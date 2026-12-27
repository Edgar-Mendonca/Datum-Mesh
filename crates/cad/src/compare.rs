//! Datum Mesh's bricks side by side with Gmsh's meshes (0.11.5), run by hand because it needs
//! Gmsh: `cargo test -p datum-cad --release gmsh_side_by_side -- --ignored` writes
//! `docs/verification/gmsh.md`. Gmsh is GPL and only ever runs as a separate program.
//!
//! Each solid of the hex mesher's corpus, made by the geometry engine, is meshed three ways in
//! both orders: our hexahedra, Gmsh's transfinite hexahedra (or its refusal), and Gmsh's
//! tetrahedra; then four solves with known answers are meshed at several sizes by each, and
//! each mesh's error is set against its number of equations.

#[cfg(test)]
mod tests {
    use crate::examples::{place, Pick, Put, Setup};
    use crate::Cad;
    use datum_core::model::{Analysis, LoadKind, Model, SupportKind};
    use datum_core::solids::quality;
    use datum_core::solids::tet::TetMesh;
    use serde_json::{json, Value};
    use std::fmt::Write;
    use std::time::Instant;

    fn run(c: &mut Cad, id: &str, p: Value) {
        c.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
    fn sketch(c: &mut Cad, plane: &str, f: impl FnOnce(&mut Cad)) {
        run(c, "sketch.create", json!({ "plane": plane }));
        f(c);
        run(c, "sketch.finish", json!({}));
    }
    fn extrude(c: &mut Cad, d: f64) {
        run(c, "solid.extrude", json!({"distance": d, "direction": "positive"}));
    }

    /// The corpus's solids, made by the geometry engine: id, what, the element size (mm).
    fn solid(id: &str) -> Cad {
        let mut c = Cad::new();
        match id {
            "cube" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [20, 20]})));
                extrude(&mut c, 20.0);
            }
            "block" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]})));
                extrude(&mut c, 20.0);
            }
            "l" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 10], [10, 10], [10, 30], [0, 30], [0, 0]]})));
                extrude(&mut c, 10.0);
            }
            "qring" => {
                sketch(&mut c, "XZ", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [40, -15]})));
                run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 90}));
            }
            "cylinder" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 10})));
                extrude(&mut c, 100.0);
            }
            "rod" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.circle.center", json!({"center": [0, 0], "radius": 5})));
                extrude(&mut c, 200.0);
            }
            "tube" => {
                sketch(&mut c, "XZ", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [30, 40]})));
                run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            }
            "ring" => {
                sketch(&mut c, "XZ", |c| run(c, "sketch.line", json!({"points": [[20, 0], [30, -5], [30, -45], [20, -40], [20, 0]]})));
                run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            }
            "elbow" => {
                sketch(&mut c, "XZ", |c| {
                    run(c, "sketch.circle.center", json!({"center": [300, 0], "radius": 60}));
                    run(c, "sketch.circle.center", json!({"center": [300, 0], "radius": 50}));
                });
                run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 90, "profiles": [{"point": [355, 0]}]}));
            }
            "steps" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 10], [40, 10], [40, 25], [20, 25], [20, 10], [0, 10], [0, 0]]})));
                extrude(&mut c, 30.0);
            }
            "plate" => {
                sketch(&mut c, "XY", |c| {
                    run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]}));
                    run(c, "sketch.circle.center", json!({"center": [55, 25], "radius": 10}));
                });
                extrude(&mut c, 10.0);
            }
            "cone" => {
                sketch(&mut c, "XZ", |c| run(c, "sketch.line", json!({"points": [[0, 0], [20, 0], [0, -40], [0, 0]]})));
                run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            }
            "stack" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 40]})));
                extrude(&mut c, 10.0);
                run(&mut c, "sketch.create", json!({"plane": {"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}));
                run(&mut c, "sketch.rectangle.two_point", json!({"p0": [10, 10], "p1": [30, 30]}));
                run(&mut c, "sketch.finish", json!({}));
                run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "join"}));
            }
            "triangle" => {
                sketch(&mut c, "XY", |c| run(c, "sketch.line", json!({"points": [[0, 0], [30, 0], [0, 20], [0, 0]]})));
                extrude(&mut c, 10.0);
            }
            _ => panic!("{id}"),
        }
        c
    }

    const SOLIDS: [(&str, &str, f64); 13] = [
        ("cube", "Cube 20 mm", 5.0),
        ("block", "Block 100 × 20 × 20 mm", 5.0),
        ("l", "L 40 × 30 mm, 10 wide, 10 thick", 2.5),
        ("qring", "Quarter ring, radii 20 and 40 mm, 15 thick", 4.0),
        ("cylinder", "Cylinder Ø20 × 100 mm", 2.5),
        ("tube", "Tube, radii 20 and 30 mm, 40 tall (full revolve)", 2.5),
        ("ring", "Ring with cone-shaped ends (full revolve)", 2.5),
        ("elbow", "90° pipe elbow, Ø120 × 10 mm wall, bend radius 300", 10.0),
        ("steps", "A box on a box the full depth (T outline)", 5.0),
        ("plate", "Plate 80 × 50 × 10 mm with a Ø20 hole", 4.0),
        ("cone", "Cone Ø40 × 40 mm", 4.0),
        ("stack", "A box on a smaller box, narrower both ways", 5.0),
        ("triangle", "Triangular prism", 4.0),
    ];

    #[derive(Clone, Copy, PartialEq)]
    enum Mesher {
        Ours,
        GmshHex,
        GmshTet,
    }
    impl Mesher {
        fn name(self) -> &'static str {
            match self {
                Mesher::Ours => "Datum Mesh bricks",
                Mesher::GmshHex => "Gmsh transfinite bricks",
                Mesher::GmshTet => "Gmsh tetrahedra",
            }
        }
    }

    /// One mesh, timed (s).
    fn mesh(c: &Cad, m: Mesher, size: f64, order: u8, gmsh: &std::path::Path, work: &std::path::Path) -> (Result<TetMesh, String>, f64) {
        let t0 = Instant::now();
        let r = match m {
            Mesher::Ours => {
                let s = datum_core::model::MeshSettings { hex: true, order, ..Default::default() };
                c.mesh_hex(size, &s).map(|x| x.0)
            }
            Mesher::GmshHex => c.mesh_as(size, &[], true, true, order, gmsh, work),
            Mesher::GmshTet => c.mesh_as(size, &[], true, false, order, gmsh, work),
        };
        (r, t0.elapsed().as_secs_f64())
    }

    /// A refusal shortened to its first sentence.
    fn short(e: &str) -> String {
        let s = e.split(". ").next().unwrap_or(e).trim_end_matches('.');
        let mut out = String::new();
        for w in s.split(' ') {
            if out.chars().count() + w.chars().count() > 150 {
                out.push_str(" …");
                break;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(w);
        }
        out.replace('|', "/")
    }

    fn quality_cells(ms: &TetMesh) -> String {
        let q = quality::report(ms);
        let (sj, asp) = (&q.metrics[0], &q.metrics[1]);
        format!("{} | {} | {:.3} | {:.3} | {:.2} | {:.2} | {}", ms.tets.len(), ms.nodes.len(), sj.min, sj.mean, asp.mean, asp.max, q.volume_error.map(|e| format!("{:.1e}", e.abs())).unwrap_or_else(|| "—".into()))
    }

    /// A solve with a known answer: the solid, its supports and loads, the answer, and how the
    /// mesh's answer is read.
    struct Case {
        name: &'static str,
        known: &'static str,
        build: fn() -> (Cad, Setup),
        want: fn(&Model) -> f64,
        got: fn(&Model) -> Result<(f64, usize), String>,
        unit: &'static str,
        sizes: &'static [f64],
        /// The two errors the summary counts equations to.
        tols: [f64; 2],
        /// What to say about the known answer, if anything.
        note: &'static str,
    }

    fn setup(places: Vec<(Pick, Put)>) -> Setup {
        let mut m = Model::new(Analysis::Solid);
        m.materials = vec![datum_core::materials::get("steel-1020").unwrap().to_material(1)];
        Setup { model: m, places, size: 0.0 }
    }

    fn static_solve(m: &Model) -> Result<datum_core::solid::SolidResults, String> {
        match datum_core::solve_for(m, None)? {
            datum_core::Results::Solid(r) => {
                if r.imbalance > 1e-6 {
                    return Err(format!("out of balance by {:e}", r.imbalance));
                }
                Ok(r)
            }
            _ => Err("not a solid's results".into()),
        }
    }

    fn cases() -> Vec<Case> {
        vec![
            Case {
                name: "Cantilever 100 × 20 × 20 mm, fixed at one end, 1 kN across the other",
                known: "Timoshenko beam: PL³/3EI + PL/(κGA), κ = 5/6",
                build: || (solid("block"), setup(vec![(Pick::Plane(0, 0.0), Put::Support(SupportKind::Fixed)), (Pick::Plane(0, 0.1), Put::Load(LoadKind::Traction { fx: 0.0, fy: -1000.0, fz: 0.0, total: true }))])),
                want: |m| {
                    let (e, nu, l, h) = (m.materials[0].e, m.materials[0].nu, 0.1f64, 0.02f64);
                    1000.0 * l.powi(3) / (3.0 * e * h.powi(4) / 12.0) + 1000.0 * l / (5.0 / 6.0 * e / (2.0 * (1.0 + nu)) * h * h)
                },
                got: |m| static_solve(m).map(|r| (-r.volume.disp.iter().map(|u| u[1]).fold(f64::INFINITY, f64::min), r.stats.equations)),
                unit: "m",
                sizes: &[10.0, 5.0, 3.3, 2.5],
                tols: [2e-2, 1.3e-2],
                note: "The beam formula leaves out what the fixed end does in 3D (it holds the section from narrowing as it bends there, so the solid is a little stiffer): every mesher's finest meshes agree with each other far better than with the formula, so its error cannot fall much under about 1.3 % on this short cantilever (L/h = 5), and the summary counts to 2 % and 1.3 %.",
            },
            Case {
                name: "Thick cylinder quarter, radii 20 and 40 mm, 15 thick, 10 MPa inside, plane strain",
                known: "Lamé: u(a) = (1+ν) a p [(1−2ν) a² + b²] / [E (b² − a²)]",
                build: || {
                    let sym = |a, v| (Pick::Plane(a, v), Put::Support(SupportKind::Symmetry));
                    (solid("qring"), setup(vec![sym(0, 0.0), sym(2, 0.0), sym(1, 0.0), sym(1, 0.015), (Pick::RadiusY(0.02), Put::Load(LoadKind::Pressure { p: 10e6 }))]))
                },
                want: |m| {
                    let (e, nu, a, b, p) = (m.materials[0].e, m.materials[0].nu, 0.02f64, 0.04f64, 10e6);
                    (1.0 + nu) * a * p / e * ((1.0 - 2.0 * nu) * a * a + b * b) / (b * b - a * a)
                },
                got: |m| {
                    static_solve(m).map(|r| {
                        let u = r.volume.nodes.iter().zip(&r.volume.disp).filter(|(p, _)| ((p[0] * p[0] + p[2] * p[2]).sqrt() - 0.02).abs() < 1e-6).map(|(p, u)| (p[0] * u[0] + p[2] * u[2]) / 0.02).fold(0.0, f64::max);
                        (u, r.stats.equations)
                    })
                },
                unit: "m",
                sizes: &[8.0, 4.0, 2.0],
                tols: [1e-2, 1e-3],
                note: "",
            },
            Case {
                name: "Steel rod Ø10 × 200 mm fixed at one end: first natural frequency",
                known: "Euler–Bernoulli cantilever: (1.8751²/2πL²)√(EI/ρA)",
                build: || (solid("rod"), setup(vec![(Pick::Plane(1, 0.0), Put::Support(SupportKind::Fixed))])),
                want: |m| {
                    let (e, rho, r, l) = (m.materials[0].e, m.materials[0].rho, 0.005f64, 0.2f64);
                    1.875_104_068_7f64.powi(2) / (2.0 * std::f64::consts::PI * l * l) * (e * r * r / 4.0 / rho).sqrt()
                },
                got: |m| {
                    let ms = m.volume.as_ref().ok_or("no mesh")?;
                    let held: std::collections::BTreeSet<usize> = ms.nodes.iter().enumerate().filter(|(_, p)| p[1].abs() < 1e-9).map(|(i, _)| i).collect();
                    let md = datum_core::solids::tet::modes(m, 3)?;
                    Ok((md.modes[0].f, 3 * (ms.nodes.len() - held.len())))
                },
                unit: "Hz",
                sizes: &[5.0, 2.5, 1.7],
                tols: [1e-2, 1e-3],
                note: "",
            },
            Case {
                name: "The brick tube example: steel tube Ø60 × 10 mm wall, 200 tall, fixed at its base, 2 kN sideways at the top",
                known: "Timoshenko beam with Cowper's (1966) shear coefficient of a thick tube",
                build: || crate::examples::build("m-tubehex").unwrap(),
                want: |m| {
                    let (mt, l, ro, ri) = (&m.materials[0], 0.2f64, 0.03f64, 0.02f64);
                    let i = std::f64::consts::PI / 4.0 * (ro.powi(4) - ri.powi(4));
                    let a = std::f64::consts::PI * (ro * ro - ri * ri);
                    let (nu, k) = (mt.nu, ri / ro);
                    let kappa = 6.0 * (1.0 + nu) * (1.0 + k * k).powi(2) / ((7.0 + 6.0 * nu) * (1.0 + k * k).powi(2) + (20.0 + 12.0 * nu) * k * k);
                    2000.0 * l.powi(3) / (3.0 * mt.e * i) + 2000.0 * l / (kappa * mt.e / (2.0 * (1.0 + nu)) * a)
                },
                got: |m| static_solve(m).map(|r| (r.volume.disp.iter().map(|u| u[0]).fold(0.0, f64::max), r.stats.equations)),
                unit: "m",
                sizes: &[10.0, 5.0, 3.3],
                tols: [1e-2, 1e-3],
                note: "",
            },
        ]
    }

    /// A mesh's elements, nodes and equations, smallest scaled Jacobian, time to mesh and to
    /// solve (s), and its answer.
    type Line = (usize, usize, usize, f64, f64, f64, f64);

    /// One solve's line: the mesher, order, size, mesh, timing, answer, error and equations.
    struct Solved {
        mesher: Mesher,
        order: u8,
        size: f64,
        out: Result<Line, String>,
    }

    #[test]
    #[ignore]
    fn gmsh_side_by_side() {
        let Some(g) = crate::tests::gmsh() else { panic!("Gmsh is needed: set DATUM_GMSH or put gmsh on the path") };
        let version = std::process::Command::new(&g).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string() + String::from_utf8_lossy(&o.stderr).trim()).unwrap_or_default();
        let work = std::env::temp_dir().join(format!("datum-cad-compare-{}", std::process::id()));
        let mut md = String::new();
        let _ = writeln!(md, "# Datum Mesh's bricks side by side with Gmsh's meshes\n");
        let core = include_str!("../../core/Cargo.toml").lines().find_map(|l| l.strip_prefix("version = \"")).map(|v| v.trim_end_matches('"').to_string()).unwrap_or_default();
        let _ = writeln!(md, "Datum Mesh {core}'s own hex mesher (mapped and swept bricks) against Gmsh {version}, an open mesher run as a separate program: its transfinite hexahedra (two passes, for solids that are blocks of six four-sided faces) and its tetrahedra. Each solid of the hex mesher's corpus is made by the geometry engine and meshed in both orders at the corpus's element size; then four problems with known answers are meshed at several sizes by each and solved by Datum Mesh. Written by `cargo test -p datum-cad --release gmsh_side_by_side -- --ignored` (`crates/cad/src/compare.rs`). Times are wall-clock on the machine that wrote the record (meshing includes writing the solids out and reading the mesh back; Gmsh's includes starting the program) and will differ elsewhere. SI units.\n");
        // 1. The corpus.
        let _ = writeln!(md, "## The corpus, meshed three ways\n");
        let _ = writeln!(md, "Scaled Jacobian (SJ): 1 for a perfect element, at corner nodes. Aspect: the longest edge over the shortest of each element. Volume error: the mesh's volume against the solid's exact one. A refusal is the mesher's own reason, shortened.\n");
        let _ = writeln!(md, "| Solid | Order | Mesher | Elements | Nodes | SJ smallest | SJ mean | Aspect mean | Aspect largest | Volume error | Time (s) |");
        let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
        let mut maps = vec![];
        for (id, what, size) in SOLIDS {
            let c = solid(id);
            for order in [1u8, 2] {
                for m in [Mesher::Ours, Mesher::GmshHex, Mesher::GmshTet] {
                    let (r, t) = mesh(&c, m, size, order, &g, &work);
                    let cells = match &r {
                        Ok(ms) => format!("{} | {t:.2}", quality_cells(ms)),
                        Err(e) => format!("refused: {} | | | | | | | ", short(e)),
                    };
                    if m != Mesher::GmshTet && order == 2 {
                        maps.push((id, m, r.is_ok()));
                    }
                    let _ = writeln!(md, "| {what} | {} | {} | {cells} |", if order == 2 { "quadratic" } else { "linear" }, m.name());
                    eprintln!("{id} {order} {}: {}", m.name(), r.as_ref().map(|x| x.tets.len().to_string()).unwrap_or_else(|e| short(e)));
                }
            }
        }
        let ours: Vec<&str> = maps.iter().filter(|x| x.1 == Mesher::Ours && x.2).map(|x| x.0).collect();
        let theirs: Vec<&str> = maps.iter().filter(|x| x.1 == Mesher::GmshHex && x.2).map(|x| x.0).collect();
        let _ = writeln!(md, "\nIn bricks, Datum Mesh's mesher meshed {} of the 13 solids ({}); Gmsh's transfinite mapping meshed {} ({}). Gmsh meshed every solid in tetrahedra.\n", ours.len(), ours.join(", "), theirs.len(), theirs.join(", "));
        // 2. Known answers.
        let _ = writeln!(md, "## Known answers against the number of equations\n");
        let _ = writeln!(md, "Each problem meshed by each mesher at each element size (mm), solved by Datum Mesh. Equations: the unknowns solved for, after the supports. Error: the answer's difference from the known one, over the known one.\n");
        let mut summary = String::new();
        for case in cases() {
            let (c0, s0) = (case.build)();
            let want = (case.want)(&s0.model);
            let _ = c0;
            let _ = writeln!(md, "### {}\n\nKnown answer: {} = {want:.6e} {}.{}\n", case.name, case.known, case.unit, if case.note.is_empty() { String::new() } else { format!(" {}", case.note) });
            let _ = writeln!(md, "| Mesher | Order | Size (mm) | Elements | Nodes | Equations | SJ smallest | Mesh (s) | Solve (s) | Answer | Error |");
            let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
            let mut rows: Vec<Solved> = vec![];
            for m in [Mesher::Ours, Mesher::GmshHex, Mesher::GmshTet] {
                for order in [1u8, 2] {
                    for &size in case.sizes {
                        let (c, s) = (case.build)();
                        let (r, tm) = mesh(&c, m, size, order, &g, &work);
                        let out = r.and_then(|ms| {
                            let (el, nn, sj) = (ms.tets.len(), ms.nodes.len(), quality::report(&ms).metrics[0].min);
                            let model = place(&s, ms)?;
                            let t0 = Instant::now();
                            let (ans, eq) = (case.got)(&model)?;
                            Ok((el, nn, eq, sj, tm, t0.elapsed().as_secs_f64(), ans))
                        });
                        let refused = out.is_err();
                        rows.push(Solved { mesher: m, order, size, out });
                        if refused && m == Mesher::GmshHex {
                            break;
                        }
                    }
                }
            }
            for r in &rows {
                let o = if r.order == 2 { "quadratic" } else { "linear" };
                match &r.out {
                    Ok((el, nn, eq, sj, tm, ts, ans)) => {
                        let _ = writeln!(md, "| {} | {o} | {} | {el} | {nn} | {eq} | {sj:.3} | {tm:.2} | {ts:.2} | {ans:.6e} | {:.2e} |", r.mesher.name(), r.size, ((ans - want) / want).abs());
                    }
                    Err(e) => {
                        let _ = writeln!(md, "| {} | {o} | {} | refused: {} | | | | | | | | |", r.mesher.name(), r.size, short(e));
                    }
                }
            }
            // The fewest equations each reached 1 % and 0.1 % with, and the error each had at
            // the largest count of equations under our quadratic bricks' middle mesh.
            let _ = writeln!(summary, "| {} |", case.name);
            for tol in case.tols {
                let mut cells = vec![];
                for m in [Mesher::Ours, Mesher::GmshHex, Mesher::GmshTet] {
                    for order in [1u8, 2] {
                        let best = rows.iter().filter(|r| r.mesher == m && r.order == order).filter_map(|r| r.out.as_ref().ok()).filter(|o| ((o.6 - want) / want).abs() <= tol).map(|o| o.2).min();
                        cells.push(best.map(|n| n.to_string()).unwrap_or_else(|| "not reached".into()));
                    }
                }
                let _ = writeln!(summary, "| … within {:.1} % | {} |", tol * 100.0, cells.join(" | "));
            }
            let _ = writeln!(md);
        }
        let _ = writeln!(md, "## Fewest equations to reach the known answer\n");
        let _ = writeln!(md, "For each problem, the fewest equations with which each mesher and order came within the error shown of the known answer (1 % and 0.1 %; for the cantilever 2 % and 1.3 %, as said above), among the meshes above (\"not reached\": none of its meshes did; \"refused\" rows count as not reached).\n");
        let _ = writeln!(md, "| Problem | Datum bricks, 8-node | Datum bricks, 20-node | Gmsh bricks, 8-node | Gmsh bricks, 20-node | Gmsh tetrahedra, 4-node | Gmsh tetrahedra, 10-node |");
        let _ = writeln!(md, "| --- | --- | --- | --- | --- | --- | --- |");
        md.push_str(&summary.replace("| Cantilever", "| **Cantilever").replace("| Thick", "| **Thick").replace("| Steel rod", "| **Steel rod").replace("| The brick", "| **The brick").lines().map(|l| if l.starts_with("| **") { format!("{}** | | | | | | |", l.trim_end_matches(" |")) } else { l.to_string() }).collect::<Vec<_>>().join("\n"));
        let _ = writeln!(md, "\n\nNot compared here: stresses, nonlinear and contact solves (bricks are solved linearly in this release), meshes of several solids at once, and meshing time at scale.");
        let _ = std::fs::remove_dir_all(&work);
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/verification/gmsh.md"), &md).unwrap();
        eprintln!("{md}");
    }
}
