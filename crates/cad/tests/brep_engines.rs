//! Our own B-rep (stage G3 of docs/PLAN-GEOMETRY.md) against the geometry engine the window uses
//! today, as black boxes: the same primitives made by the window's commands there (`Cad::run`)
//! and by our Euler operators (`datum_geo::brep`), their volumes compared (the old engine's from
//! the closed triangle mesh it gives the window; ours exact), and both engines' STEP files meshed
//! by the same Gmsh with the same options, the node and element counts and the meshed volumes
//! compared. The old engine's STEP file is the one it hands Gmsh when it meshes (`Cad::mesh`, run
//! with a stand-in for Gmsh that keeps a copy of what it is given). Without Gmsh the meshing part
//! is skipped and says so.

use datum_geo::basics::{v2, Frame};
use datum_geo::brep::{build, step};
use datum_geo::sketch::{regions, Sketch};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn gmsh() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("DATUM_GMSH") {
        return Some(p.into());
    }
    let p = Path::new("/usr/bin/gmsh");
    p.exists().then(|| p.to_path_buf())
}

/// The old engine: a sketch on XY drawn by `cmds`, then `feature` with its parameters.
fn old_solid(cmds: &[(&str, Value)], feature: Option<(&str, Value)>) -> datum_cad::Cad {
    let mut c = datum_cad::Cad::new();
    if let Some((id, mut p)) = feature {
        c.run("sketch.create", &json!({"plane": "XY"})).unwrap();
        for (id, p) in cmds {
            c.run(id, p).unwrap();
        }
        let sk = serde_json::to_value(c.scene().unwrap()).unwrap()["sketches"].as_array().unwrap().last().unwrap()["id"].clone();
        c.run("sketch.finish", &json!({})).unwrap();
        p["sketch"] = sk;
        c.run(id, &p).unwrap();
    } else {
        for (id, p) in cmds {
            c.run(id, p).unwrap();
        }
    }
    c
}

/// The volume (mm³) of the old engine's display mesh of its first body.
fn old_volume(c: &datum_cad::Cad) -> f64 {
    let s = c.scene().unwrap();
    let b = &s.bodies[0];
    let p = |i: u32| [b.pos[3 * i as usize] as f64, b.pos[3 * i as usize + 1] as f64, b.pos[3 * i as usize + 2] as f64];
    b.tris.chunks(3).map(|t| {
        let (a, q, r) = (p(t[0]), p(t[1]), p(t[2]));
        (a[0] * (q[1] * r[2] - q[2] * r[1]) - a[1] * (q[0] * r[2] - q[2] * r[0]) + a[2] * (q[0] * r[1] - q[1] * r[0])) / 6.0
    }).sum()
}

/// Gmsh on a STEP file: 3D, linear tetrahedra, size `h` mm. (nodes, tetrahedra, volume mm³).
fn mesh_step(g: &Path, file: &Path, h: f64) -> Option<(usize, usize, f64)> {
    let out = file.with_extension("msh");
    let st = std::process::Command::new(g).arg(file).args(["-3", "-format", "msh2", "-clmax", &h.to_string(), "-clmin", &(h / 2.0).to_string(), "-o"]).arg(&out).output().ok()?;
    if !st.status.success() {
        return None;
    }
    let text = std::fs::read_to_string(&out).ok()?;
    let mut lines = text.lines();
    let mut nodes = std::collections::HashMap::new();
    let mut tets = vec![];
    while let Some(l) = lines.next() {
        if l == "$Nodes" {
            let n: usize = lines.next()?.trim().parse().ok()?;
            for _ in 0..n {
                let v: Vec<f64> = lines.next()?.split_whitespace().map(|x| x.parse().unwrap_or(0.0)).collect();
                nodes.insert(v[0] as usize, [v[1], v[2], v[3]]);
            }
        } else if l == "$Elements" {
            let n: usize = lines.next()?.trim().parse().ok()?;
            for _ in 0..n {
                let v: Vec<usize> = lines.next()?.split_whitespace().map(|x| x.parse().unwrap_or(0)).collect();
                if v[1] == 4 {
                    let nt = v[2];
                    tets.push([v[3 + nt], v[4 + nt], v[5 + nt], v[6 + nt]]);
                }
            }
        }
    }
    let vol: f64 = tets.iter().map(|t| {
        let p = t.map(|i| nodes[&i]);
        let d = |k: usize| [p[k][0] - p[0][0], p[k][1] - p[0][1], p[k][2] - p[0][2]];
        let (a, b, c) = (d(1), d(2), d(3));
        (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])).abs() / 6.0
    }).sum();
    Some((nodes.len(), tets.len(), vol))
}

/// Our sketch region (metres) from closed curves.
fn region(draw: impl Fn(&mut Sketch)) -> datum_geo::sketch::Region {
    let mut sk = Sketch::new();
    draw(&mut sk);
    regions(&sk).into_iter().find(|r| r.material).unwrap()
}

struct Case {
    name: &'static str,
    old: datum_cad::Cad,
    ours: datum_geo::brep::Solid,
    exact: f64,
}

fn cases() -> Vec<Case> {
    use std::f64::consts::PI;
    let xy = Frame::WORLD;
    let up = |d: f64| json!({"distance": d, "direction": "positive"});
    let rev = json!({"axis": "y", "angle": 360.0});
    vec![
        Case {
            name: "box",
            old: old_solid(&[("sketch.rectangle.two_point", json!({"p0": [0.0, 0.0], "p1": [10.0, 20.0]}))], Some(("solid.extrude", up(30.0)))),
            ours: build::cuboid(&xy, 0.010, 0.020, 0.030, "box1").unwrap(),
            exact: 6000.0,
        },
        Case {
            name: "cylinder",
            old: old_solid(&[("solid.cylinder", json!({"base": [0.0, 0.0, 0.0], "radius": 10.0, "height": 20.0}))], None),
            ours: build::cylinder(&xy, 0.010, 0.020, "cyl1").unwrap(),
            exact: PI * 100.0 * 20.0,
        },
        Case {
            name: "cone",
            old: old_solid(&[("sketch.line", json!({"points": [[0.0, 0.0], [10.0, 0.0], [0.0, 20.0], [0.0, 0.0]]}))], Some(("solid.revolve", rev.clone()))),
            ours: build::revolve_region(&xy, &region(|s| {
                s.line(v2(0.0, 0.0), v2(0.010, 0.0));
                s.line(v2(0.010, 0.0), v2(0.0, 0.020));
                s.line(v2(0.0, 0.020), v2(0.0, 0.0));
            }), v2(0.0, 0.0), v2(0.0, 1.0), "cone1").unwrap(),
            exact: PI * 100.0 * 20.0 / 3.0,
        },
        Case {
            name: "sphere",
            old: old_solid(&[("sketch.arc.center_point", json!({"center": [0.0, 0.0], "start": [0.0, -10.0], "end": [0.0, 10.0]})), ("sketch.line", json!({"points": [[0.0, 10.0], [0.0, -10.0]]}))], Some(("solid.revolve", rev.clone()))),
            ours: build::sphere(&xy, 0.010, "sphere1").unwrap(),
            exact: 4.0 / 3.0 * PI * 1000.0,
        },
        Case {
            name: "torus",
            old: old_solid(&[("sketch.circle.center", json!({"center": [20.0, 0.0], "radius": 5.0}))], Some(("solid.revolve", rev.clone()))),
            ours: build::torus(&xy, 0.020, 0.005, "torus1").unwrap(),
            exact: 2.0 * PI * PI * 20.0 * 25.0,
        },
        Case {
            name: "washer",
            old: old_solid(&[("sketch.rectangle.two_point", json!({"p0": [10.0, 0.0], "p1": [20.0, 5.0]}))], Some(("solid.revolve", rev))),
            ours: build::revolve_region(&xy, &region(|s| {
                let (a, b, c, d) = (v2(0.010, 0.0), v2(0.020, 0.0), v2(0.020, 0.005), v2(0.010, 0.005));
                s.line(a, b);
                s.line(b, c);
                s.line(c, d);
                s.line(d, a);
            }), v2(0.0, 0.0), v2(0.0, 1.0), "washer1").unwrap(),
            exact: PI * (400.0 - 100.0) * 5.0,
        },
    ]
}

#[test]
fn primitives_match_the_old_engine() {
    let dir = std::env::temp_dir().join(format!("datum-brep-engines-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let g = gmsh();
    let mut report = vec![];
    for c in cases() {
        let ours = c.ours.mass().unwrap().volume * 1e9;
        let old = old_volume(&c.old);
        assert!(c.ours.check().is_empty(), "{}: {:?}", c.name, c.ours.check());
        assert!((ours - c.exact).abs() <= 1e-9 * c.exact, "{}: ours {ours} against {}", c.name, c.exact);
        // The old engine's display mesh is within its own chord tolerance of the exact volume.
        assert!((old - c.exact).abs() <= 2e-2 * c.exact, "{}: the old engine's mesh gives {old} against {}", c.name, c.exact);
        let mut line = format!("{:<9} exact {:>10.3} mm³  ours {:>10.3} (err {:.1e})  old engine's display mesh {:>10.3} (err {:.1e})", c.name, c.exact, ours, (ours - c.exact).abs() / c.exact, old, (old - c.exact).abs() / c.exact);
        if let Some(g) = &g {
            let work = dir.join(c.name);
            std::fs::create_dir_all(&work).unwrap();
            let size = 4.0;
            // The old engine is run with a stand-in for Gmsh that keeps a copy of the files it
            // is handed (and its arguments), then runs the real Gmsh.
            let keep = work.join("kept");
            std::fs::create_dir_all(&keep).unwrap();
            let shim = work.join("gmsh-shim.sh");
            std::fs::write(&shim, format!("#!/bin/sh\necho \"$@\" >> '{k}/args.txt'\nfor a in \"$@\"; do if [ -f \"$a\" ]; then cp \"$(dirname \"$a\")\"/* '{k}/'; fi; done\nexec '{g}' \"$@\"\n", k = keep.display(), g = g.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::create_dir_all(work.join("old")).unwrap();
            let old_mesh = c.old.mesh(size, &shim, &work.join("old"));
            let old_step: Vec<PathBuf> = std::fs::read_dir(&keep).unwrap().filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("step") || x.eq_ignore_ascii_case("stp"))).collect();
            let args = std::fs::read_to_string(keep.join("args.txt")).unwrap_or_default();
            if c.name == "box" {
                let files: Vec<String> = std::fs::read_dir(&keep).unwrap().filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned())).collect();
                line += &format!("\n          the old engine runs Gmsh with: {} (files: {})", args.trim().replace(&keep.display().to_string(), "…").replace(&work.display().to_string(), "…"), files.join(", "));
            }
            let ours_step = work.join("ours.step");
            std::fs::write(&ours_step, step::to_step(&c.ours, c.name)).unwrap();
            let topo = |p: &Path| -> String {
                let text = std::fs::read_to_string(p).unwrap_or_default();
                match step::parse(&text) {
                    Ok(m) => {
                        let n = step::census(&m);
                        let k = |s: &str| n.get(s).copied().unwrap_or(0);
                        format!("{} faces, {} edges, {} vertices", k("ADVANCED_FACE"), k("EDGE_CURVE"), k("VERTEX_POINT"))
                    }
                    Err(e) => format!("not read: {e}"),
                }
            };
            let theirs = old_step.first();
            line += &format!("\n          our STEP: {}", topo(&ours_step));
            match mesh_step(g, &ours_step, size) {
                Some((n, e, v)) => line += &format!("; Gmsh {n} nodes, {e} tetrahedra, {v:.3} mm³ (err {:.1e})", (v - c.exact).abs() / c.exact),
                None => line += "; Gmsh failed on it",
            }
            match theirs {
                Some(t) => {
                    let read = match step::read_solids(&std::fs::read_to_string(t).unwrap_or_default()) {
                        Ok(v) if !v.is_empty() => {
                            // Our reader takes the old engine's file whole: valid, and the exact volume.
                            let s = &v[0];
                            let vol = s.mass().map_or(f64::NAN, |m| m.volume * 1e9);
                            assert!(s.check().is_empty() && (vol - c.exact).abs() <= 1e-9 * c.exact, "{}: the old engine's STEP read by ours: {:?}, {vol}", c.name, s.check());
                            format!("read by ours: {} faults, volume {vol:.3} mm³", s.check().len())
                        }
                        Ok(_) => "no solid read by ours".into(),
                        Err(e) => format!("not read by ours: {e}"),
                    };
                    line += &format!("\n          old STEP: {} ({read})", topo(t));
                    let t = &work.join("old.step");
                    let _ = std::fs::copy(old_step.first().unwrap(), t);
                    match mesh_step(g, t, size) {
                        Some((n, e, v)) => line += &format!("; Gmsh {n} nodes, {e} tetrahedra, {v:.3} mm³ (err {:.1e})", (v - c.exact).abs() / c.exact),
                        None => line += "; Gmsh failed on it",
                    }
                }
                None => line += &format!("\n          old STEP: none handed to Gmsh ({})", if old_mesh.is_ok() { "it meshed" } else { "it did not mesh" }),
            }
            let ours_mesh = mesh_step(g, &ours_step, size);
            assert!(ours_mesh.is_some_and(|m| (m.2 - c.exact).abs() <= 0.1 * c.exact), "{}: Gmsh on our STEP file: {ours_mesh:?}", c.name);
        } else {
            line += "\n          Gmsh not found: the STEP files were not meshed";
        }
        report.push(line);
    }
    eprintln!("{}", report.join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
}
