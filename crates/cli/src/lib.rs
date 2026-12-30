//! Datum Mesh's commands (0.10.5): one catalogue that the command line and AI agents (over MCP)
//! both run, on the same engine and with the same edits (`doc::Op`) as the window. A session
//! holds one open model, as the window does. The engine and the files keep SI units (m, N, Pa).

use datum_core::doc::{Doc, Op};
use datum_core::model::{self, Model};
use serde_json::{json, Value};

/// One command: its name, what it does and the JSON schema of its parameters.
pub struct Command {
    pub name: &'static str,
    pub what: &'static str,
    pub params: fn() -> Value,
}

fn none() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// Every command, in the order a model is made, solved and checked.
pub fn catalogue() -> Vec<Command> {
    vec![
        Command { name: "examples", what: "List the ready-made models and blank starting points (id, name, what it shows, its analysis).", params: none },
        Command { name: "new", what: "Start a model: a blank one of an analysis (frame, space, stress, strain, axi, heat, solid, solidheat) or an example by its id. Replaces the open model.", params: || json!({ "type": "object", "properties": { "analysis": { "type": "string", "description": "frame (2D frame), space (3D frame), stress, strain, axi, heat, solid, solidheat" }, "example": { "type": "string", "description": "an example's id from `examples`" } } }) },
        Command { name: "open", what: "Open a .dmesh file.", params: || json!({ "type": "object", "properties": { "path": { "type": "string" } }, "required": ["path"] }) },
        Command { name: "save", what: "Save the open model as a .dmesh file (to its own path when none is given).", params: || json!({ "type": "object", "properties": { "path": { "type": "string" } } }) },
        Command { name: "model", what: "The open model as JSON (SI units: m, N, Pa, K), or with summary: true only its counts.", params: || json!({ "type": "object", "properties": { "summary": { "type": "boolean" } } }) },
        Command { name: "apply", what: "Apply edits to the open model, the same edits the window makes (each an Op as JSON, e.g. {\"AddMember\": {\"from\": [0,0], \"to\": [4,0], \"kind\": \"beam\", \"section\": null, \"material\": null, \"z\": [0,0]}}). A material is changed whole, {\"Set\": {\"item\": {\"Material\": {…every field…}}}}; its metal plasticity (0.11.7) is \"metal\": {\"johnson_cook\": {\"a\", \"b\", \"n\", \"c\", \"rate0\", \"m\", \"t_room\", \"t_melt\"}, \"back\": [{\"c\", \"gamma\"}, …]} (SI: Pa, 1/s, K; γ = 0 for linear kinematic hardening; at most 3 back stresses). All or nothing: an edit that fails undoes the ones before it. Returns the ids each made.", params: || json!({ "type": "object", "properties": { "ops": { "type": "array", "items": { "type": "object" } } }, "required": ["ops"] }) },
        Command { name: "undo", what: "Undo the last edit.", params: none },
        Command { name: "redo", what: "Redo the edit undone last.", params: none },
        Command { name: "check", what: "The model check of a frame: loose nodes, nodes nearly meeting, overlapping members, pieces nothing holds, short members, design members broken; worst first.", params: || json!({ "type": "object", "properties": { "near": { "type": "number", "description": "nodes closer than this (m) are reported; default 0.005" } } }) },
        Command { name: "solve", what: "Solve the open model (its steps, or one linear static step) under all its loads, a load case or a combination. Returns a summary: the balance of loads and reactions, the extremes, warnings; with full: true every result.", params: || json!({ "type": "object", "properties": { "case": { "type": "integer" }, "combo": { "type": "integer" }, "full": { "type": "boolean" } } }) },
        Command { name: "modes", what: "The open model's lowest natural frequencies (Hz), or with buckling: true its lowest buckling load factors under all its loads, a load case or a combination (0.11.6). count: how many, 1 to 30 (default 6); fewer than asked (a model with fewer ways to move, or more than 30 asked) is said in warnings.", params: || json!({ "type": "object", "properties": { "count": { "type": "integer" }, "buckling": { "type": "boolean" }, "case": { "type": "integer" }, "combo": { "type": "integer" } } }) },
        Command { name: "export", what: "Solve the open model and write its results to a file (0.10.21): CSV, every node (or every station of every member) with its place, movement and values; or VTU, the mesh with its values for free open viewers. SI units.", params: || json!({ "type": "object", "properties": { "path": { "type": "string", "description": "The file to write" }, "format": { "type": "string", "enum": ["csv", "vtu"], "description": "csv or vtu (default: from the path's extension)" } }, "required": ["path"] }) },
        Command { name: "mech_checks", what: "Mechanics checks of every design member (stress against yield, Euler buckling, deflection from the chord) and the storey drift, each with its status and working; not a design code.", params: none },
        Command { name: "member_values", what: "Axial force, shear, moment and deflection at a distance (m) along a design member, both sides of a jump.", params: || json!({ "type": "object", "properties": { "id": { "type": "integer" }, "at": { "type": "number" }, "case": { "type": "integer" }, "combo": { "type": "integer" } }, "required": ["id", "at"] }) },
        Command { name: "section_table", what: "Every property of a section shape (area, second moments, elastic and plastic moduli, radii of gyration, torsion constant), e.g. {\"shape\": {\"kind\": \"rect\", \"b\": 0.1, \"h\": 0.2}}.", params: || json!({ "type": "object", "properties": { "shape": { "type": "object" } }, "required": ["shape"] }) },
        Command { name: "seed", what: "Seeds on edges of the modelled solids, for the hex mesher (0.11.4): each {\"edge\": name, \"count\": n} (kept as it is) or {\"edge\": name, \"size\": metres} (a target); {\"edge\": name} alone takes that edge's seed off. Edges by their lasting names (Body1/F2:top|F2:side:l1). Kept in the mesh settings and the .dmesh file.", params: || json!({ "type": "object", "properties": { "seeds": { "type": "array", "items": { "type": "object", "properties": { "edge": { "type": "string" }, "count": { "type": "integer" }, "size": { "type": "number" } }, "required": ["edge"] } } }, "required": ["seeds"] }) },
        Command { name: "element_type", what: "Element Type for the modelled solids (0.11.5), kept in the mesh settings and the .dmesh file: \"automatic\" (the default for new models: bricks where Datum Mesh's own mesher maps or sweeps the solid, otherwise tetrahedra, the choice and its reason kept with the mesh), \"tetrahedra\" or \"hexahedra\"; order 2 (10-node tetrahedra, 20-node bricks) or 1 (4-node, 8-node); gmsh_limit: seconds Gmsh may take on one meshing job (0: ten minutes). The window meshes the solids; with no type given, returns the settings as they are.", params: || json!({ "type": "object", "properties": { "type": { "type": "string", "enum": ["automatic", "tetrahedra", "hexahedra"] }, "order": { "type": "integer", "enum": [1, 2] }, "gmsh_limit": { "type": "number" } } }) },
        Command { name: "mesh_quality", what: "The quality report of the open model's 3D mesh (0.11.4): scaled Jacobian, aspect ratio and Knupp's shape and skew (each smallest, mean, largest, histogram, definition), elements inside out, repeated, faces on three elements, unused nodes, an outer surface not closed, and the mesh's volume against the geometry's.", params: none },
        Command { name: "batch", what: "Run several .dmesh files as a job queue (0.11.12): each opened and solved in turn (or `parallel` at once), under all its loads, a load case or a combination. One failing job never stops the rest. Returns each job's name, state (done, failed with the reason), seconds and solve summary, in the order given.", params: || json!({ "type": "object", "properties": { "paths": { "type": "array", "items": { "type": "string" } }, "parallel": { "type": "integer", "description": "jobs at once, 1 (default) to 16" }, "case": { "type": "integer" }, "combo": { "type": "integer" } }, "required": ["paths"] }) },
        Command { name: "verify", what: "Run the verification benchmarks (every element and solver path against a known answer); returns the counts and any row that failed.", params: || json!({ "type": "object", "properties": { "all": { "type": "boolean", "description": "every row, not only the failures" } } }) },
    ]
}

/// The session: the open model, as in the window.
pub struct Session {
    pub doc: Doc,
}

impl Default for Session {
    fn default() -> Self {
        Session { doc: Doc::new(Model::new(model::Analysis::Frame)) }
    }
}

fn which(p: &Value) -> Option<datum_core::cases::Which> {
    if let Some(id) = p.get("combo").and_then(Value::as_u64) {
        return Some(datum_core::cases::Which::Combo { id: id as u32 });
    }
    p.get("case").and_then(Value::as_u64).map(|id| datum_core::cases::Which::Case { id: id as u32 })
}

fn to<T: serde::Serialize>(x: T) -> Result<Value, String> {
    serde_json::to_value(x).map_err(|e| e.to_string())
}

/// The largest absolute value in a list of numbers, and where.
fn peak(v: &Value) -> Option<f64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_f64).fold(0.0, |m: f64, x| m.max(x.abs())))
}

/// A solve's summary: what an engineer reads first.
pub fn summary(r: &Value) -> Value {
    let mut out = json!({ "kind": r["kind"], "imbalance": r["imbalance"], "warnings": r["warnings"], "stats": r["stats"] });
    if let Some(d) = r["disp"].as_array() {
        // A 2D frame's and a part's movements are (ux, uy) and then a turn; 3D ones (ux, uy, uz).
        let n = if matches!(r["kind"].as_str(), Some("frame" | "plane")) { 2 } else { 3 };
        let mv = d.iter().filter_map(|p| p.as_array()).map(|p| p.iter().take(n).filter_map(Value::as_f64).map(|x| x * x).sum::<f64>().sqrt()).fold(0.0, f64::max);
        out["largest_movement_m"] = json!(mv);
    }
    if let Some(ms) = r["members"].as_array() {
        let get = |k: &str| ms.iter().filter_map(|m| peak(&m[k])).fold(0.0, f64::max);
        out["members"] = json!({ "count": ms.len(), "largest_axial_N": get("n"), "largest_moment_Nm": get("m").max(get("mz")).max(get("my")), "largest_utilisation": ms.iter().filter_map(|m| m["util"].as_f64()).fold(0.0, f64::max) });
    }
    if let Some(fs) = r["fields"].as_array() {
        out["fields"] = Value::Array(fs.iter().map(|f| json!({ "key": f["key"], "name": f["name"], "min": f["min"], "max": f["max"] })).collect());
    }
    // 0.11.9: the accuracy card: the estimated error, the verdict in words, where it is largest
    // and any passes of refinement.
    let a = &r["accuracy"];
    if a.is_object() {
        out["accuracy"] = json!({ "estimated_error": a["eta"], "verdict": a["verdict"], "words": a["words"], "largest_at_m": a["at"], "balanced": a["balanced"], "target": a["target"], "passes": a["passes"], "reached": a["reached"], "note": a["note"] });
    }
    // 0.11.11: the mixed u–p elements used and the pressure's range (Pa, compression positive),
    // and each beam joined to the solid: its end forces and largest stress.
    if let Some(mx) = r["mixed"].as_str() {
        let p = r["fields"].as_array().and_then(|fs| fs.iter().find(|f| f["key"] == "p"));
        out["mixed"] = json!({ "elements": mx, "pressure_min_Pa": p.map(|f| f["min"].clone()), "pressure_max_Pa": p.map(|f| f["max"].clone()) });
    }
    if let Some(bs) = r["beams"].as_array() {
        out["beams"] = Value::Array(bs.iter().map(|b| json!({ "id": b["id"], "length_m": b["length"], "end_a_N_Nm": b["a"], "end_b_N_Nm": b["b"], "largest_stress_Pa": b["stress"] })).collect());
    }
    // 0.11.10: heat in time, and heat and stress together: how it was stepped, the heat stored,
    // and at each time kept the largest temperature (K) and, with the stress, the largest von Mises
    // stress (Pa), from the frames the window plays.
    let t = &r["time"];
    if t.is_object() {
        let f = &r["frames"];
        let most = |v: &Value| -> Vec<f64> { v.as_array().map(|a| a.iter().map(|x| x.as_array().map_or(f64::NAN, |q| q.iter().filter_map(Value::as_f64).fold(f64::MIN, f64::max))).collect()).unwrap_or_default() };
        let temps = if f["field"] == "t" { most(&f["v"]) } else { f["more"].as_array().and_then(|m| m.iter().find(|x| x["key"] == "t")).map_or(vec![], |x| most(&x["v"])) };
        let mut o = json!({ "steps": t["steps"], "time_step_s": t["dt"], "theta": t["theta"], "start_K": t["start"], "length_s": t["duration"], "heat_stored_J": t["energy"], "times_s": f["at"], "largest_temperature_K": temps });
        if f["field"] == "vm" {
            o["largest_von_mises_Pa"] = json!(most(&f["v"]));
        }
        out["in_time"] = o;
    }
    // 0.11.13: an electric step: the power (W) or energy (J) both ways, the current or charge at
    // each fixed voltage, and between two voltages the resistance or the capacitance.
    let e = &r["elec"];
    if e.is_object() {
        let es = e["kind"] == "electrostatic";
        let mut o = json!({ "kind": e["kind"], if es { "energy_J" } else { "power_W" }: e["power"], if es { "energy_from_the_boundary_J" } else { "power_from_the_boundary_W" }: e["boundary"] });
        o[if es { "charge_on_each_fixed_voltage_C" } else { "current_into_each_fixed_voltage_A" }] = if e["terminals"].is_array() { e["terminals"].clone() } else { r["supports"].clone() };
        if let Some(b) = e["between"].as_array() {
            o["between_two_voltages"] = json!({ "voltage_V": b[0], if es { "charge_C" } else { "current_A" }: b[1], if es { "capacitance_F" } else { "resistance_ohm" }: b[2] });
        }
        out["electric"] = o;
    }
    out
}

impl Session {
    /// Run one command with its parameters.
    pub fn run(&mut self, name: &str, p: &Value) -> Result<Value, String> {
        match name {
            "examples" => Ok(Value::Array(datum_core::examples::list().iter().map(|e| json!({ "id": e.id, "name": e.name, "what": e.what, "analysis": e.analysis, "group": e.group })).collect())),
            "new" => {
                let m = if let Some(id) = p.get("example").and_then(Value::as_str) {
                    datum_core::examples::get(id).ok_or(format!("There is no example \"{id}\": `examples` lists them."))?
                } else {
                    let a: model::Analysis = serde_json::from_value(p.get("analysis").cloned().unwrap_or(json!("frame"))).map_err(|_| "The analysis is one of frame, space, stress, strain, axi, heat, solid, solidheat.".to_string())?;
                    Model::new(a)
                };
                self.doc = Doc::new(m);
                Ok(json!({ "analysis": self.doc.m.analysis, "nodes": self.doc.m.nodes.len(), "members": self.doc.m.members.len() }))
            }
            "open" => {
                let path = p.get("path").and_then(Value::as_str).ok_or("Give the file's path.")?;
                let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
                let (m, warnings) = model::from_json(&text)?;
                self.doc = Doc::new(m);
                self.doc.path = Some(path.to_string());
                Ok(json!({ "analysis": self.doc.m.analysis, "warnings": warnings }))
            }
            "save" => {
                let path = p.get("path").and_then(Value::as_str).map(str::to_string).or(self.doc.path.clone()).ok_or("Give a path to save to.")?;
                std::fs::write(&path, model::to_json(&self.doc.m)).map_err(|e| format!("{path}: {e}"))?;
                self.doc.path = Some(path.clone());
                self.doc.mark_saved();
                Ok(json!({ "saved": path }))
            }
            "model" => {
                let m = &self.doc.m;
                if p.get("summary").and_then(Value::as_bool).unwrap_or(false) {
                    return Ok(json!({ "analysis": m.analysis, "nodes": m.nodes.len(), "members": m.members.len(), "shapes": m.shapes.len(), "supports": m.supports.len(), "loads": m.loads.len(), "cases": m.cases.len(), "combos": m.combos.len(), "design_members": m.design_members.len(), "materials": m.materials.len(), "sections": m.sections.len() }));
                }
                serde_json::from_str(&model::to_json(m)).map_err(|e| e.to_string())
            }
            "apply" => {
                let ops = p.get("ops").and_then(Value::as_array).ok_or("Give the edits as ops: [ … ].")?;
                let mut made = vec![];
                for (k, o) in ops.iter().enumerate() {
                    let r = serde_json::from_value::<Op>(o.clone()).map_err(|e| format!("Edit {}: not an edit Datum Mesh knows ({e}).", k + 1)).and_then(|op| self.doc.apply(op).map_err(|e| format!("Edit {}: {e}", k + 1)));
                    match r {
                        Ok(ids) => made.push(ids),
                        Err(e) => {
                            for _ in 0..made.len() {
                                self.doc.undo();
                            }
                            return Err(e);
                        }
                    }
                }
                Ok(json!({ "created": made }))
            }
            "undo" => Ok(json!({ "undone": self.doc.undo() })),
            "redo" => Ok(json!({ "redone": self.doc.redo() })),
            "check" => to(datum_core::frames::check::model_check(&self.doc.m, p.get("near").and_then(Value::as_f64).unwrap_or(0.005))),
            "solve" => {
                let r = to(datum_core::solve_for(&self.doc.m, which(p))?)?;
                Ok(if p.get("full").and_then(Value::as_bool).unwrap_or(false) { r } else { summary(&r) })
            }
            "export" => {
                let path = p.get("path").and_then(Value::as_str).ok_or("Give a path to write to.")?.to_string();
                let f = match p.get("format").and_then(Value::as_str).unwrap_or(if path.to_lowercase().ends_with(".vtu") { "vtu" } else { "csv" }) {
                    "csv" => datum_core::export::Format::Csv,
                    "vtu" => datum_core::export::Format::Vtu,
                    x => return Err(format!("{x}: the format is csv or vtu.")),
                };
                let r = datum_core::solve_for(&self.doc.m, which(p))?;
                let text = datum_core::export::write(&self.doc.m, &r, f);
                std::fs::write(&path, &text).map_err(|e| format!("{path}: {e}"))?;
                Ok(json!({ "written": path, "bytes": text.len() }))
            }
            "mech_checks" => to(datum_core::frames::mech::run(&self.doc.m)?),
            "member_values" => {
                let id = p.get("id").and_then(Value::as_u64).ok_or("Give the design member's id.")? as u32;
                let at = p.get("at").and_then(Value::as_f64).ok_or("Give the distance along it (m).")?;
                to(datum_core::frames::mech::along(&self.doc.m, which(p), id, at)?)
            }
            "section_table" => {
                let shape: model::SectionShape = serde_json::from_value(p.get("shape").cloned().ok_or("Give the shape.")?).map_err(|e| format!("Not a section shape ({e})."))?;
                to(datum_core::sections::table(&shape)?)
            }
            "seed" => {
                let seeds: Vec<model::Seed> = serde_json::from_value(p.get("seeds").cloned().ok_or("Give the seeds: [{\"edge\": …, \"count\": n}].")?).map_err(|e| format!("Not a list of seeds ({e})."))?;
                self.doc.apply(Op::Seed { seeds })?;
                Ok(json!({ "seeds": to(&self.doc.m.mesh.seeds)? }))
            }
            "element_type" => {
                let m = &self.doc.m;
                let mut mesh = m.mesh.clone();
                match p.get("type").and_then(Value::as_str) {
                    Some("automatic") => mesh.auto = true,
                    Some("tetrahedra") => (mesh.auto, mesh.hex) = (false, false),
                    Some("hexahedra") => (mesh.auto, mesh.hex) = (false, true),
                    Some(x) => return Err(format!("{x}: the element type is automatic, tetrahedra or hexahedra.")),
                    None => {}
                }
                if let Some(o) = p.get("order") {
                    mesh.order = match o.as_u64() { Some(1) => 1, Some(2) => 2, _ => return Err("The order is 1 (linear) or 2 (quadratic).".into()) };
                }
                if let Some(l) = p.get("gmsh_limit") {
                    mesh.gmsh_limit = l.as_f64().filter(|x| x.is_finite() && *x >= 0.0).ok_or("Gmsh's time limit is a number of seconds, 0 or more (0: ten minutes).")?;
                }
                if mesh != m.mesh {
                    // The other settings are left as they are (absent: unchanged).
                    let s: datum_core::doc::Settings = serde_json::from_value(json!({ "analysis": m.analysis, "units": m.units, "grid": m.grid, "thickness": m.thickness, "mesh": mesh })).map_err(|e| e.to_string())?;
                    self.doc.apply(Op::SetSettings { s })?;
                }
                let ms = &self.doc.m.mesh;
                Ok(json!({ "type": if ms.auto { "automatic" } else if ms.hex { "hexahedra" } else { "tetrahedra" }, "order": ms.order, "gmsh_limit_s": ms.gmsh_limit(), "chosen": self.doc.m.volume.as_ref().map(|v| v.choice.clone()).filter(|c| !c.is_empty()) }))
            }
            "modes" => {
                let count = p.get("count").and_then(Value::as_u64).unwrap_or(6) as usize;
                let buckle = p.get("buckling").and_then(Value::as_bool).unwrap_or(false);
                let r = if buckle { datum_core::buckling_for(&self.doc.m, count, which(p))? } else { datum_core::modes(&self.doc.m, count)? };
                let v = to(&r)?;
                let key = if buckle { "lambda" } else { "f" };
                let values: Vec<f64> = v["modes"].as_array().map(|a| a.iter().filter_map(|x| x[key].as_f64()).collect()).unwrap_or_default();
                Ok(json!({ "kind": v["kind"], if buckle { "load_factors" } else { "frequencies_hz" }: values, "warnings": v["warnings"] }))
            }
            "mesh_quality" => {
                let ms = self.doc.m.volume.as_deref().ok_or("The open model has no 3D mesh (mesh its solids in the window, or open a model with one).")?;
                let mut q = to(datum_core::solids::quality::report(ms))?;
                // 0.11.5: how it was made, and Automatic's choice and its reason.
                q["method"] = json!(ms.method);
                q["choice"] = json!(ms.choice);
                Ok(q)
            }
            "batch" => {
                let paths: Vec<String> = p.get("paths").and_then(Value::as_array).ok_or("Give the files: \"paths\": [\"a.dmesh\", …].")?.iter().map(|x| x.as_str().map(str::to_string).ok_or("Each path is a string.".to_string())).collect::<Result<_, _>>()?;
                let parallel = p.get("parallel").and_then(Value::as_u64).unwrap_or(1) as usize;
                batch(&paths, parallel, which(p))
            }
            "verify" => {
                let rows = datum_core::bench::run();
                let failed: Vec<_> = rows.iter().filter(|r| !r.pass).collect();
                let mut out = json!({ "rows": rows.len(), "passed": rows.len() - failed.len(), "failed": to(&failed)?, "not_verified": to(datum_core::bench::not_verified())? });
                if p.get("all").and_then(Value::as_bool).unwrap_or(false) {
                    out["all"] = to(&rows)?;
                }
                Ok(out)
            }
            _ => Err(format!("There is no command \"{name}\": `commands` lists them.")),
        }
    }
}

/// A model read from a .dmesh file, its geometry engine's design left out (the analysis model
/// is what solves).
pub fn read_model(path: &str) -> Result<Model, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let text = match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(mut o)) if o.contains_key("geometry") => {
            o.remove("geometry");
            Value::Object(o).to_string()
        }
        _ => text,
    };
    model::from_json(&text).map(|(m, _)| m).map_err(|e| format!("{path}: {e}"))
}

/// The batch (0.11.12): the files as a job queue (`datum_core::jobs`), `parallel` at once, each
/// solved on its own thread; a failure is that job's alone.
pub fn batch(paths: &[String], parallel: usize, which: Option<datum_core::cases::Which>) -> Result<Value, String> {
    use datum_core::jobs::{Queue, Snapshot, Source};
    use std::collections::HashMap;
    if paths.is_empty() {
        return Err("Give at least one .dmesh file.".into());
    }
    let mut q = Queue::default();
    q.set_limit(parallel)?;
    for path in paths {
        let name = std::path::Path::new(path).file_stem().map_or(path.clone(), |s| s.to_string_lossy().into_owned());
        q.add(&name, Source::File { path: path.clone() }, read_model(path).map(|m| Snapshot::of(&m, which)));
    }
    let t0 = std::time::Instant::now();
    let now = || t0.elapsed().as_secs_f64();
    let (tx, rx) = std::sync::mpsc::channel::<(u32, Result<(datum_core::jobs::Brief, Value), String>)>();
    let mut sums: HashMap<u32, Value> = HashMap::new();
    std::thread::scope(|sc| loop {
        for (id, s) in q.start_next(now()) {
            let tx = tx.clone();
            sc.spawn(move || {
                let r = datum_core::jobs::solve(&s).and_then(|r| Ok((datum_core::jobs::brief(&r), summary(&to(&r)?))));
                let _ = tx.send((id, r));
            });
        }
        if q.running() == 0 {
            break;
        }
        let Ok((id, r)) = rx.recv() else { break };
        let r = r.map(|(b, v)| {
            sums.insert(id, v);
            b
        });
        let _ = q.finish(id, now(), r);
    });
    let jobs: Vec<Value> = q.jobs.iter().map(|j| {
        let mut v = to(j).unwrap_or_default();
        if let Some(s) = sums.remove(&j.id) {
            v["summary"] = s;
        }
        v
    }).collect();
    let failed = q.jobs.iter().filter(|j| !matches!(j.state, datum_core::jobs::State::Done)).count();
    Ok(json!({ "jobs": jobs, "done": q.jobs.len() - failed, "failed": failed, "seconds": now() }))
}

/// The MCP server (0.10.5): JSON-RPC 2.0 over standard input and output, one message a line.
/// Every command of the catalogue is a tool.
pub fn mcp_reply(s: &mut Session, msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let p = msg.get("params").cloned().unwrap_or(json!({}));
    let ok = |result: Value| Some(json!({ "jsonrpc": "2.0", "id": id.clone(), "result": result }));
    let id = id.clone()?; // notifications get no answer
    let result = match method {
        "initialize" => json!({
            "protocolVersion": p.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "datum-mesh", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Datum Mesh: structural and finite-element analysis. Start with `examples` or `new`, edit with `apply` (the window's edits as JSON), then `solve`, `check`, `mech_checks`. Units are SI (m, N, Pa, K)."
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": catalogue().iter().map(|c| json!({ "name": c.name, "description": c.what, "inputSchema": (c.params)() })).collect::<Vec<_>>() }),
        "tools/call" => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let args = p.get("arguments").cloned().unwrap_or(json!({}));
            match s.run(name, &args) {
                Ok(v) => json!({ "content": [{ "type": "text", "text": v.to_string() }], "isError": false }),
                Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
            }
        }
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("No method {method}") } })),
    };
    ok(result)
}

#[cfg(test)]
mod tests {
    #[test]
    fn modes_say_when_fewer_come_back_than_asked() {
        // 0.11.6: the command line had no frequencies, and the window's count was cut quietly.
        let mut s = super::Session::default();
        s.run("new", &serde_json::json!({ "example": "portal" })).unwrap();
        let r = s.run("modes", &serde_json::json!({ "count": 40 })).unwrap();
        assert_eq!(r["frequencies_hz"].as_array().unwrap().len(), 30);
        assert!(r["warnings"].to_string().contains("at most 30"), "{r}");
        let r = s.run("modes", &serde_json::json!({ "count": 2 })).unwrap();
        assert_eq!(r["frequencies_hz"].as_array().unwrap().len(), 2);
        let r = s.run("modes", &serde_json::json!({ "buckling": true, "count": 1 })).unwrap();
        assert!(r["load_factors"][0].as_f64().unwrap() > 0.0, "{r}");
    }

    use super::*;

    #[test]
    fn a_material_takes_its_metal_plasticity_by_apply() {
        // 0.11.7: Johnson–Cook and back stresses set through `apply`, read back by `model`.
        let mut s = Session::default();
        s.run("new", &json!({ "analysis": "stress" })).unwrap();
        let mut mt = serde_json::to_value(&s.doc.m.materials[0]).unwrap();
        mt["metal"] = json!({ "johnson_cook": { "a": 792e6, "b": 510e6, "n": 0.26, "c": 0.014, "rate0": 1.0, "m": 1.03, "t_room": 294.0, "t_melt": 1793.0 }, "back": [{ "c": 2e10, "gamma": 40.0 }] });
        s.run("apply", &json!({ "ops": [{ "Set": { "item": { "Material": mt } } }] })).unwrap();
        let m = s.run("model", &json!({})).unwrap();
        assert_eq!(m["materials"][0]["metal"]["johnson_cook"]["b"].as_f64(), Some(510e6), "{m}");
        assert_eq!(m["materials"][0]["metal"]["back"][0]["gamma"].as_f64(), Some(40.0));
        // A value out of range is refused, the material kept.
        let mut bad = serde_json::to_value(&s.doc.m.materials[0]).unwrap();
        bad["metal"]["johnson_cook"]["n"] = json!(-1.0);
        assert!(s.run("apply", &json!({ "ops": [{ "Set": { "item": { "Material": bad } } }] })).is_err());
        assert_eq!(s.doc.m.materials[0].metal.as_ref().and_then(|x| x.johnson_cook).map(|j| j.n), Some(0.26));
    }

    #[test]
    fn a_frame_made_and_solved_by_commands() {
        let mut s = Session::default();
        s.run("new", &json!({ "analysis": "frame" })).unwrap();
        let ops = json!([
            { "AddMember": { "from": [0.0, 0.0], "to": [4.0, 0.0], "kind": "beam", "section": null, "material": null, "z": [0.0, 0.0] } }
        ]);
        s.run("apply", &json!({ "ops": ops })).unwrap();
        let m = s.run("model", &json!({})).unwrap();
        let n: Vec<u64> = m["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_u64().unwrap()).collect();
        let ops = json!([
            { "Add": { "item": { "Support": { "id": 0, "at": { "on": "node", "id": n[0] }, "kind": { "kind": "fixed" } } } } },
            { "Add": { "item": { "Load": { "id": 0, "case": 0, "at": { "on": "node", "id": n[1] }, "kind": { "kind": "force", "fx": 0.0, "fy": -1000.0 } } } } }
        ]);
        s.run("apply", &json!({ "ops": ops })).unwrap();
        let r = s.run("solve", &json!({})).unwrap();
        assert!(r["imbalance"].as_f64().unwrap() < 1e-9, "{r}");
        // A cantilever 4 m long: PL³/3EI at the tip.
        let e = s.doc.m.materials[0].e;
        let i = datum_core::sections::props(&s.doc.m.sections[0].shape).unwrap().i;
        let want = 1000.0 * 64.0 / (3.0 * e * i);
        assert!((r["largest_movement_m"].as_f64().unwrap() - want).abs() < 1e-9 * want.max(1.0) + want * 1e-6, "{r} {want}");
        assert!((r["members"]["largest_moment_Nm"].as_f64().unwrap() - 4000.0).abs() < 1e-6);
        // A bad edit in the middle leaves the model as it was.
        let before = s.doc.m.clone();
        let bad = json!([{ "AddMember": { "from": [0.0, 1.0], "to": [4.0, 1.0], "kind": "beam", "section": null, "material": null, "z": [0.0, 0.0] } }, { "NoSuchEdit": {} }]);
        let err = s.run("apply", &json!({ "ops": bad }));
        assert!(err.is_err());
        assert_eq!(s.doc.m, before);
    }

    #[test]
    fn a_solve_in_time_is_summed_up_at_every_time_kept() {
        // 0.11.10: heat in time and heat and stress together, by command: the times kept and,
        // at each, the largest temperature (and stress).
        let mut s = Session::default();
        s.run("new", &json!({ "example": "fin" })).unwrap();
        let id = s.doc.m.next;
        s.doc.m.next += 1;
        s.doc.m.steps.push(datum_core::model::Step { id, name: "In time".into(), kind: datum_core::model::StepKind::HeatTime, duration: 600.0, dt: 10.0, increments: 6, start: Some(298.15), time: vec![], ..Default::default() });
        let r = s.run("solve", &json!({})).unwrap();
        let t = &r["in_time"];
        assert_eq!(t["steps"], 60, "{r}");
        assert_eq!(t["times_s"].as_array().map(Vec::len), Some(7), "{t}");
        let temps: Vec<f64> = t["largest_temperature_K"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert!(temps.len() == 7 && temps.iter().all(|x| *x <= 353.15 + 1e-3) && t["heat_stored_J"].as_f64().unwrap() > 0.0, "{t}");
        assert!(t.get("largest_von_mises_Pa").is_none());
        // Heat and stress together on the heated plate: the stress at each time too.
        s.run("new", &json!({ "example": "hotplate" })).unwrap();
        let id = s.doc.m.next;
        s.doc.m.next += 1;
        s.doc.m.steps.push(datum_core::model::Step { id, name: "In time".into(), kind: datum_core::model::StepKind::Coupled, duration: 300.0, dt: 10.0, increments: 3, time: vec![], ..Default::default() });
        let r = s.run("solve", &json!({})).unwrap();
        let vm = r["in_time"]["largest_von_mises_Pa"].as_array().unwrap();
        assert_eq!(vm.len(), 4, "{r}");
        // The hot edge is raised at once: a thermal shock at the start (σ near −EαΔT/(1 − ν) at
        // that edge), easing as the heat spreads in.
        assert!(vm.iter().all(|x| x.as_f64().unwrap() > 1e6) && vm[0].as_f64().unwrap() > vm[3].as_f64().unwrap(), "{r}");
    }

    #[test]
    fn an_electric_solve_is_summed_up() {
        // 0.11.13: the bus bar's Joule heating: the power both ways and the current at its
        // fixed voltage; current flow alone gives the same power.
        let mut s = Session::default();
        s.run("new", &json!({ "example": "busbar" })).unwrap();
        let r = s.run("solve", &json!({})).unwrap();
        let e = &r["electric"];
        let (p, b) = (e["power_W"].as_f64().unwrap(), e["power_from_the_boundary_W"].as_f64().unwrap());
        assert!(e["kind"] == "current" && p > 50.0 && (p - b).abs() < 1e-9 * p, "{r}");
        assert!((e["current_into_each_fixed_voltage_A"][0]["q"].as_f64().unwrap() + 2000.0).abs() < 1e-6, "{r}");
        s.doc.m.steps[0].kind = datum_core::model::StepKind::Current;
        let c = s.run("solve", &json!({})).unwrap();
        assert!((c["electric"]["power_W"].as_f64().unwrap() - p).abs() < 1e-9 * p, "{c}");
    }

    #[test]
    fn a_solve_summary_names_mixed_elements_and_beams() {
        // 0.11.11: a nearly incompressible block solves with mixed elements (Automatic), and the
        // summary says which and gives the pressure; a beam joined to it gives its end forces.
        use datum_core::model::{Beam, Coupling, Load, LoadKind, RefPoint, Section, SectionShape, Support, SupportKind, Target};
        let mut s = Session::default();
        s.run("new", &json!({ "analysis": "solid" })).unwrap();
        let ms = datum_core::solids::tet::grid([4, 1, 1], 2, |q| [q[0], 0.1 * q[1], 0.1 * q[2]]).unwrap();
        let m = &mut s.doc.m;
        m.materials[0].nu = 0.4999;
        m.volume = Some(Box::new(ms));
        let face = |m: &datum_core::model::Model, f: &dyn Fn([f64; 3]) -> bool| Target::Face { face: m.volume.as_ref().unwrap().face_where(f).unwrap() };
        let (root, tip) = (face(m, &|q| q[0].abs() < 1e-9), face(m, &|q| (q[0] - 1.0).abs() < 1e-9));
        let mut id = m.next;
        let mut fresh = || { id += 1; id };
        let (s1, r1, r2, sec, b1, l1) = (fresh(), fresh(), fresh(), fresh(), fresh(), fresh());
        m.supports.push(Support { id: s1, at: root, kind: SupportKind::Fixed });
        m.refs.push(RefPoint { id: r1, name: "RP1".into(), at: [1.0, 0.05, 0.05], on: tip, coupling: Coupling::Rigid });
        m.refs.push(RefPoint { id: r2, name: "RP2".into(), at: [2.0, 0.05, 0.05], on: Target::Body, coupling: Coupling::Rigid });
        m.sections.push(Section { id: sec, name: "Bar".into(), shape: SectionShape::Rect { b: 0.1, h: 0.1 } });
        m.beams.push(Beam { id: b1, name: "Beam 1".into(), a: r1, b: r2, section: sec, material: 1, roll: 0.0 });
        m.loads.push(Load { case: 0, id: l1, at: Target::Ref { id: r2 }, kind: LoadKind::Force { fx: 0.0, fy: -1e3, fz: 0.0 } });
        m.next = id + 1;
        let r = s.run("solve", &json!({})).unwrap();
        assert!(r["mixed"]["elements"].as_str().unwrap().contains("10-node"), "{r}");
        assert!(r["mixed"]["pressure_max_Pa"].as_f64().is_some(), "{r}");
        let b = &r["beams"][0];
        // The beam's moment where it meets the solid: P × 1 m.
        assert!((b["end_a_N_Nm"][5].as_f64().unwrap().abs() - 1e3).abs() < 1e-6, "{b}");
        assert!(b["largest_stress_Pa"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn a_solve_summary_says_how_far_to_trust_it() {
        // 0.11.9: the accuracy card in the summary: the estimated error and the verdict in words.
        let mut s = Session::default();
        s.run("new", &json!({ "example": "bracket" })).unwrap();
        let r = s.run("solve", &json!({})).unwrap();
        let a = &r["accuracy"];
        let eta = a["estimated_error"].as_f64().unwrap();
        assert!(eta > 0.0 && eta < 1.0, "{r}");
        assert!(["good", "acceptable", "refine"].contains(&a["verdict"].as_str().unwrap()), "{a}");
        assert!(a["words"].as_str().unwrap().contains("Estimated error"), "{a}");
        // Refined to a target: the passes are listed.
        s.doc.m.mesh.adapt = Some(datum_core::model::Adapt { target: 0.5 * eta, passes: 3 });
        let r = s.run("solve", &json!({})).unwrap();
        assert!(r["accuracy"]["passes"].as_array().is_some_and(|p| p.len() >= 2), "{r}");
    }

    #[test]
    fn an_elastic_model_is_set_by_apply() {
        // 0.11.7: a material's elastic model through `apply`, as the window sets it: an
        // orthotropic material solves the elbow; a Mooney–Rivlin one has E kept at 2μ0(1 + ν).
        let mut s = Session::default();
        s.run("new", &json!({ "example": "elbow" })).unwrap();
        let mut mt = serde_json::to_value(&s.doc.m.materials[0]).unwrap();
        mt["elastic"] = json!({ "model": "orthotropic", "e1": 200e9, "e2": 100e9, "e3": 100e9, "nu12": 0.3, "nu13": 0.3, "nu23": 0.3, "g12": 50e9, "g13": 50e9, "g23": 40e9 });
        s.run("apply", &json!({ "ops": [{ "Set": { "item": { "Material": mt.clone() } } }] })).unwrap();
        assert!(s.doc.m.materials[0].ortho().is_some());
        let r = s.run("solve", &json!({})).unwrap();
        assert!(r["imbalance"].as_f64().unwrap() < 1e-6, "{r}");
        mt["nu"] = json!(0.49);
        mt["elastic"] = json!({ "model": "mooney-rivlin", "c10": 0.3e6, "c01": 0.05e6 });
        s.run("apply", &json!({ "ops": [{ "Set": { "item": { "Material": mt.clone() } } }] })).unwrap();
        assert!((s.doc.m.materials[0].e - 2.0 * 0.7e6 * 1.49).abs() < 1e-6);
        // Unstable constants are refused, and the model stays as it was.
        mt["elastic"] = json!({ "model": "orthotropic", "e1": 200e9, "e2": 1e9, "e3": 1e9, "nu12": 20.0, "nu13": 0.3, "nu23": 0.3, "g12": 50e9, "g13": 50e9, "g23": 40e9 });
        let err = s.run("apply", &json!({ "ops": [{ "Set": { "item": { "Material": mt } } }] })).unwrap_err();
        assert!(err.contains("positive definite"), "{err}");
    }

    #[test]
    fn the_mcp_server_lists_and_calls_every_tool() {
        let mut s = Session::default();
        let init = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "datum-mesh");
        assert!(mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), catalogue().len());
        let call = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "new", "arguments": { "example": "portal" } } })).unwrap();
        assert_eq!(call["result"]["isError"], false, "{call}");
        let solved = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "solve", "arguments": {} } })).unwrap();
        let text: Value = serde_json::from_str(solved["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(text["imbalance"].as_f64().unwrap() < 1e-6, "{text}");
        let bad = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "nothing", "arguments": {} } })).unwrap();
        assert_eq!(bad["result"]["isError"], true);
        let none = mcp_reply(&mut s, &json!({ "jsonrpc": "2.0", "id": 6, "method": "no/such" })).unwrap();
        assert_eq!(none["error"]["code"], -32601);
    }

    #[test]
    fn export_writes_the_results_the_solve_gives() {
        // 0.10.21: the L-bracket solved and written as CSV (by its extension) and as VTU.
        let mut s = Session::default();
        s.run("new", &json!({ "example": "bracket" })).unwrap();
        let dir = std::env::temp_dir().join(format!("dm-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (c, v) = (dir.join("b.csv"), dir.join("b.vtu"));
        s.run("export", &json!({ "path": c.to_str().unwrap() })).unwrap();
        s.run("export", &json!({ "path": v.to_str().unwrap() })).unwrap();
        let csv = std::fs::read_to_string(&c).unwrap();
        let datum_core::Results::Plane(p) = datum_core::solve(&s.doc.m).unwrap() else { panic!() };
        assert_eq!(csv.lines().count(), 2 + p.mesh.nodes.len());
        assert!(std::fs::read_to_string(&v).unwrap().contains("<VTKFile type=\"UnstructuredGrid\""));
        assert!(s.run("export", &json!({ "path": c.to_str().unwrap(), "format": "xls" })).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn seeds_and_the_quality_report_by_command() {
        // 0.11.4: seeds go into the mesh settings by the edge's name; a bad one changes nothing.
        let mut s = Session::default();
        s.run("new", &json!({ "example": "elbowhex" })).unwrap();
        let r = s.run("seed", &json!({ "seeds": [{ "edge": "Body1/a|b", "count": 6 }, { "edge": "Body1/c|d", "size": 0.002 }] })).unwrap();
        assert_eq!(r["seeds"].as_array().unwrap().len(), 2);
        assert!(s.run("seed", &json!({ "seeds": [{ "edge": "Body1/a|b", "count": 0 }] })).is_err());
        assert_eq!(s.doc.m.mesh.seeds.len(), 2);
        s.run("seed", &json!({ "seeds": [{ "edge": "Body1/a|b" }] })).unwrap();
        assert_eq!(s.doc.m.mesh.seeds.len(), 1);
        // The saved file keeps them; an old file without them still opens.
        let back = datum_core::model::from_json(&datum_core::model::to_json(&s.doc.m)).unwrap().0;
        assert_eq!(back.mesh.seeds, s.doc.m.mesh.seeds);
        // The brick elbow's report: every element valid, the scaled Jacobian above zero.
        let q = s.run("mesh_quality", &json!({})).unwrap();
        assert_eq!(q["inverted"], 0);
        assert_eq!(q["duplicate"], 0);
        assert!(q["metrics"][0]["min"].as_f64().unwrap() > 0.0, "{q}");
    }

    /// 0.11.5: Element Type by command: Automatic for new models, kept in the file; an old file
    /// with none keeps what it said; a bad type or order changes nothing.
    #[test]
    fn the_element_type_by_command() {
        let mut s = Session::default();
        s.run("new", &json!({ "analysis": "solid" })).unwrap();
        assert_eq!(s.run("element_type", &json!({})).unwrap()["type"], "automatic");
        let r = s.run("element_type", &json!({ "type": "hexahedra", "order": 1, "gmsh_limit": 30 })).unwrap();
        assert_eq!((r["type"].as_str(), r["order"].as_u64(), r["gmsh_limit_s"].as_f64()), (Some("hexahedra"), Some(1), Some(30.0)));
        assert!(s.doc.m.mesh.hex && !s.doc.m.mesh.auto);
        assert!(s.run("element_type", &json!({ "type": "prisms" })).is_err() && s.run("element_type", &json!({ "order": 3 })).is_err());
        assert!(s.doc.m.mesh.hex && s.doc.m.mesh.order == 1);
        s.run("element_type", &json!({ "type": "automatic" })).unwrap();
        let text = datum_core::model::to_json(&s.doc.m);
        assert!(text.contains("\"auto\": true") || text.contains("\"auto\":true"), "{text}");
        assert!(datum_core::model::from_json(&text).unwrap().0.mesh.auto);
        // A file from before 0.11.5 says nothing of it: as its hex flag says.
        let mut old = s.doc.m.clone();
        old.mesh.auto = false;
        let back = datum_core::model::from_json(&datum_core::model::to_json(&old)).unwrap().0;
        assert!(!back.mesh.auto && back.mesh.hex);
    }

    #[test]
    fn a_batch_runs_every_file_and_a_failure_stops_none() {
        // 0.11.12: two examples saved, a file that is not there and a model that cannot solve, two
        // at once: the good ones are done with the answer a direct solve gives, the others failed
        // with their reasons, in the order given.
        let dir = std::env::temp_dir().join(format!("dm-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Session::default();
        let mut paths = vec![];
        for ex in ["portal", "bracket"] {
            s.run("new", &json!({ "example": ex })).unwrap();
            let f = dir.join(format!("{ex}.dmesh")).display().to_string();
            s.run("save", &json!({ "path": f })).unwrap();
            paths.push(f);
        }
        s.run("new", &json!({ "analysis": "frame" })).unwrap();
        s.run("apply", &json!({ "ops": [{ "AddMember": { "from": [0.0, 0.0], "to": [4.0, 0.0], "kind": "beam", "section": null, "material": null, "z": [0.0, 0.0] } }] })).unwrap();
        let loose = dir.join("loose.dmesh").display().to_string();
        s.run("save", &json!({ "path": loose })).unwrap();
        paths.insert(1, dir.join("missing.dmesh").display().to_string());
        paths.push(loose);
        let r = s.run("batch", &json!({ "paths": paths, "parallel": 2 })).unwrap();
        let jobs = r["jobs"].as_array().unwrap();
        let states: Vec<&str> = jobs.iter().map(|j| j["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["done", "failed", "done", "failed"], "{r}");
        assert_eq!((r["done"].as_u64(), r["failed"].as_u64()), (Some(2), Some(2)));
        assert!(jobs[1]["why"].as_str().unwrap().contains("missing.dmesh"), "{r}");
        s.run("open", &json!({ "path": paths[0] })).unwrap();
        let direct = s.run("solve", &json!({})).unwrap();
        assert_eq!(jobs[0]["summary"]["largest_movement_m"], direct["largest_movement_m"], "{r}");
        assert_eq!(jobs[0]["name"], "portal");
        assert!(s.run("batch", &json!({ "paths": [] })).is_err() && s.run("batch", &json!({ "paths": [paths[0]], "parallel": 0 })).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_command_in_the_catalogue_runs() {
        let names: Vec<&str> = catalogue().iter().map(|c| c.name).collect();
        let mut s = Session::default();
        for n in names.into_iter().filter(|n| *n != "verify") {
            // Each answers (or says why not); none is missing from `run`.
            let r = s.run(n, &json!({}));
            if let Err(e) = &r {
                assert!(!e.starts_with("There is no command"), "{n}: {e}");
            }
        }
    }
}
