//! Datum Mesh desktop shell: owns the open model, files, options and recovery, and talks to the
//! window. All calculation is in `datum-core`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod jobs;
mod mem;
mod update;

use datum_core::doc::{Doc, Op};
use datum_core::model::{self, Analysis, Model, SectionShape};
use datum_core::{bench, examples, materials, mesh, sections};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_dialog::DialogExt;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Options {
    /// Minutes between recovery saves; 0 turns them off.
    autosave: u32,
    beta: bool,
    /// auto, light or dark.
    theme: String,
    open_last: bool,
    /// Display units for new models: SI or US.
    units: String,
    snap: bool,
    grid: bool,
    rulers: bool,
    /// Contour colours: "rainbow" (blue to red), "viridis" (colour-blind safe) or "coolwarm".
    contours: String,
    /// How many colour bands (6 to 24, 0.10.21), and whether they are drawn smooth.
    bands: u32,
    smooth: bool,
    paper: String,
    landscape: bool,
    company: String,
}

impl Default for Options {
    fn default() -> Self {
        Self { autosave: 5, beta: false, theme: "auto".into(), open_last: false, units: "SI".into(), snap: true, grid: true, rulers: true, contours: "rainbow".into(), bands: 12, smooth: false, paper: "A4".into(), landscape: true, company: String::new() }
    }
}

struct App {
    doc: Doc,
    opts: Options,
    /// The last results solved, with the model they were solved for (0.10.21: for export).
    last: Option<Box<(Model, datum_core::Results)>>,
}

struct St(Mutex<App>);

impl St {
    /// A command that panicked must not lock every later one out, so a poisoned lock is reused.
    fn lock(&self) -> std::sync::MutexGuard<'_, App> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
type R<T> = Result<T, String>;

/// What the window needs after every change: the whole model (small: the mesh and results are
/// sent separately) and the document's state.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Out {
    /// The model, an imported mesh sent as its preview (0.5.5).
    m: serde_json::Value,
    path: Option<String>,
    dirty: bool,
    undo: bool,
    redo: bool,
    created: Vec<u32>,
    /// What a damaged file lost or changed when it was opened.
    warnings: Vec<String>,
}

fn out(a: &App) -> Out {
    Out { m: datum_core::solids::tet::for_window(&a.doc.m), path: a.doc.path.clone(), dirty: a.doc.dirty, undo: a.doc.can_undo(), redo: a.doc.can_redo(), created: vec![], warnings: vec![] }
}

fn dir(app: &AppHandle, data: bool) -> Option<PathBuf> {
    let d = if data { app.path().app_data_dir() } else { app.path().app_config_dir() }.ok()?;
    std::fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn fresh(a: &App, mut m: Model) -> Model {
    if m.nodes.is_empty() && m.shapes.is_empty() && (a.opts.units == "SI" || a.opts.units == "US") {
        m.units = a.opts.units.clone();
    }
    m
}

// ---------------------------------------------------------------- the geometry engine (0.7.1)

/// The design modelled with the geometry engine (sketches and solids), beside the analysis model.
struct CadSt(Mutex<datum_cad::Cad>);

impl CadSt {
    fn lock(&self) -> std::sync::MutexGuard<'_, datum_cad::Cad> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Runs one geometry-engine command (a sketch tool, a feature, undo…) and returns the scene.
#[tauri::command]
fn cad_run(st: State<CadSt>, app: State<St>, id: String, params: serde_json::Value) -> R<datum_cad::Scene> {
    let mut c = st.lock();
    c.run(&id, &params)?;
    // The geometry is part of the file: a change to it is a change to save.
    app.lock().doc.mark_unsaved();
    c.scene()
}

/// A STEP file's solids brought into the design (0.7.6), as a component named after the file;
/// 0.11.1: also IGES, FreeCAD (.FCStd) and Rhino (.3dm) files, read by the same command.
#[tauri::command]
async fn cad_import_step(app: AppHandle, st: State<'_, CadSt>, doc: State<'_, St>) -> R<Option<datum_cad::Scene>> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("3D models (STEP, IGES, FreeCAD, Rhino)", &["step", "stp", "igs", "iges", "FCStd", "fcstd", "3dm"])
        .add_filter("STEP", &["step", "stp"])
        .add_filter("IGES", &["igs", "iges"])
        .add_filter("FreeCAD", &["FCStd", "fcstd"])
        .add_filter("Rhino", &["3dm"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok())
    else {
        return Ok(None);
    };
    let mut c = st.lock();
    c.run("file.insert_step", &serde_json::json!({ "path": path }))?;
    doc.lock().doc.mark_unsaved();
    Ok(Some(c.scene()?))
}

/// The design's solids saved as a STEP or STL file (0.7.6), for other programs.
#[tauri::command]
async fn cad_export(app: AppHandle, st: State<'_, CadSt>, name: String, format: String) -> R<Option<String>> {
    let (ext, cmd) = if format == "stl" { ("stl", "file.export_stl") } else { ("step", "file.export_step") };
    let Some(path) = app.dialog().file().add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{name}.{ext}")).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    st.lock().run(cmd, &serde_json::json!({ "path": path }))?;
    Ok(Some(path.display().to_string()))
}

/// The command line installed beside the program (0.10.5, `cli/datum-mesh-cli.exe`), for Help ›
/// Command Line; None when it is not there (a development build).
#[tauri::command]
fn cli_path() -> Option<String> {
    let exe = if cfg!(windows) { "datum-mesh-cli.exe" } else { "datum-mesh-cli" };
    let d = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [d.join("cli").join(exe), d.join("resources").join("cli").join(exe), d.join(exe)].into_iter().find(|p| p.exists()).map(|p| p.display().to_string())
}

/// Gmsh, the mesher (a separate program, GPL): `DATUM_GMSH`, then the copy installed with Datum
/// Mesh (`gmsh/gmsh.exe` beside the program), then `gmsh` on the path.
fn gmsh_path() -> PathBuf {
    if let Ok(p) = std::env::var("DATUM_GMSH") {
        return p.into();
    }
    let exe = if cfg!(windows) { "gmsh.exe" } else { "gmsh" };
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        for p in [d.join("gmsh").join(exe), d.join("resources").join("gmsh").join(exe)] {
            if p.exists() {
                return p;
            }
        }
    }
    exe.into()
}

/// Mesh the design's solids (0.7.3): Gmsh fills them with tetrahedra (or, 0.11.2, maps them into hexahedra) about `size` mm
/// across (0: chosen from their size), and the mesh becomes the model's solid. Supports and loads
/// already on faces stay on the same faces of the solid (found by the face's lasting name); one
/// whose face is gone is dropped, and said so.
/// 0.11.5: meshing runs off the window's thread under the solve monitor, so Stop in the bottom
/// panel ends it (Gmsh is killed) and Automatic's choice reaches the Messages.
#[tauri::command]
async fn cad_mesh(h: AppHandle, size: f64) -> R<Out> {
    remesh_watched(h, size, false).await
}

async fn remesh_watched(h: AppHandle, size: f64, apart: bool) -> R<Out> {
    let h2 = h.clone();
    watched(h, move || remesh(&h2.state::<CadSt>(), &h2.state::<St>(), size, apart)).await?
}

/// Contact between two solids (0.8.0): the solids are meshed apart, the faces where solid `a`
/// touches solid `b` (closer than half an element) are found, and a contact with friction
/// coefficient `friction` is made on each pair, finer face first.
#[tauri::command]
async fn cad_contacts(h: AppHandle, app: State<'_, St>, a: String, b: String, friction: f64, size: f64) -> R<Out> {
    remesh_watched(h, size, true).await?;
    let mut d = app.lock();
    let ms = d.doc.m.volume.as_ref().ok_or("The solids could not be meshed.")?;
    let faces_of = |body: &str| ms.faces.iter().enumerate().filter(|(_, f)| f.name.starts_with(&format!("{body}/"))).map(|(i, _)| i as u32).collect::<Vec<u32>>();
    let (fa, fb) = (faces_of(&a), faces_of(&b));
    let h = datum_core::solids::tet::mean_edge(ms);
    let pairs = datum_core::solids::contact::touching(ms, &fa, &fb, 0.5 * h);
    if pairs.is_empty() {
        return Err(format!("{a} and {b} do not touch (nowhere closer than half an element, {:.2} mm): move one onto the other, or pick two that touch.", 0.5 * h * 1e3));
    }
    let ops = pairs.into_iter().map(|(x, y)| datum_core::doc::Op::Add { item: datum_core::doc::Item::Contact(datum_core::model::Contact { id: 0, a: datum_core::model::Target::Face { face: x }, b: datum_core::model::Target::Face { face: y }, friction }) }).collect();
    let created = d.doc.apply(datum_core::doc::Op::Batch(ops))?;
    let mut o = out(&d);
    o.created = created;
    Ok(o)
}

/// Mesh the solids again, keeping supports, loads, contacts and finer places on their faces;
/// `apart`: mesh the solids apart even with no contact yet.
fn remesh(st: &CadSt, app: &St, size: f64, apart: bool) -> R<Out> {
    let work = std::env::temp_dir().join(format!("datum-mesh-{}", std::process::id()));
    // Finer near chosen faces (0.7.7): each face's name and its size (mm).
    let fine: Vec<(String, f64)> = {
        let a = app.lock();
        let names: Vec<String> = a.doc.m.volume.as_ref().map(|v| v.faces.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
        a.doc.m.mesh.refine.iter().filter_map(|r| match r.at { datum_core::model::Target::Face { face } => names.get(face as usize).map(|n| (n.clone(), r.size * 1e3)), _ => None }).collect()
    };
    // Solids with contact between them are meshed apart (0.8.0); else touching solids are one.
    let fuse = !apart && app.lock().doc.m.contacts.is_empty();
    // 0.11.2: the elements the mesh settings ask for (Mesh › Element Type).
    // 0.11.4: hexahedra by our own mesher (seeds on edges), or Gmsh's mapping when the setting says.
    // 0.11.5: or chosen by Automatic, with Gmsh's time limit from the settings; each job in a
    // fresh folder inside `work`, removed afterwards.
    let model = app.lock().doc.m.clone();
    let meshed = st.lock().mesh_for(if size.is_finite() && size > 0.0 { size } else { 0.0 }, &fine, fuse, &model, &gmsh_path(), &work);
    let _ = std::fs::remove_dir(&work);
    let (ms, seed_warnings) = meshed?;
    let mut a = app.lock();
    let mut m = a.doc.m.clone();
    let old: Vec<String> = m.volume.as_ref().map(|v| v.faces.iter().map(|f| f.name.clone()).collect()).unwrap_or_default();
    // 0.10.14 (the standards review): what was on a face follows the face's name to the new mesh.
    // A face the solid no longer has keeps what was on it as an item to repair (it is not taken
    // off quietly), and one that comes back by name takes it back.
    let (lost, found) = datum_core::model::follow_faces(&mut m, &old, &ms.faces.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
    let mut v = ms;
    v.material = m.volume.as_ref().map(|o| o.material).filter(|id| m.materials.iter().any(|x| x.id == *id)).unwrap_or(m.materials[0].id);
    v.mats.clear();
    // 0.10.14: each solid keeps the material given to it, by its name.
    datum_core::doc::apply_body_mats(&mut v, &m.body_mats);
    m.volume = Some(Box::new(v));
    a.doc.replace(m)?;
    let mut o = out(&a);
    o.warnings.extend(seed_warnings);
    if lost > 0 {
        o.warnings.push(format!("{lost} {} on faces the solid no longer has: {} kept to repair (Model tree, Needs repair: put {} on a face, or delete). Nothing is solved until then.", if lost == 1 { "item is" } else { "items are" }, if lost == 1 { "it is" } else { "they are" }, if lost == 1 { "it" } else { "each" }));
    }
    if found > 0 {
        o.warnings.push(format!("{found} {} back on {} face{} again.", if found == 1 { "item waiting for repair is" } else { "items waiting for repair are" }, if found == 1 { "its" } else { "their" }, if found == 1 { "" } else { "s" }));
    }
    Ok(o)
}

/// A 3D frame drawn with the sketch tools (0.7.5): every straight piece of the finished sketches
/// becomes a member (`truss`: truss bars, else beams), joined where their ends meet, as one step
/// Undo takes back; the sketches are then taken out of the design (the members are the frame).
#[tauri::command]
fn cad_members(st: State<CadSt>, app: State<St>, truss: bool, plates: Option<bool>) -> R<Out> {
    let mut c = st.lock();
    let mut a = app.lock();
    let material = a.doc.m.materials.first().map(|x| x.id).unwrap_or(0);
    let (ops, used) = c.frame_ops(truss, plates.unwrap_or(false), material)?;
    let created = a.doc.apply(datum_core::doc::Op::Batch(ops))?;
    // The sketches are the members now (the frame is edited as members from here).
    let ids: Vec<u64> = c.scene()?.features.iter().filter(|f| used.contains(&f.id)).map(|f| f.id).collect();
    for id in ids {
        c.run("timeline.delete", &serde_json::json!({ "feature": id }))?;
    }
    let mut o = out(&a);
    o.created = created;
    Ok(o)
}

/// A 2D part's outline in the sketcher (0.10.13): the sketch it was last drawn with, opened again
/// when the shapes are still as it left them (its dimensions and constraints kept); else a new
/// sketch on XY drawn from the shapes. Plates and parts of assemblies are not drawn this way.
#[tauri::command]
fn cad_outline_open(st: State<CadSt>, app: State<St>) -> R<datum_cad::Scene> {
    let mut c = st.lock();
    let shapes: Vec<(datum_core::model::Geom, bool)> = app.lock().doc.m.shapes.iter().filter(|s| s.part == 0 && s.plate.is_none()).map(|s| (s.geom.clone(), s.hole)).collect();
    match (!shapes.is_empty()).then(|| c.outline_sketch(&shapes)).flatten() {
        Some(id) => {
            c.run("sketch.edit", &serde_json::json!({ "sketch": id }))?;
        }
        None => {
            // Earlier outline sketches no longer match the part: they go, and it is drawn afresh.
            let old: Vec<u64> = c.scene()?.sketches.iter().map(|s| s.id).collect();
            for id in old {
                let _ = c.run("timeline.delete", &serde_json::json!({ "feature": id }));
            }
            c.seed_outline(&shapes)?;
        }
    }
    c.scene()
}

/// A 2D part's outline from the sketch just finished (0.10.13), as one step to undo: the shapes
/// replaced, supports and loads following their edges; those left with no edge are named.
#[tauri::command]
fn cad_outline_apply(st: State<CadSt>, app: State<St>, sketch: u64) -> R<Out> {
    let c = st.lock();
    let shapes = c.outline_of(sketch)?;
    let mut a = app.lock();
    let before: Vec<(u32, String)> = a.doc.m.supports.iter().map(|s| (s.id, "support".to_string())).chain(a.doc.m.loads.iter().map(|l| (l.id, "load".to_string()))).collect();
    let created = a.doc.apply(datum_core::doc::Op::Outline { shapes, part: 0 })?;
    let gone: Vec<&(u32, String)> = before.iter().filter(|(id, _)| !a.doc.m.supports.iter().any(|s| s.id == *id) && !a.doc.m.loads.iter().any(|l| l.id == *id)).collect();
    let mut o = out(&a);
    o.created = created;
    if !gone.is_empty() {
        let (ns, nl) = (gone.iter().filter(|g| g.1 == "support").count(), gone.iter().filter(|g| g.1 == "load").count());
        o.warnings.push(format!("{} on edges the outline no longer has {} taken off: put {} back on the new edges (Undo brings the old outline back).", [(ns, "support"), (nl, "load")].iter().filter(|(n, _)| *n > 0).map(|(n, w)| format!("{n} {w}{}", if *n == 1 { "" } else { "s" })).collect::<Vec<_>>().join(" and "), if gone.len() == 1 { "was" } else { "were" }, if gone.len() == 1 { "it" } else { "them" }));
    }
    Ok(o)
}

/// A 2D frame drawn with the sketcher (0.10.13): the sketch's lines become members (`truss`:
/// truss bars), joined where they meet, as one step to undo; the sketch is then taken out.
#[tauri::command]
fn cad_frame2d_apply(st: State<CadSt>, app: State<St>, sketch: u64, truss: bool) -> R<Out> {
    let mut c = st.lock();
    let ops = c.frame2d_ops(sketch, truss)?;
    let mut a = app.lock();
    let created = a.doc.apply(datum_core::doc::Op::Batch(ops))?;
    c.run("timeline.delete", &serde_json::json!({ "feature": sketch }))?;
    let mut o = out(&a);
    o.created = created;
    Ok(o)
}

/// The edges of the solids (0.11.4), for Mesh › Seeds: each edge's lasting name, length (mm) and
/// middle; with the count each had in the last mesh by our hex mesher.
#[tauri::command]
fn cad_edges(st: State<CadSt>, app: State<St>) -> R<serde_json::Value> {
    let edges = st.lock().edges()?;
    let a = app.lock();
    let counts: std::collections::HashMap<String, u32> = a.doc.m.volume.as_ref().map(|v| v.edge_counts.iter().cloned().collect()).unwrap_or_default();
    Ok(serde_json::Value::Array(edges.into_iter().map(|e| { let n = counts.get(&e.name).copied(); serde_json::json!({ "name": e.name, "length": e.length, "at": e.at, "count": n }) }).collect()))
}

/// The element size (mm) the mesh uses when none is given.
#[tauri::command]
fn cad_auto_size(st: State<CadSt>) -> f64 {
    st.lock().auto_size()
}

/// The geometry engine's scene as it is.
#[tauri::command]
fn cad_scene(st: State<CadSt>) -> R<datum_cad::Scene> {
    st.lock().scene()
}

/// One geometry-engine command's own reply (a sketch's report, the parameters list…).
#[tauri::command]
fn cad_query(st: State<CadSt>, id: String, params: serde_json::Value) -> R<serde_json::Value> {
    st.lock().run(&id, &params)
}

/// A new, empty design for the geometry engine.
#[tauri::command]
fn cad_new(st: State<CadSt>) -> R<datum_cad::Scene> {
    let mut c = st.lock();
    *c = datum_cad::Cad::new();
    c.scene()
}

// ---------------------------------------------------------------- the model

#[tauri::command]
fn state(st: State<St>) -> Out {
    out(&st.lock())
}

#[tauri::command]
fn apply(st: State<St>, op: Op) -> R<Out> {
    let mut a = st.lock();
    let created = a.doc.apply(op)?;
    let mut o = out(&a);
    o.created = created;
    Ok(o)
}

/// Import a part's section from a DXF drawing (0.3.5): the outlines join the model as shapes and
/// holes, in one step to undo. `scale` (metres per drawing unit) overrides the units the file
/// gives. None if the person cancelled the file dialog.
#[tauri::command]
async fn import_dxf(app: AppHandle, st: State<'_, St>, scale: Option<f64>) -> R<Option<Out>> {
    let Some(path) = pick(&app, "DXF drawing", &["dxf"]) else { return Ok(None) };
    let bytes = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let imp = datum_core::dxf::read(&String::from_utf8_lossy(&bytes), scale)?;
    let mut a = st.lock();
    if !a.doc.m.analysis.is_plane() {
        return Err("A DXF brings in a part's section: switch to a part (plane stress, axisymmetric, a 3D solid, …) on Home first.".into());
    }
    let material = a.doc.m.materials.first().map(|x| x.id).ok_or("Add a material first.")?;
    let (n, holes) = (imp.shapes.iter().filter(|s| !s.1).count(), imp.shapes.iter().filter(|s| s.1).count());
    let ops = imp.shapes.into_iter().map(|(geom, hole)| Op::Add { item: datum_core::doc::Item::Shape(datum_core::model::Shape { id: 0, name: String::new(), hole, material, geom, plate: None, part: 0 }) }).collect();
    let created = a.doc.apply(Op::Batch(ops))?;
    let mut o = out(&a);
    o.created = created;
    o.warnings = std::iter::once(format!("Imported {n} {} and {holes} {} from {}.", if n == 1 { "shape" } else { "shapes" }, if holes == 1 { "hole" } else { "holes" }, path.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default())).chain(imp.warnings).collect();
    Ok(Some(o))
}

/// The part's section as a DXF drawing (0.3.5), for the window to save.
#[tauri::command]
fn export_dxf(st: State<St>) -> String {
    datum_core::dxf::write(&st.lock().doc.m)
}

#[tauri::command]
fn history(st: State<St>, redo: bool) -> Out {
    let mut a = st.lock();
    if redo {
        a.doc.redo();
    } else {
        a.doc.undo();
    }
    out(&a)
}

#[tauri::command]
fn examples_list() -> Vec<examples::Example> {
    // The modelled examples (0.7.4) under the same headings, before each heading's older ones.
    let mut v: Vec<examples::Example> = datum_cad::examples::list().into_iter().map(|e| examples::Example { id: e.id, name: e.name, what: e.what, analysis: Analysis::Solid, group: e.group }).collect();
    v.extend(examples::list());
    let order = |g: &str| examples::GROUPS.iter().position(|x| *x == g).unwrap_or(usize::MAX);
    v.sort_by_key(|e| if e.group == "Blank" { 0 } else { 1 + order(e.group) });
    v
}

/// A new model: a worked example by id, or a blank one of a kind (frame, stress, strain, heat).
#[tauri::command]
async fn new_model(st: State<'_, St>, cad: State<'_, CadSt>, example: Option<String>, analysis: Option<Analysis>) -> R<Out> {
    // A modelled example (0.7.4): its design, meshed by Gmsh, with its supports, loads and steps.
    // Meshed off the window's thread (0.9.1: the window froze while Gmsh ran).
    if let Some(id) = example.clone().filter(|id| id.starts_with("m-")) {
        let (c, m) = tauri::async_runtime::spawn_blocking(move || -> R<_> {
            let (c, setup) = datum_cad::examples::build(&id)?;
            let work = std::env::temp_dir().join(format!("datum-mesh-{}-{id}", std::process::id()));
            // 0.11.4: in the elements its mesh settings ask for (the tube in bricks by our own mesher).
            let ms = c.mesh_for(setup.size, &[], true, &setup.model, &gmsh_path(), &work).map(|x| x.0);
            let _ = std::fs::remove_dir_all(&work);
            let ms = ms.map_err(|e| format!("This example is meshed when it opens, and meshing failed: {e}"))?;
            Ok((c, datum_cad::examples::place(&setup, ms)?))
        })
        .await
        .map_err(|e| e.to_string())??;
        *cad.lock() = c;
        let mut a = st.lock();
        let m = fresh(&a, m);
        a.doc = Doc::new(m);
        return Ok(out(&a));
    }
    *cad.lock() = datum_cad::Cad::new();
    let mut a = st.lock();
    let m = match example.as_deref() {
        Some(id) => examples::get(id).ok_or("That example does not exist.")?,
        None => Model::new(analysis.unwrap_or_default()),
    };
    let m = fresh(&a, m);
    a.doc = Doc::new(m);
    Ok(out(&a))
}

/// File › Import Mesh (0.5.5): a tetrahedral mesh from a mesher (Gmsh `.msh`, or `.inp` in the
/// CalculiX input format) as a new 3D solid; its coordinates are in `unit` metres (0.001 for mm).
#[tauri::command]
async fn import_mesh(app: AppHandle, st: State<'_, St>, path: Option<String>, unit: f64) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Tetrahedral mesh", &["msh", "inp"])) else { return Ok(None) };
    if !(unit.is_finite() && unit > 0.0) {
        return Err("The mesh's units must be a positive length.".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut ms = if ext == "inp" { datum_core::solids::tet::read_inp(&text, unit)? } else { datum_core::solids::tet::read_msh(&text, unit)? };
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Imported mesh".into());
    ms.source = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut a = st.lock();
    let mut m = fresh(&a, Model::new(Analysis::Solid));
    m.name = name;
    ms.material = m.materials[0].id;
    m.volume = Some(Box::new(ms));
    m.check()?;
    a.doc = Doc::new(m);
    Ok(Some(out(&a)))
}

/// The flag the solve running now watches (0.9.1): Solve › Stop sets it.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

/// Run `f` off the window's thread, its progress sent to the window as `solver` events: batches of
/// `datum_core::progress::Event`, about ten a second (the latest time only, of a time-stepped solve).
async fn watched<T: Send + 'static>(app: AppHandle, f: impl FnOnce() -> T + Send + 'static) -> R<T> {
    use datum_core::progress::{watch, Event};
    use std::{cell::RefCell, rc::Rc, time::Instant};
    let flag = Arc::new(AtomicBool::new(false));
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(flag.clone());
    let r = tauri::async_runtime::spawn_blocking(move || {
        let buf = Rc::new(RefCell::new((Vec::<Event>::new(), Instant::now())));
        let (b2, a2) = (buf.clone(), app.clone());
        let sink = move |e: &Event| {
            let mut b = b2.borrow_mut();
            if matches!(e, Event::Time { .. }) && matches!(b.0.last(), Some(Event::Time { .. })) {
                b.0.pop();
            }
            b.0.push(e.clone());
            if b.1.elapsed().as_millis() >= 100 || b.0.len() >= 500 {
                let _ = a2.emit("solver", &b.0);
                b.0.clear();
                b.1 = Instant::now();
            }
        };
        let out = watch(sink, flag, f);
        let rest = std::mem::take(&mut buf.borrow_mut().0);
        if !rest.is_empty() {
            let _ = app.emit("solver", &rest);
        }
        out
    })
    .await
    .map_err(|e| e.to_string());
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    r
}

/// Solve › Stop (0.9.1): the solve running ends at its next increment or time step, keeping what
/// it has reached.
#[tauri::command]
fn stop_solve() -> bool {
    match RUNNING.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(f) => {
            f.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// Solve the open model: frames and trusses, plane stress or strain, or heat conduction. Parts are
/// meshed first. Runs off the window's thread, its progress shown in the solver monitor.
#[tauri::command]
async fn solve(app: AppHandle, st: State<'_, St>, which: Option<datum_core::cases::Which>) -> R<serde_json::Value> {
    let m = st.lock().doc.m.clone();
    let (m2, r) = watched(app, move || datum_core::solve_for(&m, which).map(|r| (m, r))).await??;
    let v = small(&r);
    st.lock().last = Some(Box::new((m2, r)));
    Ok(v)
}

/// Results › Export (0.10.21): the last results solved, written by the engine as CSV or as a VTU
/// file, saved where the person picks.
#[tauri::command]
async fn export_results(app: AppHandle, st: State<'_, St>, format: datum_core::export::Format) -> R<Option<String>> {
    let (text, name) = {
        let a = st.lock();
        let Some(l) = a.last.as_ref() else { return Err("Solve first: there are no results to export yet.".into()) };
        let ext = if format == datum_core::export::Format::Csv { "csv" } else { "vtu" };
        (datum_core::export::write(&l.0, &l.1, format), format!("{} results.{ext}", if l.0.name.trim().is_empty() { "Model" } else { l.0.name.trim() }))
    };
    save_as(&app, &name, text.as_bytes())
}

/// Combinations by rule (0.10.3): what the rule would make from the model's cases, before it is
/// applied (the dialog's preview).
#[tauri::command]
fn combos_preview(st: State<'_, St>, rule: datum_core::model::ComboRule) -> R<Vec<datum_core::model::Combo>> {
    datum_core::cases::by_rule(&st.lock().doc.m, &rule)
}

/// The largest and smallest member forces and reactions over every combination (0.3.3).
#[tauri::command]
async fn envelope(st: State<'_, St>) -> R<datum_core::cases::Envelope> {
    let m = st.lock().doc.m.clone();
    tauri::async_runtime::spawn_blocking(move || datum_core::cases::envelope(&m)).await.map_err(|e| e.to_string())?
}

/// The steel section tables (0.3.3).
#[tauri::command]
fn sections_library() -> Vec<datum_core::steel::LibSection> {
    datum_core::steel::library()
}

/// Results with their long arrays packed small for the window (`datum_core::wire`).
fn small<T: Serialize>(r: &T) -> serde_json::Value {
    datum_core::wire::encode(serde_json::to_value(r).unwrap_or_default())
}

/// The lowest natural frequencies and mode shapes of the open model (0.2.2).
#[tauri::command]
async fn modes(app: AppHandle, st: State<'_, St>, count: usize) -> R<serde_json::Value> {
    let m = st.lock().doc.m.clone();
    watched(app, move || datum_core::modes(&m, count).map(|r| small(&r))).await?
}

/// The lowest buckling load factors and shapes of the open frame (0.2.3; 3D frames 0.2.6), sent as modes.
#[tauri::command]
async fn buckling(app: AppHandle, st: State<'_, St>, count: usize, which: Option<datum_core::cases::Which>) -> R<serde_json::Value> {
    let m = st.lock().doc.m.clone();
    watched(app, move || datum_core::buckling_for(&m, count, which).map(|r| small(&r))).await?
}

/// Mesh the open part without solving it (the Mesh view and its statistics).
#[tauri::command]
async fn mesh(st: State<'_, St>) -> R<serde_json::Value> {
    let m = st.lock().doc.m.clone();
    if !m.analysis.is_plane() {
        return Err("Frames and trusses are not meshed: each member is one element.".into());
    }
    tauri::async_runtime::spawn_blocking(move || mesh::mesh(&m).map(|r| small(&r))).await.map_err(|e| e.to_string())?
}

/// The materials library (from Datum Atlas, with sources).
#[tauri::command]
fn materials_library() -> Vec<materials::LibMaterial> {
    materials::library()
}

/// The verification benchmarks, solved now by this version's engine.
#[tauri::command]
async fn verification() -> R<Vec<bench::Check>> {
    tauri::async_runtime::spawn_blocking(bench::run).await.map_err(|e| e.to_string())
}

/// What the benchmarks do not yet check (0.10.6), for Help › Verification.
#[tauri::command]
fn not_verified() -> Vec<bench::Gap> {
    bench::not_verified()
}

/// Area, second moment of area and extreme-fibre distance of a section, for the window.
#[tauri::command]
fn section_props(shape: SectionShape) -> R<sections::Props> {
    sections::props(&shape)
}

/// The mechanics checks of every design member and the storey drift (0.10.4): each combination
/// solved on its own.
#[tauri::command]
async fn mech_checks(st: State<'_, St>) -> R<datum_core::frames::mech::Report> {
    let m = st.lock().doc.m.clone();
    tauri::async_runtime::spawn_blocking(move || datum_core::frames::mech::run(&m)).await.map_err(|e| e.to_string())?
}

/// Values at a distance along a design member (0.10.4), under a case or combination.
#[tauri::command]
async fn member_values(st: State<'_, St>, id: u32, at: f64, which: Option<datum_core::cases::Which>) -> R<datum_core::frames::mech::Probe> {
    let m = st.lock().doc.m.clone();
    tauri::async_runtime::spawn_blocking(move || datum_core::frames::mech::along(&m, which, id, at)).await.map_err(|e| e.to_string())?
}

/// A design member's chain and segments (0.10.4), for its card.
#[tauri::command]
fn design_member(st: State<'_, St>, id: u32) -> R<datum_core::frames::design::Info> {
    datum_core::frames::design::info(&st.lock().doc.m, id)
}

/// Every property of a section in one table (0.10.4): elastic and plastic moduli, radii of gyration.
#[tauri::command]
fn section_table(shape: SectionShape) -> R<sections::Table> {
    sections::table(&shape)
}

/// Solve › Model Check (0.10.3): what would spoil a frame's solve, each with the items to go to.
#[tauri::command]
fn model_check(st: State<'_, St>, near: f64) -> Vec<datum_core::frames::check::Finding> {
    datum_core::frames::check::model_check(&st.lock().doc.m, near)
}

// ---------------------------------------------------------------- files

/// The model as written to a .dmesh file, with the geometry engine's design (0.7.1) under
/// `geometry` when it has anything in it.
fn file_text(a: &App, cad: &datum_cad::Cad) -> String {
    let text = model::to_json(&a.doc.m);
    if cad.is_empty() {
        return text;
    }
    match (serde_json::from_str::<serde_json::Value>(&text), cad.to_json()) {
        (Ok(serde_json::Value::Object(mut o)), Ok(g)) => {
            o.insert("geometry".into(), g);
            serde_json::to_string_pretty(&serde_json::Value::Object(o)).unwrap_or(text)
        }
        _ => text,
    }
}

/// A .dmesh file's text split into the model's and the geometry engine's design (none in files
/// before 0.7.1, or one that cannot be read, said in the warnings).
fn split_file(text: &str) -> (String, Option<datum_cad::Cad>, Vec<String>) {
    let Ok(serde_json::Value::Object(mut o)) = serde_json::from_str::<serde_json::Value>(text) else { return (text.to_string(), None, vec![]) };
    let Some(g) = o.remove("geometry") else { return (text.to_string(), None, vec![]) };
    let rest = serde_json::to_string(&serde_json::Value::Object(o)).unwrap_or_default();
    match datum_cad::Cad::from_json(g) {
        Ok(c) => (rest, Some(c), vec![]),
        Err(e) => (rest, None, vec![e]),
    }
}


fn pick(app: &AppHandle, name: &str, exts: &[&str]) -> Option<PathBuf> {
    app.dialog().file().add_filter(name, exts).blocking_pick_file().and_then(|f| f.into_path().ok())
}

#[tauri::command]
async fn open(app: AppHandle, st: State<'_, St>, cad: State<'_, CadSt>, path: Option<String>) -> R<Option<Out>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Datum Mesh model", &["dmesh"])) else { return Ok(None) };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let (text, geometry, lost) = split_file(&text);
    let (mut m, mut warnings) = model::from_json(&text)?;
    // 0.11.6: lost geometry is a repair to accept too.
    model::note_repairs(&mut m, &lost);
    warnings.extend(lost);
    remember(&app, &path);
    *cad.lock() = geometry.unwrap_or_default();
    let mut a = st.lock();
    a.doc = Doc::new(m);
    a.doc.path = Some(path.display().to_string());
    let mut o = out(&a);
    o.warnings = warnings;
    Ok(Some(o))
}

#[tauri::command]
async fn save(app: AppHandle, st: State<'_, St>, cad: State<'_, CadSt>, as_new: bool) -> R<Option<Out>> {
    let (known, name) = {
        let a = st.lock();
        (a.doc.path.clone().filter(|_| !as_new), a.doc.m.name.clone())
    };
    let path = match known {
        Some(p) => PathBuf::from(p),
        None => match app.dialog().file().add_filter("Datum Mesh model", &["dmesh"]).set_file_name(format!("{name}.dmesh")).blocking_save_file() {
            Some(f) => f.into_path().map_err(|e| e.to_string())?,
            None => return Ok(None),
        },
    };
    let mut a = st.lock();
    write_safely(&path, file_text(&a, &cad.lock()).as_bytes()).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    a.doc.path = Some(path.display().to_string());
    a.doc.mark_saved();
    remember(&app, &path);
    clear_recovery(&app);
    Ok(Some(out(&a)))
}

/// Saves a picture or a file the window made (SVG text, PNG data URL, CSV text).
#[tauri::command]
async fn save_file(app: AppHandle, name: String, data: String) -> R<Option<String>> {
    let bytes = match data.strip_prefix("data:").and_then(|d| d.split_once(";base64,")) {
        Some((_, b64)) => base64_decode(b64)?,
        None => data.into_bytes(),
    };
    save_as(&app, &name, &bytes)
}

/// Ask where to save a file named `name` (its extension the filter), and write it there safely.
fn save_as(app: &AppHandle, name: &str, bytes: &[u8]) -> R<Option<String>> {
    let ext = name.rsplit('.').next().unwrap_or("txt").to_string();
    let Some(path) = app.dialog().file().add_filter(ext.to_uppercase(), &[&ext]).set_file_name(name).blocking_save_file().and_then(|f| f.into_path().ok()) else { return Ok(None) };
    write_safely(&path, bytes).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

/// Write a file so a crash or a full disk never leaves it half written: write a temporary file
/// beside it, flush it to disk, then rename it over the old one (0.1.1 review).
fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("{}.saving", path.extension().and_then(|e| e.to_str()).unwrap_or("tmp")));
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn base64_decode(s: &str) -> R<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        acc = acc << 6 | val(c).ok_or("The picture data is damaged.")? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------- options, recovery, recent

fn options_file(app: &AppHandle) -> Option<PathBuf> {
    dir(app, false).map(|d| d.join("options.json"))
}

#[tauri::command]
fn options(st: State<St>) -> Options {
    st.lock().opts.clone()
}

#[tauri::command]
fn set_options(app: AppHandle, st: State<St>, opts: Options) -> Out {
    if let Some(f) = options_file(&app) {
        let _ = write_safely(&f, serde_json::to_string(&opts).unwrap_or_default().as_bytes());
    }
    let mut a = st.lock();
    a.opts = opts;
    out(&a)
}

#[derive(Serialize, Deserialize)]
struct Recovery {
    name: String,
    path: Option<String>,
    saved: String,
}

fn recovery_files(app: &AppHandle) -> Option<(PathBuf, PathBuf)> {
    dir(app, true).map(|d| (d.join("recovery.dmesh"), d.join("recovery.json")))
}

fn clear_recovery(app: &AppHandle) {
    if let Some((a, b)) = recovery_files(app) {
        let _ = std::fs::remove_file(a);
        let _ = std::fs::remove_file(b);
    }
}

#[tauri::command]
fn autosave(app: AppHandle, st: State<St>, cad: State<CadSt>) {
    let a = st.lock();
    if let (true, Some((file, meta))) = (a.doc.dirty, recovery_files(&app)) {
        let info = Recovery { name: a.doc.m.name.clone(), path: a.doc.path.clone(), saved: chrono::Local::now().format("%d-%b-%y %H:%M").to_string() };
        let _ = write_safely(&file, file_text(&a, &cad.lock()).as_bytes());
        let _ = write_safely(&meta, serde_json::to_string(&info).unwrap_or_default().as_bytes());
    }
}

#[tauri::command]
fn recovery(app: AppHandle) -> Option<Recovery> {
    let (file, meta) = recovery_files(&app)?;
    file.exists().then_some(())?;
    serde_json::from_str(&std::fs::read_to_string(meta).ok()?).ok()
}

#[tauri::command]
fn recover(app: AppHandle, st: State<St>, cad: State<CadSt>, keep: bool) -> R<Option<Out>> {
    let info = recovery(app.clone());
    let files = recovery_files(&app);
    if !keep {
        clear_recovery(&app);
        return Ok(None);
    }
    let (file, _) = files.ok_or("No recovered model was found.")?;
    let (text, geometry, lost) = split_file(&std::fs::read_to_string(file).map_err(|e| e.to_string())?);
    let (mut m, mut warnings) = model::from_json(&text)?;
    // 0.11.6: lost geometry is a repair to accept too.
    model::note_repairs(&mut m, &lost);
    warnings.extend(lost);
    *cad.lock() = geometry.unwrap_or_default();
    let mut a = st.lock();
    a.doc = Doc::new(m);
    a.doc.path = info.and_then(|i| i.path);
    a.doc.mark_unsaved();
    let mut o = out(&a);
    o.warnings = warnings;
    Ok(Some(o))
}

fn recent_paths(app: &AppHandle) -> Vec<String> {
    options_file(app).map(|f| f.with_file_name("recent.json")).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn remember(app: &AppHandle, path: &Path) {
    let p = path.display().to_string();
    let mut v = recent_paths(app);
    v.retain(|x| *x != p);
    v.insert(0, p);
    v.truncate(12);
    if let Some(f) = options_file(app).map(|f| f.with_file_name("recent.json")) {
        let _ = write_safely(&f, serde_json::to_string(&v).unwrap_or_default().as_bytes());
    }
}

#[derive(Serialize)]
struct Recent {
    path: String,
    name: String,
    /// The folder it is in (0.11.14: shown on Home beside its name).
    folder: String,
    /// When it was last changed, or empty when the file is no longer there.
    modified: String,
    /// The file has been moved or deleted since (0.11.14: Home shows it as such).
    missing: bool,
}

#[tauri::command]
fn recent(app: AppHandle) -> Vec<Recent> {
    recent_paths(&app)
        .into_iter()
        .filter_map(|p| {
            let path = Path::new(&p);
            let name = path.file_stem()?.to_string_lossy().into_owned();
            let folder = path.parent().map(|f| f.display().to_string()).unwrap_or_default();
            let when = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok());
            let modified = when.map(|m| chrono::DateTime::<chrono::Local>::from(m).format("%d-%b-%y %H:%M").to_string()).unwrap_or_default();
            Some(Recent { missing: when.is_none(), path: p, name, folder, modified })
        })
        .collect()
}

/// A worked example's picture (0.11.14): its solved result as the window draws it, made by
/// tools/example-pictures.sh and installed beside the program (`pictures/<id>.webp`, not in the
/// window's code). An error when there is none; the window then draws the example's outline.
#[tauri::command]
fn example_picture(app: AppHandle, id: String) -> R<tauri::ipc::Response> {
    if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("No such example.".into());
    }
    let file = format!("{id}.webp");
    let mut dirs: Vec<PathBuf> = app.path().resource_dir().map(|d| vec![d.join("pictures")]).unwrap_or_default();
    if cfg!(debug_assertions) {
        dirs.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("pictures"));
    }
    dirs.iter().find_map(|d| std::fs::read(d.join(&file)).ok()).map(tauri::ipc::Response::new).ok_or_else(|| "No picture for this example.".into())
}

/// tools/example-pictures.sh (0.11.14, debug builds only): with `DATUM_PICTURES` set to a folder,
/// the window opens and solves each example (those in `DATUM_PICTURES_IDS`, or all) and hands the
/// script the part of the screen to keep. None otherwise.
#[tauri::command]
fn picture_plan() -> Option<Vec<String>> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var_os("DATUM_PICTURES")?;
    let only: Vec<String> = std::env::var("DATUM_PICTURES_IDS").unwrap_or_default().split([',', ' ']).filter(|s| !s.is_empty()).map(String::from).collect();
    Some(examples_list().into_iter().filter(|e| e.group != "Blank" && (only.is_empty() || only.iter().any(|o| o == e.id))).map(|e| e.id.to_string()).collect())
}

/// The window has drawn an example: the rectangle (x, y, w, h in screen pixels) for the script to
/// take, as `<id>.rect` in the pictures folder. `done` (no rectangle) says every one is drawn.
#[tauri::command]
fn picture_ready(id: String, rect: Option<[i64; 4]>) -> R<()> {
    let Some(dir) = std::env::var_os("DATUM_PICTURES").filter(|_| cfg!(debug_assertions)) else { return Err("Not making pictures.".into()) };
    let dir = PathBuf::from(dir);
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err("No such example.".into());
    }
    let text = rect.map(|[x, y, w, h]| format!("{w}x{h}+{x}+{y}\n")).unwrap_or_default();
    std::fs::write(dir.join(format!("{id}.rect")), text).map_err(|e| e.to_string())
}

/// Whether the script has taken the picture (it removes `<id>.rect`).
#[tauri::command]
fn picture_taken(id: String) -> bool {
    std::env::var_os("DATUM_PICTURES").is_none_or(|d| !PathBuf::from(d).join(format!("{id}.rect")).exists())
}

#[tauri::command]
fn startup_file(app: AppHandle, st: State<St>) -> Option<String> {
    let last = || if st.lock().opts.open_last { recent_paths(&app).into_iter().find(|p| Path::new(p).exists()) } else { None };
    std::env::args().skip(1).find(|a| { let l = a.to_lowercase(); l.ends_with(".dmesh") || l.ends_with(".dlink") }).or_else(last)
}

/// Datum Link (0.5.4, docs/LINKS.md): write a packet for another Datum app to
/// `%LOCALAPPDATA%\Datum\links` and start that app with it when it is installed. Returns what
/// happened, for the window to say.
#[tauri::command]
fn send_link(app: AppHandle, st: State<St>, to: String, title: String, what: datum_core::link::Outgoing) -> R<String> {
    let name = datum_core::link::APPS.iter().find(|a| a.0 == to).map(|a| a.1).ok_or("Unknown Datum app.")?;
    let file = st.lock().doc.path.as_deref().and_then(|p| Path::new(p).file_name().map(|f| f.to_string_lossy().into_owned())).unwrap_or_default();
    let now = chrono::Utc::now();
    let text = datum_core::link::envelope(&to, &title, &file, &what, &now.to_rfc3339())?;
    let base = app.path().local_data_dir().map_err(|e| e.to_string())?;
    let dir = base.join("Datum").join("links");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make the links folder: {e}"))?;
    let path = dir.join(format!("{}-{}.dlink", now.format("%Y%m%d-%H%M%S"), to));
    std::fs::write(&path, &text).map_err(|e| format!("Could not write the link file: {e}"))?;
    // Each Datum app installs for the user in %LOCALAPPDATA%\<its name>.
    let exe = std::fs::read_dir(base.join(name)).ok().and_then(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) && !p.file_name().is_some_and(|f| f.to_string_lossy().to_lowercase().contains("unins"))));
    match exe {
        Some(x) => {
            std::process::Command::new(x).arg(&path).spawn().map_err(|e| format!("Could not start {name}: {e}"))?;
            Ok(format!("Sent to {name}."))
        }
        None => Ok(format!("{name} is not installed on this computer. The data is saved in {} and copied, ready to paste; {name} is at edgar-mendonca.github.io/Datum.", path.display())),
    }
}

/// Datum Link: read a packet another Datum app made for Datum Mesh (a material from Datum
/// Atlas), from the given file or one picked. Returns who sent it and the material.
#[tauri::command]
async fn read_link(app: AppHandle, path: Option<String>) -> R<Option<(String, datum_core::model::Material)>> {
    let Some(path) = path.map(PathBuf::from).or_else(|| pick(&app, "Datum link", &["dlink"])) else { return Ok(None) };
    let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
    let (who, datum_core::link::Incoming::Material(m)) = datum_core::link::read(&text)?;
    Ok(Some((who, m)))
}

/// Opens one of the project's GitHub pages in the browser (only those).
#[tauri::command]
fn open_url(url: String) -> R<()> {
    if !url.starts_with("https://github.com/Edgar-Mendonca/Datum-Mesh") && !url.starts_with("https://edgar-mendonca.github.io/Datum") {
        return Err("Only the Datum GitHub pages can be opened.".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&url).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
fn quit(app: AppHandle) {
    clear_recovery(&app);
    app.exit(0);
}

#[tauri::command]
async fn check_update(st: State<'_, St>) -> R<update::Info> {
    let beta = st.lock().opts.beta;
    tauri::async_runtime::spawn_blocking(move || update::check(beta)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_update(app: AppHandle, url: String, sums: Option<String>) -> R<()> {
    tauri::async_runtime::spawn_blocking(move || update::install(&app, &url, sums.as_deref())).await.map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let opts: Options = options_file(app.handle()).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            let a = App { doc: Doc::new(Model::new(Analysis::Frame)), opts, last: None };
            let m = fresh(&a, Model::new(Analysis::Frame));
            app.manage(St(Mutex::new(App { doc: Doc::new(m), ..a })));
            app.manage(CadSt(Mutex::new(datum_cad::Cad::new())));
            jobs::manage(app.handle());
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                if w.state::<St>().lock().doc.dirty {
                    api.prevent_close();
                    let _ = w.emit("close-requested", ());
                } else {
                    clear_recovery(w.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            stop_solve,
            cad_run, cad_scene, cad_outline_open, cad_outline_apply, cad_frame2d_apply, cad_mesh, cad_contacts, cad_import_step, cad_export, cad_auto_size, cad_edges, cad_members, cad_new, cad_query, state, apply, history, examples_list, new_model, section_props, section_table, design_member, mech_checks, cli_path, not_verified, member_values, model_check, combos_preview, solve, envelope, sections_library, import_dxf, export_dxf, modes, buckling, mesh, materials_library, verification, open, save, save_file,
            jobs::jobs_state, jobs::jobs_add, jobs::jobs_add_files, jobs::jobs_cancel, jobs::jobs_remove, jobs::jobs_move, jobs::jobs_limit, jobs::job_differs, jobs::job_load, jobs::job_results,
            jobs::python_info, jobs::python_examples, jobs::python_run, jobs::python_stop,
            options, set_options, export_results, autosave, recovery, recover, recent, startup_file, open_url, send_link, read_link, import_mesh, version, quit, check_update, install_update,
            example_picture, picture_plan, picture_ready, picture_taken, mem::memory
        ])
        .run(tauri::generate_context!())
        .expect("Datum Mesh failed to start");
}

#[cfg(test)]
mod tests {
    #[test]
    fn saving_replaces_the_file_whole_and_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("datum-mesh-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("model.dmesh");
        super::write_safely(&f, b"first, and longer than the second").unwrap();
        super::write_safely(&f, b"second").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file left");
        // A folder that does not exist: an error, and nothing written.
        assert!(super::write_safely(&dir.join("no/such/model.dmesh"), b"x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
