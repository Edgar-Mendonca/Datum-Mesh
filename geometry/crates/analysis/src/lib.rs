//! Datum Mesh analysis of a design's solids (0.7.0).
//!
//! A [`Study`] is what the Simulation workspace sets up: one material, supports and loads on
//! faces named as the modeller names them (so they follow the faces through edits), and an
//! element size. It is saved in the design under [`METADATA_KEY`].
//!
//! Meshing: the solids go to Gmsh (a separate program, GPL, run as its own process) as STEP; it
//! fuses touching solids so they share nodes, marks every surface, and writes quadratic
//! tetrahedra. Each mesh surface is then traced back to the model face it lies on, by the
//! model's own surface triangles, so supports and loads find their facets.
//!
//! Solving: the mesh, the material and the supports and loads become a `datum_core` model of an
//! imported mesh, solved by its verified tetrahedra (benchmark 28 and on).

use datum_core::model::{Analysis, Load, LoadKind, Model, Support, SupportKind, Target};
use datum_core::solids::tet::TetMesh;
use serde::{Deserialize, Serialize};
use datum_geo_geom::Mesh;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where a study is kept in the design's metadata.
pub const METADATA_KEY: &str = "com.edgarmendonca.datummesh.study";

/// How a set of faces is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hold {
    /// Held still.
    Fixed,
    /// Free to slide on the face, held across it.
    Roller,
    /// A plane of symmetry: held across it.
    Symmetry,
}

/// What pushes on a set of faces.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Push {
    /// A force (N) shared over the faces by area, along X, Y, Z of the design.
    Force { x: f64, y: f64, z: f64 },
    /// A pressure (Pa) on the faces, pushing into the solid.
    Pressure { p: f64 },
}

/// A face of a solid, by the solid's name and the face's persistent name.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FaceRef {
    pub body: String,
    pub face: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupportSet {
    pub id: u32,
    pub hold: Hold,
    pub faces: Vec<FaceRef>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoadSet {
    pub id: u32,
    pub push: Push,
    pub faces: Vec<FaceRef>,
}

/// The analysis set up on a design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Study {
    /// The material's id in the library (`datum_core::materials`).
    pub material: String,
    pub supports: Vec<SupportSet>,
    pub loads: Vec<LoadSet>,
    /// Element size (mm); 0: chosen from the solids' size.
    pub size: f64,
    pub next: u32,
}

impl Default for Study {
    fn default() -> Self {
        Study { material: "steel-1020".into(), supports: vec![], loads: vec![], size: 0.0, next: 1 }
    }
}

impl Study {
    /// The study saved in a design's metadata (or a new one).
    pub fn from_json(v: Option<&serde_json::Value>) -> Study {
        v.and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
    /// What is still missing before it can be solved, in words (empty: ready).
    pub fn missing(&self) -> Vec<&'static str> {
        let mut v = vec![];
        if datum_core::materials::get(&self.material).is_none() {
            v.push("a material");
        }
        if self.supports.is_empty() {
            v.push("a support (hold a face)");
        }
        if self.loads.is_empty() {
            v.push("a load (push on a face)");
        }
        v
    }
}

/// The materials offered: (id, name, family).
pub fn materials() -> Vec<(String, String, String)> {
    datum_core::materials::library().into_iter().map(|m| (m.id, m.name, m.family)).collect()
}

/// One solid to mesh: its name, the modelling core's body, its surface triangles with the face of
/// each, and its faces' names.
pub struct Solid<'a> {
    pub name: &'a str,
    pub body: &'a datum_geo_kernel::Body,
    pub surface: &'a Mesh,
    pub face_names: &'a [String],
}

/// A study's mesh: the tetrahedra (m), and for each of its faces the model face it lies on.
pub struct Meshed {
    pub mesh: TetMesh,
    pub owner: Vec<Option<FaceRef>>,
}

/// The element size (mm) for solids this big when none is given: about a twentieth of the
/// largest extent.
pub fn auto_size(solids: &[Solid]) -> f64 {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for s in solids {
        for p in &s.surface.positions {
            for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                lo[k] = lo[k].min(v);
                hi[k] = hi[k].max(v);
            }
        }
    }
    let span = (0..3).map(|k| hi[k] - lo[k]).fold(0.0_f64, f64::max);
    if span.is_finite() && span > 0.0 { span / 20.0 } else { 5.0 }
}

/// 0.11.5: one physical volume per solid, `B1`, `B2`, … in the order the solids were written,
/// so each element's solid is read from the mesh, never guessed. Fusing touching solids keeps
/// their volumes' numbers; solids that overlap are cut into pieces, more than there were solids
/// or under new numbers, and are refused (an element there would belong to two solids).
const VOLUMES: &str = r#"w() = Volume{:};
If (#w() != #v())
  Error("DATUM-OVERLAP %g solids became %g pieces", #v(), #w());
  Exit;
EndIf
For i In {0:#w()-1}
  kept = 0;
  For j In {0:#v()-1}
    If (w(i) == v(j))
      kept = 1;
    EndIf
  EndFor
  If (kept == 0)
    Error("DATUM-OVERLAP piece %g is none of the solids", w(i));
    Exit;
  EndIf
  Physical Volume(Sprintf("B%g", w(i))) = {w(i)};
EndFor
"#;

/// The Gmsh script: read the solids, fuse touching ones, name every surface `S<tag>`, mesh in
/// quadratic tetrahedra of about `size` (mm) and save as text.
pub fn gmsh_script(step: &str, msh: &str, size: f64) -> String {
    gmsh_script_fine(step, msh, size, &[], true)
}

/// A region meshed finer (0.7.7): a box (mm, the design's axes) and the element size inside it.
pub type Fine = ([f64; 3], [f64; 3], f64);

/// The Gmsh script, with elements of `fine.2` (mm) inside each box of `fine`, growing to `size`
/// over a few elements outside it (box size fields, the smallest of them taken).
/// `fuse`: touching solids are fused (meshed as one, sharing nodes where they touch); else each is
/// meshed on its own, for contact between them (0.8.0).
pub fn gmsh_script_fine(step: &str, msh: &str, size: f64, fine: &[Fine], fuse: bool) -> String {
    let fragments = if fuse { "If (#v() > 1)\n  BooleanFragments{ Volume{:}; Delete; }{}\nEndIf\n" } else { "" };
    let volumes = VOLUMES;
    let mut fields = String::new();
    for (i, (lo, hi, h)) in fine.iter().enumerate() {
        let pad = h * 0.5;
        fields.push_str(&format!(
            "Field[{n}] = Box;\nField[{n}].VIn = {h};\nField[{n}].VOut = {size};\nField[{n}].XMin = {};\nField[{n}].XMax = {};\nField[{n}].YMin = {};\nField[{n}].YMax = {};\nField[{n}].ZMin = {};\nField[{n}].ZMax = {};\nField[{n}].Thickness = {t};\n",
            lo[0] - pad, hi[0] + pad, lo[1] - pad, hi[1] + pad, lo[2] - pad, hi[2] + pad,
            n = i + 1,
            t = 3.0 * size,
        ));
    }
    if !fine.is_empty() {
        let list = (1..=fine.len()).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
        fields.push_str(&format!("Field[{m}] = Min;\nField[{m}].FieldsList = {{{list}}};\nBackground Field = {m};\nMesh.MeshSizeExtendFromBoundary = 0;\n", m = fine.len() + 1));
    }
    let min = fine.iter().map(|f| f.2 / 2.0).fold(size / 10.0, f64::min);
    format!(
        r#"SetFactory("OpenCASCADE");
Merge "{step}";
v() = Volume{{:}};
{fragments}{volumes}s() = Surface{{:}};
For i In {{0:#s()-1}}
  Physical Surface(Sprintf("S%g", s(i))) = {{s(i)}};
EndFor
{fields}Mesh.MeshSizeMax = {size};
Mesh.MeshSizeMin = {min};
Mesh.MeshSizeFromCurvature = 12;
Mesh.ElementOrder = 2;
Mesh.HighOrderOptimize = 1;
Mesh.MshFileVersion = 4.1;
Mesh.Binary = 0;
Mesh 3;
Save "{msh}";
"#
    )
}

/// How to run Gmsh (0.11.5): the program, the time limit for one job, and a question asked
/// while it runs, "stop now?" (the window's Stop button).
pub struct Gmsh<'a> {
    pub path: &'a Path,
    pub limit: Duration,
    pub stop: &'a dyn Fn() -> bool,
}

/// Gmsh's time limit when none is set: the engine's default.
pub fn default_limit() -> Duration {
    Duration::from_secs_f64(datum_core::model::GMSH_LIMIT)
}

fn never() -> bool {
    false
}

impl<'a> Gmsh<'a> {
    /// The program with the default time limit, never stopped.
    pub fn at(path: &'a Path) -> Gmsh<'a> {
        Gmsh { path, limit: default_limit(), stop: &never }
    }
}

/// A fresh folder for one meshing job inside `parent`, removed when it goes out of scope (also
/// when the job fails or is stopped).
pub struct WorkDir(PathBuf);

impl WorkDir {
    pub fn new(parent: &Path) -> Result<WorkDir, String> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = parent.join(format!("job-{}-{}-{t}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).map_err(|e| format!("The mesh folder could not be made ({}): {e}", dir.display()))?;
        Ok(WorkDir(dir))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The last lines of Gmsh's output, for a message: its error lines if it printed any, else
/// its last few lines.
pub fn tail(log: &str) -> String {
    let lines: Vec<&str> = log.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let errors: Vec<&str> = lines.iter().copied().filter(|l| l.starts_with("Error")).collect();
    let pick: Vec<&str> = if errors.is_empty() { lines.iter().rev().take(4).rev().copied().collect() } else { errors.iter().rev().take(4).rev().copied().collect() };
    if pick.is_empty() { "no output".into() } else { pick.join(" / ") }
}

/// Run Gmsh on the script `geo` in `dir` (0.11.5): its output goes to a file there; a non-zero
/// exit status is an error quoting the end of the output; past the time limit, or when `stop`
/// says so, the process is killed. Returns the output.
pub fn run_gmsh(g: &Gmsh, geo: &Path, dir: &Path) -> Result<String, String> {
    let log_path = dir.join("gmsh.log");
    let log = std::fs::File::create(&log_path).map_err(|e| format!("The mesher's log could not be made: {e}"))?;
    let err = log.try_clone().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(g.path)
        .arg(geo)
        .arg("-parse_and_exit")
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .stdout(log)
        .stderr(err)
        .spawn()
        .map_err(|e| format!("The mesher (Gmsh) could not be started from {}: {e}", g.path.display()))?;
    let t0 = Instant::now();
    let read = || std::fs::read_to_string(&log_path).unwrap_or_default();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = read();
                if !status.success() {
                    let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "none (ended by a signal)".into());
                    return Err(format!("The mesher (Gmsh) failed (exit status {code}): {}", tail(&out)));
                }
                return Ok(out);
            }
            Ok(None) => {}
            Err(e) => return Err(format!("The mesher (Gmsh) could not be watched: {e}")),
        }
        let stop = (g.stop)();
        if stop || t0.elapsed() > g.limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if stop {
                "Meshing was stopped at your request (Gmsh was ended); the model keeps the mesh it had.".into()
            } else {
                format!("The mesher (Gmsh) did not finish within {:.0} s, the time limit in the mesh settings, and was stopped. Try a larger element size, simplify small details, or raise the limit.", g.limit.as_secs_f64())
            });
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Mesh the solids: STEP out, Gmsh (`gmsh`, a program path), the mesh read back and each of its
/// faces traced to a model face. `work` holds a fresh folder for the job's files.
pub fn mesh(solids: &[Solid], size: f64, gmsh: &Path, work: &Path) -> Result<Meshed, String> {
    mesh_fine(solids, size, &[], true, gmsh, work)
}

/// The elements asked for (0.11.2): tetrahedra or hexahedra, quadratic (`order` 2) or linear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Elements {
    pub hex: bool,
    pub order: u8,
}

impl Default for Elements {
    fn default() -> Self {
        Elements { hex: false, order: 2 }
    }
}

/// As `mesh`, finer inside the boxes of `fine` (0.7.7).
pub fn mesh_fine(solids: &[Solid], size: f64, fine: &[Fine], fuse: bool, gmsh: &Path, work: &Path) -> Result<Meshed, String> {
    mesh_with(solids, size, fine, fuse, Elements::default(), &Gmsh::at(gmsh), work)
}

/// The Gmsh script that reads the solids and writes their topology (0.11.2), for mapping them
/// into hexahedra: each volume's faces, each face's curves in order round it, and each curve's
/// box (mm), written to `topo` as lines `V vol faces`, `F vol face`, `C face curve x0 y0 z0 x1 y1 z1`.
pub fn gmsh_topology_script(step: &str, topo: &str, fuse: bool) -> String {
    let fragments = if fuse { "If (#v() > 1)\n  BooleanFragments{ Volume{:}; Delete; }{}\nEndIf\n" } else { "" };
    format!(
        r#"SetFactory("OpenCASCADE");
Merge "{step}";
v() = Volume{{:}};
{fragments}v() = Volume{{:}};
For i In {{0:#v()-1}}
  f() = Abs(Boundary{{ Volume{{v(i)}}; }});
  Printf("V %g %g", v(i), #f()) >> "{topo}";
  For j In {{0:#f()-1}}
    c() = Abs(Boundary{{ Surface{{f(j)}}; }});
    Printf("F %g %g", v(i), f(j)) >> "{topo}";
    For k In {{0:#c()-1}}
      b() = BoundingBox Curve{{c(k)}};
      Printf("C %g %g %.10g %.10g %.10g %.10g %.10g %.10g", f(j), c(k), b(0), b(1), b(2), b(3), b(4), b(5)) >> "{topo}";
    EndFor
  EndFor
EndFor
"#
    )
}
/// The number of elements along each curve so every volume maps into hexahedra (0.11.2): every
/// volume must have six faces of four curves each; opposite curves of a face get one count (the
/// largest any of them needs at `size` mm), shared through every face they touch. Errs, saying
/// why, when a volume cannot be mapped.
pub fn hex_divisions(topo: &str, size: f64) -> Result<Vec<(u64, usize)>, String> {
    use std::collections::BTreeMap;
    let mut vols: BTreeMap<u64, usize> = BTreeMap::new();
    let mut faces: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let mut len: BTreeMap<u64, f64> = BTreeMap::new();
    for l in topo.lines() {
        let x: Vec<&str> = l.split_whitespace().collect();
        let num = |i: usize| x.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        match x.first() {
            Some(&"V") => {
                vols.insert(num(1) as u64, num(2) as usize);
            }
            Some(&"C") => {
                let (f, c) = (num(1) as u64, num(2) as u64);
                let list = faces.entry(f).or_default();
                // A face is listed once for each volume it bounds: keep its curves once.
                if !list.contains(&c) {
                    list.push(c);
                }
                let d = ((num(6) - num(3)).powi(2) + (num(7) - num(4)).powi(2) + (num(8) - num(5)).powi(2)).sqrt();
                len.insert(c, d);
            }
            _ => {}
        }
    }
    if vols.is_empty() {
        return Err("The mesher found no solid to map into hexahedra.".into());
    }
    let cannot = "Hexahedra need solids that can be mapped into bricks: each a block of six four-sided faces, such as a box or a four-sided face extruded or swept. These solids cannot be (a solid has more or fewer faces, or a face with more or fewer than four sides): mesh them with tetrahedra (Mesh › Element Type).";
    if vols.values().any(|&n| n != 6) || faces.values().any(|c| c.len() != 4) {
        return Err(cannot.into());
    }
    // Classes of curves that must have the same count: opposite sides of every face.
    let ids: Vec<u64> = len.keys().copied().collect();
    let at = |c: u64| ids.binary_search(&c).unwrap_or(0);
    let mut parent: Vec<usize> = (0..ids.len()).collect();
    fn root(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for c in faces.values() {
        for (a, b) in [(c[0], c[2]), (c[1], c[3])] {
            let (ra, rb) = (root(&mut parent, at(a)), root(&mut parent, at(b)));
            parent[ra] = rb;
        }
    }
    let mut need: BTreeMap<usize, usize> = BTreeMap::new();
    for (i, c) in ids.iter().enumerate() {
        let n = ((len[c] / size.max(1e-9)).round() as usize).max(1);
        let r = root(&mut parent, i);
        let e = need.entry(r).or_insert(1);
        *e = (*e).max(n);
    }
    Ok(ids.iter().enumerate().map(|(i, &c)| (c, need[&root(&mut parent, i)])).collect())
}

/// The Gmsh script for hexahedra (0.11.2): as `gmsh_script_fine`'s, every curve given its count
/// (`divisions`), every face and volume mapped (transfinite) and recombined into quadrilaterals
/// and bricks; 20-node bricks for `order` 2 (serendipity: no face or body nodes).
pub fn gmsh_hex_script(step: &str, msh: &str, divisions: &[(u64, usize)], order: u8, fuse: bool) -> String {
    let fragments = if fuse { "If (#v() > 1)\n  BooleanFragments{ Volume{:}; Delete; }{}\nEndIf\n" } else { "" };
    let volumes = VOLUMES;
    let mut counts = String::new();
    for (c, n) in divisions {
        counts.push_str(&format!("Transfinite Curve{{{c}}} = {};\n", n + 1));
    }
    let second = if order == 2 { "Mesh.ElementOrder = 2;\nMesh.SecondOrderIncomplete = 1;\nMesh.HighOrderOptimize = 1;\n" } else { "Mesh.ElementOrder = 1;\n" };
    format!(
        r#"SetFactory("OpenCASCADE");
Merge "{step}";
v() = Volume{{:}};
{fragments}{volumes}s() = Surface{{:}};
For i In {{0:#s()-1}}
  Physical Surface(Sprintf("S%g", s(i))) = {{s(i)}};
EndFor
{counts}Transfinite Surface{{:}};
Recombine Surface{{:}};
Transfinite Volume{{:}};
{second}Mesh.MshFileVersion = 4.1;
Mesh.Binary = 0;
Mesh 3;
Save "{msh}";
"#
    )
}

/// As `mesh_fine`, with the elements asked for (0.11.2) and Gmsh run as `g` says (0.11.5).
/// Hexahedra are mapped (no local sizes); solids that cannot be mapped are refused, never
/// meshed with other shapes. Each element's solid is read from its physical volume and each
/// mesh face's model face from its physical surface (one per Gmsh surface).
pub fn mesh_with(solids: &[Solid], size: f64, fine: &[Fine], fuse: bool, elements: Elements, g: &Gmsh, work: &Path) -> Result<Meshed, String> {
    if solids.is_empty() {
        return Err("There is no solid to mesh: model a solid first.".into());
    }
    let size = if size > 0.0 { size } else { auto_size(solids) };
    std::fs::create_dir_all(work).map_err(|e| format!("The mesh folder could not be made: {e}"))?;
    let job = WorkDir::new(work)?;
    let dir = job.path();
    let bodies: Vec<&datum_geo_kernel::Body> = solids.iter().map(|s| s.body).collect();
    let step = datum_geo_kernel::step_export(&bodies, "Datum Mesh").map_err(|e| format!("The solids could not be written for meshing: {e}"))?;
    let (step_path, geo_path, msh_path) = (dir.join("model.step"), dir.join("mesh.geo"), dir.join("mesh.msh"));
    std::fs::write(&step_path, step).map_err(|e| e.to_string())?;
    let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let run = |geo: &str| -> Result<String, String> {
        std::fs::write(&geo_path, geo).map_err(|e| e.to_string())?;
        run_gmsh(g, &geo_path, dir).map_err(|e| overlap(&e, solids).unwrap_or(e))
    };
    let script = if elements.hex {
        // 0.11.2: hexahedra by mapping: the topology first, then each curve's count.
        if !fine.is_empty() {
            return Err("Finer Near a Face is for tetrahedra: hexahedra are mapped evenly through each block. Take the finer places off (the tree, under Mesh), or mesh with tetrahedra.".into());
        }
        let topo_path = dir.join("topo.txt");
        run(&gmsh_topology_script(&slash(&step_path), &slash(&topo_path), fuse))?;
        let topo = std::fs::read_to_string(&topo_path).map_err(|_| "The mesher could not read the solids' faces for mapping them into hexahedra.".to_string())?;
        gmsh_hex_script(&slash(&step_path), &slash(&msh_path), &hex_divisions(&topo, size)?, elements.order, fuse)
    } else {
        let mut g = gmsh_script_fine(&slash(&step_path), &slash(&msh_path), size, fine, fuse);
        if elements.order == 1 {
            g = g.replace("Mesh.ElementOrder = 2;\nMesh.HighOrderOptimize = 1;\n", "Mesh.ElementOrder = 1;\n");
        }
        g
    };
    let log = run(&script).map_err(|e| if elements.hex { format!("{e} Hexahedra need blocks of six four-sided faces; mesh with tetrahedra (Mesh › Element Type).") } else { e })?;
    let text = std::fs::read_to_string(&msh_path).map_err(|_| format!("The mesher finished but wrote no mesh ({}). Try a larger element size, or simplify small details.", tail(&log)))?;
    // The design is in millimetres; the solver works in metres.
    let mut mesh = datum_core::solids::tet::read_msh(&text, 1e-3).map_err(|e| if elements.hex { format!("{e} Hexahedra need blocks of six four-sided faces; mesh with tetrahedra (Mesh › Element Type).") } else { e })?;
    if elements.hex != mesh.hex {
        return Err("The mesher did not give the elements asked for; mesh with tetrahedra (Mesh › Element Type).".into());
    }
    if elements.hex {
        // A block the mapping failed on is left empty or filled otherwise: refused, never solved.
        if let Some(l) = log.lines().find(|l| l.trim_start().starts_with("Error")) {
            return Err(format!("The mesher could not map these solids into hexahedra ({}). Hexahedra need blocks of six four-sided faces; mesh with tetrahedra (Mesh › Element Type).", l.trim()));
        }
    }
    own_bodies(&mut mesh, solids)?;
    let owner = trace_faces(&mesh, solids)?;
    Ok(Meshed { mesh, owner })
}

/// Gmsh's refusal of overlapping solids, in words (None: another error).
fn overlap(e: &str, solids: &[Solid]) -> Option<String> {
    e.contains("DATUM-OVERLAP").then(|| {
        let names: Vec<&str> = solids.iter().map(|s| s.name).collect();
        format!("The solids {} overlap, so the elements where they overlap would belong to two solids: move them so they only touch, or join them into one solid (Combine).", names.join(", "))
    })
}

/// 0.11.5: each element's solid by construction: the mesh's physical volumes are `B1`, `B2`, …
/// in the order the solids were written; every element must carry one.
pub fn own_bodies(mesh: &mut TetMesh, solids: &[Solid]) -> Result<(), String> {
    if mesh.el_body.len() != mesh.tets.len() || mesh.bodies.is_empty() {
        return Err("The mesher's output gives no solid for some elements (no physical volume): the mesh is refused rather than its solids guessed.".into());
    }
    let index: Vec<usize> = mesh
        .bodies
        .iter()
        .map(|b| b.strip_prefix('B').and_then(|k| k.parse::<usize>().ok()).filter(|&k| k >= 1 && k <= solids.len()).map(|k| k - 1).ok_or_else(|| format!("The mesher's output names a volume \"{b}\" that is none of the solids: the mesh is refused.")))
        .collect::<Result<_, _>>()?;
    for e in mesh.el_body.iter_mut() {
        *e = index[*e as usize] as u32;
    }
    mesh.bodies = solids.iter().map(|s| s.name.to_string()).collect();
    Ok(())
}

/// The model face each mesh face lies on (0.11.5). Gmsh gives one physical surface per surface
/// of the solids, so each mesh face is one Gmsh surface, made of whole facets; which model face
/// it is, is found by its facets' centres, each matched to the nearest model surface triangle
/// facing the same way of the solid its element belongs to (from the physical volumes), and
/// the face most of them land on. A mesh face whose facets land equally on two model faces is
/// refused, naming both, rather than given to either.
pub fn trace_faces(mesh: &TetMesh, solids: &[Solid]) -> Result<Vec<Option<FaceRef>>, String> {
    // Each model triangle's centre (mm), outward normal, solid and face.
    let mut pts: Vec<([f64; 3], [f64; 3], usize, u32)> = vec![];
    for (b, s) in solids.iter().enumerate() {
        for (t, tri) in s.surface.triangles.iter().enumerate() {
            let p = tri.map(|i| {
                let v = &s.surface.positions[i as usize];
                [v.x, v.y, v.z]
            });
            let c = [0, 1, 2].map(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0);
            pts.push((c, cross3(sub3(p[1], p[0]), sub3(p[2], p[0])), b, s.surface.tri_face.get(t).copied().unwrap_or(0)));
        }
    }
    let by_body = mesh.el_body.len() == mesh.tets.len();
    // The nearest model triangle of the element's solid facing the same way; any nearest of
    // that solid if none does (a facet across a seam).
    let nearest = |q: [f64; 3], n: [f64; 3], body: Option<usize>| -> Option<(usize, u32)> {
        let best = |same: bool| pts.iter().filter(|p| body.is_none_or(|b| p.2 == b) && (!same || dot3(p.1, n) > 0.0)).min_by(|a, b| d2(a.0, q).total_cmp(&d2(b.0, q)));
        best(true).or_else(|| best(false)).map(|p| (p.2, p.3))
    };
    let nc = mesh.facet_corners();
    let name = |(b, face): (usize, u32)| -> String { solids.get(b).map(|s| format!("{}/{}", s.name, s.face_names.get(face as usize).cloned().unwrap_or_else(|| format!("face {}", face + 1)))).unwrap_or_default() };
    let mut out = vec![];
    for f in &mesh.faces {
        let count = |step: usize| -> Vec<((usize, u32), usize)> {
            let mut votes: std::collections::BTreeMap<(usize, u32), usize> = Default::default();
            for &(e, k) in f.facets.iter().step_by(step) {
                let fc = mesh.facet(e as usize, k as usize);
                let c = fc[..nc].iter().fold([0.0; 3], |a, &i| {
                    let p = mesh.nodes[i as usize];
                    [a[0] + p[0] * 1e3 / nc as f64, a[1] + p[1] * 1e3 / nc as f64, a[2] + p[2] * 1e3 / nc as f64]
                });
                // The facet's outward normal (facets are ordered outward; 0.11.2: quadrilaterals too).
                let n = mesh.facet_normal(e as usize, k as usize);
                let body = by_body.then(|| mesh.el_body[e as usize] as usize);
                if let Some(hit) = nearest(c, n, body) {
                    *votes.entry(hit).or_default() += 1;
                }
            }
            let mut v: Vec<_> = votes.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            v
        };
        // A sample of each face's facets first; every facet when the sample does not decide.
        let mut v = count((f.facets.len() / 48).max(1));
        if v.len() > 1 && v[0].1 == v[1].1 {
            v = count(1);
        }
        if v.len() > 1 && v[0].1 == v[1].1 {
            return Err(format!("The mesh surface {} lies as much on {} as on {} ({} facets each), so which face it is cannot be told: it is refused rather than given to either. Mesh again with another element size, or split the face.", f.name, name(v[0].0), name(v[1].0), v[0].1));
        }
        out.push(v.first().and_then(|&((b, face), _)| {
            let s = solids.get(b)?;
            Some(FaceRef { body: s.name.to_string(), face: s.face_names.get(face as usize)?.clone() })
        }));
    }
    Ok(out)
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn d2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

/// The engine's model of the study on its mesh.
pub fn model(meshed: &Meshed, study: &Study) -> Result<Model, String> {
    let lib = datum_core::materials::get(&study.material).ok_or("Choose a material (step 1).")?;
    let mut m = Model::new(Analysis::Solid);
    m.name = "Study".into();
    let mat = lib.to_material(1);
    m.materials = vec![mat];
    let mut mesh = meshed.mesh.clone();
    mesh.material = 1;
    m.volume = Some(Box::new(mesh));
    let mut next = 100;
    let faces_of = |faces: &[FaceRef]| -> Vec<u32> {
        meshed.owner.iter().enumerate().filter(|(_, o)| o.as_ref().is_some_and(|o| faces.contains(o))).map(|(i, _)| i as u32).collect()
    };
    for s in &study.supports {
        let kind = match s.hold {
            Hold::Fixed => SupportKind::Fixed,
            Hold::Roller => SupportKind::Roller,
            Hold::Symmetry => SupportKind::Symmetry,
        };
        let on = faces_of(&s.faces);
        if on.is_empty() {
            return Err("A support's faces are no longer on the model: pick them again.".into());
        }
        for face in on {
            m.supports.push(Support { id: next, at: Target::Face { face }, kind: kind.clone() });
            next += 1;
        }
    }
    for l in &study.loads {
        let on = faces_of(&l.faces);
        if on.is_empty() {
            return Err("A load's faces are no longer on the model: pick them again.".into());
        }
        let area = |f: u32| face_area(&meshed.mesh, f as usize);
        let total: f64 = on.iter().map(|&f| area(f)).sum::<f64>().max(1e-300);
        for face in on {
            let kind = match l.push {
                Push::Force { x, y, z } => {
                    let share = area(face) / total;
                    LoadKind::Traction { fx: x * share, fy: y * share, fz: z * share, total: true }
                }
                Push::Pressure { p } => LoadKind::Pressure { p },
            };
            m.loads.push(Load { case: 0, id: next, at: Target::Face { face }, kind });
            next += 1;
        }
    }
    m.next = next;
    Ok(m)
}

/// A mesh face's area (m²), by its facets' corners.
pub fn face_area(mesh: &TetMesh, f: usize) -> f64 {
    let Some(face) = mesh.faces.get(f) else { return 0.0 };
    face.facets
        .iter()
        .map(|&(e, k)| {
            // Half the normal's length: a triangle's area, or a flat quadrilateral's (0.11.2).
            let n = mesh.facet_normal(e as usize, k as usize);
            0.5 * dot3(n, n).sqrt()
        })
        .sum()
}

/// Solve the study on its mesh: the engine's results for a 3D solid (surface, movements, fields).
pub fn solve(meshed: &Meshed, study: &Study) -> Result<datum_core::solid::SolidResults, String> {
    let m = model(meshed, study)?;
    match datum_core::solve_for(&m, None)? {
        datum_core::Results::Solid(r) => Ok(r),
        _ => Err("The solver returned something other than a solid's results.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_study_round_trips_through_the_design_metadata_and_says_what_is_missing() {
        let mut s = Study::default();
        assert_eq!(s.missing(), vec!["a support (hold a face)", "a load (push on a face)"]);
        s.supports.push(SupportSet { id: 1, hold: Hold::Fixed, faces: vec![FaceRef { body: "Body1".into(), face: "F1:back".into() }] });
        s.loads.push(LoadSet { id: 2, push: Push::Force { x: 0.0, y: 0.0, z: -1000.0 }, faces: vec![FaceRef { body: "Body1".into(), face: "F2:front".into() }] });
        assert!(s.missing().is_empty());
        assert_eq!(Study::from_json(Some(&s.to_json())), s);
        assert_eq!(Study::from_json(None), Study::default());
        assert!(materials().iter().any(|m| m.0 == "steel-1020"));
    }

    #[test]
    fn hexahedra_share_counts_across_opposite_curves_and_refuse_what_cannot_be_mapped() {
        // 0.11.2: one block 100 × 20 × 10 mm: twelve curves in three classes of four.
        let mut topo = String::from("V 1 6\n");
        let curve = |f: u64, c: u64, a: [f64; 3], b: [f64; 3]| format!("C {f} {c} {} {} {} {} {} {}\n", a[0], a[1], a[2], b[0], b[1], b[2]);
        let (x, y, z) = (100.0, 20.0, 10.0);
        // Curves 1–4 along x, 5–8 along y, 9–12 along z; faces by their curves in order round them.
        let along = |c: u64| -> ([f64; 3], [f64; 3]) {
            let k = (c - 1) % 4;
            let (p, q) = ((k & 1) as f64, (k >> 1) as f64);
            match (c - 1) / 4 {
                0 => ([0.0, p * y, q * z], [x, p * y, q * z]),
                1 => ([p * x, 0.0, q * z], [p * x, y, q * z]),
                _ => ([p * x, q * y, 0.0], [p * x, q * y, z]),
            }
        };
        for (f, cs) in [(1u64, [1u64, 6, 2, 5]), (2, [3, 8, 4, 7]), (3, [1, 10, 3, 9]), (4, [2, 12, 4, 11]), (5, [5, 11, 7, 9]), (6, [6, 12, 8, 10])] {
            topo += &format!("F 1 {f}\n");
            for c in cs {
                let (a, b) = along(c);
                topo += &curve(f, c, a, b);
            }
        }
        let d = hex_divisions(&topo, 5.0).unwrap();
        let n = |c: u64| d.iter().find(|x| x.0 == c).unwrap().1;
        assert_eq!((n(1), n(4), n(5), n(8), n(9), n(12)), (20, 20, 4, 4, 2, 2));
        let g = gmsh_hex_script("a/model.step", "a/mesh.msh", &d, 2, true);
        assert!(g.contains("Transfinite Curve{1} = 21;") && g.contains("Recombine Surface{:};") && g.contains("Transfinite Volume{:};") && g.contains("Mesh.SecondOrderIncomplete = 1;"));
        // A volume of seven faces, or a face of five curves: refused, saying why.
        assert!(hex_divisions(&topo.replace("V 1 6", "V 1 7"), 5.0).unwrap_err().contains("Hexahedra need"));
        assert!(hex_divisions(&(topo.clone() + "C 6 13 0 0 0 1 1 1\n"), 5.0).unwrap_err().contains("Hexahedra need"));
    }

    #[test]
    fn the_gmsh_script_names_every_surface_and_asks_for_quadratic_tetrahedra() {
        let g = gmsh_script("a/model.step", "a/mesh.msh", 4.0);
        assert!(g.contains("Merge \"a/model.step\";") && g.contains("Physical Surface(Sprintf(\"S%g\", s(i)))") && g.contains("Mesh.ElementOrder = 2;") && g.contains("Mesh.MeshSizeMax = 4;") && g.contains("Save \"a/mesh.msh\";"));
    }

    #[test]
    fn each_solid_is_its_own_physical_volume_and_overlaps_are_refused_in_the_script() {
        // 0.11.5: one physical volume per solid (B1, B2, …), not one for every body.
        for g in [gmsh_script("a/model.step", "a/mesh.msh", 4.0), gmsh_hex_script("a/model.step", "a/mesh.msh", &[(1, 2)], 2, true)] {
            assert!(!g.contains("Physical Volume(\"solid\")"), "{g}");
            assert!(g.contains("Physical Volume(Sprintf(\"B%g\", w(i))) = {w(i)};") && g.contains("DATUM-OVERLAP"), "{g}");
        }
    }

    /// A stand-in for Gmsh: a shell script that does what `body` says.
    #[cfg(unix)]
    fn fake(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join("fake-gmsh");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// 0.11.5: a non-zero exit status is an error quoting the end of Gmsh's output (the mesh file
    /// it may have left is never read).
    #[cfg(unix)]
    #[test]
    fn a_failed_gmsh_is_an_error_that_quotes_its_output() {
        let root = std::env::temp_dir().join(format!("datum-analysis-exit-{}", std::process::id()));
        let g = fake(&root, "echo 'Info    : Reading'\necho 'Error   : Unknown entity 7' >&2\necho 'Info    : Done'\n: > mesh.msh\nexit 3");
        let job = WorkDir::new(&root).unwrap();
        std::fs::write(job.path().join("mesh.geo"), "").unwrap();
        let e = run_gmsh(&Gmsh::at(&g), &job.path().join("mesh.geo"), job.path()).unwrap_err();
        assert!(e.contains("exit status 3") && e.contains("Error   : Unknown entity 7"), "{e}");
        // A clean run gives its output back.
        let ok = fake(&root.join("ok"), "echo 'Info    : Done meshing'");
        assert!(run_gmsh(&Gmsh::at(&ok), &job.path().join("mesh.geo"), job.path()).unwrap().contains("Done meshing"));
        assert_eq!(tail("Info: a\nInfo: b\n\nInfo: c\nInfo: d\nInfo: e"), "Info: b / Info: c / Info: d / Info: e");
        drop(job);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 0.11.5: past the time limit Gmsh is killed, and so it is when Stop is pressed; neither waits
    /// for the program to end by itself.
    #[cfg(unix)]
    #[test]
    fn a_hung_gmsh_is_killed_at_the_time_limit_or_when_stopped() {
        let root = std::env::temp_dir().join(format!("datum-analysis-hang-{}", std::process::id()));
        // exec: the script becomes the sleeping process, so the kill reaches it.
        let g = fake(&root, "exec sleep 30");
        let job = WorkDir::new(&root).unwrap();
        let geo = job.path().join("mesh.geo");
        let t0 = Instant::now();
        let e = run_gmsh(&Gmsh { path: &g, limit: Duration::from_millis(300), stop: &never }, &geo, job.path()).unwrap_err();
        assert!(e.contains("did not finish within") && e.contains("time limit"), "{e}");
        assert!(t0.elapsed() < Duration::from_secs(5), "{:?}", t0.elapsed());
        let asked = std::sync::atomic::AtomicBool::new(false);
        let stop = || asked.swap(true, std::sync::atomic::Ordering::SeqCst);
        let t0 = Instant::now();
        let e = run_gmsh(&Gmsh { path: &g, limit: Duration::from_secs(60), stop: &stop }, &geo, job.path()).unwrap_err();
        assert!(e.contains("stopped at your request"), "{e}");
        assert!(t0.elapsed() < Duration::from_secs(5));
        // A program that is not there.
        let e = run_gmsh(&Gmsh::at(&root.join("none")), &geo, job.path()).unwrap_err();
        assert!(e.contains("could not be started"), "{e}");
        drop(job);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 0.11.5: each job has a folder of its own, removed afterwards (also after a failure).
    #[test]
    fn each_job_has_a_fresh_folder_removed_afterwards() {
        let root = std::env::temp_dir().join(format!("datum-analysis-work-{}", std::process::id()));
        let (a, b) = (WorkDir::new(&root).unwrap(), WorkDir::new(&root).unwrap());
        assert_ne!(a.path(), b.path());
        std::fs::write(a.path().join("mesh.msh"), "x").unwrap();
        let (pa, pb) = (a.path().to_path_buf(), b.path().to_path_buf());
        drop(a);
        drop(b);
        assert!(!pa.exists() && !pb.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A unit cube of tetrahedra (m) whose outer facets are all one mesh face, and a model
    /// surface (mm) with one triangle at the middle of each side of the cube.
    fn cube_and_model(faces_of_sides: [u32; 6]) -> (TetMesh, Mesh) {
        let mut ms = datum_core::solids::tet::grid([2, 2, 2], 1, |p| [p[0] * 1e-3, p[1] * 1e-3, p[2] * 1e-3]).unwrap();
        let all: Vec<(u32, u8)> = ms.faces.iter().flat_map(|f| f.facets.clone()).collect();
        ms.faces = vec![datum_core::solids::tet::FaceSet { name: "S7".into(), facets: all }];
        let mut m = Mesh::default();
        // Each side: its outward axis and sign; a small triangle at its middle, turned outward.
        for (side, &face) in faces_of_sides.iter().enumerate() {
            let (k, out) = (side / 2, if side % 2 == 0 { 0.0 } else { 1.0 });
            let at = |u: f64, v: f64| {
                let mut p = [0.5, 0.5, 0.5];
                p[k] = out;
                p[(k + 1) % 3] += u;
                p[(k + 2) % 3] += v;
                datum_brep_record::Vec3::new(p[0], p[1], p[2])
            };
            let n = m.positions.len() as u32;
            m.positions.extend([at(0.0, 0.0), at(0.01, 0.0), at(0.0, 0.01)]);
            m.triangles.push(if out > 0.5 { [n, n + 1, n + 2] } else { [n, n + 2, n + 1] });
            m.tri_face.push(face);
        }
        (ms, m)
    }

    /// 0.11.5: a mesh face whose facets land equally on two model faces is refused, naming both;
    /// one with a clear majority is given its face; the vote only looks at the element's solid.
    #[test]
    fn a_tied_face_is_refused_and_the_vote_keeps_to_the_elements_solid() {
        let body = datum_geo_kernel::box_solid(datum_brep_record::Vec3::new(0.0, 0.0, 0.0), datum_brep_record::Vec3::new(1.0, 1.0, 1.0)).unwrap();
        let names: Vec<String> = vec!["F1:a".into(), "F1:b".into()];
        let (mut ms, tied) = cube_and_model([0, 0, 0, 1, 1, 1]);
        let one = [Solid { name: "Body1", body: &body, surface: &tied, face_names: &names }];
        let e = trace_faces(&ms, &one).unwrap_err();
        assert!(e.contains("S7") && e.contains("Body1/F1:a") && e.contains("Body1/F1:b") && e.contains("refused"), "{e}");
        let (_, most) = cube_and_model([0, 0, 0, 0, 1, 1]);
        let one = [Solid { name: "Body1", body: &body, surface: &most, face_names: &names }];
        assert_eq!(trace_faces(&ms, &one).unwrap(), vec![Some(FaceRef { body: "Body1".into(), face: "F1:a".into() })]);
        // Two solids at the same place: the elements say they are Body2's, so Body2's faces win.
        let (_, other) = cube_and_model([1, 1, 1, 1, 1, 1]);
        let two = [Solid { name: "Body1", body: &body, surface: &most, face_names: &names }, Solid { name: "Body2", body: &body, surface: &other, face_names: &names }];
        ms.bodies = vec!["Body1".into(), "Body2".into()];
        ms.el_body = vec![1; ms.tets.len()];
        assert_eq!(trace_faces(&ms, &two).unwrap(), vec![Some(FaceRef { body: "Body2".into(), face: "F1:b".into() })]);
    }

    /// 0.11.5: each element's solid from its physical volume, mapped to the solids by `B<n>`; a
    /// mesh with elements and no volume, or a volume that is none of the solids, is refused.
    #[test]
    fn bodies_come_from_physical_volumes_or_the_mesh_is_refused() {
        let body = datum_geo_kernel::box_solid(datum_brep_record::Vec3::new(0.0, 0.0, 0.0), datum_brep_record::Vec3::new(1.0, 1.0, 1.0)).unwrap();
        let (ms, m) = cube_and_model([0; 6]);
        let names: Vec<String> = vec!["F1:a".into()];
        let two = [Solid { name: "Plate", body: &body, surface: &m, face_names: &names }, Solid { name: "Lug", body: &body, surface: &m, face_names: &names }];
        let mut a = ms.clone();
        a.bodies = vec!["B2".into(), "B1".into()];
        a.el_body = (0..a.tets.len() as u32).map(|e| e % 2).collect();
        own_bodies(&mut a, &two).unwrap();
        assert_eq!(a.bodies, vec!["Plate".to_string(), "Lug".to_string()]);
        assert_eq!(&a.el_body[..2], &[1, 0]);
        let mut none = ms.clone();
        assert!(own_bodies(&mut none, &two).unwrap_err().contains("no physical volume"));
        let mut far = ms.clone();
        far.bodies = vec!["B3".into()];
        far.el_body = vec![0; far.tets.len()];
        assert!(own_bodies(&mut far, &two).unwrap_err().contains("\"B3\""));
    }
}
