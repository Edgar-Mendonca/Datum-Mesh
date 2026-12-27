//! Writes the corpus solids, modelled with the geometry engine, as .dmesh files for checking the
//! hex mesher in the real window (0.11.4; development, not a test):
//!   cargo run -q -p datum-cad --example hexfiles -- OUTDIR
//! Each solid the mesher meshes is saved meshed in 20-node bricks by it, held at its lowest
//! face (the model's y) and pushed sideways at its highest, in hexahedra; a solid it refuses is
//! saved unmeshed, with Hexahedra chosen, so meshing it in the window shows the reason.

use datum_cad::Cad;
use datum_core::model::{Analysis, Load, LoadKind, Model, Support, SupportKind, Target};
use serde_json::{json, Value};

fn run(c: &mut Cad, id: &str, p: Value) {
    c.run(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"));
}

fn solid(id: &str) -> (Cad, f64) {
    let mut c = Cad::new();
    let sk = |c: &mut Cad, plane: &str| run(c, "sketch.create", json!({ "plane": plane }));
    let size = match id {
        "block" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [100, 20]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 20.0, "direction": "positive"}));
            5.0
        }
        "l" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.line", json!({"points": [[0, 0], [40, 0], [40, 10], [10, 10], [10, 30], [0, 30], [0, 0]]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
            2.5
        }
        "cylinder" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.circle.center", json!({"center": [0, 0], "radius": 10}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 100.0, "direction": "positive"}));
            2.5
        }
        "tube" => {
            sk(&mut c, "XZ");
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [30, -40]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            2.5
        }
        "ring" => {
            sk(&mut c, "XZ");
            run(&mut c, "sketch.line", json!({"points": [[20, 0], [30, -5], [30, -45], [20, -40], [20, 0]]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            2.5
        }
        "qring" => {
            sk(&mut c, "XZ");
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [20, 0], "p1": [40, -15]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 90}));
            4.0
        }
        "elbow" => {
            sk(&mut c, "XZ");
            run(&mut c, "sketch.circle.center", json!({"center": [300, 0], "radius": 60}));
            run(&mut c, "sketch.circle.center", json!({"center": [300, 0], "radius": 50}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 90, "profiles": [{"point": [355, 0]}]}));
            10.0
        }
        "plate" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [80, 50]}));
            run(&mut c, "sketch.circle.center", json!({"center": [55, 25], "radius": 10}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
            4.0
        }
        "steps" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.line", json!({"points": [[0, 0], [60, 0], [60, 10], [40, 10], [40, 25], [20, 25], [20, 10], [0, 10], [0, 0]]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 30.0, "direction": "positive"}));
            5.0
        }
        "cone" => {
            sk(&mut c, "XZ");
            run(&mut c, "sketch.line", json!({"points": [[0, 0], [20, 0], [0, -40], [0, 0]]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.revolve", json!({"axis": "y", "angle": 360}));
            4.0
        }
        "stack" => {
            sk(&mut c, "XY");
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [0, 0], "p1": [40, 40]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive"}));
            run(&mut c, "sketch.create", json!({"plane": {"origin": [0, 0, 10], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}}));
            run(&mut c, "sketch.rectangle.two_point", json!({"p0": [10, 10], "p1": [30, 30]}));
            run(&mut c, "sketch.finish", json!({}));
            run(&mut c, "solid.extrude", json!({"distance": 10.0, "direction": "positive", "operation": "join"}));
            5.0
        }
        _ => panic!("no solid {id}"),
    };
    (c, size)
}

fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "hexfiles".into()));
    std::fs::create_dir_all(&out).expect("folder");
    for id in ["block", "l", "cylinder", "tube", "ring", "qring", "elbow", "plate", "steps", "cone", "stack"] {
        let (c, size) = solid(id);
        let mut m = Model::new(Analysis::Solid);
        m.name = format!("Hex corpus: {id}");
        m.mesh.hex = true;
        m.mesh.size = size * 1e-3;
        match c.mesh_hex(size, &m.mesh) {
            Ok((ms, _)) => {
                // Held at the lowest face along y, pushed along x at the highest.
                let ys: Vec<(usize, f64)> = (0..ms.faces.len()).map(|f| (f, ms.face_centre(f)[1])).collect();
                let lo = ys.iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0).unwrap_or(0);
                let hi = ys.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0).unwrap_or(0);
                eprintln!("{id}: {} bricks ({})", ms.tets.len(), ms.method);
                let mut v = ms;
                v.material = m.materials[0].id;
                m.volume = Some(Box::new(v));
                m.supports.push(Support { id: 100, at: Target::Face { face: lo as u32 }, kind: SupportKind::Fixed });
                m.loads.push(Load { case: 0, id: 101, at: Target::Face { face: hi as u32 }, kind: LoadKind::Traction { fx: 1000.0, fy: 0.0, fz: 0.0, total: true } });
                m.next = 102;
            }
            Err(e) => eprintln!("{id}: refused: {e}"),
        }
        let mut o: serde_json::Map<String, Value> = serde_json::from_str(&datum_core::model::to_json(&m)).expect("model");
        o.insert("geometry".into(), c.to_json().expect("geometry"));
        std::fs::write(out.join(format!("{id}.dmesh")), serde_json::to_string_pretty(&Value::Object(o)).expect("json")).expect("write");
    }
}
