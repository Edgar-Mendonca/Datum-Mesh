//! One small interface for a geometry engine (docs/PLAN-GEOMETRY.md, rule 3), with two
//! implementations side by side: the engine the window uses (`Cad`, the default) and Datum
//! Mesh's own (`Ours`, `datum_geo::feature`), chosen by the setting `DATUM_GEOMETRY_ENGINE`
//! (`ours`; anything else, or nothing, is the default). The same command scripts run through
//! either; what comes back is the window's JSON replies, the solids' volumes and face names, and
//! a mesh of quadratic tetrahedra for the solver. The window does not use `Ours` yet. Since
//! 0.11.13 ours also answers Combine, Split a solid and Split a face, and the cuts and holes the
//! first features refused, by its Booleans (`datum_geo::boolean`).

use crate::Cad;
use datum_core::solids::tet::TetMesh;
use serde_json::Value;
use std::path::Path;

/// A solid as both engines describe it: its name, volume (mm³), area (mm²) and the lasting
/// names of its faces (as the window shows them, "F2:top").
#[derive(Clone, Debug, PartialEq)]
pub struct SolidInfo {
    pub name: String,
    pub volume: f64,
    pub area: f64,
    pub faces: Vec<String>,
}

/// What the rest of Datum Mesh asks of a geometry engine.
pub trait GeometryEngine {
    fn label(&self) -> &'static str;
    /// One window command; its reply, or a message for the user.
    fn run(&mut self, id: &str, params: &Value) -> Result<Value, String>;
    /// The solids of the design.
    fn solids(&mut self) -> Result<Vec<SolidInfo>, String>;
    /// The solids meshed into quadratic tetrahedra by Gmsh (`size` mm), each mesh face named
    /// `Body/face`, in the model's axes (m, Y up).
    fn mesh(&mut self, size: f64, gmsh: &Path, work: &Path) -> Result<TetMesh, String>;
}

/// Which engine answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The engine the window uses (the default).
    Old,
    /// Datum Mesh's own (`datum_geo`).
    Ours,
}

impl Which {
    /// From the setting's value: "ours" (any case) is ours, anything else the default.
    pub fn from_setting(v: Option<&str>) -> Which {
        match v.map(|s| s.trim().to_ascii_lowercase()) {
            Some(s) if s == "ours" => Which::Ours,
            _ => Which::Old,
        }
    }
    /// The setting `DATUM_GEOMETRY_ENGINE`.
    pub fn chosen() -> Which {
        Which::from_setting(std::env::var("DATUM_GEOMETRY_ENGINE").ok().as_deref())
    }
}

/// A new, empty design in the engine asked for.
pub fn engine(w: Which) -> Box<dyn GeometryEngine> {
    match w {
        Which::Old => Box::new(Cad::new()),
        Which::Ours => Box::new(Ours::default()),
    }
}

impl GeometryEngine for Cad {
    fn label(&self) -> &'static str {
        "the engine the window uses"
    }
    fn run(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        Cad::run(self, id, params)
    }
    fn solids(&mut self) -> Result<Vec<SolidInfo>, String> {
        let m = Cad::run(self, "inspect.measure", &serde_json::json!({}))?;
        let sc = self.scene()?;
        Ok(sc
            .bodies
            .iter()
            .map(|b| {
                let e = m["bodies"].as_array().and_then(|a| a.iter().find(|x| x["name"] == b.name.as_str())).cloned().unwrap_or(Value::Null);
                SolidInfo { name: b.name.clone(), volume: e["volume_mm3"].as_f64().unwrap_or(f64::NAN), area: e["area_mm2"].as_f64().unwrap_or(f64::NAN), faces: b.names.clone() }
            })
            .collect())
    }
    fn mesh(&mut self, size: f64, gmsh: &Path, work: &Path) -> Result<TetMesh, String> {
        self.mesh_as(size, &[], true, false, 2, gmsh, work)
    }
}

/// Datum Mesh's own geometry engine behind the same interface.
#[derive(Clone, Debug)]
pub struct Ours {
    pub session: datum_geo::feature::session::Session,
}

impl Default for Ours {
    fn default() -> Self {
        Ours { session: datum_geo::feature::session::Session::new() }
    }
}

impl GeometryEngine for Ours {
    fn label(&self) -> &'static str {
        "Datum Mesh's own engine"
    }
    fn run(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        self.session.run(id, params)
    }
    fn solids(&mut self) -> Result<Vec<SolidInfo>, String> {
        let m = self.session.measure();
        let sc = self.session.scene();
        Ok(self
            .session
            .bodies()
            .iter()
            .enumerate()
            .map(|(i, b)| SolidInfo {
                name: b.name.clone(),
                volume: m["bodies"][i]["volume_mm3"].as_f64().unwrap_or(f64::NAN),
                area: m["bodies"][i]["area_mm2"].as_f64().unwrap_or(f64::NAN),
                faces: sc["bodies"][i]["names"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            })
            .collect())
    }
    fn mesh(&mut self, size: f64, gmsh: &Path, work: &Path) -> Result<TetMesh, String> {
        mesh_ours(&self.session, size, gmsh, work)
    }
}

/// Our solids through Gmsh: our STEP file (mm), a script that names each surface after our face
/// (in the order the file lists them) and the solid's volume, quadratic tetrahedra; every named
/// face then checked against our face (its nodes on its surface and inside its box), so a face
/// is never given the wrong name.
pub fn mesh_ours(s: &datum_geo::feature::session::Session, size: f64, gmsh: &Path, work: &Path) -> Result<TetMesh, String> {
    use datum_geo::feature::timeline::shown;
    let bodies = s.bodies();
    let [b] = bodies else {
        return Err(if bodies.is_empty() { "There is no solid to mesh yet.".into() } else { "Our engine meshes one solid at a time for now.".into() });
    };
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let step = work.join("ours.step");
    std::fs::write(&step, datum_geo::brep::step::to_step_in(&b.solid, &b.name, true)).map_err(|e| e.to_string())?;
    let faces: Vec<usize> = b.solid.face_ids().collect();
    let mut geo = format!("Merge \"{}\";\nMesh.CharacteristicLengthMax = {size};\nMesh.CharacteristicLengthMin = {};\nMesh.ElementOrder = 2;\nMesh.MshFileVersion = 2.2;\nPhysical Volume(\"{}\") = {{1}};\n", step.display(), size / 2.0, b.name);
    for (k, &f) in faces.iter().enumerate() {
        geo += &format!("Physical Surface(\"{}/{}\") = {{{}}};\n", b.name, shown(&b.solid.f(f).name), k + 1);
    }
    let script = work.join("ours.geo");
    std::fs::write(&script, geo).map_err(|e| e.to_string())?;
    let out = work.join("ours.msh");
    let st = std::process::Command::new(gmsh).arg(&script).args(["-3", "-o"]).arg(&out).output().map_err(|e| format!("Gmsh did not run: {e}"))?;
    if !st.status.success() {
        return Err(format!("Gmsh failed on our STEP file: {}", String::from_utf8_lossy(&st.stderr)));
    }
    let text = std::fs::read_to_string(&out).map_err(|e| e.to_string())?;
    let mut ms = datum_core::solids::tet::read_msh(&text, 1e-3)?;
    // Each named face's nodes on its own face of ours.
    let tol = b.solid.tol();
    for fs in &ms.faces {
        let Some(role) = fs.name.strip_prefix(&format!("{}/", b.name)) else { continue };
        let f = *faces.iter().find(|&&f| shown(&b.solid.f(f).name) == role).ok_or(format!("Gmsh named a face {role} that is not ours"))?;
        let sg = b.solid.f(f).surface.clone().ok_or("a face without a surface")?;
        let mut bb = datum_geo::basics::Bbox::of(b.solid.f(f).loops.iter().flat_map(|&l| b.solid.loop_hes(l)).filter_map(|h| b.solid.h(h).edge).filter_map(|e| b.solid.e(e).curve.clone()).flat_map(|c| {
            let (a, z) = c.range();
            (0..=32).map(move |i| c.point(a + (z - a) * i as f64 / 32.0)).collect::<Vec<_>>()
        }));
        if matches!(sg, datum_geo::brep::SurfGeom::Sphere(_) | datum_geo::brep::SurfGeom::Torus(_) | datum_geo::brep::SurfGeom::Nurbs(_)) {
            bb = b.solid.bbox();
        }
        for &(e, k) in fs.facets.iter().take(20) {
            for &i in &ms.facet(e as usize, k as usize)[..3] {
                let p = ms.nodes[i as usize];
                let q = datum_geo::v3(p[0], p[1], p[2]);
                let (u, v) = sg.uv(q, &tol);
                let d = sg.surface().point(u, v).dist(q);
                if d > 1e-6 || !bb.contains(q, 1e-6) {
                    return Err(format!("Gmsh's surface named {role} is not our face {role} (a node {d:.2e} m off it)"));
                }
            }
        }
    }
    ms.bodies = vec![b.name.clone()];
    ms.el_body = vec![0; ms.tets.len()];
    for p in ms.nodes.iter_mut() {
        *p = [p[0], p[2], -p[1]];
    }
    ms.source = "geometry".into();
    ms.geom_volume = b.solid.mass().map(|m| m.volume);
    Ok(ms)
}
