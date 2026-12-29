//! The geometry engine behind Datum Mesh's window (0.7.1): a headless session of the
//! modelling engine in `geometry/` (adapted from open-source code; NOTICE), driven by its JSON commands
//! (`sketch.circle.three_point`, `solid.extrude`, …), and the scene the window draws from it.
//! The window never sees the engine's types: only [`Scene`], in millimetres, as the design is.

use serde::Serialize;
use serde_json::Value;
use datum_geo_engine::Session;

pub mod engines;
pub mod examples;
pub mod hexmesh;
mod compare;

/// A straight piece of a frame: its two ends (m, the model's axes).
pub type Segment = ([f64; 3], [f64; 3]);
/// A plate found in a frame's sketch (0.7.6): its plane, depth (m) and outline (m, in the plane).
pub type PlateLoop = (datum_core::model::PlaneKind, f64, Vec<[f64; 2]>);

/// One design being modelled.
pub struct Cad {
    session: Session,
}

/// A solid as the 3D view draws it: triangles with the face each one belongs to, and the edges.
#[derive(Serialize)]
pub struct Body {
    pub name: String,
    /// x, y, z of each vertex (mm).
    pub pos: Vec<f32>,
    /// The surface's normal at each vertex.
    pub nrm: Vec<f32>,
    /// Three vertices per triangle.
    pub tris: Vec<u32>,
    /// The face of each triangle (its index in the solid).
    pub face: Vec<u32>,
    /// Each face's lasting name (it follows the face through edits): `names[face[t]]`.
    pub names: Vec<String>,
    /// Each edge as a polyline: x, y, z after one another (mm).
    pub edges: Vec<Vec<f32>>,
    pub closed: bool,
}

/// The solid each element of a mesh with no solid of its own lies in (0.10.14; 0.11.5 only for
/// meshes that carry no ids, such as one read from a file with no physical volumes): given each
/// solid's closed surface (mm), the solids whose box holds the element's middle (nodes in m),
/// then whether a ray from it crosses that solid's surface an odd number of times. An element
/// in no solid, or in more than one, is refused, naming the elements, rather than given the
/// first solid or the first candidate.
pub fn bodies_by_place(ms: &datum_core::solids::tet::TetMesh, surfaces: &[&datum_geo_geom::Mesh], names: &[String]) -> Result<Vec<u32>, String> {
    if surfaces.len() <= 1 {
        return Ok(vec![0; ms.tets.len()]);
    }
    let boxes: Vec<([f64; 3], [f64; 3])> = surfaces
        .iter()
        .map(|m| {
            let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
            for p in &m.positions {
                for (k, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                    lo[k] = lo[k].min(v);
                    hi[k] = hi[k].max(v);
                }
            }
            (lo, hi)
        })
        .collect();
    let inside = |m: &datum_geo_geom::Mesh, q: [f64; 3]| -> bool {
        // A ray from q, a little off the axes so it does not run along an edge.
        let d = [1.0, 0.000_317, 0.000_173];
        let mut hits = 0;
        for t in &m.triangles {
            let v = |i: u32| { let p = &m.positions[i as usize]; [p.x, p.y, p.z] };
            let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let pv = [d[1] * e2[2] - d[2] * e2[1], d[2] * e2[0] - d[0] * e2[2], d[0] * e2[1] - d[1] * e2[0]];
            let det = e1[0] * pv[0] + e1[1] * pv[1] + e1[2] * pv[2];
            if det.abs() < 1e-18 {
                continue;
            }
            let tv = [q[0] - a[0], q[1] - a[1], q[2] - a[2]];
            let u = (tv[0] * pv[0] + tv[1] * pv[1] + tv[2] * pv[2]) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let qv = [tv[1] * e1[2] - tv[2] * e1[1], tv[2] * e1[0] - tv[0] * e1[2], tv[0] * e1[1] - tv[1] * e1[0]];
            let w = (d[0] * qv[0] + d[1] * qv[1] + d[2] * qv[2]) / det;
            if w < 0.0 || u + w > 1.0 {
                continue;
            }
            if (e2[0] * qv[0] + e2[1] * qv[1] + e2[2] * qv[2]) / det > 0.0 {
                hits += 1;
            }
        }
        hits % 2 == 1
    };
    let (mut out, mut none, mut many) = (vec![], vec![], vec![]);
    for (e, el) in ms.tets.iter().enumerate() {
        let mut c = [0.0; 3];
        let corners = if ms.hex { 8 } else { 4 };
        for &n in el.iter().take(corners) {
            for (ck, v) in c.iter_mut().zip(ms.nodes[n as usize]) {
                *ck += v * 1e3 / corners as f64;
            }
        }
        let tol = 1e-6;
        let hits: Vec<usize> = boxes.iter().enumerate().filter(|(i, (lo, hi))| (0..3).all(|k| c[k] >= lo[k] - tol && c[k] <= hi[k] + tol) && inside(surfaces[*i], c)).map(|(i, _)| i).collect();
        match hits.len() {
            1 => out.push(hits[0] as u32),
            0 => none.push(e + 1),
            _ => many.push((e + 1, hits)),
        }
    }
    let list = |v: &[usize]| {
        let shown: Vec<String> = v.iter().take(8).map(|e| e.to_string()).collect();
        format!("{}{}", shown.join(", "), if v.len() > 8 { format!(" and {} more", v.len() - 8) } else { String::new() })
    };
    if !none.is_empty() {
        return Err(format!("Elements {} lie in none of the solids, so which solid they belong to cannot be told: the mesh is refused rather than given to the first.", list(&none)));
    }
    if let Some((_, w)) = many.first() {
        let who: Vec<&str> = w.iter().filter_map(|&i| names.get(i).map(String::as_str)).collect();
        return Err(format!("Elements {} lie in more than one solid ({}), so which they belong to cannot be told: the mesh is refused rather than given to either.", list(&many.iter().map(|m| m.0).collect::<Vec<_>>()), who.join(", ")));
    }
    Ok(out)
}

/// A curve of a sketch: its points in the sketch's plane (mm).
#[derive(Serialize)]
pub struct SketchCurve {
    pub id: String,
    pub pts: Vec<[f64; 2]>,
    pub construction: bool,
    /// line, circle, arc, ellipse, spline or conic.
    pub kind: &'static str,
    /// Its points' ids: a line's and an arc's ends ("start", "end"), a circle's or arc's centre.
    pub start: Option<String>,
    pub end: Option<String>,
    pub center: Option<String>,
    /// Fully fixed by its dimensions and constraints.
    pub fixed: bool,
}

/// A point of a sketch (an end or a centre): what a click on the sheet snaps to and picks.
#[derive(Serialize)]
pub struct SketchPoint {
    pub id: String,
    pub at: [f64; 2],
    pub fixed: bool,
}

/// A dimension or constraint, placed by what it ties: a label for the sheet.
#[derive(Serialize)]
pub struct SketchMark {
    pub id: String,
    /// The engine's name for it (Distance, Radius, Parallel, Tangent…).
    pub name: String,
    /// A dimension's value: mm, or degrees for an angle; none for a constraint.
    pub value: Option<f64>,
    pub at: [f64; 2],
    /// The points and curves it ties (0.10.11): what the window lights up when it is pointed at.
    pub ents: Vec<String>,
    /// A reference dimension: it measures, it does not hold the size.
    pub driven: bool,
    /// The parameter that holds a driving dimension's value (`d1`): what a typed size changes.
    pub param: Option<String>,
    /// It cannot be met together with the others (the sketch is over-defined there).
    pub failing: bool,
    /// Implied by the others: it removes no freedom.
    pub redundant: bool,
    /// What a dimension measures, to draw its lines and arrows (none for a constraint).
    pub frame: Option<DimShape>,
    /// Where its value was placed, relative to its frame (none: the default place).
    pub text: Option<[f64; 2]>,
}

/// What a dimension measures, in sketch mm (0.10.11): the window draws its extension and
/// dimension lines, arrows and value from this, at any zoom.
#[derive(Serialize)]
#[serde(tag = "k", rename_all = "lowercase")]
pub enum DimShape {
    /// From `p0` to `p1`, measured along the unit `dir`.
    Linear { p0: [f64; 2], p1: [f64; 2], dir: [f64; 2] },
    /// A radius or diameter of a circle or arc about `c`.
    Radial { c: [f64; 2], r: f64, dia: bool },
    /// The angle at `v` from the unit ray `d0`, anticlockwise by `sweep` radians.
    Angular { v: [f64; 2], d0: [f64; 2], sweep: f64 },
    /// A length along an arc about `c` from angle `start` by `sweep` (radians).
    Arc { c: [f64; 2], r: f64, start: f64, sweep: f64 },
}

/// A sketch: its plane (origin and in-plane axes, world mm) and its curves.
#[derive(Serialize)]
pub struct Sketch {
    pub id: u64,
    pub name: String,
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub curves: Vec<SketchCurve>,
    pub points: Vec<SketchPoint>,
    pub marks: Vec<SketchMark>,
    /// Closed regions the sketch makes (what Extrude and Revolve can use).
    pub profiles: usize,
    /// Those regions as outlines in sketch mm (0.10.17): drawn while Extrude or Revolve is open,
    /// so the regions to use can be clicked. Index i is the engine's profile i.
    pub regions: Vec<RegionOutline>,
    /// Whether the sketch is fully defined, says what is still free, or that it failed.
    pub status: String,
    /// Sizes and positions still free (0: fully defined; 0.10.11).
    pub dof: usize,
    /// Constraints and dimensions that cannot all be met (over-defined; 0.10.11).
    pub conflicts: Vec<String>,
}

/// A closed region of a sketch as outlines (sketch mm): its outer loop and its holes.
#[derive(Serialize)]
pub struct RegionOutline {
    pub outer: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
    pub area: f64,
    /// Whether Extrude and Revolve use it when no regions are picked: a region nested inside
    /// another's hole an odd number of times is a hole itself (the engine's own rule).
    pub material: bool,
}

/// A loop of a region as points (sketch mm): lines by their ends, arcs and curves sampled.
fn loop_points(lp: &Value) -> Vec<[f64; 2]> {
    let v2 = |v: &Value| -> Option<[f64; 2]> { Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]) };
    let lerp = |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let bez = |ctrl: &[[f64; 2]], t: f64| -> [f64; 2] {
        let mut p = ctrl.to_vec();
        while p.len() > 1 {
            p = p.windows(2).map(|w| lerp(w[0], w[1], t)).collect();
        }
        p.first().copied().unwrap_or([0.0, 0.0])
    };
    let mut out = vec![];
    for sg in lp.get("segs").and_then(Value::as_array).into_iter().flatten() {
        let kind = sg.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "line" => out.extend(v2(sg.get("a").unwrap_or(&Value::Null))),
            "arc" => {
                let (Some(c), Some(r), Some(a0), Some(sw)) = (sg.get("center").and_then(v2), sg.get("radius").and_then(Value::as_f64), sg.get("start").and_then(Value::as_f64), sg.get("sweep").and_then(Value::as_f64)) else { continue };
                let n = ((sw.abs() / 0.12).ceil() as usize).clamp(4, 96);
                out.extend((0..n).map(|i| {
                    let t = a0 + sw * i as f64 / n as f64;
                    [c[0] + r * t.cos(), c[1] + r * t.sin()]
                }));
            }
            _ => {
                // Cubic, conic and Bézier pieces: their control points, sampled as a Bézier.
                let ctrl: Vec<[f64; 2]> = match kind {
                    "cubic" => ["p0", "p1", "p2", "p3"].iter().filter_map(|k| sg.get(*k).and_then(v2)).collect(),
                    "conic" => ["a", "apex", "b"].iter().filter_map(|k| sg.get(*k).and_then(v2)).collect(),
                    _ => {
                        let n = sg.get("n").and_then(Value::as_u64).unwrap_or(0) as usize + 1;
                        sg.get("p").and_then(Value::as_array).map(|a| a.iter().take(n).filter_map(v2).collect()).unwrap_or_default()
                    }
                };
                if ctrl.len() >= 2 {
                    out.extend((0..16).map(|i| bez(&ctrl, i as f64 / 16.0)));
                }
            }
        }
    }
    out
}

/// A feature of the design's history, in order: what the tree and the timeline list.
#[derive(Serialize)]
pub struct FeatureItem {
    pub id: u64,
    pub name: String,
    /// Sketch, Extrude, Revolve, Hole, Fillet, Chamfer, Shell, Pattern… (the engine's type).
    pub kind: String,
    pub suppressed: bool,
}

/// What the window draws and lists.
#[derive(Serialize)]
pub struct Scene {
    pub bodies: Vec<Body>,
    pub sketches: Vec<Sketch>,
    /// The history, in order.
    pub features: Vec<FeatureItem>,
    /// How many features are active (the timeline's marker); none: all of them.
    pub marker: Option<usize>,
    /// The sketch being edited, if any.
    pub active: Option<u64>,
    pub undo: bool,
    pub redo: bool,
    /// The construction planes (0.7.6: levels to sketch on).
    pub planes: Vec<NamedPlane>,
}

/// A construction plane: its name, and where it is (origin, x_dir, y_dir; mm, the design's axes).
#[derive(Serialize)]
pub struct NamedPlane {
    pub name: String,
    pub plane: Value,
}

impl Default for Cad {
    fn default() -> Self {
        Self::new()
    }
}

impl Cad {
    /// An empty design.
    pub fn new() -> Self {
        Cad { session: Session::new(datum_geo_doc::Document::default()) }
    }

    /// The design as it is kept in a .dmesh file (its `geometry`).
    pub fn to_json(&self) -> Result<Value, String> {
        serde_json::to_value(&*self.session.doc).map_err(|e| e.to_string())
    }

    /// A design read back from a .dmesh file's `geometry`.
    pub fn from_json(mut v: Value) -> Result<Self, String> {
        // A design saved before 0.10.15 carries the engine's old format tag: read it and keep the
        // same format number under the new tag, so the file is saved back with Datum's name.
        if let Some(n) = v.get("format").and_then(Value::as_str).and_then(datum_geo_doc::format::version_of) {
            v["format"] = Value::from(datum_geo_doc::format::format_string(n));
        }
        let doc: datum_geo_doc::Document = serde_json::from_value(v).map_err(|e| format!("The geometry in this file could not be read: {e}"))?;
        Ok(Cad { session: Session::new(doc) })
    }

    /// Whether the design has anything in it (a file without geometry stays as it was).
    pub fn is_empty(&self) -> bool {
        self.scene().map(|s| s.sketches.is_empty() && s.bodies.is_empty()).unwrap_or(true)
    }

    /// Runs one engine command; its reply, or the engine's message for a user.
    pub fn run(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        self.session.execute(id, params).map_err(|e| e.to_string())
    }

    /// Mesh the solids into quadratic tetrahedra (0.7.3) with Gmsh (`gmsh`, a separate program),
    /// `size` mm across (0: chosen from the solids), passing files through `work`. Each mesh face
    /// is named `Body/face` after the solid's face it lies on, so supports and loads find their
    /// faces again after the design changes and is meshed again. Coordinates in metres.
    pub fn mesh(&self, size: f64, gmsh: &std::path::Path, work: &std::path::Path) -> Result<datum_core::solids::tet::TetMesh, String> {
        self.mesh_fine(size, &[], true, gmsh, work)
    }

    /// As `mesh`, with elements of a given size (mm) near the faces named in `fine`
    /// (`Body/face`, as the mesh names them; 0.7.7). A name no solid has is passed over.
    /// `fuse`: solids that touch are meshed as one; else each on its own, for contact (0.8.0).
    pub fn mesh_fine(&self, size: f64, fine: &[(String, f64)], fuse: bool, gmsh: &std::path::Path, work: &std::path::Path) -> Result<datum_core::solids::tet::TetMesh, String> {
        self.mesh_as(size, fine, fuse, false, 2, gmsh, work)
    }

    /// As `mesh_fine`, in the elements asked for (0.11.2): `hex` hexahedra (mapped, for solids
    /// that are blocks of six four-sided faces; others are refused) or tetrahedra, of `order` 2
    /// (quadratic) or 1 (linear).
    #[allow(clippy::too_many_arguments)]
    pub fn mesh_as(&self, size: f64, fine: &[(String, f64)], fuse: bool, hex: bool, order: u8, gmsh: &std::path::Path, work: &std::path::Path) -> Result<datum_core::solids::tet::TetMesh, String> {
        self.mesh_gmsh(size, fine, fuse, hex, order, &datum_analysis::Gmsh::at(gmsh), work)
    }

    /// As `mesh_as`, with Gmsh run as `g` says (0.11.5: its time limit and stop question).
    #[allow(clippy::too_many_arguments)]
    pub fn mesh_gmsh(&self, size: f64, fine: &[(String, f64)], fuse: bool, hex: bool, order: u8, g: &datum_analysis::Gmsh, work: &std::path::Path) -> Result<datum_core::solids::tet::TetMesh, String> {
        let st = self.session.world_state().map_err(|e| e.to_string())?;
        let parts: Vec<_> = st.bodies.iter().map(|b| (b.name.clone(), b.body.clone(), (*b.mesh()).clone(), (*datum_geo_engine::doc::naming::face_names(b)).clone())).collect();
        if parts.is_empty() {
            return Err("There is no solid to mesh yet: make one in step 1 (New Sketch, then Extrude).".into());
        }
        if let Some(b) = st.bodies.iter().find(|b| !b.is_closed()) {
            return Err(format!("{} is not closed, so it cannot be filled with elements. Close it (or delete it) first.", b.name));
        }
        let list: Vec<datum_analysis::Solid> = parts.iter().map(|(n, b, m, f)| datum_analysis::Solid { name: n, body: b, surface: m, face_names: f }).collect();
        // Each named face's box (mm), from the solid's surface triangles on it.
        let boxes: Vec<datum_analysis::Fine> = fine
            .iter()
            .filter_map(|(name, h)| {
                let (body, face) = name.split_once('/')?;
                let (_, _, m, f) = parts.iter().find(|p| p.0 == body)?;
                let k = f.iter().position(|x| x == face)? as u32;
                let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
                for (t, tri) in m.triangles.iter().enumerate() {
                    if m.tri_face.get(t) != Some(&k) {
                        continue;
                    }
                    for &i in tri {
                        let p = &m.positions[i as usize];
                        for (c, v) in [p.x, p.y, p.z].into_iter().enumerate() {
                            lo[c] = lo[c].min(v);
                            hi[c] = hi[c].max(v);
                        }
                    }
                }
                (lo[0] <= hi[0] && *h > 0.0).then_some((lo, hi, *h))
            })
            .collect();
        if hex && !fine.is_empty() {
            return Err("Finer Near a Face is for tetrahedra: hexahedra are mapped evenly through each block. Take the finer places off (the tree, under Mesh), or mesh with tetrahedra.".into());
        }
        let meshed = datum_analysis::mesh_with(&list, size, &boxes, fuse, datum_analysis::Elements { hex, order: if order == 1 { 1 } else { 2 } }, g, work)?;
        let mut ms = meshed.mesh;
        for (f, o) in ms.faces.iter_mut().zip(&meshed.owner) {
            if let Some(o) = o {
                f.name = format!("{}/{}", o.body, o.face);
            }
        }
        // Faces of one solid face split by Gmsh (seams) come back as one.
        let mut merged: Vec<datum_core::solids::tet::FaceSet> = vec![];
        for f in ms.faces.drain(..) {
            match merged.iter_mut().find(|g| g.name == f.name) {
                Some(g) => g.facets.extend(f.facets),
                None => merged.push(f),
            }
        }
        ms.faces = merged;
        // 0.10.14: each element's solid, so each solid can have its own material. 0.11.5: read
        // from the mesh's physical volumes (one per solid), by construction; placed by where the
        // element is only for a mesh that carries none, and refused where that is ambiguous.
        let names: Vec<String> = parts.iter().map(|p| p.0.clone()).collect();
        if ms.el_body.len() != ms.tets.len() || ms.bodies != names {
            ms.el_body = bodies_by_place(&ms, &parts.iter().map(|p| &p.2).collect::<Vec<_>>(), &names)?;
        }
        ms.bodies = names;
        // The design is Z up; Datum Mesh's model is Y up (the window shows it Z up again): the
        // same turn as the 3D view's, (X, Y, Z) → (X, Z, −Y), a rotation, so no element turns
        // inside out.
        for p in ms.nodes.iter_mut() {
            *p = [p[0], p[2], -p[1]];
        }
        ms.source = "geometry".into();
        // 0.11.4: the solids' exact volume, for the quality report.
        let gv: f64 = st.bodies.iter().filter_map(|b| datum_geo_kernel::measure(&b.body).ok()).map(|m| m.volume * 1e-9).sum();
        ms.geom_volume = (gv > 0.0).then_some(gv);
        Ok(ms)
    }

    /// Frames drawn with the sketch tools (0.7.5): every straight piece of the sketches' curves
    /// (lines as they are, arcs and circles in short straight pieces; construction lines left
    /// out), each end in the model's axes (m, Y up), and the sketches they came from.
    pub fn member_lines(&self) -> Result<(Vec<Segment>, Vec<u64>), String> {
        let sc = self.scene()?;
        let mut out = vec![];
        let mut used = vec![];
        for sk in sc.sketches.iter().filter(|s| Some(s.id) != sc.active) {
            let at = |p: [f64; 2]| {
                let q: [f64; 3] = std::array::from_fn(|k| sk.origin[k] + p[0] * sk.x[k] + p[1] * sk.y[k]);
                [q[0] * 1e-3, q[2] * 1e-3, -q[1] * 1e-3]
            };
            let before = out.len();
            for c in sk.curves.iter().filter(|c| !c.construction) {
                // A line is one member; a curve is cut into pieces about 10° each.
                let pts: Vec<[f64; 2]> = if c.kind == "line" { vec![c.pts[0], c.pts[c.pts.len() - 1]] } else { c.pts.iter().step_by((c.pts.len() / 12).max(1)).copied().chain(c.pts.last().copied()).collect() };
                for w in pts.windows(2) {
                    let (a, b) = (at(w[0]), at(w[1]));
                    if (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>() > 1e-12 {
                        out.push((a, b));
                    }
                }
            }
            if out.len() > before {
                used.push(sk.id);
            }
        }
        Ok((out, used))
    }

    /// A 2D part's outline from a sketch on XY (0.10.13): each closed region's outer loop as a
    /// shape and its inner loops as holes, in metres. Lines stay lines, arcs become bulged edges,
    /// a full circle a circle; other curves (splines, ellipses) are followed by short straight
    /// pieces.
    pub fn outline_of(&self, sketch: u64) -> Result<Vec<(datum_core::model::Geom, bool)>, String> {
        use datum_core::model::Geom;
        let st = self.session.world_state().map_err(|e| e.to_string())?;
        let sk = st.sketches.iter().find(|s| s.feature == sketch).ok_or("That sketch is not in the design.")?;
        let k = 1e-3;
        // Metres, to the nanometre: the solver's 1e-16 m round-offs do not become coordinates.
        let nm = |x: f64| (x * 1e9).round() / 1e9;
        let v2 = |v: &Value| -> Option<[f64; 2]> { Some([nm(v.get(0)?.as_f64()? * k), nm(v.get(1)?.as_f64()? * k)]) };
        let lerp = |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let bez = |ctrl: &[[f64; 2]], t: f64| -> [f64; 2] {
            let mut p = ctrl.to_vec();
            while p.len() > 1 {
                p = p.windows(2).map(|w| lerp(w[0], w[1], t)).collect();
            }
            p[0]
        };
        let to_geom = |lp: &Value| -> Option<Geom> {
            let segs = lp.get("segs")?.as_array()?;
            if segs.len() == 1 && segs[0].get("type")?.as_str()? == "arc" && (segs[0].get("sweep")?.as_f64()?.abs() - std::f64::consts::TAU).abs() < 1e-9 {
                return Some(Geom::Circle { c: v2(segs[0].get("center")?)?, r: nm(segs[0].get("radius")?.as_f64()? * k) });
            }
            let (mut pts, mut bulge) = (vec![], vec![]);
            for sg in segs {
                match sg.get("type")?.as_str()? {
                    "line" => {
                        pts.push(v2(sg.get("a")?)?);
                        bulge.push(0.0);
                    }
                    "arc" => {
                        let (c, r, a0, sw) = (v2(sg.get("center")?)?, sg.get("radius")?.as_f64()? * k, sg.get("start")?.as_f64()?, sg.get("sweep")?.as_f64()?);
                        // An arc past a half turn is split in two, so each bulge stays below 1.
                        let n = if sw.abs() > std::f64::consts::PI * 0.99 { 2 } else { 1 };
                        for i in 0..n {
                            let t = a0 + sw * i as f64 / n as f64;
                            pts.push([nm(c[0] + r * t.cos()), nm(c[1] + r * t.sin())]);
                            bulge.push((sw / n as f64 / 4.0).tan());
                        }
                    }
                    kind => {
                        // Curves without an exact form here: followed by 16 straight pieces.
                        let ctrl: Vec<[f64; 2]> = match kind {
                            "cubic" => ["p0", "p1", "p2", "p3"].iter().filter_map(|n| v2(sg.get(*n)?)).collect(),
                            "bezier" => {
                                let n = sg.get("n")?.as_u64()? as usize;
                                sg.get("p")?.as_array()?.iter().take(n + 1).filter_map(v2).collect()
                            }
                            "conic" => {
                                let (a, apex, b, w) = (v2(sg.get("a")?)?, v2(sg.get("apex")?)?, v2(sg.get("b")?)?, sg.get("w")?.as_f64()?);
                                for i in 0..16 {
                                    let t = i as f64 / 16.0;
                                    let (u0, u1, u2) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t) * w, t * t);
                                    let d = u0 + u1 + u2;
                                    pts.push([(u0 * a[0] + u1 * apex[0] + u2 * b[0]) / d, (u0 * a[1] + u1 * apex[1] + u2 * b[1]) / d]);
                                    bulge.push(0.0);
                                }
                                continue;
                            }
                            _ => return None,
                        };
                        if ctrl.len() < 2 {
                            return None;
                        }
                        for i in 0..16 {
                            pts.push(bez(&ctrl, i as f64 / 16.0));
                            bulge.push(0.0);
                        }
                    }
                }
            }
            (pts.len() >= 2).then_some(Geom::Poly { pts, bulge })
        };
        let mut out = vec![];
        for pr in &sk.profiles {
            let rg = serde_json::to_value(&pr.region).map_err(|e| e.to_string())?;
            if let Some(g) = rg.get("outer").and_then(to_geom) {
                out.push((g, false));
            }
            for h in rg.get("holes").and_then(Value::as_array).into_iter().flatten() {
                if let Some(g) = to_geom(h) {
                    out.push((g, true));
                }
            }
        }
        // A loop that is a hole of one region and the outline of another (a ring with a disc in
        // its hole) is kept once: as the hole.
        let same = |a: &Geom, b: &Geom| serde_json::to_string(a).ok() == serde_json::to_string(b).ok();
        let holes: Vec<Geom> = out.iter().filter(|(_, h)| *h).map(|(g, _)| g.clone()).collect();
        out.retain(|(g, h)| *h || !holes.iter().any(|x| same(x, g)));
        Ok(out)
    }

    /// A 2D part's outline drawn again in the sketcher (0.10.13): a new sketch on XY with the
    /// shapes' edges as lines, arcs and circles (mm), joined where they meet; it is left open.
    pub fn seed_outline(&mut self, shapes: &[(datum_core::model::Geom, bool)]) -> Result<(), String> {
        use datum_core::model::{arc, Geom};
        use serde_json::json;
        self.run("sketch.create", &json!({"plane": "XY"}))?;
        let mm = |p: [f64; 2]| [p[0] * 1e3, p[1] * 1e3];
        for (g, _) in shapes {
            match g {
                Geom::Circle { c, r } => {
                    self.run("sketch.circle.center", &json!({"center": mm(*c), "radius": r * 1e3}))?;
                }
                Geom::Poly { pts, bulge } => {
                    let n = pts.len();
                    for i in 0..n {
                        let (p, q) = (pts[i], pts[(i + 1) % n]);
                        let b = bulge.get(i).copied().unwrap_or(0.0);
                        if b.abs() < 1e-12 {
                            self.run("sketch.line", &json!({"points": [mm(p), mm(q)]}))?;
                        } else {
                            let (cen, rad, a0, th) = arc(p, q, b);
                            let t = a0 + th / 2.0;
                            self.run("sketch.arc.three_point", &json!({"start": mm(p), "end": mm(q), "through": mm([cen[0] + rad * t.cos(), cen[1] + rad * t.sin()])}))?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The finished sketches whose outline is exactly `shapes` (0.10.13): the one drawn last,
    /// opened again keeps its dimensions and constraints.
    pub fn outline_sketch(&self, shapes: &[(datum_core::model::Geom, bool)]) -> Option<u64> {
        let sc = self.scene().ok()?;
        let key = |v: &[(datum_core::model::Geom, bool)]| serde_json::to_string(v).ok();
        let want = key(shapes)?;
        sc.sketches.iter().rev().filter(|s| Some(s.id) != sc.active).find(|s| self.outline_of(s.id).ok().and_then(|o| key(&o)).is_some_and(|k| k == want)).map(|s| s.id)
    }

    /// A 2D frame drawn with the sketcher (0.10.13): each straight piece of sketch `sketch`
    /// (construction left out) as a member in the plane (m), joined where their ends meet.
    pub fn frame2d_ops(&self, sketch: u64, truss: bool) -> Result<Vec<datum_core::doc::Op>, String> {
        use datum_core::doc::Op;
        use datum_core::model::MemberKind;
        let sc = self.scene()?;
        let sk = sc.sketches.iter().find(|s| s.id == sketch).ok_or("That sketch is not in the design.")?;
        let kind = if truss { MemberKind::Truss } else { MemberKind::Beam };
        let mut ops = vec![];
        for c in sk.curves.iter().filter(|c| !c.construction) {
            let pts: Vec<[f64; 2]> = if c.kind == "line" { vec![c.pts[0], c.pts[c.pts.len() - 1]] } else { c.pts.iter().step_by((c.pts.len() / 12).max(1)).copied().chain(c.pts.last().copied()).collect() };
            for w in pts.windows(2) {
                let nm = |x: f64| (x * 1e-3 * 1e9).round() / 1e9;
                let (a, b) = ([nm(w[0][0]), nm(w[0][1])], [nm(w[1][0]), nm(w[1][1])]);
                if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9 {
                    ops.push(Op::AddMember { from: a, to: b, kind, section: None, material: None, z: [0.0, 0.0] });
                }
            }
        }
        if ops.is_empty() {
            return Err("The sketch has no lines to make members of: draw lines (construction lines are left out).".into());
        }
        Ok(ops)
    }

    /// 3D frames drawn with the sketch tools: the model operations that make the finished
    /// sketches' lines into members (truss bars or beams) and, with `plates`, closed outlines on
    /// their own into plates 0.2 m thick (0.7.6); and the sketches used.
    pub fn frame_ops(&self, truss: bool, plates: bool, material: u32) -> Result<(Vec<datum_core::doc::Op>, Vec<u64>), String> {
        use datum_core::doc::{Item, Op};
        use datum_core::model::{Geom, MemberKind, Plate, Shape};
        let (lines, used) = self.member_lines()?;
        if lines.is_empty() {
            return Err("The sketch has no lines to make members of: draw lines (construction lines are left out).".into());
        }
        let (lines, loops) = if plates { Cad::plates_of(&lines) } else { (lines, vec![]) };
        let kind = if truss { MemberKind::Truss } else { MemberKind::Beam };
        let mut ops: Vec<Op> = lines.iter().map(|(p, q)| Op::AddMember { from: [p[0], p[1]], to: [q[0], q[1]], kind, section: None, material: None, z: [p[2], q[2]] }).collect();
        ops.extend(loops.into_iter().map(|(plane, depth, pts)| Op::Add { item: Item::Shape(Shape { id: 0, name: String::new(), hole: false, material, geom: Geom::Poly { bulge: vec![0.0; pts.len()], pts }, plate: Some(Plate { plane, depth, t: 0.2 }), part: 0 }) }));
        Ok((ops, used))
    }

    /// 0.7.6: the frame's pieces split into plates and members. A closed outline whose corners
    /// touch nothing else (a rectangle, a polygon, a circle drawn on its own) lying flat on a
    /// plane square to an axis becomes a plate: (plane, depth, outline in that plane's (u, v), as
    /// `Plate::at` reads them). Every other piece stays a member.
    pub fn plates_of(segs: &[Segment]) -> (Vec<Segment>, Vec<PlateLoop>) {
        use datum_core::model::PlaneKind;
        let tol = 1e-6;
        let mut pts: Vec<[f64; 3]> = vec![];
        let mut id = |p: [f64; 3]| match pts.iter().position(|q| (0..3).all(|k| (q[k] - p[k]).abs() < tol)) {
            Some(i) => i,
            None => {
                pts.push(p);
                pts.len() - 1
            }
        };
        let edges: Vec<(usize, usize)> = segs.iter().map(|(a, b)| (id(*a), id(*b))).collect();
        let mut deg = vec![0usize; pts.len()];
        for &(a, b) in &edges {
            deg[a] += 1;
            deg[b] += 1;
        }
        let mut used = vec![false; edges.len()];
        let mut plates = vec![];
        for start in 0..edges.len() {
            if used[start] || deg[edges[start].0] != 2 || deg[edges[start].1] != 2 {
                continue;
            }
            // Walk round from this edge while every corner has two pieces.
            let (mut chain, mut ring) = (vec![start], vec![edges[start].0]);
            let mut at = edges[start].1;
            let closed = loop {
                if at == ring[0] {
                    break true;
                }
                if deg[at] != 2 {
                    break false;
                }
                ring.push(at);
                let Some(next) = (0..edges.len()).find(|&e| !chain.contains(&e) && (edges[e].0 == at || edges[e].1 == at)) else { break false };
                chain.push(next);
                at = if edges[next].0 == at { edges[next].1 } else { edges[next].0 };
            };
            if !closed || ring.len() < 3 {
                continue;
            }
            let flat = |k: usize| ring.iter().all(|&i| (pts[i][k] - pts[ring[0]][k]).abs() < tol);
            let plane = if flat(2) { Some((PlaneKind::Xy, 2)) } else if flat(1) { Some((PlaneKind::Xz, 1)) } else if flat(0) { Some((PlaneKind::Zy, 0)) } else { None };
            let Some((plane, k)) = plane else { continue };
            let uv: Vec<[f64; 2]> = ring
                .iter()
                .map(|&i| {
                    let p = pts[i];
                    match plane {
                        PlaneKind::Xy => [p[0], p[1]],
                        PlaneKind::Xz => [p[0], -p[2]],
                        PlaneKind::Zy => [p[2], p[1]],
                    }
                })
                .collect();
            for &e in &chain {
                used[e] = true;
            }
            plates.push((plane, pts[ring[0]][k], uv));
        }
        let rest = segs.iter().zip(&used).filter(|(_, u)| !**u).map(|(s, _)| *s).collect();
        (rest, plates)
    }

    /// The element size (mm) used when none is given: about a twentieth of the largest extent.
    pub fn auto_size(&self) -> f64 {
        let Ok(st) = self.session.world_state() else { return 5.0 };
        let parts: Vec<_> = st.bodies.iter().map(|b| (b.name.clone(), b.body.clone(), (*b.mesh()).clone())).collect();
        let none: Vec<String> = vec![];
        let list: Vec<datum_analysis::Solid> = parts.iter().map(|(n, b, m)| datum_analysis::Solid { name: n, body: b, surface: m, face_names: &none }).collect();
        datum_analysis::auto_size(&list)
    }

    /// The design as the window draws it.
    pub fn scene(&self) -> Result<Scene, String> {
        let st = self.session.world_state().map_err(|e| e.to_string())?;
        let bodies = st
            .bodies
            .iter()
            .map(|b| {
                let m = b.mesh();
                Body {
                    name: b.name.clone(),
                    pos: m.positions.iter().flat_map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(),
                    nrm: m.normals.iter().flat_map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect(),
                    tris: m.triangles.iter().flatten().copied().collect(),
                    face: m.tri_face.clone(),
                    names: (*datum_geo_engine::doc::naming::face_names(b)).clone(),
                    edges: m.edges.iter().map(|e| e.iter().flat_map(|p| [p.x as f32, p.y as f32, p.z as f32]).collect()).collect(),
                    closed: b.is_closed(),
                }
            })
            .collect();
        let sketches = st
            .sketches
            .iter()
            .map(|s| {
                let pl = &s.plane;
                Sketch {
                    id: s.feature,
                    name: s.name.clone(),
                    origin: [pl.origin.x, pl.origin.y, pl.origin.z],
                    x: [pl.x.x, pl.x.y, pl.x.z],
                    y: [pl.y.x, pl.y.y, pl.y.z],
                    curves: (0..s.sketch.curves.len()).map(|i| curve(&s.sketch, &s.report, i)).collect(),
                    points: s.sketch.points.iter().enumerate().map(|(i, p)| SketchPoint { id: p.id.clone(), at: [p.pos.x, p.pos.y], fixed: s.report.point_determined.get(i).copied().unwrap_or(false) }).collect(),
                    marks: s.sketch.constraints.iter().filter_map(|c| mark(&s.sketch, &s.report, c)).collect(),
                    profiles: s.profiles.len(),
                    regions: s
                        .profiles
                        .iter()
                        .map(|p| {
                            use datum_geo_geom::{Loop2Geom, Region2Geom};
                            let probe = p.region.interior_point();
                            let depth = s.profiles.iter().filter(|o| o.region.holes.iter().any(|h| h.contains(probe))).count();
                            let rv = serde_json::to_value(&p.region).unwrap_or(Value::Null);
                            RegionOutline {
                                outer: loop_points(rv.get("outer").unwrap_or(&Value::Null)),
                                holes: rv.get("holes").and_then(Value::as_array).map(|h| h.iter().map(loop_points).collect()).unwrap_or_default(),
                                area: p.area,
                                material: depth % 2 == 0,
                            }
                        })
                        .collect(),
                    status: if s.report.dof == 0 { format!("{:?}", s.report.status) } else { format!("{:?}, {} free", s.report.status, s.report.dof) },
                    dof: s.report.dof,
                    conflicts: s.report.failing.clone(),
                }
            })
            .collect();
        let doc = &self.session.doc;
        let features = doc
            .features
            .iter()
            .map(|f| FeatureItem { id: f.id, name: f.name.clone(), kind: f.kind.type_name().trim_end_matches("Feature").to_string(), suppressed: f.suppressed })
            .collect();
        let planes = st.construct.iter().filter(|c| matches!(c.geom, datum_geo_doc::construct::ConstructGeom::Plane(_))).map(|c| NamedPlane { name: c.name.clone(), plane: match &c.geom { datum_geo_doc::construct::ConstructGeom::Plane(p) => serde_json::to_value(p).unwrap_or_default(), _ => Value::Null } }).collect();
        Ok(Scene { bodies, sketches, features, marker: doc.marker, active: self.session.active_sketch, undo: !self.session.undo.is_empty(), redo: !self.session.redo.is_empty(), planes })
    }
}

/// A curve as the sheet draws and picks it.
fn curve(sk: &datum_geo_sketch::Sketch, rep: &datum_geo_sketch::SolveReport, i: usize) -> SketchCurve {
    use datum_geo_sketch::CurveKind as K;
    let c = &sk.curves[i];
    let id = |k: usize| sk.points.get(k).map(|p| p.id.clone());
    let (kind, start, end, center) = match &c.kind {
        K::Line { a, b } => ("line", id(*a), id(*b), None),
        K::Circle { c, .. } => ("circle", None, None, id(*c)),
        K::Arc { c, a, b } => ("arc", id(*a), id(*b), id(*c)),
        K::Ellipse { c, .. } => ("ellipse", None, None, id(*c)),
        K::Spline { .. } => ("spline", None, None, None),
        K::Conic { a, b, .. } => ("conic", id(*a), id(*b), None),
    };
    SketchCurve {
        id: c.id.clone(),
        pts: sk.polyline(i).iter().map(|p| [p.x, p.y]).collect(),
        construction: c.construction,
        kind,
        start,
        end,
        center,
        fixed: rep.curve_determined.get(i).copied().unwrap_or(false),
    }
}

/// Where a dimension or constraint is labelled: amid the points (`p`, `q`) and curves (`l`, `c`,
/// `a`, `b`) it ties, as the engine's own record of it names them; its value for a dimension.
fn mark(sk: &datum_geo_sketch::Sketch, rep: &datum_geo_sketch::SolveReport, c: &datum_geo_sketch::Constraint) -> Option<SketchMark> {
    let v = serde_json::to_value(&c.kind).ok()?;
    let o = v.as_object()?;
    let name = c.kind.name().to_string();
    if name.starts_with("Pattern") {
        return None;
    }
    let mut at: Vec<[f64; 2]> = Vec::new();
    let mut ents: Vec<String> = Vec::new();
    for (k, x) in o {
        let Some(i) = x.as_u64().map(|i| i as usize) else { continue };
        match k.as_str() {
            "p" | "q" => {
                if let Some(p) = sk.points.get(i) {
                    at.push([p.pos.x, p.pos.y]);
                    ents.push(p.id.clone());
                }
            }
            "l" | "c" | "a" | "b" => {
                let pl = sk.polyline(i);
                if let Some(m) = pl.get(pl.len() / 2) {
                    at.push([m.x, m.y]);
                }
                if let Some(cv) = sk.curves.get(i) {
                    ents.push(cv.id.clone());
                }
            }
            _ => {}
        }
    }
    if at.is_empty() {
        return None;
    }
    let n = at.len() as f64;
    let mid = [at.iter().map(|p| p[0]).sum::<f64>() / n, at.iter().map(|p| p[1]).sum::<f64>() / n];
    let value = o.get("value").and_then(Value::as_f64).map(|x| if name.starts_with("Angular") || name.contains("Angle") || name.contains("Sweep") { x.to_degrees() } else { x });
    use datum_geo_sketch::DimFrame as F;
    macro_rules! v2 {
        ($p:expr) => {{
            let q = $p;
            [q.x, q.y]
        }};
    }
    let frame = datum_geo_sketch::dim_frame(sk, &c.kind).map(|f| match f {
        F::Linear { p0, p1, dir } => DimShape::Linear { p0: v2!(p0), p1: v2!(p1), dir: v2!(dir) },
        F::Radial { center, radius, diameter, .. } => DimShape::Radial { c: v2!(center), r: radius, dia: diameter },
        F::Angular { vertex, d0, sweep } => DimShape::Angular { v: v2!(vertex), d0: v2!(d0), sweep },
        F::ArcLength { center, radius, start, sweep } => DimShape::Arc { c: v2!(center), r: radius, start, sweep },
        F::HalfAxis { center, dir, len } => DimShape::Linear { p0: v2!(center), p1: v2!(center + dir * len), dir: v2!(dir) },
    });
    Some(SketchMark {
        id: c.id.clone(),
        name,
        value,
        at: mid,
        ents,
        driven: c.driven,
        param: c.param.clone(),
        failing: rep.failing.contains(&c.id),
        redundant: rep.redundant.contains(&c.id),
        frame,
        text: c.text.map(|t| [t.x, t.y]),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(c: &mut Cad, id: &str, p: Value) -> Value {
        c.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    /// 0.10.13: a 2D part drawn into the sketcher and back. A plate 100 × 80 mm with a rounded
    /// top (an arc edge) and a round hole goes into a sketch and comes back as the same outline
    /// and hole, the arc as an arc; finished and asked for again, the same sketch is found (its
    /// dimensions kept); a 2D frame's lines become members.
    #[test]
    fn a_sketch_lists_its_regions_as_outlines() {
        // A 40 x 30 rectangle with a circle of radius 5 inside: two regions, the plate with its
        // hole and the disc (0.10.17: Extrude and Revolve let the regions be picked).
        let mut c = Cad::new();
        c.run("sketch.create", &serde_json::json!({"plane": "XY"})).unwrap();
        c.run("sketch.rectangle.two_point", &serde_json::json!({"p0": [0, 0], "p1": [40, 30]})).unwrap();
        c.run("sketch.circle.center", &serde_json::json!({"center": [20, 15], "radius": 5})).unwrap();
        let sc = c.scene().unwrap();
        let sk = sc.sketches.last().unwrap();
        assert_eq!(sk.regions.len(), sk.profiles);
        assert_eq!(sk.regions.len(), 2, "the plate and the disc");
        let plate = sk.regions.iter().find(|r| r.holes.len() == 1).expect("the plate has the hole");
        assert!((plate.area - (1200.0 - std::f64::consts::PI * 25.0)).abs() < 1.0, "{}", plate.area);
        assert!(plate.outer.len() >= 4 && plate.holes[0].len() >= 8);
        assert!(sk.regions.iter().any(|r| r.holes.is_empty() && (r.area - std::f64::consts::PI * 25.0).abs() < 1.0));
        assert!(plate.material && sk.regions.iter().filter(|r| r.material).count() == 1, "the disc sits in the plate's hole: by default it is a hole");
    }

    #[test]
    fn the_geometry_tools_of_0_10_19() {
        // A 40 x 30 x 10 block with a Ø10 hole through it: the engine commands the window's
        // geometry tools send, each with the reference the window gives (a point on a face or
        // an edge, in engine mm).
        let mut c = Cad::new();
        let j = |v: serde_json::Value| v;
        c.run("sketch.create", &j(serde_json::json!({"plane": "XY"}))).unwrap();
        c.run("sketch.rectangle.two_point", &j(serde_json::json!({"p0": [0, 0], "p1": [40, 30]}))).unwrap();
        c.run("sketch.circle.center", &j(serde_json::json!({"center": [20, 15], "radius": 5}))).unwrap();
        c.run("sketch.finish", &j(serde_json::json!({}))).unwrap();
        let sk = c.scene().unwrap().sketches.last().unwrap().id;
        c.run("solid.extrude", &j(serde_json::json!({"distance": 10, "sketch": sk}))).unwrap();
        let planes = |c: &Cad| c.scene().unwrap().planes.len();
        let n0 = planes(&c);
        // Reference plane 5 mm off the top face, and halfway between the two ends.
        c.run("construct.plane.offset", &j(serde_json::json!({"base": {"face": [10, 5, 10]}, "offset": 5}))).unwrap();
        c.run("construct.plane.midplane", &j(serde_json::json!({"a": {"face": [0, 15, 5]}, "b": {"face": [40, 15, 5]}}))).unwrap();
        assert_eq!(planes(&c), n0 + 2, "two reference planes");
        // Axes along an edge and through the hole; a point at the hole's centre.
        c.run("construct.axis.edge", &j(serde_json::json!({"edge": {"edge": [20, 0, 10]}}))).unwrap();
        c.run("construct.axis.through_cylinder", &j(serde_json::json!({"face": {"face": [15, 15, 5]}}))).unwrap();
        c.run("construct.point.center", &j(serde_json::json!({"of": {"edge": [25, 15, 10]}}))).unwrap();
        // Split the top face by the midplane between the ends: one face more.
        let faces = |c: &Cad| c.scene().unwrap().bodies.iter().map(|b| *b.face.iter().max().unwrap_or(&0) + 1).sum::<u32>();
        let f0 = faces(&c);
        c.run("solid.split_face", &j(serde_json::json!({"faces": [[10, 5, 10]], "plane": {"origin": [20, 0, 0], "normal": [1, 0, 0]}}))).unwrap();
        assert_eq!(faces(&c), f0 + 1, "the top face is split in two");
        // A rounded edge, then its face deleted: the neighbouring faces close over it again. (A
        // hole straight through cannot be closed this way: the engine says so.)
        c.run("solid.fillet", &j(serde_json::json!({"edges": [[10, 0, 10]], "radius": 2}))).unwrap();
        let f1 = faces(&c);
        c.run("face.delete", &j(serde_json::json!({"faces": [[10, 0.586, 9.414]]}))).unwrap();
        assert_eq!(faces(&c), f1 - 1, "the rounded face is gone");
        assert!(c.run("face.delete", &j(serde_json::json!({"faces": [[15, 15, 5]]}))).is_err(), "a hole through cannot be closed by its neighbours");
        // Overlaps: a second block through the first is found, with its volume.
        c.run("solid.box", &j(serde_json::json!({"length": 10, "width": 10, "height": 10, "corner": [35, 0, 0], "operation": "new"}))).unwrap();
        let ov = c.run("inspect.interference", &j(serde_json::json!({}))).unwrap();
        let list = ov.get("interferences").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        assert_eq!(list.len(), 1, "{ov}");
        // Repair takes a body by name; a sound one is refused with the reason, which the window shows.
        let body = c.scene().unwrap().bodies[0].name.clone();
        let rep = c.run("body.repair", &j(serde_json::json!({"body": body}))).unwrap_err();
        assert!(rep.contains("nothing to repair"), "{rep}");
    }

    #[test]
    fn sketch_tools_project_and_tangent_arcs() {
        let mut c = Cad::new();
        c.run("solid.box", &serde_json::json!({"length": 40, "width": 30, "height": 10})).unwrap();
        c.run("sketch.create", &serde_json::json!({"plane": "XY"})).unwrap();
        let body = c.scene().unwrap().bodies[0].name.clone();
        let before = c.scene().unwrap().sketches.last().unwrap().curves.len();
        c.run("sketch.project", &serde_json::json!({"refs": [{"body": body}]})).unwrap();
        let sk = c.scene().unwrap().sketches.last().unwrap().curves.len();
        assert!(sk >= before + 4, "the box's outline projected: {sk} curves");
        // A line, then an arc tangent to it from its end.
        c.run("sketch.line", &serde_json::json!({"points": [[60, 0], [80, 0]]})).unwrap();
        let s = c.scene().unwrap();
        let ln = s.sketches.last().unwrap().curves.last().unwrap().id.clone();
        c.run("sketch.arc.tangent", &serde_json::json!({"start": format!("{ln}.end"), "end": [90, 10]})).unwrap();
        let after = c.scene().unwrap();
        assert!(after.sketches.last().unwrap().curves.iter().any(|k| k.kind == "arc"), "a tangent arc");
        assert!(after.sketches.last().unwrap().marks.iter().any(|m| m.name == "Tangent"), "held tangent");
    }

    #[test]
    fn extrude_takes_only_the_regions_picked() {
        let setup = || {
            let mut c = Cad::new();
            c.run("sketch.create", &serde_json::json!({"plane": "XY"})).unwrap();
            c.run("sketch.rectangle.two_point", &serde_json::json!({"p0": [0, 0], "p1": [40, 30]})).unwrap();
            c.run("sketch.circle.center", &serde_json::json!({"center": [20, 15], "radius": 5})).unwrap();
            c.run("sketch.finish", &serde_json::json!({})).unwrap();
            let sk = c.scene().unwrap().sketches.last().unwrap().id;
            let sc = c.scene().unwrap();
            let regions = &sc.sketches.last().unwrap().regions;
            let plate = regions.iter().position(|r| r.holes.len() == 1).unwrap();
            let disc = regions.iter().position(|r| r.holes.is_empty()).unwrap();
            (c, sk, plate, disc)
        };
        let faces = |c: &Cad| c.scene().unwrap().bodies.iter().map(|b| *b.face.iter().max().unwrap_or(&0) + 1).sum::<u32>();
        let (mut c, sk, plate, _) = setup();
        c.run("solid.extrude", &serde_json::json!({"distance": 10, "sketch": sk, "profiles": [plate], "exact_regions": true})).unwrap();
        assert_eq!(faces(&c), 7, "the plate with its hole: six sides and the bore");
        let (mut c, sk, _, disc) = setup();
        c.run("solid.extrude", &serde_json::json!({"distance": 10, "sketch": sk, "profiles": [disc], "exact_regions": true})).unwrap();
        assert_eq!(faces(&c), 3, "the disc alone: a cylinder");
    }

    #[test]
    fn a_step_file_exported_names_datum_mesh() {
        let mut c = Cad::new();
        c.run("solid.box", &serde_json::json!({"length": 10, "width": 20, "height": 5})).unwrap();
        let path = std::env::temp_dir().join(format!("datum-step-name-{}.step", std::process::id()));
        c.run("file.export", &serde_json::json!({"path": path.to_string_lossy()})).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(text.contains("'Datum Mesh','Datum Mesh'"), "{}", &text[..text.len().min(400)]);
        assert!(!text.to_lowercase().contains(concat!("solid", "craft")));
    }

    #[test]
    fn a_design_saved_before_the_rename_opens_and_is_saved_with_the_new_tag() {
        let mut c = Cad::new();
        c.run("solid.box", &serde_json::json!({"length": 10, "width": 20, "height": 5})).unwrap();
        let mut v = c.to_json().unwrap();
        let tag = v["format"].as_str().unwrap().to_string();
        assert!(tag.starts_with("datumgeo/"), "{tag}");
        // As 0.10.14 and earlier wrote it.
        v["format"] = Value::from(tag.replace("datumgeo/", concat!("solid", "craft/")));
        let back = Cad::from_json(v).unwrap();
        assert_eq!(back.scene().unwrap().bodies.len(), 1, "the solid is still there");
        assert_eq!(back.to_json().unwrap()["format"].as_str().unwrap(), tag, "saved again under the new tag");
    }

    #[test]
    fn a_2d_outline_goes_into_the_sketcher_and_back() {
        use datum_core::model::Geom;
        let shapes = vec![
            (Geom::Poly { pts: vec![[0.0, 0.0], [0.1, 0.0], [0.1, 0.06], [0.0, 0.06]], bulge: vec![0.0, 0.0, 0.3, 0.0] }, false),
            (Geom::Circle { c: [0.05, 0.03], r: 0.01 }, true),
        ];
        let mut c = Cad::new();
        c.seed_outline(&shapes).unwrap();
        let id = c.scene().unwrap().active.expect("the sketch is open");
        run(&mut c, "sketch.finish", json!({}));
        let back = c.outline_of(id).unwrap();
        assert_eq!(back.len(), 2, "{back:?}");
        let (outer, hole) = (back.iter().find(|(_, h)| !h).unwrap(), back.iter().find(|(_, h)| *h).unwrap());
        assert!((outer.0.area().abs() - shapes[0].0.area().abs()).abs() < 1e-9, "same area with the arc: {} vs {}", outer.0.area(), shapes[0].0.area());
        match &outer.0 {
            Geom::Poly { bulge, .. } => assert!(bulge.iter().any(|b| (b.abs() - 0.3).abs() < 1e-9), "the arc stays an arc: {bulge:?}"),
            g => panic!("{g:?}"),
        }
        match &hole.0 {
            Geom::Circle { c, r } => assert!((c[0] - 0.05).abs() < 1e-12 && (c[1] - 0.03).abs() < 1e-12 && (r - 0.01).abs() < 1e-12),
            g => panic!("{g:?}"),
        }
        assert_eq!(c.outline_sketch(&back), Some(id), "the sketch it came from is found again");
        // A 2D frame: a portal of three lines becomes three members.
        let mut f = Cad::new();
        run(&mut f, "sketch.create", json!({"plane": "XY"}));
        run(&mut f, "sketch.line", json!({"points": [[0, 0], [0, 3000], [4000, 3000], [4000, 0]]}));
        let fid = f.scene().unwrap().active.unwrap();
        run(&mut f, "sketch.finish", json!({}));
        let ops = f.frame2d_ops(fid, false).unwrap();
        assert_eq!(ops.len(), 3);
        let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Frame));
        d.apply(datum_core::doc::Op::Batch(ops)).unwrap();
        assert_eq!((d.m.members.len(), d.m.nodes.len()), (3, 4), "joined where they meet");
    }

    /// The history as the tree lists it, and every action of its right-click menu with the inputs
    /// the window sends: inspect (the inputs Edit Feature shows), change an input, rename,
    /// suppress, roll back, delete, edit a sketch, rename and delete a solid.
    #[test]
    fn history_menu() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 10.0}));
        run(&mut c, "solid.fillet", json!({"edges": [[20.0, 0.0, 10.0]], "radius": 2}));
        let sc = c.scene().unwrap();
        let kinds: Vec<&str> = sc.features.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(kinds, ["Sketch", "Extrude", "Fillet"], "{kinds:?}");
        assert!(sc.marker.is_none());
        let (sk, ex, fi) = (sc.features[0].id, sc.features[1].id, sc.features[2].id);
        let ins = run(&mut c, "timeline.inspect", json!({"feature": ex}));
        assert!(ins.get("definition").is_some() || ins.get("inputs").is_some(), "inspect says what Edit can change: {ins}");
        let top = |c: &Cad| c.scene().unwrap().bodies[0].pos.chunks(3).map(|p| p[2]).fold(f32::MIN, f32::max);
        // Edit Feature: the extrusion's distance 10 → 25, through its named input (as the window does).
        let input = &ins["inputs"][0];
        assert_eq!(input["label"], "Distance", "{ins}");
        run(&mut c, "parameters.change", json!({"name": input["param"], "expression": "25"}));
        assert!((top(&c) - 25.0).abs() < 1e-3, "edited to 25: top at {}", top(&c));
        run(&mut c, "timeline.rename", json!({"feature": ex, "name": "Base"}));
        assert_eq!(c.scene().unwrap().features[1].name, "Base");
        let faces = |c: &Cad| c.scene().unwrap().bodies.iter().map(|b| b.face.iter().max().map_or(0, |m| m + 1)).sum::<u32>();
        assert_eq!(faces(&c), 7);
        run(&mut c, "timeline.suppress", json!({"feature": fi}));
        assert!(c.scene().unwrap().features[2].suppressed && faces(&c) == 6, "suppressed: the fillet's face goes");
        run(&mut c, "timeline.suppress", json!({"feature": fi}));
        assert_eq!(faces(&c), 7, "unsuppressed again");
        run(&mut c, "timeline.rollback", json!({"position": 1}));
        let r = c.scene().unwrap();
        assert!(r.marker == Some(1) && r.bodies.is_empty(), "rolled back to the sketch: no solid yet");
        run(&mut c, "timeline.rollback", json!({"position": "end"}));
        assert_eq!(c.scene().unwrap().bodies.len(), 1);
        run(&mut c, "sketch.edit", json!({"sketch": sk}));
        assert_eq!(c.scene().unwrap().active, Some(sk), "Edit Sketch opens it");
        run(&mut c, "sketch.finish", json!({}));
        let body = c.scene().unwrap().bodies[0].name.clone();
        run(&mut c, "body.rename", json!({"body": body, "name": "Plate"}));
        assert_eq!(c.scene().unwrap().bodies[0].name, "Plate");
        run(&mut c, "timeline.delete", json!({"feature": fi}));
        assert_eq!(c.scene().unwrap().features.len(), 2);
        run(&mut c, "solid.remove", json!({"bodies": ["Plate"]}));
        assert!(c.scene().unwrap().bodies.is_empty());
    }

    /// A design written to JSON and read back draws the same solid.
    /// A box's closed surface (mm), twelve triangles turned outward.
    fn box_surface(lo: [f64; 3], hi: [f64; 3]) -> datum_geo_geom::Mesh {
        let mut m = datum_geo_geom::Mesh::default();
        for k in 0..8 {
            let p = [if k & 1 == 0 { lo[0] } else { hi[0] }, if k & 2 == 0 { lo[1] } else { hi[1] }, if k & 4 == 0 { lo[2] } else { hi[2] }];
            m.positions.push(datum_brep_record::Vec3::new(p[0], p[1], p[2]));
        }
        for q in [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
            m.triangles.push([q[0], q[1], q[2]]);
            m.triangles.push([q[0], q[2], q[3]]);
        }
        m
    }

    /// 0.11.5: placing elements in solids by where they are (only for meshes with no ids): an
    /// element in exactly one solid goes to it; one in none, or in two, refuses the mesh, naming
    /// the elements, where it was given the first solid or the first candidate.
    #[test]
    fn placing_elements_by_where_they_are_refuses_what_is_ambiguous() {
        // Two cubes side by side, 0–1 and 1–2 mm along x; tetrahedra filling 0–2 mm.
        let ms = datum_core::solids::tet::grid([4, 2, 2], 1, |p| [2e-3 * p[0], 1e-3 * p[1], 1e-3 * p[2]]).unwrap();
        let (a, b) = (box_surface([0.0; 3], [1.0, 1.0, 1.0]), box_surface([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]));
        let names = vec!["Body1".to_string(), "Body2".to_string()];
        let got = bodies_by_place(&ms, &[&a, &b], &names).unwrap();
        assert!(got.iter().zip(&ms.tets).all(|(&w, el)| (w == 1) == (el.iter().map(|&n| ms.nodes[n as usize][0]).sum::<f64>() / 4.0 > 1e-3)));
        // A gap between the two: the elements in it lie in none.
        let short = box_surface([0.0; 3], [0.9, 1.0, 1.0]);
        let e = bodies_by_place(&ms, &[&short, &box_surface([1.2, 0.0, 0.0], [2.0, 1.0, 1.0])], &names).unwrap_err();
        assert!(e.contains("lie in none of the solids") && e.contains("Elements "), "{e}");
        // Two cubes in the same place: every element is in both.
        let e = bodies_by_place(&ms, &[&box_surface([0.0; 3], [2.0, 1.0, 1.0]), &box_surface([0.0; 3], [2.0, 1.0, 1.0])], &names).unwrap_err();
        assert!(e.contains("more than one solid (Body1, Body2)") && e.contains("and ") && e.contains("more"), "{e}");
        // One solid: every element is its own.
        assert_eq!(bodies_by_place(&ms, &[&a], &names).unwrap(), vec![0; ms.tets.len()]);
    }

    #[test]
    fn kept_in_the_file() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.circle.center", json!({"center": [0, 0], "radius": 10}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 5.0}));
        let v = c.to_json().unwrap();
        let d = Cad::from_json(serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap()).unwrap();
        let (a, b) = (c.scene().unwrap(), d.scene().unwrap());
        assert_eq!(a.bodies.len(), 1);
        assert_eq!(a.bodies[0].tris.len(), b.bodies[0].tris.len());
        assert_eq!(a.sketches.len(), b.sketches.len());
        assert!(!d.is_empty() && Cad::new().is_empty());
    }

    /// Gmsh for the tests: `DATUM_GMSH`, or `gmsh` on the path; none: the test says so and stops.
    pub(crate) fn gmsh() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("DATUM_GMSH") {
            return Some(p.into());
        }
        std::process::Command::new("gmsh").arg("--version").output().ok().filter(|o| o.status.success()).map(|_| "gmsh".into())
    }

    /// 0.11.1: IGES, FreeCAD and Rhino files open the way STEP files do (as a component named
    /// after the file), with their solids' volume, and mesh (when Gmsh is installed).
    #[test]
    fn iges_freecad_and_rhino_files_open_and_mesh() {
        let dir = std::env::temp_dir().join(format!("datum-cad-formats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // An IGES file written by the engine, and the engine's FreeCAD and Rhino fixtures (a 10 × 20 × 30 block).
        let mut c = Cad::new();
        run(&mut c, "solid.box", json!({"length": 10, "width": 20, "height": 5}));
        let igs = dir.join("plate.igs");
        run(&mut c, "file.export", json!({"path": igs.to_string_lossy()}));
        let fc = dir.join("block.FCStd");
        std::fs::write(&fc, include_bytes!("../../../geometry/crates/io/src/native_cad/fixtures/block.FCStd")).unwrap();
        let rh = dir.join("block.3dm");
        std::fs::write(&rh, include_bytes!("../../../geometry/crates/io/src/native_cad/fixtures/block.3dm")).unwrap();
        for (path, vol) in [(&igs, 1000.0), (&fc, 6000.0), (&rh, 6000.0)] {
            let mut d = Cad::new();
            let r = run(&mut d, "file.insert_step", json!({"path": path.to_string_lossy()}));
            assert!(r["component_name"].as_str().is_some_and(|n| !n.is_empty()), "{}: {r}", path.display());
            let got = run(&mut d, "inspect.measure", json!({}))["total"]["volume_mm3"].as_f64().unwrap();
            assert!((got - vol).abs() < 1e-6 * vol, "{}: volume {got} mm³, not {vol}", path.display());
            if let Some(g) = gmsh() {
                let work = dir.join("mesh");
                let ms = d.mesh(4.0, &g, &work).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                assert!(ms.tets.len() > 20 && ms.faces.len() >= 6, "{}: {} elements, {} faces", path.display(), ms.tets.len(), ms.faces.len());
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 0.11.1: a named set on the top face of an extrusion keeps it through the design's edits
    /// (meshed by Gmsh): a total force of 200 N on the set stays 200 N when the solid is made
    /// taller and when its top is split in two, and the set follows the top 2 mm up.
    #[test]
    fn a_set_keeps_its_face_through_edits() {
        use datum_core::model::{Analysis, Load, LoadKind, Model, NamedSet, Support, SupportKind, Target};
        let Some(g) = gmsh() else {
            eprintln!("Gmsh is not installed: a_set_keeps_its_face_through_edits did not run");
            return;
        };
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [20, 10]}));
        run(&mut c, "sketch.finish", json!({}));
        let ext = run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        let work = std::env::temp_dir().join(format!("datum-cad-set-{}", std::process::id()));
        let ms = c.mesh(3.0, &g, &work).expect("meshed");
        // The top (y = 10 mm in the model's axes) by where it is, then kept by its name only.
        let top = |ms: &datum_core::solids::tet::TetMesh, y: f64| ms.face_where(|q| (q[1] - y).abs() < 1e-9).map(|f| ms.faces[f as usize].name.clone());
        let name = top(&ms, 0.01).expect("top face");
        let solve = |ms: datum_core::solids::tet::TetMesh| {
            let mut m = Model::new(Analysis::Solid);
            let bottom = ms.face_where(|q| q[1].abs() < 1e-9).expect("bottom");
            m.volume = Some(Box::new(ms));
            m.sets.push(NamedSet { id: 3, name: "Top".into(), faces: vec![name.clone()], ..Default::default() });
            m.supports.push(Support { id: 4, at: Target::Face { face: bottom }, kind: SupportKind::Fixed });
            m.loads.push(Load { case: 0, id: 5, at: Target::Set { id: 3 }, kind: LoadKind::Traction { fx: 0.0, fy: -200.0, fz: 0.0, total: true } });
            m.next = 6;
            m.check().expect("valid");
            let faces = datum_core::sets::faces_of(&m, m.volume.as_deref().unwrap(), &Target::Set { id: 3 }).unwrap();
            let high = faces.iter().map(|&f| m.volume.as_ref().unwrap().face_centre(f)[1]).fold(f64::MIN, f64::max);
            match datum_core::solve_for(&m, None).expect("solved") {
                datum_core::Results::Solid(r) => (faces.len(), high, -r.applied[1]),
                _ => panic!("not a solid's results"),
            }
        };
        let (n, y, f) = solve(ms);
        assert!(n == 1 && (y - 0.01).abs() < 1e-9 && (f - 200.0).abs() < 1e-9, "{n} faces at {y} m carry {f} N");
        // Taller: the extrusion 12 mm.
        let id = ext["feature"].clone();
        run(&mut c, "timeline.edit", json!({"feature": id, "set": {"extent": {"distance": "12"}}}));
        let ms = c.mesh(3.0, &g, &work).expect("meshed again");
        assert_eq!(top(&ms, 0.012).as_deref(), Some(name.as_str()), "the top keeps its name");
        let (n, y, f) = solve(ms);
        assert!(n == 1 && (y - 0.012).abs() < 1e-9 && (f - 200.0).abs() < 1e-9, "taller: {n} faces at {y} m carry {f} N");
        // The top split at x = 10 mm: both pieces, one total.
        run(&mut c, "solid.split_face", json!({"faces": [[5, 5, 12]], "plane": {"origin": [10, 0, 0], "normal": [1, 0, 0]}}));
        let ms = c.mesh(3.0, &g, &work).expect("meshed split");
        let (n, y, f) = solve(ms);
        let _ = std::fs::remove_dir_all(&work);
        assert!(n == 2 && (y - 0.012).abs() < 1e-9 && (f - 200.0).abs() < 1e-9, "split: {n} faces at {y} m carry {f} N");
    }

    /// 0.11.2: hexahedra from Gmsh, for solids it can map: a 100 × 20 × 20 mm block in 20- and
    /// 8-node bricks, solved as a cantilever against beam theory with shear; a cylinder and an
    /// L-shaped extrusion are refused (never meshed in other shapes), and so are finer places.
    #[test]
    fn hexahedra_from_gmsh_for_solids_it_can_map() {
        let Some(g) = gmsh() else {
            eprintln!("Gmsh is not installed: hexahedra_from_gmsh_for_solids_it_can_map did not run");
            return;
        };
        use datum_core::model::{Analysis, Load, LoadKind, Model, Support, SupportKind, Target};
        let work = std::env::temp_dir().join(format!("datum-cad-hex-{}", std::process::id()));
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 20.0, "direction": "positive"}));
        for order in [2u8, 1] {
            let ms = c.mesh_as(5.0, &[], true, true, order, &g, &work).expect("hexahedra");
            assert!(ms.hex && ms.order == order && ms.tets.iter().all(|e| e.len() == ms.per()));
            assert_eq!(ms.tets.len(), 20 * 4 * 4, "a 5 mm brick mesh of the block");
            assert_eq!(ms.faces.len(), 6, "one mesh face per face of the block: {:?}", ms.faces.iter().map(|f| &f.name).collect::<Vec<_>>());
            assert!(ms.faces.iter().all(|f| f.name.starts_with("Body1/")), "named after the solid's faces");
            let at = |x: f64| ms.face_where(|q| (q[0] - x).abs() < 1e-9).expect("end face");
            let mut m = Model::new(Analysis::Solid);
            let (e, nu) = (m.materials[0].e, m.materials[0].nu);
            m.supports.push(Support { id: 50, at: Target::Face { face: at(0.0) }, kind: SupportKind::Fixed });
            m.loads.push(Load { case: 0, id: 51, at: Target::Face { face: at(0.1) }, kind: LoadKind::Traction { fx: 0.0, fy: -1000.0, fz: 0.0, total: true } });
            m.next = 52;
            let mut v = ms.clone();
            v.material = m.materials[0].id;
            m.volume = Some(Box::new(v));
            let r = match datum_core::solve_for(&m, None).expect("solved") {
                datum_core::Results::Solid(r) => r,
                _ => panic!("not a solid's results"),
            };
            assert!(r.imbalance < 1e-8, "balance {:e}", r.imbalance);
            let tip = r.disp.iter().map(|d| d[1]).fold(0.0_f64, f64::min);
            let (l, h): (f64, f64) = (0.1, 0.02);
            let want = -(1000.0 * l * l * l / (3.0 * e * h.powi(4) / 12.0) + 1000.0 * l / (5.0 / 6.0 * e / (2.0 * (1.0 + nu)) * h * h));
            assert!(((tip - want) / want).abs() < 0.03, "order {order}: tip {tip:e} m against {want:e} m");
        }
        // Finer places are for tetrahedra.
        let err = c.mesh_as(5.0, &[("Body1/x".into(), 1.0)], true, true, 2, &g, &work).unwrap_err();
        assert!(err.contains("Finer Near a Face"), "{err}");
        // A cylinder and an L-shaped extrusion cannot be mapped: refused, saying why.
        for shape in ["circle", "l"] {
            let mut d = Cad::new();
            run(&mut d, "sketch.create", json!({"plane": "XY"}));
            if shape == "circle" {
                run(&mut d, "sketch.circle.center", json!({"center": [0, 0], "radius": 10}));
            } else {
                run(&mut d, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 10], [10, 10], [10, 30], [0, 30], [0, 0]]}));
            }
            run(&mut d, "sketch.finish", json!({}));
            run(&mut d, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
            let err = d.mesh_as(4.0, &[], true, true, 2, &g, &work).unwrap_err();
            assert!(err.contains("Hexahedra need"), "{shape}: {err}");
            // The same solid in tetrahedra meshes as before.
            assert!(d.mesh_as(4.0, &[], true, false, 2, &g, &work).is_ok_and(|m| !m.hex), "{shape} in tetrahedra");
        }
        let _ = std::fs::remove_dir_all(&work);
    }

    /// 0.7.3: a solid modelled here, meshed by Gmsh and solved by datum-core: a 100 × 20 × 20 mm
    /// steel cantilever with an end load of 1 kN, against beam theory with shear (Timoshenko).
    #[test]
    fn mesh_and_solve_a_cantilever() {
        let Some(g) = gmsh() else {
            eprintln!("Gmsh is not installed: mesh_and_solve_a_cantilever did not run");
            return;
        };
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 20.0, "direction": "positive"}));
        let work = std::env::temp_dir().join(format!("datum-cad-test-{}", std::process::id()));
        let ms = c.mesh(4.0, &g, &work).expect("meshed");
        let _ = std::fs::remove_dir_all(&work);
        assert_eq!(ms.order, 2);
        assert!(ms.tets.len() > 200, "{} elements", ms.tets.len());
        assert_eq!(ms.faces.len(), 6, "one mesh face per face of the block: {:?}", ms.faces.iter().map(|f| &f.name).collect::<Vec<_>>());
        assert!(ms.faces.iter().all(|f| f.name.starts_with("Body1/")), "named after the solid's faces");
        // Y up: the extrusion (the design's z, 0 to 20 mm) is the model's y; the design's y (0 to 20 mm) is the model's −z.
        let (ymax, zmin) = (ms.nodes.iter().map(|p| p[1]).fold(f64::MIN, f64::max), ms.nodes.iter().map(|p| p[2]).fold(f64::MAX, f64::min));
        assert!((ymax - 0.02).abs() < 1e-9 && (zmin + 0.02).abs() < 1e-9, "turned to Y up: y to {ymax}, z from {zmin}");
        // The faces at x = 0 and x = 0.1 m, by their nodes.
        let at = |x: f64| ms.faces.iter().position(|f| f.facets.iter().all(|&(e, k)| datum_core::solids::tet::FACES[k as usize].iter().all(|&i| (ms.nodes[ms.tets[e as usize][i] as usize][0] - x).abs() < 1e-9))).expect("end face");
        let (fixed, free) = (at(0.0), at(0.1));
        use datum_core::model::{Analysis, Load, LoadKind, Model, Support, SupportKind, Target};
        let mut m = Model::new(Analysis::Solid);
        let mut v = ms.clone();
        v.material = m.materials[0].id;
        let (e, nu) = (m.materials[0].e, m.materials[0].nu);
        m.volume = Some(Box::new(v));
        m.supports.push(Support { id: 50, at: Target::Face { face: fixed as u32 }, kind: SupportKind::Fixed });
        m.loads.push(Load { case: 0, id: 51, at: Target::Face { face: free as u32 }, kind: LoadKind::Traction { fx: 0.0, fy: -1000.0, fz: 0.0, total: true } });
        m.next = 52;
        let r = match datum_core::solve_for(&m, None).expect("solved") {
            datum_core::Results::Solid(r) => r,
            _ => panic!("not a solid's results"),
        };
        let tip = r.disp.iter().map(|d| d[1]).fold(0.0_f64, f64::min);
        let (l, h) = (0.1, 0.02);
        let i = h * h * h * h / 12.0;
        let g_mod = e / (2.0 * (1.0 + nu));
        let want = -(1000.0 * l * l * l / (3.0 * e * i) + 1000.0 * l / (5.0 / 6.0 * g_mod * h * h));
        assert!(((tip - want) / want).abs() < 0.04, "tip {tip:e} m against {want:e} m");
    }

    /// 0.7.4: a thin aluminium tube (radius 20 mm, wall 2 mm, 60 mm long) crushed 15 mm by its top
    /// face: the force rises to a peak, then falls as the wall folds (collapse). Long (minutes):
    /// `cargo test --release -p datum-cad tube_crush -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn tube_crush_collapses() {
        let Some(g) = gmsh() else { return };
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.circle.center", json!({"center": [0, 0], "radius": 20}));
        run(&mut c, "sketch.circle.center", json!({"center": [0, 0], "radius": 18}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 60.0, "direction": "positive"}));
        let work = std::env::temp_dir().join(format!("datum-cad-tube-{}", std::process::id()));
        let ms = c.mesh(std::env::var("TUBE_SIZE").ok().and_then(|v| v.parse().ok()).unwrap_or(4.0), &g, &work).expect("meshed");
        let _ = std::fs::remove_dir_all(&work);
        eprintln!("{} tetrahedra, {} nodes, faces {:?}", ms.tets.len(), ms.nodes.len(), ms.faces.iter().map(|f| &f.name).collect::<Vec<_>>());
        use datum_core::model::{Analysis, Load, LoadKind, Model, Step, StepKind, Support, SupportKind, Target};
        // The ends: the design's z = 0 and 0.06 m, the model's y (Y up).
        let at = |z: f64| ms.faces.iter().position(|f| f.facets.iter().all(|&(e, k)| datum_core::solids::tet::FACES[k as usize].iter().all(|&i| (ms.nodes[ms.tets[e as usize][i] as usize][1] - z).abs() < 1e-9))).expect("end face");
        let (base, top) = (at(0.0), at(0.06));
        let mut m = Model::new(Analysis::Solid);
        m.materials[0] = datum_core::materials::get("al-6061-t6").expect("al").to_material(1);
        m.materials[0].hardening = 0.5e9;
        let mut v = ms.clone();
        v.material = 1;
        m.volume = Some(Box::new(v));
        m.supports.push(Support { id: 50, at: Target::Face { face: base as u32 }, kind: SupportKind::Fixed });
        m.supports.push(Support { id: 51, at: Target::Face { face: top as u32 }, kind: SupportKind::hold(true, false, true) });
        m.loads.push(Load { case: 0, id: 52, at: Target::Face { face: top as u32 }, kind: LoadKind::Settlement { dx: 0.0, dy: -0.015, dz: 0.0 } });
        m.steps.push(Step { kind: StepKind::LargePlastic, increments: 20, ..Default::default() });
        m.next = 60;
        let t0 = std::time::Instant::now();
        let r = match datum_core::solve_for(&m, None).expect("solved") {
            datum_core::Results::Solid(r) => r,
            _ => panic!("not a solid's results"),
        };
        let p = r.path.as_ref().expect("path");
        eprintln!("{:.1} s; warnings {:?}", t0.elapsed().as_secs_f64(), r.warnings);
        for (u, f) in p.umax.iter().zip(&p.force) {
            eprintln!("  {:7.3} mm  {:9.3} kN", u * 1e3, f / 1e3);
        }
        let (imax, fmax) = p.force.iter().enumerate().fold((0, 0.0_f64), |a, (i, &f)| if f > a.1 { (i, f) } else { a });
        let squash = 240e6 * std::f64::consts::PI * (0.02f64.powi(2) - 0.018f64.powi(2));
        eprintln!("peak {:.2} kN at {:.2} mm; squash load σy A = {:.2} kN", fmax / 1e3, p.umax[imax] * 1e3, squash / 1e3);
        assert!(fmax > 0.8 * squash && fmax < 1.3 * squash, "peak near the squash load");
        assert!(p.force.last().copied().unwrap_or(0.0) < 0.9 * fmax, "the force falls after the peak (collapse)");
    }

    /// 0.7.4: every modelled example builds, meshes, finds the faces of its supports and loads,
    /// and (but the long crushing one) solves with the reactions balancing the loads.
    #[test]
    fn modelled_examples_build_mesh_and_solve() {
        let Some(g) = gmsh() else {
            eprintln!("Gmsh is not installed: modelled_examples_build_mesh_and_solve did not run");
            return;
        };
        for e in crate::examples::list() {
            let (c, setup) = crate::examples::build(e.id).unwrap_or_else(|x| panic!("{}: {x}", e.id));
            let work = std::env::temp_dir().join(format!("datum-cad-ex-{}-{}", e.id, std::process::id()));
            let ms = c.mesh_for(setup.size, &[], true, &setup.model, &g, &work).map(|x| x.0).unwrap_or_else(|x| panic!("{}: {x}", e.id));
            let _ = std::fs::remove_dir_all(&work);
            // 0.11.5: every modelled example is a new model, so Element Type Automatic: bricks
            // where our mesher maps or sweeps the solid, else tetrahedra, saying which and why.
            eprintln!("{}: {} {} ({})", e.id, ms.tets.len(), ms.kind(), ms.choice);
            assert!(setup.model.mesh.auto && ms.choice.starts_with("Element Type Automatic chose"), "{}: {}", e.id, ms.choice);
            assert_eq!(ms.hex, ms.choice.contains("chose bricks"), "{}", e.id);
            if e.id == "m-tubehex" {
                assert!(ms.hex, "the brick tube: {}", ms.choice);
            }
            if e.id == "m-tubecrush" {
                assert!(!ms.hex && ms.choice.contains("yielding"), "the crush is nonlinear: {}", ms.choice);
            }
            let bb: Vec<(f64, f64)> = (0..3).map(|a| ms.nodes.iter().fold((f64::MAX, f64::MIN), |b, p| (b.0.min(p[a]), b.1.max(p[a])))).collect();
            let m = crate::examples::place(&setup, ms).unwrap_or_else(|x| panic!("{}: {x} (the mesh spans {bb:?} m)", e.id));
            assert!(!m.supports.is_empty(), "{}", e.id);
            if e.id == "m-tubecrush" {
                continue;
            }
            if e.id == "m-tuning" {
                let r = datum_core::solids::tet::modes(&m, 3).unwrap_or_else(|x| panic!("{}: {x}", e.id));
                // A cantilever strip 150 × 5 mm deep: f1 = (1.875²/2π) √(EI/ρA L⁴).
                let mt = &m.materials[0];
                let (l, h) = (0.15f64, 0.005f64);
                let f1 = 1.875f64.powi(2) / (2.0 * std::f64::consts::PI) * (mt.e * h * h / 12.0 / (mt.rho * l.powi(4))).sqrt();
                let got = r.modes[0].f;
                assert!((got - f1).abs() < 0.05 * f1, "{}: first frequency {got} Hz against {f1} Hz", e.id);
                continue;
            }
            match datum_core::solve_for(&m, None).unwrap_or_else(|x| panic!("{}: {x}", e.id)) {
                datum_core::Results::Solid(r) => assert!(r.imbalance < 1e-6, "{}: imbalance {}", e.id, r.imbalance),
                datum_core::Results::SolidHeat(r) => {
                    // Heat in through the base balances heat out to the air; every temperature
                    // between the air's and the base's.
                    assert!(r.imbalance < 1e-6, "{}: heat imbalance {}", e.id, r.imbalance);
                    let t = r.field("t");
                    assert!(t.min > 293.15 - 1e-6 && t.max < 353.15 + 1e-6 && t.min < 353.0, "{}: temperatures {} to {} K", e.id, t.min, t.max);
                }
                _ => panic!("{}: not a solid's results", e.id),
            }
        }
    }

    /// 0.7.5: a frame drawn with the sketch tools: a portal on the front plane (XZ) gives three
    /// members, in the model's axes (Y up): the posts upright, the beam level at 3 m.
    #[test]
    fn sketch_lines_become_members() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XZ"}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [0, -3000], [4000, -3000], [4000, 0]]}));
        run(&mut c, "sketch.finish", json!({}));
        let (lines, used) = c.member_lines().unwrap();
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(used.len(), 1);
        let ys: Vec<f64> = lines.iter().flat_map(|(a, b)| [a[1], b[1]]).collect();
        assert!(ys.iter().any(|y| (y.abs() - 3.0).abs() < 1e-9), "a member end at 3 m height: {lines:?}");
        assert!(lines.iter().all(|(a, b)| (a[2]).abs() < 1e-9 && (b[2]).abs() < 1e-9), "on the front plane (z = 0): {lines:?}");
    }

    /// 0.7.6: the primitives, Combine and the further sketch shapes, with the inputs the window
    /// sends.
    #[test]
    fn primitives_combine_and_more_shapes() {
        let mut c = Cad::new();
        run(&mut c, "solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20}));
        run(&mut c, "solid.cylinder", json!({"base": [20, 15, 0], "radius": 8, "height": 30}));
        let sc = c.scene().unwrap();
        assert_eq!(sc.bodies.len(), 2, "a box and a cylinder");
        let (a, b) = (sc.bodies[0].name.clone(), sc.bodies[1].name.clone());
        run(&mut c, "solid.combine", json!({"target": a, "tools": [b], "operation": "cut"}));
        assert_eq!(c.scene().unwrap().bodies.len(), 1, "the cylinder cut out of the box");
        run(&mut c, "solid.sphere", json!({"center": [100, 0, 0], "radius": 10}));
        run(&mut c, "solid.cone", json!({"base": [150, 0, 0], "radius": 10, "height": 20}));
        assert_eq!(c.scene().unwrap().bodies.len(), 3, "a sphere and a cone besides");
        let mut s = Cad::new();
        run(&mut s, "sketch.create", json!({"plane": "XY"}));
        run(&mut s, "sketch.ellipse", json!({"center": [0, 0], "major": [20, 0], "minor_radius": 8}));
        run(&mut s, "sketch.spline.fit_point", json!({"points": [[40, 0], [50, 10], [60, 0], [70, 10]]}));
        run(&mut s, "sketch.rectangle.rounded", json!({"p0": [100, -10], "p1": [140, 10], "radius": 4}));
        let sk = &s.scene().unwrap().sketches[0];
        assert!(sk.curves.iter().any(|c| c.kind == "ellipse") && sk.curves.iter().any(|c| c.kind == "spline"), "{:?}", sk.curves.iter().map(|c| c.kind).collect::<Vec<_>>());
        assert_eq!(sk.profiles, 2, "the ellipse and the rounded rectangle are closed");
    }

    /// 0.7.6: sweep, loft, draft, split, measure, STEP out and back in, with the inputs the window sends.
    #[test]
    fn sweep_loft_draft_split_measure_step() {
        let mut c = Cad::new();
        // Sweep: a circle on the side plane along an L-shaped path on the floor.
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [50, 0], [50, 40]]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "sketch.create", json!({"plane": "YZ"}));
        run(&mut c, "sketch.circle.center", json!({"center": [0, 0], "radius": 4}));
        run(&mut c, "sketch.finish", json!({}));
        let sc = c.scene().unwrap();
        let (path, prof) = (&sc.sketches[0], &sc.sketches[1]);
        let ids: Vec<_> = path.curves.iter().map(|k| k.id.clone()).collect();
        run(&mut c, "solid.sweep", json!({"sketch": prof.id, "path_sketch": path.id, "path": ids}));
        assert_eq!(c.scene().unwrap().bodies.len(), 1, "a bent bar swept");
        // Loft: a square on the floor to a circle 30 mm up.
        let mut l = Cad::new();
        run(&mut l, "sketch.create", json!({"plane": "XY"}));
        run(&mut l, "sketch.rectangle.center", json!({"center": [0, 0], "corner": [10, 10]}));
        run(&mut l, "sketch.finish", json!({}));
        run(&mut l, "construct.plane.offset", json!({"base": "XY", "offset": 30, "name": "Up"}));
        assert_eq!(l.scene().unwrap().planes.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Up"], "the plane is listed by name");
        run(&mut l, "sketch.create", json!({"plane": "Up"}));
        run(&mut l, "sketch.circle.center", json!({"center": [0, 0], "radius": 6}));
        run(&mut l, "sketch.finish", json!({}));
        let sk: Vec<u64> = l.scene().unwrap().sketches.iter().map(|s| s.id).collect();
        run(&mut l, "solid.loft", json!({"sections": sk.iter().map(|i| json!({"sketch": i})).collect::<Vec<_>>()}));
        assert_eq!(l.scene().unwrap().bodies.len(), 1, "a square lofted into a circle");
        // Draft a side of a box, then split it in two, then measure it.
        let mut d = Cad::new();
        run(&mut d, "solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20}));
        let b = d.scene().unwrap().bodies[0].name.clone();
        run(&mut d, "solid.draft", json!({"faces": [[0.0, 15.0, 10.0]], "angle": 5, "neutral": "XY", "body": b}));
        let m = d.run("inspect.measure", &json!({"bodies": [b]})).unwrap();
        let v = m.pointer("/bodies/0/volume_mm3").and_then(|v| v.as_f64()).unwrap_or_else(|| panic!("{m}"));
        let less = 0.5 * 20.0 * 20.0 * (5f64).to_radians().tan() * 30.0;
        assert!((v - (24000.0 - less)).abs() < 1.0, "the draft took a wedge off: {v}");
        let face = d.run("inspect.measure", &json!({"items": [{"type": "face", "body": b, "point": [20.0, 15.0, 20.0]}]})).unwrap();
        assert!(face.to_string().contains("area"), "a face measured: {face}");
        let two = d.run("inspect.measure", &json!({"items": [{"type": "face", "body": b, "point": [20.0, 15.0, 20.0]}, {"type": "edge", "body": b, "point": [20.0, 0.0, 0.0]}]})).unwrap();
        assert!((two["distance_mm"].as_f64().unwrap() - 20.0).abs() < 1e-6, "top face to bottom edge: {two}");
        run(&mut d, "solid.split_body", json!({"body": b, "plane": {"origin": [20, 0, 0], "normal": [1, 0, 0]}}));
        assert_eq!(d.scene().unwrap().bodies.len(), 2, "split in two");
        // STEP out, and into a new design, which then meshes.
        let dir = std::env::temp_dir().join(format!("datum-step-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("box.step");
        run(&mut d, "file.export_step", json!({"path": f}));
        run(&mut d, "file.export_stl", json!({"path": dir.join("box.stl")}));
        assert!(std::fs::metadata(dir.join("box.stl")).unwrap().len() > 84);
        let mut i = Cad::new();
        run(&mut i, "file.insert_step", json!({"path": f}));
        assert_eq!(i.scene().unwrap().bodies.len(), 2, "both halves came back");
        if let Some(g) = gmsh() {
            let ms = i.mesh(5.0, &g, &dir.join("w")).unwrap();
            assert!(ms.tets.len() > 50, "the imported solids mesh");
        }
    }

    /// 0.8.0: two boxes stacked, meshed apart (not fused), a contact between them: the pressure
    /// on top passes through the contact; the touching faces are told apart by which way they face.
    #[test]
    /// 0.8.0, found in the real app: the upper of two stacked boxes held only by friction (the
    /// lower one fixed by a side face) was reported as free; a sliding node keeps a spring now.
    fn held_only_by_friction() {
        let Some(g) = gmsh() else { return };
        let mut c = Cad::new();
        run(&mut c, "solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20}));
        run(&mut c, "solid.box", json!({"corner": [0, 0, 20], "length": 40, "width": 30, "height": 20}));
        let dir = std::env::temp_dir().join(format!("datum-repro-{}", std::process::id()));
        let ms = c.mesh_fine(6.0, &[], false, &g, &dir).unwrap();
        let (b1, b2) = (c.scene().unwrap().bodies[0].name.clone(), c.scene().unwrap().bodies[1].name.clone());
        let faces_of = |body: &str| ms.faces.iter().enumerate().filter(|(_, f)| f.name.starts_with(&format!("{body}/"))).map(|(i, _)| i as u32).collect::<Vec<u32>>();
        let h = datum_core::solids::tet::mean_edge(&ms);
        let pairs = datum_core::solids::contact::touching(&ms, &faces_of(&b1), &faces_of(&b2), 0.5 * h);
        assert_eq!(pairs.len(), 1, "{pairs:?}");
        let on = |f: usize, k: usize, v: f64| ms.faces[f].facets.iter().all(|&(e, kk)| ms.facet(e as usize, kk as usize).iter().all(|&i| (ms.nodes[i as usize][k] - v).abs() < 1e-9));
        let side = (0..ms.faces.len()).find(|&f| ms.faces[f].name.starts_with(&format!("{b1}/")) && on(f, 0, 0.04)).unwrap() as u32;
        let roof = (0..ms.faces.len()).find(|&f| on(f, 1, 0.04)).unwrap() as u32;
        let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Solid));
        d.m.volume = Some(Box::new(ms));
        use datum_core::doc::{Item, Op};
        use datum_core::model::{Contact, Load, LoadKind, Support, SupportKind, Target};
        let mut ops = vec![
            Op::Add { item: Item::Support(Support { id: 0, at: Target::Face { face: side }, kind: SupportKind::Fixed }) },
            Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Face { face: roof }, kind: LoadKind::Pressure { p: 1e6 } }) },
        ];
        for (a, b) in pairs { ops.push(Op::Add { item: Item::Contact(Contact { id: 0, a: Target::Face { face: a }, b: Target::Face { face: b }, friction: 0.2 }) }); }
        d.apply(Op::Batch(ops)).unwrap();
        let r = datum_core::solids::tet::solve(&d.m).unwrap();
        let n = r.contact[0].normal;
        assert!((n - 1e6 * 1.2e-3).abs() < 2e-3 * 1.2e3, "the pressure passes through: {n}");
    }

    #[test]
    fn stacked_solids_in_contact() {
        let Some(g) = gmsh() else { return };
        let mut c = Cad::new();
        run(&mut c, "solid.box", json!({"corner": [0, 0, 0], "length": 20, "width": 20, "height": 10}));
        run(&mut c, "solid.box", json!({"corner": [0, 0, 10], "length": 20, "width": 20, "height": 10}));
        assert_eq!(c.scene().unwrap().bodies.len(), 2);
        let dir = std::env::temp_dir().join(format!("datum-contact-{}", std::process::id()));
        let ms = c.mesh_fine(4.0, &[], false, &g, &dir).unwrap();
        // Model axes are Y up (m): the boxes meet at y = 0.01.
        let on = |ms: &datum_core::solids::tet::TetMesh, f: usize, y: f64| ms.faces[f].facets.iter().all(|&(e, k)| ms.facet(e as usize, k as usize).iter().all(|&i| (ms.nodes[i as usize][1] - y).abs() < 1e-9));
        let (b1, b2) = (c.scene().unwrap().bodies[0].name.clone(), c.scene().unwrap().bodies[1].name.clone());
        let find = |body: &str, y: f64| (0..ms.faces.len()).find(|&f| ms.faces[f].name.starts_with(&format!("{body}/")) && on(&ms, f, y)).unwrap_or_else(|| panic!("{body} at {y}: {:?}", ms.faces.iter().map(|f| &f.name).collect::<Vec<_>>())) as u32;
        let (top_of_lower, under_upper, floor, roof) = (find(&b1, 0.01), find(&b2, 0.01), find(&b1, 0.0), find(&b2, 0.02));
        assert_ne!(top_of_lower, under_upper, "the two touching faces are apart");
        let faces_of = |body: &str| ms.faces.iter().enumerate().filter(|(_, f)| f.name.starts_with(&format!("{body}/"))).map(|(i, _)| i as u32).collect::<Vec<u32>>();
        let pairs = datum_core::solids::contact::touching(&ms, &faces_of(&b1), &faces_of(&b2), 1e-6);
        assert_eq!(pairs.len(), 1, "one pair of faces touches: {pairs:?}");
        assert!([pairs[0].0, pairs[0].1].contains(&top_of_lower) && [pairs[0].0, pairs[0].1].contains(&under_upper));
        let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Solid));
        d.m.volume = Some(Box::new(ms));
        use datum_core::doc::{Item, Op};
        use datum_core::model::{Contact, Load, LoadKind, Support, SupportKind, Target};
        let p = 5e6;
        d.apply(Op::Batch(vec![
            Op::Add { item: Item::Support(Support { id: 0, at: Target::Face { face: floor }, kind: SupportKind::Fixed }) },
            Op::Add { item: Item::Load(Load { id: 0, case: 0, at: Target::Face { face: roof }, kind: LoadKind::Pressure { p } }) },
            Op::Add { item: Item::Contact(Contact { id: 0, a: Target::Face { face: under_upper }, b: Target::Face { face: top_of_lower }, friction: 0.3 }) },
        ]))
        .unwrap();
        let r = datum_core::solids::tet::solve(&d.m).unwrap();
        let n = r.contact[0].normal;
        assert!((n - p * 4e-4).abs() < 1e-3 * p * 4e-4, "the contact carries pA: {n}");
        assert!(r.imbalance < 1e-6, "{}", r.imbalance);
    }

    /// 0.7.7: a finer mesh near one face: many more elements, and smaller ones there.
    #[test]
    fn finer_near_a_face() {
        let Some(g) = gmsh() else { return };
        let mut c = Cad::new();
        run(&mut c, "solid.box", json!({"corner": [0, 0, 0], "length": 100, "width": 20, "height": 20}));
        let dir = std::env::temp_dir().join(format!("datum-fine-{}", std::process::id()));
        let plain = c.mesh(10.0, &g, &dir.join("a")).unwrap();
        let end = plain.faces.iter().find(|f| {
            let pts: Vec<[f64; 3]> = f.facets.iter().flat_map(|&(e, k)| plain.facet(e as usize, k as usize).into_iter().map(|i| plain.nodes[i as usize])).collect();
            pts.iter().all(|p| p[0].abs() < 1e-9)
        }).expect("the end face at x = 0").name.clone();
        let fine = c.mesh_fine(10.0, &[(end, 2.0)], true, &g, &dir.join("b")).unwrap();
        assert!(fine.tets.len() > 2 * plain.tets.len(), "{} against {}", fine.tets.len(), plain.tets.len());
        // The elements touching the end are small, those at the far end as before.
        let edge_near = |ms: &datum_core::solids::tet::TetMesh, x: f64| ms.tets.iter().filter(|t| t[..4].iter().any(|&i| (ms.nodes[i as usize][0] - x).abs() < 1e-9)).map(|t| {
            let p: Vec<[f64; 3]> = t[..4].iter().map(|&i| ms.nodes[i as usize]).collect();
            (0..4).flat_map(|a| (a + 1..4).map(move |b| (a, b))).map(|(a, b)| ((p[a][0] - p[b][0]).powi(2) + (p[a][1] - p[b][1]).powi(2) + (p[a][2] - p[b][2]).powi(2)).sqrt()).fold(0.0, f64::max)
        }).fold(0.0, f64::max);
        assert!(edge_near(&fine, 0.0) < 0.5 * edge_near(&plain, 0.0), "{} {}", edge_near(&fine, 0.0), edge_near(&plain, 0.0));
    }

    /// 0.7.6: levels are planes to sketch on, and the grid's construction lines never become members.
    #[test]
    fn levels_and_grid() {
        let mut c = Cad::new();
        for i in 1..=2 {
            run(&mut c, "construct.plane.offset", json!({"base": "XY", "offset": i as f64 * 3500.0, "name": format!("Level {i}")}));
        }
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [0, 10000]], "construction": true}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [12000, 0]], "construction": true}));
        run(&mut c, "sketch.finish", json!({}));
        let sc = c.scene().unwrap();
        assert_eq!(sc.planes.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Level 1", "Level 2"]);
        assert_eq!(sc.planes[1].plane["origin"][2].as_f64(), Some(7000.0), "Level 2 is 7 m up");
        assert!(sc.sketches[0].curves.iter().all(|k| k.construction));
        let (segs, used) = c.member_lines().unwrap();
        assert!(segs.is_empty() && used.is_empty(), "the grid stays a guide");
        // A beam sketched on Level 2 is 7 m up (the model's y).
        run(&mut c, "sketch.create", json!({"plane": "Level 2"}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [6000, 0]]}));
        run(&mut c, "sketch.finish", json!({}));
        // A slab on Level 1 with plates on: one plate, 3.5 m up, in a real model.
        run(&mut c, "sketch.create", json!({"plane": "Level 1"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [6000, 5000]}));
        run(&mut c, "sketch.finish", json!({}));
        let mut d = datum_core::doc::Doc::new(datum_core::model::Model::new(datum_core::model::Analysis::Space));
        let mat = d.m.materials.first().map(|x| x.id).unwrap_or(0);
        let (ops, used) = c.frame_ops(false, true, mat).unwrap();
        assert_eq!(used.len(), 2, "both sketches with lines are used");
        d.apply(datum_core::doc::Op::Batch(ops)).unwrap();
        assert_eq!(d.m.members.len(), 1, "the beam on Level 2");
        assert_eq!(d.m.shapes.iter().filter(|s| s.plate.is_some()).count(), 1, "the slab on Level 1");
        let pl = d.m.shapes[0].plate.unwrap();
        assert!((pl.depth - 3.5).abs() < 1e-9, "{pl:?}");
        let segs: Vec<Segment> = c.member_lines().unwrap().0.into_iter().filter(|(a, _)| (a[1] - 7.0).abs() < 1e-9).collect();
        assert_eq!(segs.len(), 1);
        assert!((segs[0].0[1] - 7.0).abs() < 1e-9 && (segs[0].1[1] - 7.0).abs() < 1e-9, "{segs:?}");
    }

    /// 0.7.6: a rectangle on the floor on its own is a plate; a column standing on its corner is not.
    #[test]
    fn closed_outlines_become_plates() {
        let sq: Vec<Segment> = vec![([0.0, 3.0, 0.0], [4.0, 3.0, 0.0]), ([4.0, 3.0, 0.0], [4.0, 3.0, -5.0]), ([4.0, 3.0, -5.0], [0.0, 3.0, -5.0]), ([0.0, 3.0, -5.0], [0.0, 3.0, 0.0])];
        let (rest, plates) = Cad::plates_of(&sq);
        assert!(rest.is_empty() && plates.len() == 1, "{rest:?} {plates:?}");
        let (plane, depth, uv) = &plates[0];
        assert_eq!(*plane, datum_core::model::PlaneKind::Xz);
        assert!((depth - 3.0).abs() < 1e-12 && uv.len() == 4);
        let pl = datum_core::model::Plate { plane: *plane, depth: *depth, t: 0.2 };
        for (p, q) in uv.iter().zip([[0.0, 3.0, 0.0], [4.0, 3.0, 0.0], [4.0, 3.0, -5.0], [0.0, 3.0, -5.0]]) {
            let r = pl.at(p[0], p[1]);
            assert!((0..3).all(|k| (r[k] - q[k]).abs() < 1e-12), "{r:?} {q:?}");
        }
        // A column on one corner: that corner has three pieces, so the outline stays members.
        let mut more = sq.clone();
        more.push(([0.0, 0.0, 0.0], [0.0, 3.0, 0.0]));
        let (rest, plates) = Cad::plates_of(&more);
        assert!(plates.is_empty() && rest.len() == 5);
        // A wall on the front plane and a lone beam: one plate, one member.
        let mut w: Vec<Segment> = vec![([0.0, 0.0, 0.0], [6.0, 0.0, 0.0]), ([6.0, 0.0, 0.0], [6.0, 3.0, 0.0]), ([6.0, 3.0, 0.0], [0.0, 3.0, 0.0]), ([0.0, 3.0, 0.0], [0.0, 0.0, 0.0])];
        w.push(([10.0, 0.0, 0.0], [10.0, 3.0, 0.0]));
        let (rest, plates) = Cad::plates_of(&w);
        assert!(rest.len() == 1 && plates.len() == 1 && plates[0].0 == datum_core::model::PlaneKind::Xy);
    }

    /// Every 3D tool, with the inputs the window sends (points picked on faces and edges, in mm).
    #[test]
    fn each_3d_tool() {
        let block = |c: &mut Cad| {
            run(c, "sketch.create", json!({"plane": "XY"}));
            run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]}));
            run(c, "sketch.finish", json!({}));
            run(c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        };
        let faces = |c: &Cad| c.scene().unwrap().bodies.iter().map(|b| b.face.iter().max().map_or(0, |m| m + 1)).sum::<u32>();
        let mut c = Cad::new();
        block(&mut c);
        assert_eq!(faces(&c), 6);
        run(&mut c, "solid.hole", json!({"position": [20.0, 10.0, 10.0], "diameter": 6}));
        assert_eq!(faces(&c), 7, "a hole through adds its wall");
        run(&mut c, "solid.fillet", json!({"edges": [[20.0, 0.0, 10.0]], "radius": 2}));
        run(&mut c, "solid.chamfer", json!({"edges": [[20.0, 20.0, 10.0]], "distance": 1.5}));
        assert_eq!(faces(&c), 9, "a fillet and a chamfer each add a face");
        run(&mut c, "solid.press_pull", json!({"face": [0.0, 10.0, 5.0], "distance": 5}));
        let xmin = c.scene().unwrap().bodies[0].pos.chunks(3).map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!((xmin + 5.0).abs() < 1e-3, "press pull moved the end face out by 5: {xmin}");
        // Sketch on the top face, a circle, extrude a boss from it.
        run(&mut c, "sketch.create", json!({"plane": {"face": [5.0, 15.0, 10.0]}}));
        let sk = c.scene().unwrap().sketches.last().unwrap().origin;
        assert!((sk[2] - 10.0).abs() < 1e-6, "the sketch lies on the top face: {sk:?}");
        run(&mut c, "sketch.finish", json!({}));
        let mut s = Cad::new();
        block(&mut s);
        run(&mut s, "solid.shell", json!({"faces": [[20.0, 10.0, 10.0]], "thickness": 2, "body": "Body1"}));
        assert!(faces(&s) > 6, "a shell opens the top and adds inner walls");
        let mut a = Cad::new();
        block(&mut a);
        run(&mut a, "solid.move", json!({"bodies": ["Body1"], "translate": [0, 30, 0], "copy": true}));
        assert_eq!(a.scene().unwrap().bodies.len(), 2, "a copy");
        run(&mut a, "solid.mirror", json!({"bodies": ["Body1"], "plane": "YZ", "combine": false}));
        assert_eq!(a.scene().unwrap().bodies.len(), 3, "a mirror copy");
        run(&mut a, "solid.pattern.rectangular", json!({"bodies": ["Body1"], "dir1": [1, 0, 0], "count1": 3, "spacing1": 60}));
        assert_eq!(a.scene().unwrap().bodies.len(), 5, "two more in a row");
        let mut r = Cad::new();
        block(&mut r);
        run(&mut r, "solid.pattern.circular", json!({"bodies": ["Body1"], "axis": "Z", "count": 4, "angle": 360}));
        assert_eq!(r.scene().unwrap().bodies.len(), 4, "four round the Z axis");
        let reply = run(&mut r, "construct.plane.offset", json!({"base": "XY", "offset": 30}));
        let name = reply.get("name").or(reply.get("plane")).or(reply.get("id")).cloned().unwrap_or(Value::Null);
        assert!(!name.is_null(), "the plane's name comes back: {reply}");
        run(&mut r, "sketch.create", json!({"plane": name}));
        let o = r.scene().unwrap().sketches.last().unwrap().origin;
        assert!((o[2] - 30.0).abs() < 1e-6, "the sketch lies on the offset plane: {o:?}");
    }

    /// An angle dimension is listed in degrees, as the window writes it (0.11.10: it came back
    /// in radians, so 60° showed as "1.047°").
    #[test]
    fn angle_dimensions_are_in_degrees() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.line", json!({"points": [[0, 0], [40, 0]]}));
        run(&mut c, "sketch.line", json!({"points": [[0, 10], [40, 30]]}));
        let s = c.scene().unwrap().sketches.into_iter().next().unwrap();
        let ids: Vec<String> = s.curves.iter().filter(|k| k.kind == "line").map(|k| k.id.clone()).collect();
        run(&mut c, "sketch.dimension", json!({"entities": [ids[0], ids[1]], "type": "angle", "value": 60.0}));
        let s = c.scene().unwrap().sketches.into_iter().next().unwrap();
        let m = s.marks.iter().find(|m| m.name.starts_with("Angular")).expect("the angle dimension is listed");
        assert!(m.value.is_some_and(|v| (v - 60.0).abs() < 1e-6), "60° is listed as 60: {:?}", m.value);
    }

    /// Every editing tool, with the inputs the window sends, is accepted and changes the sketch.
    #[test]
    fn each_edit_tool() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [60, 40]}));
        let sk = |c: &Cad| c.scene().unwrap().sketches.into_iter().next().unwrap();
        let s = sk(&c);
        let lines: Vec<String> = s.curves.iter().filter(|k| k.kind == "line").map(|k| k.id.clone()).collect();
        assert_eq!(lines.len(), 4, "a rectangle is four lines");
        let (l0, l1, l2) = (lines[0].clone(), lines[1].clone(), lines[2].clone());
        // Dimension: a line's length, typed.
        run(&mut c, "sketch.dimension", json!({"entities": [l0], "value": 80}));
        let s = sk(&c);
        assert!(s.marks.iter().any(|m| m.value.is_some_and(|v| (v - 80.0).abs() < 1e-6)), "the dimension is listed with its value");
        // Fillet between two sides, then a chamfer on the opposite corner.
        run(&mut c, "sketch.fillet", json!({"a": l0, "b": l1, "radius": 5}));
        assert!(sk(&c).curves.iter().any(|k| k.kind == "arc"), "a fillet adds an arc");
        run(&mut c, "sketch.chamfer.equal_distance", json!({"a": lines[2], "b": lines[3], "distance": 4}));
        // Constraints between curves.
        let circ = |c: &mut Cad, x: f64| { run(c, "sketch.circle.center", json!({"center": [x, 20], "radius": 5})); sk(c).curves.last().unwrap().id.clone() };
        let c1 = circ(&mut c, 20.0);
        let c2 = circ(&mut c, 45.0);
        run(&mut c, "sketch.constraint.equal", json!({"a": c1, "b": c2}));
        run(&mut c, "sketch.constraint.fix", json!({"entity": c1}));
        let before = sk(&c).curves.len();
        // Offset a side outwards; mirror a circle in a line; copy it round; in rows; construction; delete.
        run(&mut c, "sketch.offset", json!({"curves": [l2], "distance": 5, "side": [30, 60]}));
        assert!(sk(&c).curves.len() > before, "an offset adds curves");
        let n = sk(&c).curves.len();
        run(&mut c, "sketch.line", json!({"points": [[0, -20], [80, -20]]}));
        let ml = sk(&c).curves.last().unwrap().id.clone();
        run(&mut c, "sketch.mirror", json!({"entities": [c2.clone()], "line": ml}));
        run(&mut c, "sketch.pattern.circular", json!({"entities": [c2.clone()], "center": [40, 20], "count": 4, "angle": 360}));
        run(&mut c, "sketch.pattern.rectangular", json!({"entities": [c1.clone()], "count": 3, "spacing": 12}));
        assert!(sk(&c).curves.len() >= n + 1 + 1 + 3 + 2, "mirror and patterns add copies");
        run(&mut c, "sketch.construction", json!({"curves": [ml.clone()]}));
        assert!(sk(&c).curves.iter().any(|k| k.id == ml && k.construction));
        run(&mut c, "sketch.line", json!({"points": [[-30, 0], [-10, 0]]}));
        let tl = sk(&c).curves.last().unwrap().id.clone();
        run(&mut c, "sketch.extend", json!({"curve": tl, "at": [-11, 0]}));
        run(&mut c, "sketch.line", json!({"points": [[-20, -10], [-20, 10]]}));
        let cross = sk(&c).curves.last().unwrap().id.clone();
        run(&mut c, "sketch.trim", json!({"curve": cross, "at": [-20, 8]}));
        let m = sk(&c).curves.len();
        run(&mut c, "sketch.delete", json!({"entities": [tl]}));
        assert!(sk(&c).curves.len() < m);
        run(&mut c, "sketch.constraint.horizontal_vertical", json!({"line": cross}));
        assert!(!sk(&c).status.is_empty());
        run(&mut c, "sketch.finish", json!({}));
    }

    /// Every way of drawing the ribbon offers makes curves in the sketch; a closed profile
    /// extrudes into one closed solid, drawn with its faces and edges.
    #[test]
    fn each_draw_tool_and_extrude() {
        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        let tools = [
            ("sketch.line", json!({"points": [[0, 0], [10, 0], [10, 5]]})),
            ("sketch.arc.three_point", json!({"start": [20, 0], "end": [30, 0], "through": [25, 4]})),
            ("sketch.arc.center_point", json!({"center": [40, 0], "start": [45, 0], "end": [40, 5]})),
            ("sketch.circle.center", json!({"center": [0, 30], "radius": 5})),
            ("sketch.circle.two_point", json!({"p0": [15, 30], "p1": [25, 30]})),
            ("sketch.circle.three_point", json!({"p0": [30, 30], "p1": [40, 30], "p2": [35, 35]})),
            ("sketch.rectangle.center", json!({"center": [0, 60], "corner": [5, 64]})),
            ("sketch.rectangle.three_point", json!({"p0": [20, 60], "p1": [30, 60], "p2": [30, 66]})),
            ("sketch.polygon.inscribed", json!({"center": [50, 60], "radius": 6, "sides": 6})),
            ("sketch.polygon.circumscribed", json!({"center": [70, 60], "radius": 6, "sides": 8})),
            ("sketch.polygon.edge", json!({"p0": [90, 60], "p1": [96, 60], "sides": 5})),
            ("sketch.slot.center_to_center", json!({"p0": [0, 90], "p1": [20, 90], "width": 6})),
            ("sketch.slot.overall", json!({"p0": [30, 90], "p1": [50, 90], "width": 6})),
        ];
        let mut before = 0;
        for (id, p) in tools {
            run(&mut c, id, p);
            let sc = c.scene().unwrap();
            let n = sc.sketches.iter().map(|s| s.curves.len()).sum::<usize>();
            assert!(n > before, "{id} drew nothing");
            before = n;
        }
        run(&mut c, "sketch.finish", json!({}));

        let mut c = Cad::new();
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 10.0}));
        let sc = c.scene().unwrap();
        assert_eq!(sc.bodies.len(), 1);
        let b = &sc.bodies[0];
        assert!(b.closed && b.tris.len() >= 36 && b.tris.len() == b.face.len() * 3 && b.pos.len().is_multiple_of(3));
        assert!(b.face.iter().max() == Some(&5), "six faces on a block");
        assert!(sc.undo && sc.active.is_none());
        let zmax = b.pos.chunks(3).map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!((zmax - 10.0).abs() < 1e-4, "extruded 10 mm, top at {zmax}");
    }
}
