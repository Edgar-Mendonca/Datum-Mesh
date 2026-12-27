//! Our own hex mesher on the geometry engine's solids (0.11.4): each solid's boundary
//! representation read into the mesher's form (`datum_core::solids::hexmesh::geom::Topo`):
//! vertices, edges on their true curves (lines and circles exactly, other curves as closely
//! spaced points of the exact curve), faces with their loops and their analytic surfaces for
//! placing points on them. The meshing itself is in `datum-core`. Coordinates come out in
//! metres in the model's axes (Y up), as the Gmsh path gives them.

use datum_analysis::Gmsh;
use datum_core::model::{HexMesher, MeshSettings, Model};
use datum_core::solids::hexmesh::geom::{Curve, Edge, Face, Surf, Topo, P};
use datum_core::solids::hexmesh::{self, auto, Ask, Seed};
use std::time::Duration;
use datum_core::solids::tet::TetMesh;
use serde::Serialize;

/// The design (mm, Z up) to the model (m, Y up): (X, Y, Z) → (X, Z, −Y), a rotation.
fn model_p(x: f64, y: f64, z: f64) -> P {
    [x * 1e-3, z * 1e-3, -y * 1e-3]
}
fn model_v(x: f64, y: f64, z: f64) -> P {
    [x, z, -y]
}

/// One solid's topology and geometry for the mesher.
pub fn topo_of(name: &str, b: &datum_geo_kernel::Body, face_names: &[String], edge_names: &[String]) -> Result<Topo, String> {
    use datum_brep_record::brep::{Curve as RC, Loop};
    use datum_geo_geom::brep::eval::CurveEval;
    use datum_geo_kernel::{edge_circle, face_surface, FaceSurface};
    if b.is_mesh() {
        return Err(format!("{name} is a mesh of triangles, not a modelled solid: hexahedra need its faces and edges. Mesh it with tetrahedra (Mesh › Element Type)."));
    }
    let r = b.record();
    let verts: Vec<P> = r.vertices.iter().map(|v| model_p(v.point[0], v.point[1], v.point[2])).collect();
    let mut edges = vec![];
    for (i, e) in r.edges.iter().enumerate() {
        let v = [e.vertices[0] as usize, e.vertices[1] as usize];
        let curve = if let RC::Line { .. } = e.curve {
            Curve::Line { a: verts[v[0]], b: verts[v[1]] }
        } else if let Some(c) = edge_circle(b, i) {
            let cen = model_p(c.center.x, c.center.y, c.center.z);
            let ax = model_v(c.axis.x, c.axis.y, c.axis.z);
            let s = model_p(c.start.x, c.start.y, c.start.z);
            let x = datum_core::solids::hexmesh::geom::unit(datum_core::solids::hexmesh::geom::sub(s, cen));
            let y = datum_core::solids::hexmesh::geom::cross(ax, x);
            Curve::Arc { c: cen, x, y, r: c.radius * 1e-3, t0: 0.0, t1: c.angle }
        } else {
            let ev = CurveEval::new(e.parameters()).map_err(|err| format!("An edge of {name} could not be read ({err})."))?;
            let [t0, t1] = e.interval;
            let pts: Option<Vec<P>> = (0..=256).map(|k| ev.point(t0 + (t1 - t0) * k as f64 / 256.0).map(|p| model_p(p.x, p.y, p.z))).collect();
            Curve::poly(pts.ok_or_else(|| format!("An edge of {name} could not be followed."))?)
        };
        let nm = edge_names.get(i).filter(|_| edge_names.len() == r.edges.len()).cloned().unwrap_or_else(|| format!("edge {}", i + 1));
        edges.push(Edge { v, curve, name: format!("{name}/{nm}") });
    }
    let mut faces = vec![];
    for (i, f) in r.faces.iter().enumerate() {
        let mut loops = vec![];
        for lp in &f.loops {
            match lp {
                Loop::Edges { edges: es } => loops.push(es.iter().map(|oe| (oe.edge as usize, oe.forward)).collect::<Vec<_>>()),
                Loop::Vertex { .. } => return Err(format!("{name} has a face that closes to a point ({}): bricks there would be flat. Mesh it with tetrahedra (Mesh › Element Type).", face_names.get(i).cloned().unwrap_or_default())),
            }
        }
        let surf = match face_surface(b, i) {
            Some(FaceSurface::Plane { normal, point }) => Surf::Plane { o: model_p(point.x, point.y, point.z), n: model_v(normal.x, normal.y, normal.z) },
            Some(FaceSurface::Cylinder { origin, axis, radius }) => Surf::Cylinder { o: model_p(origin.x, origin.y, origin.z), a: model_v(axis.x, axis.y, axis.z), r: radius * 1e-3 },
            Some(FaceSurface::Cone { apex, axis, half_angle }) => Surf::Cone { apex: model_p(apex.x, apex.y, apex.z), a: model_v(axis.x, axis.y, axis.z), half: half_angle },
            Some(FaceSurface::Sphere { center, radius }) => Surf::Sphere { c: model_p(center.x, center.y, center.z), r: radius * 1e-3 },
            Some(FaceSurface::Torus { center, axis, major, minor }) => Surf::Torus { c: model_p(center.x, center.y, center.z), a: model_v(axis.x, axis.y, axis.z), big: major * 1e-3, small: minor * 1e-3 },
            None => Surf::Other,
        };
        faces.push(Face { loops, surf, name: format!("{name}/{}", face_names.get(i).cloned().unwrap_or_else(|| format!("face {}", i + 1))) });
    }
    // The exact volume (mm³ → m³), when the engine can measure it.
    let volume = datum_geo_kernel::measure(b).ok().map(|m| m.volume * 1e-9).filter(|v| *v > 0.0);
    Ok(Topo { name: name.to_string(), verts, edges, faces, volume })
}

/// An edge of the solids, for the Seeds panel: its lasting name (`Body1/F2:top|F2:side:l1`),
/// its length (mm) and its count in the last mesh by our mesher (0: none yet).
#[derive(Clone, Debug, Serialize)]
pub struct EdgeItem {
    pub name: String,
    pub length: f64,
    /// Its middle (mm, the design's axes), to show where it is.
    pub at: [f64; 3],
}

impl crate::Cad {
    /// Every edge of the solids, by name, with its length.
    pub fn edges(&self) -> Result<Vec<EdgeItem>, String> {
        let st = self.session.world_state().map_err(|e| e.to_string())?;
        let mut out = vec![];
        for b in &st.bodies {
            let names = datum_geo_engine::doc::naming::edge_names(b);
            let m = b.mesh();
            for (i, poly) in m.edges.iter().enumerate() {
                let length: f64 = poly.windows(2).map(|w| ((w[0].x - w[1].x).powi(2) + (w[0].y - w[1].y).powi(2) + (w[0].z - w[1].z).powi(2)).sqrt()).sum();
                let mid = poly.get(poly.len() / 2).map(|p| [p.x, p.y, p.z]).unwrap_or([0.0; 3]);
                out.push(EdgeItem { name: format!("{}/{}", b.name, names.get(i).cloned().unwrap_or_else(|| format!("edge {}", i + 1))), length, at: mid });
            }
        }
        Ok(out)
    }

    /// The one solid of the design read into the mesher's form, refused when the design has no
    /// solid, a solid not closed, or more than one solid.
    fn one_topo(&self) -> Result<(Topo, String), String> {
        let st = self.session.world_state().map_err(|e| e.to_string())?;
        check_bodies(&st)?;
        if st.bodies.len() > 1 {
            return Err(format!("Datum Mesh's hex mesher meshes one solid at a time in this release, and the design has {}: mesh them with tetrahedra (Mesh › Element Type), or join them into one solid.", st.bodies.len()));
        }
        let b = &st.bodies[0];
        let faces = (*datum_geo_engine::doc::naming::face_names(b)).clone();
        let edges = datum_geo_engine::doc::naming::edge_names(b);
        Ok((topo_of(&b.name, &b.body, &faces, &edges)?, b.name.clone()))
    }

    /// The solids meshed in hexahedra by our own mesher (0.11.4): `size` mm (0: a twentieth of
    /// the largest extent), `order` 1 or 2, the seeds of `settings` by their edges' names. Also
    /// the warnings (seeds on edges the solids no longer have).
    pub fn mesh_hex(&self, size: f64, settings: &MeshSettings) -> Result<(TetMesh, Vec<String>), String> {
        let (topo, name) = self.one_topo()?;
        let (ask, warnings) = self.ask_for(&topo, size, settings);
        let m = hexmesh::mesh(&topo, &ask)?;
        Ok((bricks_mesh(m, &topo, name), warnings))
    }

    /// The mesher's sizes for a solid: `size` mm (0: automatic), the order and the seeds of the
    /// settings found by their edges' names; the warnings for seeds on edges it no longer has.
    fn ask_for(&self, topo: &Topo, size: f64, settings: &MeshSettings) -> (Ask, Vec<String>) {
        let mut warnings = vec![];
        let mut seeds = vec![];
        for s in &settings.seeds {
            match topo.edges.iter().position(|e| e.name == s.edge) {
                Some(i) => {
                    if let Some(n) = s.count {
                        seeds.push((i, Seed::Count(n)));
                    } else if let Some(h) = s.size {
                        seeds.push((i, Seed::Size(h)));
                    }
                }
                None => warnings.push(format!("The seed on {} is on no edge of the solid now: it is kept, but not used.", s.edge)),
            }
        }
        let size_mm = if size > 0.0 { size } else { self.auto_size() };
        (Ask { size: size_mm * 1e-3, order: if settings.order == 1 { 1 } else { 2 }, seeds }, warnings)
    }

    /// The solids meshed as the model's mesh settings ask (0.11.4; 0.11.5 Automatic): tetrahedra
    /// by Gmsh, hexahedra by our own mesher, (a setting kept for comparing them) hexahedra by
    /// Gmsh's transfinite mapping, or, with Element Type Automatic, bricks where our mesher maps
    /// or sweeps the solid and else tetrahedra, the choice and its reason kept on the mesh
    /// (`choice`). Gmsh runs with the settings' time limit and stops when the solve's stop flag
    /// is set (`datum_core::progress`), each job in a fresh folder inside `work`.
    #[allow(clippy::too_many_arguments)]
    pub fn mesh_for(&self, size: f64, fine: &[(String, f64)], fuse: bool, m: &Model, gmsh: &std::path::Path, work: &std::path::Path) -> Result<(TetMesh, Vec<String>), String> {
        let settings = &m.mesh;
        let g = Gmsh { path: gmsh, limit: Duration::from_secs_f64(settings.gmsh_limit()), stop: &datum_core::progress::stopping };
        if settings.auto {
            let st = self.session.world_state().map_err(|e| e.to_string())?;
            check_bodies(&st)?;
            let warnings = std::cell::RefCell::new(vec![]);
            let choice = auto::choose(m, st.bodies.len(), !fine.is_empty(), !fuse, &|| self.one_topo().map(|t| t.0), &|t| {
                let (ask, w) = self.ask_for(t, size, settings);
                *warnings.borrow_mut() = w;
                ask
            });
            let words = choice.words();
            datum_core::progress::note(words.clone());
            let mut ms = match choice {
                auto::Choice::Bricks(b) => {
                    let (topo, name) = self.one_topo()?;
                    bricks_mesh(*b, &topo, name)
                }
                auto::Choice::Tetrahedra(_) => {
                    warnings.borrow_mut().clear();
                    let mut ms = self.mesh_gmsh(size, fine, fuse, false, settings.order, &g, work)?;
                    ms.method = "tetrahedra by Gmsh".into();
                    ms
                }
            };
            ms.choice = words;
            return Ok((ms, warnings.into_inner()));
        }
        if settings.hex && settings.hex_mesher == HexMesher::Datum {
            if !fine.is_empty() {
                return Err("Finer Near a Face is for tetrahedra: hexahedra take their sizes from seeds on edges (Mesh › Seeds). Take the finer places off (the tree, under Mesh), or mesh with tetrahedra.".into());
            }
            if !fuse {
                return Err("Solids meshed apart for contact are meshed with tetrahedra in this release: mesh with tetrahedra (Mesh › Element Type), or remove the contact.".into());
            }
            return self.mesh_hex(size, settings);
        }
        let mut ms = self.mesh_gmsh(size, fine, fuse, settings.hex, settings.order, &g, work)?;
        ms.method = if settings.hex { "mapped by Gmsh's transfinite mapping (two passes)" } else { "tetrahedra by Gmsh" }.into();
        Ok((ms, vec![]))
    }
}

/// The design's solids can be meshed: there is one, and every one is closed.
fn check_bodies(st: &datum_geo_doc::ModelState) -> Result<(), String> {
    if st.bodies.is_empty() {
        return Err("There is no solid to mesh yet: make one in step 1 (New Sketch, then Extrude).".into());
    }
    if let Some(b) = st.bodies.iter().find(|b| !b.is_closed()) {
        return Err(format!("{} is not closed, so it cannot be filled with elements. Close it (or delete it) first.", b.name));
    }
    Ok(())
}

/// Our mesher's bricks as the model's mesh of solid `name`: every element its own (one solid,
/// by construction), the method and the count on each edge kept.
fn bricks_mesh(m: hexmesh::Meshed, topo: &Topo, name: String) -> TetMesh {
    let mut ms = m.mesh;
    ms.method = m.method;
    ms.edge_counts = topo.edges.iter().zip(&m.counts).map(|(e, &n)| (e.name.clone(), n)).collect();
    ms.bodies = vec![name];
    ms.el_body = vec![0; ms.tets.len()];
    ms.source = "geometry".into();
    ms
}

#[cfg(test)]
mod tests {
    use crate::Cad;
    use datum_core::model::{MeshSettings, Seed as MSeed};
    use datum_core::solids::quality;
    use serde_json::{json, Value};

    fn run(c: &mut Cad, id: &str, p: Value) {
        c.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    fn sketch(c: &mut Cad, plane: &str, f: impl FnOnce(&mut Cad)) {
        run(c, "sketch.create", json!({ "plane": plane }));
        f(c);
        run(c, "sketch.finish", json!({}));
    }
    fn hex(order: u8) -> MeshSettings {
        MeshSettings { hex: true, order, ..MeshSettings::default() }
    }
    /// The corpus entry's frozen count of 20-node bricks, for the same solid made by the engine.
    fn corpus_count(id: &str) -> usize {
        let c = datum_core::solids::hexmesh::corpus::corpus().into_iter().find(|c| c.id == id).unwrap();
        datum_core::solids::hexmesh::mesh(&c.solid, &datum_core::solids::hexmesh::Ask { size: c.size, order: 2, seeds: vec![] }).unwrap().mesh.tets.len()
    }

    /// 0.11.4: the geometry engine's own solids through our hex mesher: each meshes as its
    /// twin in the core's corpus does (the same count of bricks), valid, with every face named.
    #[test]
    fn the_engines_solids_mesh_as_the_corpus_does() {
        let mut cases: Vec<(&str, Cad, f64)> = vec![];
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]})));
        run(&mut c, "solid.extrude", json!({"distance": 20.0, "direction": "positive"}));
        cases.push(("block", c, 5.0));
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 10], [10, 10], [10, 30], [0, 30], [0, 0]]})));
        run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        cases.push(("l", c, 2.5));
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 10})));
        run(&mut c, "solid.extrude", json!({"distance": 100.0, "direction": "positive"}));
        cases.push(("cylinder", c, 2.5));
        let mut c = Cad::new();
        sketch(&mut c, "XZ", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [30, 40]})));
        run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
        cases.push(("tube", c, 2.5));
        let mut c = Cad::new();
        sketch(&mut c, "XZ", |c| {
            run(c, "sketch.circle.center", json!({"center": [300, 0], "radius": 60}));
            run(c, "sketch.circle.center", json!({"center": [300, 0], "radius": 50}));
        });
        run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 90, "profiles": [{"point": [355, 0]}]}));
        cases.push(("elbow", c, 10.0));
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| {
            run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]}));
            run(c, "sketch.circle.center", json!({"center": [55, 25], "radius": 10}));
        });
        run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        cases.push(("plate", c, 4.0));
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 10], [40, 10], [40, 25], [20, 25], [20, 10], [0, 10], [0, 0]]})));
        run(&mut c, "solid.extrude", json!({"distance": 30.0, "direction": "positive"}));
        cases.push(("steps", c, 5.0));
        // A ring with cone-shaped ends revolved a full turn: no end faces, turned round from its section.
        let mut c = Cad::new();
        sketch(&mut c, "XZ", |c| run(c, "sketch.line", json!({"points": [[20, 0], [30, -5], [30, -45], [20, -40], [20, 0]]})));
        run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
        cases.push(("ring", c, 2.5));
        for (id, c, size) in &cases {
            let (ms, warn) = c.mesh_hex(*size, &hex(2)).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(warn.is_empty());
            let q = quality::report(&ms);
            eprintln!("{id}: {} bricks, SJ {:.4}, volume error {:?}: {}", ms.tets.len(), q.metrics[0].min, q.volume_error, ms.method);
            assert_eq!((q.inverted, q.duplicate, q.nonmanifold, q.unused, q.open_edges), (0, 0, 0, 0, 0), "{id}");
            assert!(q.volume_error.is_some_and(|e| e.abs() < 1e-3), "{id}: {:?}", q.volume_error);
            assert!(ms.faces.iter().all(|f| f.name.starts_with("Body1/F")), "{id}: {:?}", ms.faces.iter().map(|f| &f.name).collect::<Vec<_>>());
            assert_eq!(ms.tets.len(), corpus_count(id), "{id}: the engine's solid and the corpus's twin");
            assert!(!ms.edge_counts.is_empty() && ms.edge_counts.iter().all(|(n, k)| n.starts_with("Body1/") && *k >= 1));
        }
    }

    /// 0.11.4: the tube example in our 20-node bricks, against Timoshenko's beam (shear coefficient
    /// of a thick tube, Cowper 1966): a full revolve swept ring to ring.
    #[test]
    fn the_tube_example_in_bricks_bends_as_a_beam() {
        let (c, setup) = crate::examples::build("m-tubehex").unwrap();
        let (ms, _) = c.mesh_hex(setup.size, &setup.model.mesh).unwrap();
        assert!(ms.hex && ms.order == 2 && ms.method.contains("swept"), "{}", ms.method);
        let m = crate::examples::place(&setup, ms).unwrap();
        let r = match datum_core::solve_for(&m, None).unwrap() {
            datum_core::Results::Solid(r) => r,
            _ => panic!("not a solid"),
        };
        assert!(r.imbalance < 1e-8);
        let (mt, l, ro, ri) = (&m.materials[0], 0.2f64, 0.03f64, 0.02f64);
        let i = std::f64::consts::PI / 4.0 * (ro.powi(4) - ri.powi(4));
        let a = std::f64::consts::PI * (ro * ro - ri * ri);
        let (nu, k) = (mt.nu, ri / ro);
        let kappa = 6.0 * (1.0 + nu) * (1.0 + k * k).powi(2) / ((7.0 + 6.0 * nu) * (1.0 + k * k).powi(2) + (20.0 + 12.0 * nu) * k * k);
        let want = 2000.0 * l.powi(3) / (3.0 * mt.e * i) + 2000.0 * l / (kappa * mt.e / (2.0 * (1.0 + nu)) * a);
        let tip = r.volume.disp.iter().map(|u| u[0]).fold(0.0, f64::max);
        eprintln!("tube tip {tip:e} m against {want:e} m");
        assert!(((tip - want) / want).abs() < 0.03, "tip {tip:e} m against Timoshenko {want:e} m");
    }

    /// The Gmsh mapping stays reachable as a mesh setting (for comparing the two meshers): a
    /// cylinder it cannot map is refused by it, and meshed by ours.
    #[test]
    fn the_gmsh_mapping_is_a_setting() {
        let Some(g) = crate::tests::gmsh() else {
            eprintln!("Gmsh is not installed: the_gmsh_mapping_is_a_setting did not run");
            return;
        };
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 10})));
        run(&mut c, "solid.extrude", json!({"distance": 30.0, "direction": "positive"}));
        let work = std::env::temp_dir().join(format!("datum-cad-hexset-{}", std::process::id()));
        let mut m = datum_core::model::Model::new(datum_core::model::Analysis::Solid);
        m.mesh = hex(2);
        m.mesh.hex_mesher = datum_core::model::HexMesher::Gmsh;
        let e = c.mesh_for(4.0, &[], true, &m, &g, &work).unwrap_err();
        assert!(e.contains("Hexahedra need"), "{e}");
        m.mesh.hex_mesher = datum_core::model::HexMesher::Datum;
        let (ms, _) = c.mesh_for(4.0, &[], true, &m, &g, &work).unwrap();
        assert!(ms.hex && ms.method.contains("swept"));
        let _ = std::fs::remove_dir_all(&work);
    }

    /// 0.11.5: Element Type Automatic in the geometry engine: one block in bricks, saying so; two
    /// touching solids in tetrahedra, saying why, each element's solid read from Gmsh's physical
    /// volumes (each solid's elements fill exactly its own volume); overlapping solids refused.
    #[test]
    fn automatic_chooses_per_model_and_bodies_come_from_physical_volumes() {
        let Some(g) = crate::tests::gmsh() else {
            eprintln!("Gmsh is not installed: automatic_chooses_per_model_and_bodies_come_from_physical_volumes did not run");
            return;
        };
        let work = std::env::temp_dir().join(format!("datum-cad-auto-{}", std::process::id()));
        let m = datum_core::model::Model::new(datum_core::model::Analysis::Solid);
        assert!(m.mesh.auto);
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 20]})));
        run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        let (ms, _) = c.mesh_for(5.0, &[], true, &m, &g, &work).unwrap();
        assert!(ms.hex && ms.choice.contains("chose bricks") && ms.el_body.iter().all(|&b| b == 0), "{}", ms.choice);
        // A second, smaller solid against its end: tetrahedra for both, and why.
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [40, 0], "p1": [60, 20]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "new"}));
        let (ms, _) = c.mesh_for(5.0, &[], true, &m, &g, &work).unwrap();
        assert!(!ms.hex && ms.choice.contains("chose tetrahedra") && ms.choice.contains("2 solids"), "{}", ms.choice);
        assert_eq!(ms.bodies.len(), 2);
        assert_eq!(ms.el_body.len(), ms.tets.len());
        for (b, want) in [(0u32, 40.0 * 20.0 * 10.0 * 1e-9), (1, 20.0 * 20.0 * 10.0 * 1e-9)] {
            let mut part = ms.clone();
            part.tets = ms.tets.iter().zip(&ms.el_body).filter(|(_, &e)| e == b).map(|(t, _)| t.clone()).collect();
            let got = datum_core::solids::hexmesh::mesh_volume(&part);
            assert!(((got - want) / want).abs() < 1e-9, "{}: {got} m³ against {want} m³", ms.bodies[b as usize]);
        }
        assert!(ms.faces.iter().any(|f| f.name.starts_with(&format!("{}/", ms.bodies[0]))) && ms.faces.iter().any(|f| f.name.starts_with(&format!("{}/", ms.bodies[1]))));
        // A third solid overlapping the first: refused, never shared out.
        run(&mut c, "sketch.create", json!({"plane": "XY"}));
        run(&mut c, "sketch.rectangle.two_point", json!({"p0": [10, 5], "p1": [30, 15]}));
        run(&mut c, "sketch.finish", json!({}));
        run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "new"}));
        let e = c.mesh_for(5.0, &[], true, &m, &g, &work).unwrap_err();
        assert!(e.contains("overlap"), "{e}");
        let _ = std::fs::remove_dir_all(&work);
    }

    /// Seeds by the edge's name hold through meshing again; a count that cannot hold is refused
    /// with the edges named; a seed on an edge the solid lost is kept and reported.
    #[test]
    fn seeds_on_named_edges_and_what_is_refused() {
        let mut c = Cad::new();
        sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]})));
        run(&mut c, "solid.extrude", json!({"distance": 20.0, "direction": "positive"}));
        let edges = c.edges().unwrap();
        assert_eq!(edges.len(), 12);
        let long = edges.iter().find(|e| (e.length - 100.0).abs() < 1e-6).unwrap().name.clone();
        let mut s = hex(1);
        s.seeds = vec![MSeed { edge: long.clone(), count: Some(7), size: None }, MSeed { edge: "Body1/gone".into(), count: Some(3), size: None }];
        let (ms, warn) = c.mesh_hex(5.0, &s).unwrap();
        assert!(ms.edge_counts.iter().filter(|(_, n)| *n == 7).count() == 4, "all four long edges take 7: {:?}", ms.edge_counts);
        assert!(warn.len() == 1 && warn[0].contains("Body1/gone"), "{warn:?}");
        assert_eq!(ms.tets.len(), 7 * 4 * 4);
        // A size seed: 2 mm along the long edge, so 50 along it.
        s.seeds = vec![MSeed { edge: long.clone(), count: None, size: Some(0.002) }];
        assert_eq!(c.mesh_hex(5.0, &s).unwrap().0.tets.len(), 50 * 4 * 4);
        // A short edge locked at 3 and the edge opposite it at 5: refused, both named.
        let shorts: Vec<String> = edges.iter().filter(|e| (e.length - 20.0).abs() < 1e-6).map(|e| e.name.clone()).collect();
        let ms0 = c.mesh_hex(5.0, &hex(1)).unwrap().0;
        let _ = ms0;
        let mut bad = None;
        'find: for a in &shorts {
            for b in &shorts {
                if a == b { continue; }
                let mut s2 = hex(1);
                s2.seeds = vec![MSeed { edge: a.clone(), count: Some(3), size: None }, MSeed { edge: b.clone(), count: Some(5), size: None }];
                if let Err(e) = c.mesh_hex(5.0, &s2) {
                    bad = Some((a.clone(), b.clone(), e));
                    break 'find;
                }
            }
        }
        let (a, b, e) = bad.expect("two short edges tied together");
        assert!(e.contains(&format!("{a} at 3")) && e.contains(&format!("{b} at 5")), "{e}");
        // A cone and a box on a smaller box are refused, saying why.
        let mut cone = Cad::new();
        sketch(&mut cone, "XZ", |c| run(c, "sketch.line", json!({"points": [[0, 0], [20, 0], [0, -40], [0, 0]]})));
        run(&mut cone, "solid.revolve", json!({"axis": "y", "angle": 360}));
        let e = cone.mesh_hex(4.0, &hex(2)).unwrap_err();
        assert!(e.contains("tetrahedra"), "{e}");
        let mut st = Cad::new();
        sketch(&mut st, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 40]})));
        run(&mut st, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
        run(&mut st, "sketch.create", json!({"plane": {"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}));
        run(&mut st, "sketch.rectangle.two_point", json!({"p0": [10, 10], "p1": [30, 30]}));
        run(&mut st, "sketch.finish", json!({}));
        run(&mut st, "solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "join"}));
        let e = st.mesh_hex(5.0, &hex(2)).unwrap_err();
        assert!(e.contains("cannot be meshed in bricks") && e.contains("tetrahedra"), "{e}");
    }
}
