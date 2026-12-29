//! The difference tests of docs/PLAN-GEOMETRY.md for the first features (stage G4): every
//! modelled example (File › Examples: the bracket, the shaft, the heat sink, the two tubes, the
//! ringing strip) built from the same command script (`examples::setup`) by the engine the window
//! uses and by our own (`engines::Ours`), through the one engine interface. Compared: the solids,
//! their volumes (exact in both), the names of their faces, and each named face's area and
//! middle (from each engine's display mesh, so a name is on the same face in both). Then, when
//! Gmsh is there, both meshed into quadratic tetrahedra (ours from our own STEP file), the
//! example's supports and loads put on (by position, as the window does) and solved: the
//! largest displacement, the coldest temperature or the first natural frequency compared. The
//! crushing tube is meshed but not solved (it takes minutes). Without Gmsh the solving part is
//! skipped and says so.

use datum_cad::engines::{GeometryEngine, Ours, Which};
use datum_cad::examples;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn gmsh() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DATUM_GMSH") {
        return Some(p.into());
    }
    std::process::Command::new("gmsh").arg("--version").output().ok().filter(|o| o.status.success()).map(|_| "gmsh".into())
}

/// Each named face's area (mm²) and middle (mm) from a scene's display mesh.
fn faces_of(scene: &serde_json::Value) -> BTreeMap<String, (f64, [f64; 3])> {
    let mut out: BTreeMap<String, (f64, [f64; 3])> = BTreeMap::new();
    for b in scene["bodies"].as_array().into_iter().flatten() {
        let f = |k: &str| b[k].as_array().cloned().unwrap_or_default();
        let (pos, tris, face, names) = (f("pos"), f("tris"), f("face"), f("names"));
        let p = |i: usize| [pos[3 * i].as_f64().unwrap(), pos[3 * i + 1].as_f64().unwrap(), pos[3 * i + 2].as_f64().unwrap()];
        for (t, fi) in tris.chunks(3).zip(&face) {
            let [a, q, r] = [0, 1, 2].map(|k| p(t[k].as_u64().unwrap() as usize));
            let (u, v) = ([q[0] - a[0], q[1] - a[1], q[2] - a[2]], [r[0] - a[0], r[1] - a[1], r[2] - a[2]]);
            let c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let area = 0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
            let name = format!("{}/{}", b["name"].as_str().unwrap(), names[fi.as_u64().unwrap() as usize].as_str().unwrap());
            let e = out.entry(name).or_insert((0.0, [0.0; 3]));
            e.0 += area;
            for k in 0..3 {
                e.1[k] += area * (a[k] + q[k] + r[k]) / 3.0;
            }
        }
    }
    for v in out.values_mut() {
        for k in 0..3 {
            v.1[k] /= v.0;
        }
    }
    out
}

/// The solved quantity of an example: (what, value).
fn solve(id: &str, m: &datum_core::model::Model) -> Result<(&'static str, f64), String> {
    if id == "m-tuning" {
        let r = datum_core::solids::tet::modes(m, 1)?;
        return Ok(("first natural frequency (Hz)", r.modes[0].f));
    }
    match datum_core::solve_for(m, None)? {
        datum_core::Results::Solid(r) => Ok(("largest displacement (mm)", r.field("umag").max * 1e3)),
        datum_core::Results::SolidHeat(r) => Ok(("coldest temperature (°C)", r.field("t").min - 273.15)),
        _ => Err("not a solid's results".into()),
    }
}

#[test]
fn modelled_examples_match_the_old_engine() {
    assert_eq!(Which::from_setting(None), Which::Old, "the old engine is the default");
    assert_eq!(Which::from_setting(Some("OURS")), Which::Ours);
    let g = gmsh();
    let dir = std::env::temp_dir().join(format!("datum-feature-engines-{}", std::process::id()));
    let mut table = vec!["| Example | Volume ours (mm³) | Volume old (mm³) | Named faces | Faces in the same places | Solved quantity | Ours | Old |".to_string(), "|---|---|---|---|---|---|---|---|".to_string()];
    let mut bad = vec![];
    for e in examples::list() {
        let mut old = datum_cad::Cad::new();
        let so = examples::setup(e.id, &mut old).unwrap_or_else(|x| panic!("{}: the old engine: {x}", e.id));
        let mut ours = Ours::default();
        let su = match examples::setup(e.id, &mut ours) {
            Ok(s) => s,
            Err(x) => {
                bad.push(format!("{}: ours refused: {x}", e.id));
                continue;
            }
        };
        let (a, b) = (old.solids().unwrap(), ours.solids().unwrap());
        assert_eq!(a.len(), b.len(), "{}: number of solids", e.id);
        let (va, vb): (f64, f64) = (a.iter().map(|s| s.volume).sum(), b.iter().map(|s| s.volume).sum());
        let vol_ok = (va - vb).abs() <= 1e-9 * va;
        let mut na: Vec<String> = a.iter().flat_map(|s| s.faces.iter().map(move |f| format!("{}/{f}", s.name))).collect();
        let mut nb: Vec<String> = b.iter().flat_map(|s| s.faces.iter().map(move |f| format!("{}/{f}", s.name))).collect();
        na.sort();
        nb.sort();
        let names_ok = na == nb;
        // Each name on the same face: its area and middle the same in both display meshes.
        let (fa, fb) = (faces_of(&serde_json::to_value(old.scene().unwrap()).unwrap()), faces_of(&ours.session.scene()));
        let size = fa.values().map(|x| x.0).sum::<f64>().sqrt();
        let mut place_ok = names_ok;
        for (n, (ar, c)) in &fa {
            match fb.get(n) {
                Some((br, d)) => {
                    let dist = ((c[0] - d[0]).powi(2) + (c[1] - d[1]).powi(2) + (c[2] - d[2]).powi(2)).sqrt();
                    if (ar - br).abs() > 0.02 * ar.max(1e-9) || dist > 0.01 * size {
                        place_ok = false;
                        bad.push(format!("{}: face {n}: area {br:.3} against {ar:.3} mm², middle {dist:.3} mm apart", e.id));
                    }
                }
                None => place_ok = false,
            }
        }
        if !vol_ok {
            bad.push(format!("{}: volume {vb} against {va} mm³", e.id));
        }
        if !names_ok {
            bad.push(format!("{}: faces {nb:?} against {na:?}", e.id));
        }
        let mut solved = ("not solved".to_string(), "—".to_string(), "—".to_string());
        if let Some(g) = &g {
            let wo = dir.join(format!("{}-old", e.id));
            let wu = dir.join(format!("{}-ours", e.id));
            let mo = old.mesh(so.size, g, &wo).unwrap_or_else(|x| panic!("{}: the old engine's mesh: {x}", e.id));
            match ours.mesh(su.size, g, &wu) {
                Err(x) => bad.push(format!("{}: our mesh: {x}", e.id)),
                Ok(mu) => {
                    let mv = |m: &datum_core::solids::tet::TetMesh| m.tets.len();
                    if e.id == "m-tubecrush" {
                        solved = ("meshed, not solved (minutes)".into(), format!("{} tetrahedra", mv(&mu)), format!("{} tetrahedra", mv(&mo)));
                    } else {
                        let (mut mo2, mut mu2) = (so.model.clone(), su.model.clone());
                        // Both on quadratic tetrahedra, so the comparison is of the geometry.
                        mo2.mesh.auto = false;
                        mu2.mesh.auto = false;
                        mo2.mesh.hex = false;
                        mu2.mesh.hex = false;
                        let po = examples::place(&examples::Setup { model: mo2, places: so.places.clone(), size: so.size }, mo).unwrap_or_else(|x| panic!("{}: old: {x}", e.id));
                        match examples::place(&examples::Setup { model: mu2, places: su.places.clone(), size: su.size }, mu) {
                            Err(x) => bad.push(format!("{}: our mesh's faces: {x}", e.id)),
                            Ok(pu) => {
                                let (qo, qu) = (solve(e.id, &po).unwrap_or_else(|x| panic!("{}: {x}", e.id)), solve(e.id, &pu).unwrap_or_else(|x| panic!("{}: ours: {x}", e.id)));
                                let rel = (qu.1 - qo.1).abs() / qo.1.abs().max(1e-12);
                                // Two meshes of the same solid by the same Gmsh, quadratic tetrahedra.
                                if rel > 0.03 {
                                    bad.push(format!("{}: {} {} against {} ({:.1} %)", e.id, qo.0, qu.1, qo.1, rel * 100.0));
                                }
                                solved = (qo.0.to_string(), format!("{:.5}", qu.1), format!("{:.5} ({:+.2} %)", qo.1, (qu.1 / qo.1 - 1.0) * 100.0));
                            }
                        }
                    }
                }
            }
        }
        table.push(format!("| {} | {:.4} | {:.4} | {} ({} faces) | {} | {} | {} | {} |", e.id, vb, va, if names_ok { "the same" } else { "differ" }, na.len(), if place_ok { "yes" } else { "no" }, solved.0, solved.1, solved.2));
    }
    if g.is_none() {
        table.push("Gmsh not found: the examples were not meshed or solved.".into());
    }
    eprintln!("{}", table.join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The timeline through the interface: an edit, a suppress and a rollback give the same
/// volumes and names in both engines.
#[test]
fn timeline_edits_match_the_old_engine() {
    let script = |c: &mut dyn GeometryEngine| -> Vec<(f64, Vec<String>)> {
        let mut out = vec![];
        let mut snap = |c: &mut dyn GeometryEngine| {
            let s = c.solids().unwrap();
            let mut n: Vec<String> = s.iter().flat_map(|x| x.faces.clone()).collect();
            n.sort();
            out.push((s.iter().map(|x| x.volume).sum::<f64>(), n));
        };
        c.run("sketch.create", &json!({"plane": "XY"})).unwrap();
        c.run("sketch.rectangle.two_point", &json!({"p0": [0, 0], "p1": [80, 50]})).unwrap();
        c.run("sketch.circle.center", &json!({"center": [60, 25], "radius": 8})).unwrap();
        c.run("sketch.finish", &json!({})).unwrap();
        c.run("solid.extrude", &json!({"distance": 10.0, "direction": "positive"})).unwrap();
        c.run("solid.hole", &json!({"position": [20, 25, 10], "diameter": 6})).unwrap();
        c.run("solid.hole", &json!({"position": [20, 10, 10], "diameter": 6, "depth": 4})).unwrap();
        snap(c);
        c.run("timeline.suppress", &json!({"feature": 3})).unwrap();
        snap(c);
        c.run("timeline.suppress", &json!({"feature": 3})).unwrap();
        c.run("timeline.rollback", &json!({"position": 2})).unwrap();
        snap(c);
        c.run("timeline.rollback", &json!({"position": "end"})).unwrap();
        c.run("timeline.rename", &json!({"feature": 2, "name": "Plate"})).unwrap();
        snap(c);
        out
    };
    let (a, b) = (script(&mut datum_cad::Cad::new()), script(&mut Ours::default()));
    for (k, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!((x.0 - y.0).abs() <= 1e-9 * x.0, "step {k}: volume {} against {}", y.0, x.0);
        assert_eq!(x.1, y.1, "step {k}: the faces");
    }
}

/// More scripts of the window's commands, beyond the examples: the other ways to extrude, turns
/// of less than a full circle, holes, patterns, mirror, move, a sketch on a construction plane.
/// The same solids, volumes, names, and each name on the same face.
#[test]
fn more_scripts_match_the_old_engine() {
    type Script = Vec<(&'static str, serde_json::Value)>;
    let rect = |pl: &str, p0: [f64; 2], p1: [f64; 2]| -> Script { vec![("sketch.create", json!({"plane": pl})), ("sketch.rectangle.two_point", json!({"p0": p0, "p1": p1})), ("sketch.finish", json!({}))] };
    let with = |mut a: Script, b: Script| {
        a.extend(b);
        a
    };
    let cases: Vec<(&str, Script)> = vec![
        ("extrude out of the front plane", with(rect("XZ", [0.0, 0.0], [10.0, -5.0]), vec![("solid.extrude", json!({"distance": 20.0, "direction": "positive"}))])),
        ("extrude into the front plane", with(rect("XZ", [0.0, 0.0], [10.0, -5.0]), vec![("solid.extrude", json!({"distance": 20.0, "direction": "negative"}))])),
        ("extrude both ways evenly", with(rect("XZ", [0.0, 0.0], [10.0, -5.0]), vec![("solid.extrude", json!({"distance": 20.0, "direction": "symmetric"}))])),
        ("a quarter turn about the sketch's x axis", with(rect("XY", [10.0, 0.0], [20.0, 5.0]), vec![("solid.revolve", json!({"axis": "x", "angle": 90}))])),
        ("a quarter turn about the sketch's y axis", with(rect("XY", [10.0, 0.0], [20.0, 5.0]), vec![("solid.revolve", json!({"axis": "y", "angle": 90}))])),
        ("half a turn on the side plane", with(rect("YZ", [10.0, 0.0], [20.0, 5.0]), vec![("solid.revolve", json!({"axis": "y", "angle": 180}))])),
        ("a full turn on the front plane", with(rect("XZ", [10.0, 0.0], [20.0, 5.0]), vec![("solid.revolve", json!({"axis": "y", "angle": 360}))])),
        ("a cylinder", vec![("solid.cylinder", json!({"base": [0, 0, 0], "radius": 8, "height": 30}))]),
        ("a mirror image joined on", vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.mirror", json!({"bodies": ["Body1"], "plane": "YZ", "combine": true}))]),
        ("a box", vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20}))]),
        ("holes through and blind", with(rect("XY", [0.0, 0.0], [80.0, 50.0]), vec![("solid.extrude", json!({"distance": 10.0, "direction": "positive"})), ("solid.hole", json!({"position": [20, 25, 10], "diameter": 6})), ("solid.hole", json!({"position": [60, 10, 10], "diameter": 8, "depth": 4})), ("solid.hole", json!({"position": [40, 30, 0], "diameter": 5}))])),
        ("a row of copies", vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.pattern.rectangular", json!({"bodies": ["Body1"], "dir1": [1, 0, 0], "count1": 3, "spacing1": 100}))]),
        ("copies round an axis", vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.pattern.circular", json!({"bodies": ["Body1"], "axis": "Z", "count": 4, "angle": 360}))]),
        ("a mirror image", vec![("solid.box", json!({"corner": [10, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.mirror", json!({"bodies": ["Body1"], "plane": "YZ", "combine": false}))]),
        ("a move and a turn", vec![("solid.box", json!({"corner": [0, 0, 0], "length": 40, "width": 30, "height": 20})), ("solid.move", json!({"bodies": ["Body1"], "translate": [5, 0, 0], "axis": [0, 0, 1], "angle": 90, "copy": false}))]),
        ("a sketch on a construction plane", vec![("construct.plane.offset", json!({"base": "XY", "offset": 15, "name": "Level 1"})), ("sketch.create", json!({"plane": "Level 1"})), ("sketch.circle.center", json!({"center": [10, 10], "radius": 3})), ("sketch.finish", json!({})), ("solid.extrude", json!({"distance": 5.0, "direction": "positive"}))]),
    ];
    let mut bad = vec![];
    let mut table = vec![];
    for (what, script) in cases {
        let mut old = datum_cad::Cad::new();
        let mut ours = Ours::default();
        for (id, p) in &script {
            old.run(id, p).unwrap_or_else(|x| panic!("{what}: the old engine: {id}: {x}"));
            if let Err(x) = ours.run(id, p) {
                bad.push(format!("{what}: ours refused {id}: {x}"));
            }
        }
        let (a, b) = (old.solids().unwrap(), ours.solids().unwrap());
        let (va, vb): (f64, f64) = (a.iter().map(|s| s.volume).sum(), b.iter().map(|s| s.volume).sum());
        if a.len() != b.len() || (va - vb).abs() > 1e-9 * va {
            bad.push(format!("{what}: {} solids, {vb} mm³ against {} solids, {va} mm³", b.len(), a.len()));
        }
        let (fa, fb) = (faces_of(&serde_json::to_value(old.scene().unwrap()).unwrap()), faces_of(&ours.session.scene()));
        let size = fa.values().map(|x| x.0).sum::<f64>().sqrt();
        if fa.keys().collect::<Vec<_>>() != fb.keys().collect::<Vec<_>>() {
            bad.push(format!("{what}: faces {:?} against {:?}", fb.keys().collect::<Vec<_>>(), fa.keys().collect::<Vec<_>>()));
        } else {
            for (n, (ar, c)) in &fa {
                let (br, d) = fb[n];
                let dist = ((c[0] - d[0]).powi(2) + (c[1] - d[1]).powi(2) + (c[2] - d[2]).powi(2)).sqrt();
                if (ar - br).abs() > 0.02 * ar.max(1e-9) || dist > 0.01 * size {
                    bad.push(format!("{what}: face {n}: area {br:.3} against {ar:.3} mm², middle {dist:.3} mm apart"));
                }
            }
        }
        table.push(format!("{what:<40} {:>3} faces, volume ours {vb:.4} old {va:.4}", fa.len()));
    }
    eprintln!("{}", table.join("\n"));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
