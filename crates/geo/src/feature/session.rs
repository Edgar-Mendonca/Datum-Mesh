//! Answers the window's modelling commands with this engine: the sketch commands (through the
//! sketcher's adapter), the features (`solid.extrude`, `solid.revolve`, `solid.box`,
//! `solid.cylinder`, `solid.sphere`, `solid.cone`, `solid.hole`, `solid.move`, `solid.mirror`,
//! `solid.pattern.*`, and since G5 `solid.combine`, `solid.split_body`, `solid.split_face`), the
//! construction planes and axes (`construct.*`), the timeline (`timeline.*`), undo and redo,
//! and `inspect.measure`; and describes the design the way the window draws it (`scene`). The
//! window's millimetres and degrees in, the same out. Commands this engine cannot answer yet are
//! refused with the stage that brings them. Not used by the window by default
//! (docs/PLAN-GEOMETRY.md, rule 3).

use super::timeline::{flat_face_at, num, p3, shown, Body, Feature, Timeline, MM};
use crate::basics::Vec3;
use serde_json::{json, Map, Value};

/// A design being modelled, with its undo and redo.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub tl: Timeline,
    undo: Vec<Timeline>,
    redo: Vec<Timeline>,
}

const QUERIES: &[&str] = &["timeline.inspect", "inspect.measure", "sketch.inspect", "parameters.list"];

fn text(v: &Value) -> Value {
    match v {
        Value::Number(n) => Value::String(format_num(n.as_f64().unwrap_or(0.0))),
        o => o.clone(),
    }
}
fn format_num(x: f64) -> String {
    let s = format!("{x}");
    s.trim_end_matches(".0").to_string()
}
fn set_path(v: &mut Value, path: &str, x: Value) {
    let (k, rest) = match path.split_once('.') {
        Some((k, r)) => (k, Some(r)),
        None => (path, None),
    };
    let slot: &mut Value = match (v.is_array(), k.parse::<usize>()) {
        (true, Ok(n)) => match v.as_array_mut().unwrap().get_mut(n) {
            Some(s) => s,
            None => return,
        },
        _ => {
            if !v.is_object() {
                *v = json!({});
            }
            v.as_object_mut().unwrap().entry(k.to_string()).or_insert(Value::Null)
        }
    };
    match rest {
        Some(r) => set_path(slot, r, x),
        None => *slot = x,
    }
}

impl Session {
    pub fn new() -> Session {
        Session { tl: Timeline::new(), ..Default::default() }
    }
    pub fn bodies(&self) -> &[Body] {
        &self.tl.built.bodies
    }

    /// Runs one window command; its reply, or a message for the user. A command that fails
    /// leaves the design as it was.
    pub fn run(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        match id {
            "edit.undo" => {
                let t = self.undo.pop().ok_or("Nothing to undo.")?;
                self.redo.push(std::mem::replace(&mut self.tl, t));
                return Ok(json!({}));
            }
            "edit.redo" => {
                let t = self.redo.pop().ok_or("Nothing to redo.")?;
                self.undo.push(std::mem::replace(&mut self.tl, t));
                return Ok(json!({}));
            }
            _ => {}
        }
        let before = self.tl.clone();
        match self.dispatch(id, p) {
            Ok(v) => {
                if !QUERIES.contains(&id) {
                    self.undo.push(before);
                    if self.undo.len() > 100 {
                        self.undo.remove(0);
                    }
                    self.redo.clear();
                }
                Ok(v)
            }
            Err(e) => {
                self.tl = before;
                Err(e)
            }
        }
    }

    fn feature(&self, p: &Value) -> Result<usize, String> {
        let id = p["feature"].as_u64().ok_or("`feature` must be a feature id")?;
        self.tl.index(id).ok_or(format!("feature {id} does not exist"))
    }

    /// Adds a feature and builds it; refused (and taken out again) if it cannot be built.
    fn add(&mut self, kind: &str, name: Option<String>, def: Value) -> Result<Value, String> {
        let id = self.tl.next;
        let n = self.tl.features.iter().filter(|f| f.kind == kind).count() + 1;
        let label = match kind {
            "ConstructionPlane" => "Plane",
            "ConstructionAxis" => "Axis",
            k => k,
        };
        let name = name.unwrap_or(format!("{label}{n}"));
        let had: Vec<String> = self.tl.built.bodies.iter().map(|b| b.name.clone()).collect();
        let old: Vec<(String, crate::brep::Solid)> = self.tl.built.bodies.iter().map(|b| (b.name.clone(), b.solid.clone())).collect();
        let at = self.tl.marker.unwrap_or(self.tl.features.len()).min(self.tl.features.len());
        self.tl.features.insert(at, Feature { id, name: name.clone(), kind: kind.into(), def, suppressed: false });
        if let Some(m) = self.tl.marker.as_mut() {
            *m += 1;
        }
        self.tl.next += 1;
        self.tl.rebuild();
        if let Some(e) = self.tl.error_of(id) {
            return Err(e.to_string());
        }
        let now: Vec<String> = self.tl.built.bodies.iter().map(|b| b.name.clone()).collect();
        let created: Vec<&String> = now.iter().filter(|n| !had.contains(n)).collect();
        let changed: Vec<&String> = self.tl.built.bodies.iter().filter(|b| old.iter().any(|o| o.0 == b.name && o.1 != b.solid)).map(|b| &b.name).collect();
        Ok(json!({"feature": id, "name": name, "bodies": now, "created_bodies": created, "changed_bodies": changed, "removed_bodies": [], "warning": null}))
    }

    /// Replays the history after a change; refused (the caller puts the design back) if a
    /// feature that was built before no longer can be.
    fn replay(&mut self, why: &str) -> Result<(), String> {
        let was: Vec<u64> = self.tl.built.errors.iter().map(|e| e.0).collect();
        self.tl.rebuild();
        if let Some((id, e)) = self.tl.built.errors.iter().find(|e| !was.contains(&e.0)) {
            let name = self.tl.features.iter().find(|f| f.id == *id).map(|f| f.name.clone()).unwrap_or_default();
            return Err(format!("{why}: {name} could not be built again ({e})"));
        }
        Ok(())
    }

    fn last_sketch(&self) -> Option<u64> {
        self.tl.features.iter().rev().find(|f| f.kind == "Sketch").map(|f| f.id)
    }

    fn profiles(p: &Value) -> Value {
        match p.get("profiles").and_then(Value::as_array) {
            Some(a) => json!({"type": "regions", "regions": a}),
            None => json!({"type": "all"}),
        }
    }

    fn dispatch(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        if id == "parameters.change" {
            if let Some(name) = p["name"].as_str().filter(|n| n.starts_with('F') && n.contains('.')) {
                let (f, path) = name.split_once('.').unwrap();
                let fid: u64 = f[1..].parse().map_err(|_| format!("there is no parameter {name}"))?;
                let expr = p.get("expression").or(p.get("value")).cloned().unwrap_or(Value::Null);
                return self.dispatch("timeline.edit", &json!({"feature": fid, "set": {path: expr}}));
            }
        }
        if id == "sketch.project" {
            return Err("Project is not answered by this engine yet: it comes with the rest of the commands in 0.11.16.".into());
        }
        if id.starts_with("sketch.") || id == "parameters.change" {
            return self.sketch(id, p);
        }
        match id {
            "solid.extrude" | "solid.revolve" => {
                let sk = p.get("sketch").and_then(Value::as_u64).or(self.last_sketch()).ok_or("Draw a sketch first: New Sketch, then a closed shape.")?;
                let op = p.get("operation").and_then(Value::as_str).unwrap_or("new_body");
                let mut def = json!({"sketch": sk, "profiles": Self::profiles(p), "operation": op});
                if id == "solid.extrude" {
                    let d = p.get("distance").ok_or("missing parameter `distance`")?;
                    num(d).ok_or("the distance must be a number (expressions over parameters are not read by this engine yet)")?;
                    def["extent"] = json!({"direction": p.get("direction").and_then(Value::as_str).unwrap_or("positive"), "distance": text(d), "convention": "total_distance"});
                    if let Some(d2) = p.get("distance2") {
                        def["extent"]["distance2"] = text(d2);
                        def["extent"]["direction"] = json!("two_sided");
                    }
                    if p.get("through_all").and_then(Value::as_bool).unwrap_or(false) {
                        def["extent"]["type"] = json!("through_all");
                    }
                    self.add("Extrude", None, def)
                } else {
                    let a = p.get("angle").cloned().unwrap_or(json!(360));
                    num(&a).ok_or("the angle must be a number")?;
                    def["angle"] = text(&a);
                    def["axis"] = json!({"axis": p.get("axis").and_then(Value::as_str).unwrap_or("y"), "type": "sketch_axis"});
                    def["convention"] = json!("sketch_normal");
                    self.add("Revolve", None, def)
                }
            }
            "solid.box" => {
                let def = json!({"corner": p.get("corner").cloned().unwrap_or(json!([0, 0, 0])), "length": text(&p["length"]), "width": text(&p["width"]), "height": text(&p["height"]), "operation": "new_body"});
                self.add("Box", None, def)
            }
            "solid.cylinder" => {
                let def = json!({"base": p.get("base").cloned().unwrap_or(json!([0, 0, 0])), "radius": text(&p["radius"]), "height": text(&p["height"]), "operation": "new_body"});
                self.add("Cylinder", None, def)
            }
            "solid.hole" => {
                let at = p3(&p["position"]).ok_or("`position` must be [x, y, z]")?;
                let body = p.get("body").and_then(Value::as_str);
                let (bi, f, nz) = match flat_face_at(&self.tl.built, at * MM, body) {
                    Some((bi, f, fr)) => (bi, f, fr.z),
                    None => self.tl.built.bodies.iter().enumerate().filter(|(_, b)| body.is_none_or(|n| n == b.name)).find_map(|(i, b)| crate::boolean::face_at(&b.solid, at * MM).map(|(f, n)| (i, f, n))).ok_or("Click a face of a solid for the hole.")?,
                };
                let b = &self.tl.built.bodies[bi];
                let mut def = json!({"position": p["position"], "diameter": text(&p["diameter"]), "direction": [-nz.x, -nz.y, -nz.z], "hole": {"type": "simple"}, "face": shown(&b.solid.f(f).name), "body": b.name});
                if let Some(d) = p.get("depth").filter(|v| !v.is_null()) {
                    def["depth"] = text(d);
                }
                if let (Some(cd), Some(cdp)) = (p.get("counterbore_diameter"), p.get("counterbore_depth")) {
                    def["hole"] = json!({"type": "counterbore", "cb_diameter": text(cd), "cb_depth": text(cdp)});
                }
                self.add("Hole", None, def)
            }
            "solid.move" => {
                let def = json!({"bodies": p["bodies"], "translate": p.get("translate").map(|t| Value::Array(t.as_array().into_iter().flatten().map(text).collect())).unwrap_or(json!(["0", "0", "0"])), "rotate_axis": p.get("axis").cloned().unwrap_or(json!([0, 0, 1])), "angle": text(p.get("angle").unwrap_or(&json!(0))), "copy": p.get("copy").and_then(Value::as_bool).unwrap_or(false)});
                self.add("Move", None, def)
            }
            "solid.mirror" => {
                let pl = match &p["plane"] {
                    Value::String(s) => json!({"name": s, "type": "origin"}),
                    v => v.clone(),
                };
                let def = json!({"bodies": p["bodies"], "features": [], "plane": pl, "combine": p.get("combine").and_then(Value::as_bool).unwrap_or(false)});
                self.add("Mirror", None, def)
            }
            "solid.pattern.rectangular" | "solid.pattern.circular" => {
                let circ = id.ends_with("circular");
                let mut pat = Map::new();
                pat.insert("type".into(), json!(if circ { "circular" } else { "rectangular" }));
                for k in ["dir1", "dir2", "axis", "origin"] {
                    if let Some(v) = p.get(k) {
                        pat.insert(k.into(), v.clone());
                    }
                }
                for k in ["count1", "spacing1", "count2", "spacing2", "count", "angle"] {
                    if let Some(v) = p.get(k) {
                        pat.insert(k.into(), text(v));
                    }
                }
                let def = json!({"bodies": p.get("bodies").cloned().unwrap_or(json!([])), "features": p.get("features").cloned().unwrap_or(json!([])), "pattern": pat});
                self.add(if circ { "CircularPattern" } else { "RectangularPattern" }, None, def)
            }
            "construct.plane.offset" | "construct.plane.three_points" | "construct.plane.angle" | "construct.plane.midplane" => {
                let mut def = p.clone();
                def["type"] = json!(id.rsplit('.').next().unwrap());
                if let Some(o) = def.as_object_mut() {
                    o.remove("name");
                }
                let r = self.add("ConstructionPlane", p.get("name").and_then(Value::as_str).map(String::from), def)?;
                Ok(json!({"feature": r["feature"], "name": r["name"], "bodies": r["bodies"], "created_bodies": [], "changed_bodies": []}))
            }
            "construct.axis.edge" | "construct.axis.through_cylinder" | "construct.axis.two_points" => {
                let def = match id {
                    "construct.axis.edge" => json!({"type": "edge", "edge": p["edge"].get("edge").cloned().unwrap_or(p["edge"].clone())}),
                    "construct.axis.through_cylinder" => json!({"type": "cylinder", "face": p["face"].get("face").cloned().unwrap_or(p["face"].clone())}),
                    _ => json!({"type": "two_points", "a": p["a"], "b": p["b"]}),
                };
                let r = self.add("ConstructionAxis", p.get("name").and_then(Value::as_str).map(String::from), def)?;
                Ok(json!({"feature": r["feature"], "name": r["name"]}))
            }
            "timeline.rollback" => {
                let n = self.tl.features.len();
                self.tl.marker = match &p["position"] {
                    Value::String(s) if s == "end" => None,
                    v => Some(v.as_u64().ok_or("`position` must be a number or \"end\"")? as usize).filter(|&m| m < n),
                };
                self.tl.rebuild();
                Ok(json!({"features": n, "marker": self.tl.marker.unwrap_or(n)}))
            }
            "timeline.suppress" => {
                let i = self.feature(p)?;
                let f = &mut self.tl.features[i];
                f.suppressed = !f.suppressed;
                let (fid, s) = (f.id, f.suppressed);
                self.tl.rebuild();
                Ok(json!({"feature": fid, "suppressed": s}))
            }
            "timeline.rename" => {
                let i = self.feature(p)?;
                let name = p["name"].as_str().filter(|n| !n.trim().is_empty()).ok_or("`name` must be a name")?.trim().to_string();
                self.tl.features[i].name = name.clone();
                let fid = self.tl.features[i].id;
                if let Some(d) = self.tl.sketches.docs.iter_mut().find(|d| d.id == fid && self.tl.features[i].kind == "Sketch") {
                    d.name = name.clone();
                }
                self.tl.rebuild();
                Ok(json!({"feature": fid, "name": name}))
            }
            "timeline.delete" => {
                let i = self.feature(p)?;
                let f = self.tl.features[i].clone();
                let users: Vec<String> = self.tl.features.iter().filter(|g| g.def["sketch"].as_u64() == Some(f.id) && g.kind != "Sketch" || g.def["features"].as_array().is_some_and(|a| a.iter().any(|x| x.as_u64() == Some(f.id)))).map(|g| g.name.clone()).collect();
                if !users.is_empty() {
                    return Err(format!("{} is used by {}: delete those first.", f.name, users.join(", ")));
                }
                self.tl.features.remove(i);
                if f.kind == "Sketch" {
                    self.tl.sketches.docs.retain(|d| d.id != f.id);
                    self.tl.sketches.active = None;
                }
                if let Some(m) = self.tl.marker.as_mut() {
                    if i < *m {
                        *m -= 1;
                    }
                }
                self.replay(&format!("{} cannot be deleted", f.name))?;
                Ok(json!({"feature": f.id, "deleted": true}))
            }
            "timeline.edit" => {
                let i = self.feature(p)?;
                let set = p["set"].as_object().ok_or("`set` must list the values to change")?;
                for (k, v) in set {
                    if matches!(k.as_str(), "sketch" | "body_names" | "face" | "body") {
                        return Err(format!("`{k}` cannot be changed here"));
                    }
                    if get_path(&self.tl.features[i].def, k).is_null() && !matches!(k.as_str(), "depth" | "extent.distance2") {
                        return Err(format!("{} has no `{k}`", self.tl.features[i].name));
                    }
                    set_path(&mut self.tl.features[i].def, k, text(v));
                }
                let (fid, name) = (self.tl.features[i].id, self.tl.features[i].name.clone());
                self.replay(&format!("{name} cannot take those values"))?;
                if let Some(e) = self.tl.error_of(fid) {
                    return Err(e.to_string());
                }
                Ok(json!({"feature": fid}))
            }
            "timeline.inspect" => {
                let i = self.feature(p)?;
                let f = &self.tl.features[i];
                let rolled = self.tl.marker.is_some_and(|m| i >= m);
                Ok(json!({"id": f.id, "name": f.name, "type": f.kind.to_lowercase(), "type_name": format!("{}Feature", f.kind), "definition": f.def, "inputs": inputs(f), "suppressed": f.suppressed, "rolled_back": rolled, "error": self.tl.error_of(f.id), "warning": null, "omitted": []}))
            }
            "inspect.measure" => Ok(self.measure()),
            "parameters.list" => Ok(json!({"parameters": self.tl.features.iter().flat_map(|f| inputs(f).as_array().cloned().unwrap_or_default().into_iter().map(move |x| json!({"name": x["param"], "expression": x["expression"], "feature": f.name, "input": x["label"], "unit": x["unit"]}))).collect::<Vec<_>>()})),
            "solid.sphere" => {
                let def = json!({"center": p.get("center").cloned().unwrap_or(json!([0, 0, 0])), "radius": text(&p["radius"]), "operation": "new_body"});
                self.add("Sphere", None, def)
            }
            "solid.cone" => {
                let def = json!({"base": p.get("base").cloned().unwrap_or(json!([0, 0, 0])), "radius": text(&p["radius"]), "top_radius": text(p.get("top_radius").unwrap_or(&json!(0))), "height": text(&p["height"]), "operation": "new_body"});
                self.add("Cone", None, def)
            }
            "solid.combine" => {
                let def = json!({"keep_tools": false, "operation": p.get("operation").and_then(Value::as_str).unwrap_or("join"), "target": p["target"], "tools": p.get("tools").cloned().unwrap_or(json!([]))});
                let r = self.add("Combine", None, def)?;
                let gone: Vec<Value> = p.get("tools").and_then(Value::as_array).cloned().unwrap_or_default();
                let mut r = r;
                r["removed_bodies"] = json!(gone);
                r["changed_bodies"] = json!([p["target"]]);
                Ok(r)
            }
            "solid.split_body" => {
                let def = json!({"body": p["body"], "plane": p["plane"]});
                self.add("SplitBody", None, def)
            }
            "solid.split_face" => {
                let def = json!({"body": p["body"], "faces": p["faces"], "plane": p["plane"]});
                self.add("SplitFace", None, def)
            }
            "solid.fillet" | "solid.chamfer" | "solid.shell" | "solid.draft" | "solid.press_pull" | "solid.replace_face" => Err(format!("{id} needs blends, coming in 0.11.14")),
            "solid.sweep" | "solid.loft" => Err(format!("{id} comes with the rest of the commands in 0.11.16")),
            _ => Err(format!("{id} is not answered by this engine yet")),
        }
    }

    fn sketch(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        if id == "sketch.create" {
            let plane = p.get("plane").ok_or("missing parameter `plane`")?;
            let mut q = p.clone();
            match plane {
                Value::String(s) if !matches!(s.as_str(), "XY" | "XZ" | "YZ") => {
                    let f = super::timeline::named_plane(&self.tl.built, s).ok_or(format!("there is no plane {s}"))?;
                    q["plane"] = json!({"origin": [f.o.x / MM, f.o.y / MM, f.o.z / MM], "x_dir": [f.x.x, f.x.y, f.x.z], "y_dir": [f.y.x, f.y.y, f.y.z]});
                }
                Value::Object(m) if m.contains_key("face") => {
                    let at = p3(&m["face"]).ok_or("the face must be picked at [x, y, z]")?;
                    let (_, _, f) = flat_face_at(&self.tl.built, at * MM, m.get("body").and_then(Value::as_str)).ok_or("Sketch on a flat face: this one is curved.")?;
                    let o = f.o - f.z * f.local(f.o).z;
                    let o = o + f.z * f.local(at * MM).z;
                    q["plane"] = json!({"origin": [o.x / MM, o.y / MM, o.z / MM], "x_dir": [f.x.x, f.x.y, f.x.z], "y_dir": [f.y.x, f.y.y, f.y.z]});
                }
                _ => {}
            }
            self.tl.sketches.next_id = self.tl.next - 1;
            let mut r = self.tl.sketches.run(id, &q)?;
            let fid = self.tl.next;
            let n = self.tl.features.iter().filter(|f| f.kind == "Sketch").count() + 1;
            let name = format!("Sketch{n}");
            if let Some(d) = self.tl.sketches.docs.iter_mut().find(|d| d.id == fid) {
                d.name = name.clone();
            }
            r["name"] = json!(name);
            let at = self.tl.marker.unwrap_or(self.tl.features.len()).min(self.tl.features.len());
            self.tl.features.insert(at, Feature { id: fid, name, kind: "Sketch".into(), def: json!({"plane": plane}), suppressed: false });
            if let Some(m) = self.tl.marker.as_mut() {
                *m += 1;
            }
            self.tl.next += 1;
            return Ok(r);
        }
        let r = self.tl.sketches.run(id, p)?;
        if id == "sketch.cancel" {
            let live: Vec<u64> = self.tl.sketches.docs.iter().map(|d| d.id).collect();
            self.tl.features.retain(|f| f.kind != "Sketch" || live.contains(&f.id));
        }
        if self.tl.sketches.active.is_none() && !matches!(id, "sketch.inspect") {
            self.replay("the sketch changed")?;
        }
        Ok(r)
    }

    /// Volumes, areas, centres of mass and counts of the solids (mm).
    pub fn measure(&self) -> Value {
        let mut list = vec![];
        let (mut tv, mut ta) = (0.0, 0.0);
        for b in self.bodies() {
            let Some(m) = b.solid.mass() else { continue };
            let c = b.solid.counts();
            let bb = b.solid.bbox();
            tv += m.volume / MM.powi(3);
            ta += m.area / MM.powi(2);
            list.push(json!({"name": b.name, "volume_mm3": m.volume / MM.powi(3), "area_mm2": m.area / MM.powi(2), "center_of_mass": [m.centroid.x / MM, m.centroid.y / MM, m.centroid.z / MM], "bbox": {"min": [bb.min.x / MM, bb.min.y / MM, bb.min.z / MM], "max": [bb.max.x / MM, bb.max.y / MM, bb.max.z / MM]}, "faces": c.f, "edges": c.e, "vertices": c.v, "closed": true, "measured_by": "datum-geo"}));
        }
        json!({"bodies": list, "body_count": self.bodies().len(), "total": {"volume_mm3": tv, "area_mm2": ta}})
    }

    /// The design as the window draws it (mm): bodies (triangles with their faces' lasting
    /// names, and edges), sketches, the history, its marker, the active sketch, the planes.
    pub fn scene(&self) -> Value {
        let bodies: Vec<Value> = self.bodies().iter().filter_map(|b| {
            let s = &b.solid;
            let size = s.bbox().diagonal();
            let m = s.mesh(size * 1e-3, 0.2)?;
            let faces: Vec<usize> = s.face_ids().collect();
            let idx = |f: usize| faces.iter().position(|&x| x == f).unwrap_or(0) as u32;
            let pos: Vec<f32> = m.pos.iter().flat_map(|p| [(p.x / MM) as f32, (p.y / MM) as f32, (p.z / MM) as f32]).collect();
            // One normal per point: the mean of the corners' normals there.
            let mut nrm = vec![Vec3::ZERO; m.pos.len()];
            for (t, ns) in m.tris.iter().zip(&m.normals) {
                for k in 0..3 {
                    nrm[t[k] as usize] += ns[k];
                }
            }
            let nrm: Vec<f32> = nrm.iter().flat_map(|n| {
                let u = n.unit().unwrap_or(Vec3::Z);
                [u.x as f32, u.y as f32, u.z as f32]
            }).collect();
            let edges: Vec<Vec<f32>> = m.edges.iter().map(|(_, ids)| ids.iter().flat_map(|&i| {
                let p = m.pos[i as usize];
                [(p.x / MM) as f32, (p.y / MM) as f32, (p.z / MM) as f32]
            }).collect()).collect();
            Some(json!({"name": b.name, "pos": pos, "nrm": nrm, "tris": m.tris.iter().flatten().collect::<Vec<_>>(), "face": m.face.iter().map(|&f| idx(f)).collect::<Vec<_>>(), "names": faces.iter().map(|&f| shown(&s.f(f).name)).collect::<Vec<_>>(), "edges": edges, "closed": true}))
        }).collect();
        let sk = self.tl.sketches.scene();
        let features: Vec<Value> = self.tl.features.iter().map(|f| json!({"id": f.id, "name": f.name, "kind": f.kind, "suppressed": f.suppressed})).collect();
        let planes: Vec<Value> = self.tl.built.planes.iter().map(|(n, f)| json!({"name": n, "plane": {"origin": [f.o.x / MM, f.o.y / MM, f.o.z / MM], "x_dir": [f.x.x, f.x.y, f.x.z], "y_dir": [f.y.x, f.y.y, f.y.z]}})).collect();
        json!({"bodies": bodies, "sketches": sk["sketches"], "features": features, "marker": self.tl.marker, "active": sk["active"], "undo": !self.undo.is_empty(), "redo": !self.redo.is_empty(), "planes": planes})
    }

    /// The solids as one STEP file (ISO 10303-21, AP214, mm): what Gmsh meshes.
    pub fn step(&self, name: &str) -> Result<String, String> {
        let mut all = crate::brep::Solid::default();
        for b in self.bodies() {
            all.absorb(&b.solid);
        }
        if self.bodies().is_empty() {
            return Err("There is no solid yet.".into());
        }
        Ok(crate::brep::step::to_step_in(&all, name, true))
    }
}

fn get_path<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |a, k| match (a.as_array(), k.parse::<usize>()) {
        (Some(x), Ok(n)) => x.get(n).unwrap_or(&Value::Null),
        _ => a.get(k).unwrap_or(&Value::Null),
    })
}

/// A feature's sizes, as the Edit Feature dialog lists them: each named "F<id>.<path>" (what
/// `parameters.change` takes).
fn inputs(f: &Feature) -> Value {
    let list: &[(&str, &str, &str)] = match f.kind.as_str() {
        "Extrude" => &[("extent.distance", "Distance", "mm"), ("extent.distance2", "Second distance", "mm")],
        "Revolve" => &[("angle", "Angle", "deg")],
        "Box" => &[("length", "Length", "mm"), ("width", "Width", "mm"), ("height", "Height", "mm")],
        "Cylinder" => &[("radius", "Radius", "mm"), ("height", "Height", "mm")],
        "Hole" => &[("diameter", "Diameter", "mm"), ("depth", "Depth", "mm"), ("hole.cb_diameter", "Counterbore diameter", "mm"), ("hole.cb_depth", "Counterbore depth", "mm")],
        "Move" => &[("translate.0", "X distance", "mm"), ("translate.1", "Y distance", "mm"), ("translate.2", "Z distance", "mm"), ("angle", "Angle", "deg")],
        "RectangularPattern" => &[("pattern.count1", "Quantity", ""), ("pattern.spacing1", "Spacing", "mm"), ("pattern.count2", "Second quantity", ""), ("pattern.spacing2", "Second spacing", "mm")],
        "CircularPattern" => &[("pattern.count", "Quantity", ""), ("pattern.angle", "Total angle", "deg")],
        "ConstructionPlane" => &[("offset", "Offset", "mm"), ("angle", "Angle", "deg")],
        _ => &[],
    };
    Value::Array(
        list.iter()
            .filter_map(|(path, label, unit)| {
                let v = get_path(&f.def, path).clone();
                (!v.is_null()).then(|| json!({"param": format!("F{}.{path}", f.id), "label": label, "expression": text(&v), "unit": unit}))
            })
            .collect(),
    )
}
