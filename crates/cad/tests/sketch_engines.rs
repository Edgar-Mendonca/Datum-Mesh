//! The difference tests of docs/PLAN-GEOMETRY.md for the sketcher (stage G2): the same window
//! command scripts run through the geometry engine the window uses today (`Cad::run`, read only
//! through its public JSON) and through our own (`datum_geo::sketch::adapter`), and the sketches
//! compared: the curves (kind, ends, centres and radii), the points, the degrees of freedom,
//! the constraint and dimension marks, the status and the closed regions (count, areas,
//! material), to 10⁻⁶ mm. A reference like "#C3" is the third curve of the sketch in that
//! engine, "#C3.end" its end point, "#K2" its second mark, so the scripts do not depend on how
//! each engine names things.

use datum_geo::sketch::adapter::Session;
use serde_json::{json, Value};

const TOL: f64 = 1e-6;

trait Engine {
    fn run(&mut self, id: &str, p: &Value) -> Result<Value, String>;
    fn sketch(&self) -> Value;
}
impl Engine for datum_cad::Cad {
    fn run(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        datum_cad::Cad::run(self, id, p)
    }
    fn sketch(&self) -> Value {
        let s = serde_json::to_value(self.scene().unwrap()).unwrap();
        active(&s)
    }
}
impl Engine for Session {
    fn run(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        Session::run(self, id, p)
    }
    fn sketch(&self) -> Value {
        active(&self.scene())
    }
}
fn active(s: &Value) -> Value {
    let sk = s["sketches"].as_array().cloned().unwrap_or_default();
    sk.iter().find(|k| k["id"] == s["active"]).or(sk.last()).cloned().unwrap_or(Value::Null)
}

/// "#C3", "#C3.end", "#P2", "#K1" in a command's parameters, as that engine names them.
fn resolve(v: &Value, sk: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('#') => {
            let (head, role) = s[1..].split_once('.').map(|(a, b)| (a, Some(b))).unwrap_or((&s[1..], None));
            let (kind, n) = head.split_at(1);
            let i: usize = n.parse::<usize>().unwrap() - 1;
            let list = match kind {
                "C" => &sk["curves"],
                "P" => &sk["points"],
                _ => &sk["marks"],
            };
            let item = &list[i];
            match role {
                Some(r) => item[r].clone(),
                None => item["id"].clone(),
            }
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| resolve(x, sk)).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), resolve(x, sk))).collect()),
        o => o.clone(),
    }
}

fn p2(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN)]
}
fn far(a: [f64; 2], b: [f64; 2]) -> bool {
    !((a[0] - b[0]).abs() <= TOL * (1.0 + a[0].abs()) && (a[1] - b[1]).abs() <= TOL * (1.0 + a[1].abs()))
}
fn point_at(sk: &Value, id: &Value) -> Option<[f64; 2]> {
    sk["points"].as_array()?.iter().find(|p| p["id"] == *id).map(|p| p2(&p["at"]))
}

/// What differs between the two sketches (empty: the same).
fn differences(old: &Value, ours: &Value) -> Vec<String> {
    let mut d = vec![];
    let (oc, uc) = (old["curves"].as_array().cloned().unwrap_or_default(), ours["curves"].as_array().cloned().unwrap_or_default());
    if oc.len() != uc.len() {
        d.push(format!("{} curves against {}", uc.len(), oc.len()));
    }
    for (k, (o, u)) in oc.iter().zip(&uc).enumerate() {
        if o["kind"] != u["kind"] || o["construction"] != u["construction"] {
            d.push(format!("curve {}: {} {} against {} {}", k + 1, u["kind"], u["construction"], o["kind"], o["construction"]));
            continue;
        }
        let ends = |c: &Value| {
            let p = c["pts"].as_array().unwrap();
            (p2(&p[0]), p2(&p[p.len() - 1]))
        };
        let ((o0, o1), (u0, u1)) = (ends(o), ends(u));
        if far(o0, u0) || far(o1, u1) {
            d.push(format!("curve {} ({}): ends {:?} {:?} against {:?} {:?}", k + 1, o["kind"], u0, u1, o0, o1));
        }
        if !o["center"].is_null() {
            let (Some(oc), Some(uc)) = (point_at(old, &o["center"]), point_at(ours, &u["center"])) else {
                d.push(format!("curve {}: centre missing", k + 1));
                continue;
            };
            if far(oc, uc) {
                d.push(format!("curve {}: centre {uc:?} against {oc:?}", k + 1));
            }
        }
        if o["fixed"] != u["fixed"] {
            d.push(format!("curve {}: fixed {} against {}", k + 1, u["fixed"], o["fixed"]));
        }
    }
    // Points as a set of places.
    let places = |s: &Value| -> Vec<([f64; 2], bool)> { s["points"].as_array().map(|a| a.iter().map(|p| (p2(&p["at"]), p["fixed"].as_bool().unwrap_or(false))).collect()).unwrap_or_default() };
    let (op, up) = (places(old), places(ours));
    if op.len() != up.len() {
        d.push(format!("{} points against {}", up.len(), op.len()));
    } else {
        let mut left = up.clone();
        for (q, f) in &op {
            if let Some(i) = left.iter().position(|(r, g)| !far(*q, *r) && f == g) {
                left.remove(i);
            } else {
                d.push(format!("no point at {q:?} (fixed {f})"));
            }
        }
    }
    for k in ["dof", "status", "profiles"] {
        if old[k] != ours[k] {
            d.push(format!("{k} {} against {}", ours[k], old[k]));
        }
    }
    // Marks by name and value, as sets.
    let marks = |s: &Value| -> Vec<String> {
        let mut v: Vec<String> = s["marks"].as_array().map(|a| a.iter().map(|m| format!("{}={}{}{}", m["name"].as_str().unwrap_or(""), m["value"].as_f64().map(|x| format!("{x:.6}")).unwrap_or_default(), if m["driven"].as_bool() == Some(true) { " driven" } else { "" }, if m["redundant"].as_bool() == Some(true) { " redundant" } else { "" })).collect()).unwrap_or_default();
        v.sort();
        v
    };
    let (om, um) = (marks(old), marks(ours));
    if om != um {
        d.push(format!("marks {um:?} against {om:?}"));
    }
    // Regions by area and material, as sets.
    let regs = |s: &Value| -> Vec<(i64, bool, usize)> {
        let mut v: Vec<(i64, bool, usize)> = s["regions"].as_array().map(|a| a.iter().map(|r| ((r["area"].as_f64().unwrap_or(0.0) * 1e4).round() as i64, r["material"].as_bool().unwrap_or(false), r["holes"].as_array().map_or(0, |h| h.len()))).collect()).unwrap_or_default();
        v.sort();
        v
    };
    let (or, ur) = (regs(old), regs(ours));
    if or.len() != ur.len() || or.iter().zip(&ur).any(|(a, b)| (a.0 - b.0).abs() > 2 || a.1 != b.1 || a.2 != b.2) {
        d.push(format!("regions {ur:?} against {or:?} (area × 10⁴ mm², material, holes)"));
    }
    d
}

/// Runs a script through both engines; per command, what differed (a refusal by both is the
/// same; by one only, a difference).
fn compare(script: &[(&str, Value)]) -> Vec<(String, Vec<String>)> {
    let mut old = datum_cad::Cad::new();
    let mut ours = Session::new();
    let mut out = vec![];
    for (id, p) in script {
        let (po, pu) = (resolve(p, &Engine::sketch(&old)), resolve(p, &Engine::sketch(&ours)));
        let (ro, ru) = (Engine::run(&mut old, id, &po), Engine::run(&mut ours, id, &pu));
        let mut d = match (&ro, &ru) {
            (Ok(_), Ok(_)) | (Err(_), Err(_)) => vec![],
            (Ok(_), Err(e)) => vec![format!("ours refused: {e}")],
            (Err(e), Ok(_)) => vec![format!("ours accepted what the other refused: {e}")],
        };
        if *id != "sketch.create" {
            d.extend(differences(&Engine::sketch(&old), &Engine::sketch(&ours)));
        }
        out.push((id.to_string(), d));
    }
    out
}

fn xy() -> (&'static str, Value) {
    ("sketch.create", json!({"plane": "XY"}))
}

/// The scripts: (name, commands).
fn scripts() -> Vec<(&'static str, Vec<(&'static str, Value)>)> {
    vec![
        ("lines, inferred level and upright, dimensions, fix, refusals", vec![xy(),
            ("sketch.line", json!({"points": [[10.0, 10.0], [40.0, 10.0], [40.0, 30.0]], "infer": true})),
            ("sketch.dimension", json!({"entities": ["#C1"], "value": 50.0})),
            ("sketch.dimension", json!({"entities": ["#C2"], "type": "vertical", "value": 25.0})),
            ("sketch.constraint.fix", json!({"entity": "#C1.start"})),
            ("sketch.dimension", json!({"entities": ["#C1", "#C2"], "type": "angle"})),
            ("sketch.dimension", json!({"entities": ["#C1.start", "#C2.end"], "value": 10.0})),
            ("sketch.dimension", json!({"entities": ["#C1.start", "#C2.end"], "driven": true})),
        ]),
        ("rectangle at the origin with a hole", vec![xy(),
            ("sketch.rectangle.two_point", json!({"p0": [0.0, 0.0], "p1": [40.0, 20.0]})),
            ("sketch.circle.center", json!({"center": [20.0, 10.0], "radius": 5.0})),
            ("sketch.dimension", json!({"entities": ["#C5"]})),
            ("sketch.dimension", json!({"entities": ["#C1"], "value": 60.0})),
            ("sketch.dimension", json!({"entities": ["#C2"], "value": 30.0})),
        ]),
        ("fillet and chamfer", vec![xy(),
            ("sketch.rectangle.two_point", json!({"p0": [10.0, 10.0], "p1": [50.0, 30.0]})),
            ("sketch.fillet", json!({"a": "#C1", "b": "#C2", "radius": 5.0})),
            ("sketch.chamfer.equal_distance", json!({"a": "#C3", "b": "#C4", "distance": 4.0})),
            ("sketch.fillet", json!({"a": "#C3", "b": "#C2", "radius": 50.0})),
        ]),
        ("trim, extend, offset", vec![xy(),
            ("sketch.line", json!({"points": [[0.0, 10.0], [50.0, 10.0]]})),
            ("sketch.line", json!({"points": [[20.0, 0.0], [20.0, 30.0]]})),
            ("sketch.line", json!({"points": [[0.0, -20.0], [50.0, -20.0]]})),
            ("sketch.trim", json!({"curve": "#C1", "at": [5.0, 10.0]})),
            ("sketch.extend", json!({"curve": "#C2", "at": [20.0, 1.0]})),
            ("sketch.offset", json!({"curves": ["#C2"], "distance": 3.0, "side": [25.0, 15.0]})),
        ]),
        ("circles, equal, arcs, tangent arc, reference, delete", vec![xy(),
            ("sketch.circle.center", json!({"center": [10.0, 10.0], "radius": 5.0})),
            ("sketch.dimension", json!({"entities": ["#C1"]})),
            ("sketch.circle.three_point", json!({"p0": [30.0, 0.0], "p1": [40.0, 10.0], "p2": [30.0, 20.0]})),
            ("sketch.circle.two_point", json!({"p0": [50.0, 0.0], "p1": [56.0, 0.0]})),
            ("sketch.constraint.equal", json!({"a": "#C1", "b": "#C2"})),
            ("sketch.arc.center_point", json!({"center": [60.0, 0.0], "start": [70.0, 0.0], "end": [60.0, 10.0]})),
            ("sketch.arc.tangent", json!({"start": "#C4.end", "end": [40.0, 30.0], "curve": "#C4"})),
            ("sketch.arc.three_point", json!({"start": [100.0, 0.0], "end": [120.0, 0.0], "through": [110.0, 10.0]})),
            ("sketch.toggle_driven", json!({"constraint": "#K1"})),
            ("sketch.delete", json!({"entities": ["#C2"]})),
        ]),
        ("polygons, slots, ellipse, spline", vec![xy(),
            ("sketch.polygon.inscribed", json!({"center": [0.0, 0.0], "radius": 10.0, "sides": 6, "angle": 0.0})),
            ("sketch.polygon.circumscribed", json!({"center": [0.0, 60.0], "radius": 10.0, "sides": 5, "angle": 90.0})),
            ("sketch.polygon.edge", json!({"p0": [30.0, 60.0], "p1": [40.0, 60.0], "sides": 4})),
            ("sketch.slot.center_to_center", json!({"p0": [30.0, 0.0], "p1": [60.0, 0.0], "width": 10.0})),
            ("sketch.slot.overall", json!({"p0": [30.0, 20.0], "p1": [60.0, 30.0], "width": 8.0})),
            ("sketch.ellipse", json!({"center": [0.0, 40.0], "major": [20.0, 40.0], "minor_radius": 8.0})),
            ("sketch.spline.fit_point", json!({"points": [[30.0, 30.0], [40.0, 40.0], [50.0, 30.0]]})),
        ]),
        ("rectangles by centre, rounded, three points", vec![xy(),
            ("sketch.rectangle.center", json!({"center": [0.0, 0.0], "corner": [20.0, 10.0]})),
            ("sketch.rectangle.rounded", json!({"p0": [30.0, 0.0], "p1": [60.0, 20.0], "radius": 4.0})),
            ("sketch.rectangle.three_point", json!({"p0": [70.0, 0.0], "p1": [90.0, 10.0], "p2": [85.0, 20.0]})),
        ]),
        ("mirror and rectangular pattern", vec![xy(),
            ("sketch.rectangle.two_point", json!({"p0": [10.0, 10.0], "p1": [30.0, 20.0]})),
            ("sketch.line", json!({"points": [[40.0, 0.0], [40.0, 30.0]]})),
            ("sketch.mirror", json!({"entities": ["#C1", "#C2", "#C3", "#C4"], "line": "#C5"})),
            ("sketch.pattern.rectangular", json!({"entities": ["#C1", "#C2", "#C3", "#C4"], "count": 2, "spacing": 5.0, "count2": 2, "spacing2": 40.0})),
        ]),
        ("circular pattern and a drag", vec![xy(),
            ("sketch.circle.center", json!({"center": [20.0, 0.0], "radius": 3.0})),
            ("sketch.pattern.circular", json!({"entities": ["#C1"], "center": [0.0, 0.0], "count": 4, "angle": 360.0})),
            ("sketch.drag", json!({"entity": "#C1.center", "from": [20.0, 0.0], "to": [25.0, 5.0], "live": true})),
            ("sketch.drag_end", json!({})),
        ]),
        ("dimensioned drawing and constraints", vec![xy(),
            ("sketch.draw.dimensioned", json!({"command": "sketch.rectangle.two_point", "params": {"p0": [0.0, 0.0], "p1": [30.0, 20.0]}, "dimensions": {"width": 40.0, "height": 25.0}})),
            ("sketch.line", json!({"points": [[0.0, 25.0], [20.0, 40.0]]})),
            ("sketch.constraint.horizontal_vertical", json!({"line": "#C5"})),
            ("sketch.constraint.coincident", json!({"a": "#C5.end", "b": "#C3"})),
            ("sketch.constraint.midpoint", json!({"a": "#C5.end", "b": "#C3"})),
        ]),
        ("parallel, perpendicular, tangent, concentric, collinear, symmetry", vec![xy(),
            ("sketch.line", json!({"points": [[0.0, 0.0], [30.0, 2.0]]})),
            ("sketch.line", json!({"points": [[0.0, 10.0], [28.0, 15.0]]})),
            ("sketch.constraint.parallel", json!({"a": "#C1", "b": "#C2"})),
            ("sketch.line", json!({"points": [[40.0, 0.0], [42.0, 20.0]]})),
            ("sketch.constraint.perpendicular", json!({"a": "#C1", "b": "#C3"})),
            ("sketch.circle.center", json!({"center": [15.0, 30.0], "radius": 6.0})),
            ("sketch.constraint.tangent", json!({"a": "#C2", "b": "#C4"})),
            ("sketch.circle.center", json!({"center": [16.0, 31.0], "radius": 3.0})),
            ("sketch.constraint.concentric", json!({"a": "#C4", "b": "#C5"})),
            ("sketch.line", json!({"points": [[60.0, 5.0], [80.0, 6.0]]})),
            ("sketch.constraint.collinear", json!({"a": "#C1", "b": "#C6"})),
            ("sketch.line", json!({"points": [[50.0, -10.0], [50.0, 40.0]]})),
            ("sketch.circle.center", json!({"center": [45.0, 30.0], "radius": 2.0})),
            ("sketch.circle.center", json!({"center": [56.0, 29.0], "radius": 2.0})),
            ("sketch.constraint.symmetry", json!({"a": "#C8.center", "b": "#C9.center", "line": "#C7"})),
        ]),
        ("a triangle by three lengths, fully defined", vec![xy(),
            ("sketch.line", json!({"points": [[0.0, 0.0], [40.0, 0.0], [10.0, 25.0], [0.0, 0.0]], "infer": true})),
            ("sketch.dimension", json!({"entities": ["#C1"], "value": 40.0})),
            ("sketch.dimension", json!({"entities": ["#C2"], "value": 30.0})),
            ("sketch.dimension", json!({"entities": ["#C3"], "value": 20.0})),
        ]),
        ("a tangent circle between two lines", vec![xy(),
            ("sketch.line", json!({"points": [[0.0, 0.0], [50.0, 0.0]]})),
            ("sketch.line", json!({"points": [[0.0, 0.0], [0.0, 50.0]]})),
            ("sketch.circle.two_tangent", json!({"curves": ["#C1", "#C2"], "radius": 8.0, "near": [10.0, 10.0]})),
        ]),
        ("finish, edit, cancel, a value moved, inspect", vec![xy(),
            ("sketch.rectangle.two_point", json!({"p0": [5.0, 5.0], "p1": [25.0, 15.0]})),
            ("sketch.dimension", json!({"entities": ["#C1"], "value": 30.0})),
            ("sketch.dimension_text", json!({"dimension": "#K5", "at": [20.0, -3.0]})),
            ("sketch.inspect", json!({})),
            ("sketch.finish", json!({})),
            ("sketch.edit", json!({"sketch": 1})),
            ("sketch.line", json!({"points": [[0.0, 30.0], [40.0, 30.0]]})),
            ("sketch.cancel", json!({})),
            ("sketch.edit", json!({"sketch": 1})),
            ("sketch.delete", json!({"entities": ["#K5"]})),
            ("sketch.finish", json!({})),
        ]),
        ("a value changed, angle dimension, construction", vec![xy(),
            ("sketch.line", json!({"points": [[0.0, 0.0], [30.0, 0.0]], "infer": true})),
            ("sketch.line", json!({"points": [[30.0, 0.0], [50.0, 20.0]]})),
            ("sketch.dimension", json!({"entities": ["#C1", "#C2"], "type": "angle", "value": 60.0, "text_at": [35.0, 2.0]})),
            ("parameters.change", json!({"name": "d1", "expression": "30"})),
            ("sketch.construction", json!({"curves": ["#C2"]})),
            ("sketch.dimension", json!({"entities": ["#C2"], "value": 20.0})),
        ]),
    ]
}

#[test]
fn sketch_commands_give_the_same_sketches() {
    // The differences known and accepted (each said in the release notes), by script and step:
    // an offset copy is "fixed" for the other engine though it moves with its original (ours:
    // fixed means nothing of it can move); an angle dimension on free lines settles at a
    // different shape that meets it too (ours moves the points less in all: 38.98 against
    // 40.13 mm², summed squares), and the steps after it follow from that. The other engine also
    // reports angles in radians where the window expects degrees (ours: degrees). Anything else
    // that differs is a regression.
    let known: &[(&str, &[usize])] = &[("trim, extend, offset", &[6]), ("a value changed, angle dimension, construction", &[3, 4, 5, 6])];
    let mut same = 0;
    let mut total = 0;
    let mut report = String::new();
    let mut unknown = vec![];
    for (name, script) in scripts() {
        let res = compare(&script);
        report.push_str(&format!("\n{name}:\n"));
        for (k, (id, d)) in res.into_iter().enumerate() {
            total += 1;
            if d.is_empty() {
                same += 1;
                report.push_str(&format!("  same      {id}\n"));
            } else {
                let line = format!("  DIFFERENT {id}: {}\n", d.join("; "));
                if !known.iter().any(|(n, steps)| *n == name && steps.contains(&k)) {
                    unknown.push(format!("{name}, step {k}: {line}"));
                }
                report.push_str(&line);
            }
        }
    }
    eprintln!("{report}\n{same} of {total} steps the same");
    assert!(unknown.is_empty(), "sketch steps that differ from the other engine:\n{}", unknown.join("\n"));
    assert!(same >= 104, "{same} of {total}");
}
