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
use std::path::Path;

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
{fragments}s() = Surface{{:}};
For i In {{0:#s()-1}}
  Physical Surface(Sprintf("S%g", s(i))) = {{s(i)}};
EndFor
Physical Volume("solid") = Volume{{:}};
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

/// Mesh the solids: STEP out, Gmsh (`gmsh`, a program path), the mesh read back and each of its
/// faces traced to a model face. `work` is a folder for the files passed between them.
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
    mesh_with(solids, size, fine, fuse, Elements::default(), gmsh, work)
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
    let mut counts = String::new();
    for (c, n) in divisions {
        counts.push_str(&format!("Transfinite Curve{{{c}}} = {};\n", n + 1));
    }
    let second = if order == 2 { "Mesh.ElementOrder = 2;\nMesh.SecondOrderIncomplete = 1;\nMesh.HighOrderOptimize = 1;\n" } else { "Mesh.ElementOrder = 1;\n" };
    format!(
        r#"SetFactory("OpenCASCADE");
Merge "{step}";
v() = Volume{{:}};
{fragments}s() = Surface{{:}};
For i In {{0:#s()-1}}
  Physical Surface(Sprintf("S%g", s(i))) = {{s(i)}};
EndFor
Physical Volume("solid") = Volume{{:}};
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

/// As `mesh_fine`, with the elements asked for (0.11.2). Hexahedra are mapped (no local sizes);
/// solids that cannot be mapped are refused, never meshed with other shapes.
pub fn mesh_with(solids: &[Solid], size: f64, fine: &[Fine], fuse: bool, elements: Elements, gmsh: &Path, work: &Path) -> Result<Meshed, String> {
    if solids.is_empty() {
        return Err("There is no solid to mesh: model a solid first.".into());
    }
    let size = if size > 0.0 { size } else { auto_size(solids) };
    std::fs::create_dir_all(work).map_err(|e| format!("The mesh folder could not be made: {e}"))?;
    let bodies: Vec<&datum_geo_kernel::Body> = solids.iter().map(|s| s.body).collect();
    let step = datum_geo_kernel::step_export(&bodies, "Datum Mesh").map_err(|e| format!("The solids could not be written for meshing: {e}"))?;
    let (step_path, geo_path, msh_path) = (work.join("model.step"), work.join("mesh.geo"), work.join("mesh.msh"));
    std::fs::write(&step_path, step).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&msh_path);
    let slash = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let run = |geo: &str| -> Result<std::process::Output, String> {
        std::fs::write(&geo_path, geo).map_err(|e| e.to_string())?;
        std::process::Command::new(gmsh).arg(&geo_path).arg("-parse_and_exit").output().map_err(|e| format!("The mesher (Gmsh) could not be started from {}: {e}", gmsh.display()))
    };
    let script = if elements.hex {
        // 0.11.2: hexahedra by mapping: the topology first, then each curve's count.
        if !fine.is_empty() {
            return Err("Finer Near a Face is for tetrahedra: hexahedra are mapped evenly through each block. Take the finer places off (the tree, under Mesh), or mesh with tetrahedra.".into());
        }
        let topo_path = work.join("topo.txt");
        let _ = std::fs::remove_file(&topo_path);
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
    let out = run(&script)?;
    let log = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let text = std::fs::read_to_string(&msh_path).map_err(|_| {
        let last = log.lines().rev().find(|l| l.contains("Error")).unwrap_or("no message");
        format!("The mesher could not mesh these solids ({last}). Try a larger element size, or simplify small details.")
    })?;
    if elements.hex {
        // A block the mapping failed on is left empty or filled otherwise: refused, never solved.
        if let Some(l) = log.lines().find(|l| l.contains("Error")) {
            return Err(format!("The mesher could not map these solids into hexahedra ({}). Hexahedra need blocks of six four-sided faces; mesh with tetrahedra (Mesh › Element Type).", l.trim()));
        }
    }
    // The design is in millimetres; the solver works in metres.
    let mesh = datum_core::solids::tet::read_msh(&text, 1e-3).map_err(|e| if elements.hex { format!("{e} Hexahedra need blocks of six four-sided faces; mesh with tetrahedra (Mesh › Element Type).") } else { e })?;
    if elements.hex != mesh.hex {
        return Err("The mesher did not give the elements asked for; mesh with tetrahedra (Mesh › Element Type).".into());
    }
    let owner = trace_faces(&mesh, solids);
    Ok(Meshed { mesh, owner })
}

/// The model face each mesh face lies on: by its facets' centres, each matched to the nearest
/// model surface triangle, the face most of them land on.
pub fn trace_faces(mesh: &TetMesh, solids: &[Solid]) -> Vec<Option<FaceRef>> {
    // Model triangles' centres (mm) and faces, in a grid for nearest searches.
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
    // The nearest model triangle facing the same way (solids meshed apart touch face to face,
    // their faces facing opposite ways); any nearest if none does.
    let nearest = |q: [f64; 3], n: [f64; 3]| -> Option<(usize, u32)> {
        let best = |same: bool| pts.iter().filter(|p| !same || dot3(p.1, n) > 0.0).min_by(|a, b| d2(a.0, q).total_cmp(&d2(b.0, q)));
        best(true).or_else(|| best(false)).map(|p| (p.2, p.3))
    };
    mesh.faces
        .iter()
        .map(|f| {
            let mut votes: std::collections::HashMap<(usize, u32), usize> = Default::default();
            // A sample of each face's facets is enough to tell which model face it is.
            let step = (f.facets.len() / 24).max(1);
            let nc = mesh.facet_corners();
            for &(e, k) in f.facets.iter().step_by(step) {
                let fc = mesh.facet(e as usize, k as usize);
                let c = fc[..nc].iter().fold([0.0; 3], |a, &i| {
                    let p = mesh.nodes[i as usize];
                    [a[0] + p[0] * 1e3 / nc as f64, a[1] + p[1] * 1e3 / nc as f64, a[2] + p[2] * 1e3 / nc as f64]
                });
                // The facet's outward normal (facets are ordered outward; 0.11.2: quadrilaterals too).
                let n = mesh.facet_normal(e as usize, k as usize);
                if let Some(hit) = nearest(c, n) {
                    *votes.entry(hit).or_default() += 1;
                }
            }
            let ((b, face), _) = votes.into_iter().max_by_key(|x| x.1)?;
            let s = solids.get(b)?;
            Some(FaceRef { body: s.name.to_string(), face: s.face_names.get(face as usize)?.clone() })
        })
        .collect()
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
}
