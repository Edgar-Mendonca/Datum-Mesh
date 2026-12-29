//! The feature timeline: an ordered history of features, each with its parameters (as the
//! window shows and edits them), replayed from the start to build the solids. Rolling back
//! replays only the features before the marker; a suppressed feature is passed over; editing a
//! feature's parameters, or a sketch it uses, replays the history again. Every face and edge is
//! named by the feature that made it ("F<id>") and its role there, so a replay with the same
//! topology gives the same names whatever the sizes: what supports and loads hang on.
//!
//! Lengths in the parameters are the window's millimetres and angles its degrees; the solids
//! are built in metres.

use super::cut::{cut, face_under, Depth, NEEDS_BOOLEANS};
use super::place::{copy_named, glue, mirrored, reflection, rename};
use super::profile::region_profile;
use super::sweep::{moved, sweep, Path};
use crate::basics::{v2, v3, Frame, Point3, Transform, Vec3};
use crate::brep::build::{revolve, Profile, ProfilePiece};
use crate::brep::{CurveGeom, FId, Name, Solid, SurfGeom};
use crate::curve::Circle;
use crate::sketch::adapter::{Doc, Session as Sketches};
use crate::sketch::regions;
use serde_json::{json, Value};
use std::f64::consts::PI;

pub const MM: f64 = 1e-3;

/// One feature of the history.
#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub id: u64,
    pub name: String,
    /// What it is, as the window lists it: Sketch, Extrude, Revolve, Hole, Box, Cylinder,
    /// Move, Mirror, RectangularPattern, CircularPattern, ConstructionPlane, ConstructionAxis.
    pub kind: String,
    /// Its parameters (mm, degrees; numbers or the text of a number).
    pub def: Value,
    pub suppressed: bool,
}

/// A solid of the design.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    pub solid: Solid,
}

/// What the history builds.
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub bodies: Vec<Body>,
    /// Construction planes (metres) and axes (a point and a unit direction), by name.
    pub planes: Vec<(String, Frame)>,
    pub axes: Vec<(String, Point3, Vec3)>,
    /// Features that could not be built this time, and why.
    pub errors: Vec<(u64, String)>,
}

impl Built {
    pub fn body(&self, name: &str) -> Option<&Body> {
        self.bodies.iter().find(|b| b.name == name)
    }
    fn fresh_name(&self, taken: &[String]) -> String {
        (1..).map(|k| format!("Body{k}")).find(|n| self.body(n).is_none() && !taken.contains(n)).unwrap()
    }
    /// The name a copy of `base` gets: "base (2)", "base (3)", … the first not taken.
    fn copy_name(&self, base: &str, taken: &[String]) -> String {
        (2..).map(|k| format!("{base} ({k})")).find(|n| self.body(n).is_none() && !taken.contains(n)).unwrap()
    }
}

/// A number from a parameter: a JSON number or the text of one ("10", "10 mm").
pub fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches("mm").trim_end_matches("deg").trim_end_matches('°').trim().parse().ok(),
        _ => None,
    }
}
fn get<'a>(v: &'a Value, path: &str) -> &'a Value {
    path.split('.').fold(v, |a, k| a.get(k).unwrap_or(&Value::Null))
}
fn need(v: &Value, path: &str) -> Result<f64, String> {
    num(get(v, path)).filter(|x| x.is_finite()).ok_or(format!("`{path}` must be a number"))
}
pub fn p3(v: &Value) -> Option<Vec3> {
    Some(v3(num(v.get(0)?)?, num(v.get(1)?)?, num(v.get(2)?)?))
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// A sketch's plane in metres: origin, x, y, and z = x × y.
pub fn sketch_frame(d: &Doc) -> Frame {
    let a = |p: [f64; 3]| v3(p[0], p[1], p[2]);
    let (x, y) = (a(d.x), a(d.y));
    Frame { o: a(d.origin) * MM, x, y, z: x.cross(y) }
}

fn scaled(c: &CurveGeom, k: f64) -> CurveGeom {
    match c {
        CurveGeom::Line(l) => CurveGeom::Line(crate::curve::Line { o: l.o * k, d: l.d, t0: l.t0 * k, t1: l.t1 * k }),
        CurveGeom::Circle(c) => CurveGeom::Circle(Circle { frame: Frame { o: c.frame.o * k, ..c.frame }, r: c.r * k, ..*c }),
        CurveGeom::Ellipse(e) => CurveGeom::Ellipse(crate::curve::Ellipse { frame: Frame { o: e.frame.o * k, ..e.frame }, a: e.a * k, b: e.b * k, ..*e }),
        CurveGeom::Nurbs(n) => CurveGeom::Nurbs(crate::nurbs::NurbsCurve { pw: n.pw.iter().map(|h| [h[0] * k, h[1] * k, h[2] * k, h[3]]).collect(), ..n.clone() }),
    }
}

/// The profiles (metres) of a sketch's regions picked by `sel` (`{"type": "all"}`: the
/// material regions; `{"type": "regions", "regions": [i, …]}`: those, by the window's index).
fn profiles(d: &Doc, sel: &Value) -> Result<Vec<Profile>, String> {
    let regs = regions(&d.sk);
    let pick: Vec<usize> = match get(sel, "type").as_str() {
        Some("regions") => get(sel, "regions").as_array().map(|a| a.iter().filter_map(Value::as_u64).map(|x| x as usize).collect()).unwrap_or_default(),
        _ => (0..regs.len()).filter(|&i| regs[i].material).collect(),
    };
    if pick.is_empty() {
        return Err(format!("{} has no closed region to use: close the shape.", d.name));
    }
    let f = sketch_frame(d);
    let fmm = Frame { o: f.o / MM, ..f };
    pick.iter()
        .map(|&i| {
            let r = regs.get(i).ok_or(format!("{} has no region {i}", d.name))?;
            let p = region_profile(&fmm, r, &|k| d.curve_name(k).to_string())?;
            Ok(Profile { frame: f, loops: p.loops.iter().map(|l| l.iter().map(|q| ProfilePiece { curve: scaled(&q.curve, MM), tag: q.tag.clone() }).collect()).collect() })
        })
        .collect()
}

/// A plane by name: the origin planes (XZ with its y down Z, as the window has it) or a
/// construction plane.
pub fn named_plane(b: &Built, name: &str) -> Option<Frame> {
    let f = |x: Vec3, y: Vec3| Frame { o: Vec3::ZERO, x, y, z: x.cross(y) };
    match name {
        "XY" => Some(f(Vec3::X, Vec3::Y)),
        "XZ" => Some(f(Vec3::X, -Vec3::Z)),
        "YZ" => Some(f(Vec3::Y, Vec3::Z)),
        _ => b.planes.iter().find(|p| p.0 == name).map(|p| p.1),
    }
}

/// The flat face of a body at a point (metres): (body index, face, its plane with z outwards).
pub fn flat_face_at(b: &Built, at: Point3, body: Option<&str>) -> Option<(usize, FId, Frame)> {
    for (i, bd) in b.bodies.iter().enumerate() {
        if body.is_some_and(|n| n != bd.name) {
            continue;
        }
        let s = &bd.solid;
        let probe = Profile { frame: Frame { o: at, ..Frame::WORLD }, loops: vec![vec![ProfilePiece { curve: CurveGeom::Line(crate::curve::Line { o: at, d: Vec3::X, t0: 0.0, t1: 0.0 }), tag: String::new() }]] };
        for f in s.face_ids() {
            let Some(SurfGeom::Plane(pl)) = &s.f(f).surface else { continue };
            let z = if s.f(f).sense { pl.frame.z } else { -pl.frame.z };
            let fr = Frame { o: pl.frame.o, x: pl.frame.x, y: z.cross(pl.frame.x), z };
            let pr = Profile { frame: fr, ..probe.clone() };
            if face_under(s, &pr) == Some(f) {
                return Some((i, f, fr));
            }
        }
    }
    None
}

/// A face named "F2:top" on a body: its id.
fn face_by_name(s: &Solid, name: &str) -> Option<FId> {
    s.face_ids().find(|&f| shown(&s.f(f).name) == name)
}

/// How a name is shown to the window: "F2:top".
pub fn shown(n: &Name) -> String {
    format!("{}:{}", n.feature, n.role)
}

/// The circle of radius r about `c` on the plane `fr` (z outwards), one piece tagged `tag`.
fn circle(fr: &Frame, c: Point3, r: f64, tag: &str) -> Profile {
    let f = Frame { o: c, ..*fr };
    Profile { frame: f, loops: vec![vec![ProfilePiece { curve: CurveGeom::Circle(Circle { frame: f, r, t0: 0.0, t1: 2.0 * PI }), tag: tag.into() }]] }
}

/// The history and the sketches it uses.
#[derive(Clone, Debug, Default)]
pub struct Timeline {
    pub sketches: Sketches,
    pub features: Vec<Feature>,
    /// How many features are active; none: all.
    pub marker: Option<usize>,
    pub next: u64,
    pub built: Built,
}

impl Timeline {
    pub fn new() -> Timeline {
        Timeline { next: 1, ..Default::default() }
    }
    pub fn index(&self, id: u64) -> Option<usize> {
        self.features.iter().position(|f| f.id == id)
    }
    fn doc(&self, id: u64) -> Result<&Doc, String> {
        self.sketches.docs.iter().find(|d| d.id == id).ok_or(format!("sketch {id} does not exist"))
    }
    /// Replays the history up to the marker.
    pub fn rebuild(&mut self) {
        let mut b = Built::default();
        let stop = self.marker.unwrap_or(self.features.len()).min(self.features.len());
        for i in 0..stop {
            let f = self.features[i].clone();
            if f.suppressed {
                continue;
            }
            match self.apply(&mut b, &f) {
                Ok(names) => {
                    if !names.is_empty() {
                        self.features[i].def["body_names"] = json!(names);
                    }
                }
                Err(e) => b.errors.push((f.id, e)),
            }
        }
        self.built = b;
    }
    pub fn error_of(&self, id: u64) -> Option<&str> {
        self.built.errors.iter().find(|e| e.0 == id).map(|e| e.1.as_str())
    }

    /// Builds one feature into `b`; the names of the bodies it made.
    fn apply(&self, b: &mut Built, f: &Feature) -> Result<Vec<String>, String> {
        let fname = format!("F{}", f.id);
        let def = &f.def;
        let given = strs(&def["body_names"]);
        let mut made: Vec<String> = vec![];
        let add = |b: &mut Built, s: Solid, made: &mut Vec<String>| {
            let name = given.get(made.len()).filter(|n| b.body(n).is_none()).cloned().unwrap_or_else(|| b.fresh_name(made));
            made.push(name.clone());
            b.bodies.push(Body { name, solid: s });
        };
        match f.kind.as_str() {
            "Sketch" => {}
            "ConstructionPlane" => {
                let fr = plane_of(b, def)?;
                b.planes.push((f.name.clone(), fr));
            }
            "ConstructionAxis" => {
                let (o, d) = axis_of(b, def)?;
                b.axes.push((f.name.clone(), o, d));
            }
            "Box" => {
                let c = p3(&def["corner"]).unwrap_or(Vec3::ZERO) * MM;
                let (l, w, h) = (need(def, "length")? * MM, need(def, "width")? * MM, need(def, "height")? * MM);
                if !(l > 0.0 && w > 0.0 && h > 0.0) {
                    return Err("a box's sides must be positive lengths".into());
                }
                let fr = Frame { o: c, ..Frame::WORLD };
                let p = Profile::polygon(&fr, &[v2(0.0, 0.0), v2(l, 0.0), v2(l, w), v2(0.0, w)], &["-y", "+x", "+y", "-x"]);
                add(b, sweep(&p, &Path::Line(Vec3::Z * h), &fname, "-z", "+z")?, &mut made);
            }
            "Cylinder" => {
                let c = p3(&def["base"]).unwrap_or(Vec3::ZERO) * MM;
                let (r, h) = (need(def, "radius")? * MM, need(def, "height")? * MM);
                let fr = Frame { o: c, ..Frame::WORLD };
                add(b, sweep(&circle(&fr, c, r, "side"), &Path::Line(Vec3::Z * h), &fname, "bottom", "top")?, &mut made);
            }
            "Extrude" | "Revolve" => {
                let d = self.doc(get(def, "sketch").as_u64().ok_or("`sketch` must be a sketch id")?)?;
                let ps = profiles(d, &def["profiles"])?;
                let n = sketch_frame(d).z;
                let cutting = get(def, "operation").as_str() == Some("cut");
                for p in ps {
                    let s = if f.kind == "Extrude" {
                        let dir = get(def, "extent.direction").as_str().unwrap_or("positive");
                        if cutting {
                            let depth = if get(def, "extent.type").as_str() == Some("through_all") { Depth::Through } else { Depth::Blind(need(def, "extent.distance")? * MM) };
                            let (bi, face) = b.bodies.iter().enumerate().find_map(|(i, bd)| face_under(&bd.solid, &p).map(|f| (i, f))).ok_or(format!("the cut's profile does not lie inside a flat face of a solid ({NEEDS_BOOLEANS} for other cuts)"))?;
                            let s = cut(&b.bodies[bi].solid, face, &p, depth, &fname, "floor")?;
                            b.bodies[bi].solid = s;
                            continue;
                        }
                        let h = need(def, "extent.distance")? * MM;
                        if h.is_nan() || h <= 0.0 {
                            return Err("the distance must be a positive length".into());
                        }
                        match dir {
                            "negative" => sweep(&p, &Path::Line(-n * h), &fname, "start", "bottom")?,
                            "symmetric" => sweep(&moved(&p, &Transform::translation(-n * (h / 2.0))), &Path::Line(n * h), &fname, "bottom", "top")?,
                            "two_sided" => {
                                let h2 = need(def, "extent.distance2")? * MM;
                                sweep(&moved(&p, &Transform::translation(-n * h2)), &Path::Line(n * (h + h2)), &fname, "bottom", "top")?
                            }
                            _ => sweep(&p, &Path::Line(n * h), &fname, "start", "top")?,
                        }
                    } else {
                        if cutting {
                            return Err(format!("a revolved cut {NEEDS_BOOLEANS}"));
                        }
                        let sf = sketch_frame(d);
                        let ax = match get(def, "axis.axis").as_str() {
                            Some("x") => sf.x,
                            _ => sf.y,
                        };
                        let a = need(def, "angle")?;
                        if !(a > 0.0 && a <= 360.0) {
                            return Err("the angle must be more than 0° and at most 360°".into());
                        }
                        if (a - 360.0).abs() < 1e-9 {
                            revolve(&p, sf.o, ax, &fname)?
                        } else {
                            // Turned so the profile sets off along the sketch's normal.
                            let q = p.loops[0].iter().map(|x| x.curve.point(0.5 * (x.curve.range().0 + x.curve.range().1))).max_by(|u, v| (*u - sf.o).cross(ax).norm().total_cmp(&(*v - sf.o).cross(ax).norm())).unwrap_or(sf.o);
                            let z = if ax.cross(q - sf.o).dot(n) >= 0.0 { ax } else { -ax };
                            let axis = Frame::with_z(sf.o, z).ok_or("the axis has no direction")?;
                            sweep(&p, &Path::Turn { axis, angle: a * PI / 180.0 }, &fname, "start", "end")?
                        }
                    };
                    add(b, s, &mut made);
                }
            }
            "Hole" => {
                let at = p3(&def["position"]).ok_or("`position` must be [x, y, z]")? * MM;
                let dia = need(def, "diameter")? * MM;
                if dia.is_nan() || dia <= 0.0 {
                    return Err("the diameter must be a positive length".into());
                }
                // The face it was drilled into, by its lasting name if it is still there, else
                // the flat face at the point.
                let hit = def["face"].as_str().and_then(|nm| {
                    b.bodies.iter().enumerate().find_map(|(i, bd)| face_by_name(&bd.solid, nm).map(|f| (i, f)))
                }).and_then(|(i, f)| {
                    let s = &b.bodies[i].solid;
                    let Some(SurfGeom::Plane(pl)) = &s.f(f).surface else { return None };
                    let z = if s.f(f).sense { pl.frame.z } else { -pl.frame.z };
                    Some((i, f, Frame { o: pl.frame.o, x: pl.frame.x, y: z.cross(pl.frame.x), z }))
                }).or_else(|| flat_face_at(b, at, None));
                let (bi, face, fr) = hit.ok_or("the hole's place is not on a flat face of a solid")?;
                let c = at - fr.z * fr.local(at).z;
                let mut s = b.bodies[bi].solid.clone();
                let (mut fc, mut c0) = (face, c);
                if let (Some(cd), Some(cdp)) = (num(get(def, "hole.cb_diameter")), num(get(def, "hole.cb_depth"))) {
                    s = cut(&s, fc, &circle(&fr, c0, cd * MM / 2.0, "cbore:side:0"), Depth::Blind(cdp * MM), &fname, "cbore:base")?;
                    fc = s.face_ids().find(|&x| s.f(x).name == Name::new(&fname, "cbore:base")).ok_or("the counterbore has no floor")?;
                    c0 = c - fr.z * (cdp * MM);
                }
                let depth = match num(get(def, "depth")) {
                    Some(d) => Depth::Blind(d * MM),
                    None => Depth::Through,
                };
                s = cut(&s, fc, &circle(&fr, c0, dia / 2.0, "bore:side:0"), depth, &fname, "bore:base")?;
                b.bodies[bi].solid = s;
            }
            "Move" => {
                let t = move_of(def)?;
                for n in strs(&def["bodies"]) {
                    let i = b.bodies.iter().position(|x| x.name == n).ok_or(format!("there is no solid {n}"))?;
                    if def["copy"].as_bool().unwrap_or(false) {
                        let mut s = b.bodies[i].solid.transformed(&t);
                        rename(&mut s, &format!("@{fname}.1"));
                        let name = given.get(made.len()).cloned().unwrap_or_else(|| b.copy_name(&n, &made));
                        made.push(name.clone());
                        b.bodies.push(Body { name, solid: s });
                    } else {
                        b.bodies[i].solid = b.bodies[i].solid.transformed(&t);
                    }
                }
            }
            "Mirror" => {
                let pl = match &def["plane"] {
                    Value::String(s) => named_plane(b, s),
                    v => get(v, "name").as_str().and_then(|s| named_plane(b, s)),
                }
                .ok_or("the mirror plane does not exist")?;
                let m = reflection(pl.o, pl.z);
                for n in strs(&def["bodies"]) {
                    let i = b.bodies.iter().position(|x| x.name == n).ok_or(format!("there is no solid {n}"))?;
                    let mut s = mirrored(&b.bodies[i].solid, &m);
                    if def["combine"].as_bool().unwrap_or(false) {
                        rename(&mut s, &format!("@{fname}.1"));
                        b.bodies[i].solid = glue(&b.bodies[i].solid, &s, pl.o, pl.z).map_err(|e| format!("{e} (joining a mirror image that does not meet the original in one flat face {NEEDS_BOOLEANS})"))?;
                    } else {
                        rename(&mut s, &format!("@{fname}.1"));
                        let name = given.get(made.len()).cloned().unwrap_or_else(|| b.copy_name(&n, &made));
                        made.push(name.clone());
                        b.bodies.push(Body { name, solid: s });
                    }
                }
            }
            "RectangularPattern" | "CircularPattern" => {
                let moves = pattern_of(def, f.kind == "CircularPattern")?;
                for n in strs(&def["bodies"]) {
                    let i = b.bodies.iter().position(|x| x.name == n).ok_or(format!("there is no solid {n}"))?;
                    for (k, t) in moves.iter().enumerate() {
                        let name = given.get(made.len()).cloned().unwrap_or_else(|| b.copy_name(&n, &made));
                        made.push(name.clone());
                        let s = copy_named(&b.bodies[i].solid, t, &format!("@{fname}.{}", k + 1));
                        b.bodies.push(Body { name, solid: s });
                    }
                }
                // Features patterned: each hole again where the pattern moves it.
                for id in def["features"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                    let src = self.features.iter().find(|x| x.id == id).ok_or(format!("feature {id} does not exist"))?;
                    if src.kind != "Hole" {
                        return Err(format!("a pattern of a {} {NEEDS_BOOLEANS}; holes can be patterned", src.kind));
                    }
                    let at = p3(&src.def["position"]).ok_or("the hole has no position")?;
                    for (k, t) in moves.iter().enumerate() {
                        let mut d2 = src.def.clone();
                        let q = t.point(at * MM) / MM;
                        d2["position"] = json!([q.x, q.y, q.z]);
                        d2.as_object_mut().unwrap().remove("face");
                        let inst = Feature { id: src.id, name: src.name.clone(), kind: "Hole".into(), def: d2, suppressed: false };
                        let before: Vec<(String, Solid)> = b.bodies.iter().map(|x| (x.name.clone(), x.solid.clone())).collect();
                        self.apply(b, &inst).map_err(|e| format!("copy {} of {}: {e}", k + 1, src.name))?;
                        // The copy's faces and edges named after the pattern.
                        let tag = format!("@{fname}.{}", k + 1);
                        for bd in b.bodies.iter_mut() {
                            let old = before.iter().find(|x| x.0 == bd.name).map(|x| &x.1);
                            if old == Some(&bd.solid) {
                                continue;
                            }
                            let fid = format!("F{}", src.id);
                            for (fi, fc) in bd.solid.faces.iter_mut().enumerate() {
                                let Some(fc) = fc else { continue };
                                let was = old.and_then(|o| o.faces.get(fi)).and_then(|x| x.as_ref()).is_some();
                                if fc.name.feature == fid && !was {
                                    fc.name.role = format!("{}{tag}", fc.name.role);
                                }
                            }
                            for (ei, ed) in bd.solid.edges.iter_mut().enumerate() {
                                let Some(ed) = ed else { continue };
                                let was = old.and_then(|o| o.edges.get(ei)).and_then(|x| x.as_ref()).is_some();
                                if ed.name.feature == fid && !was {
                                    ed.name.role = format!("{}{tag}", ed.name.role);
                                }
                            }
                        }
                    }
                }
            }
            k => return Err(format!("{k} is not built by this engine yet")),
        }
        for bd in &b.bodies {
            let faults = bd.solid.check();
            if !faults.is_empty() {
                return Err(format!("{} would not be a valid solid ({})", bd.name, faults[0]));
            }
        }
        Ok(made)
    }
}

/// A rigid move: a turn of `angle`° about `rotate_axis` through the origin, then `translate` (mm).
pub fn move_of(def: &Value) -> Result<Transform, String> {
    let t = p3(&def["translate"]).unwrap_or(Vec3::ZERO) * MM;
    let a = num(&def["angle"]).unwrap_or(0.0);
    let r = if a != 0.0 {
        let ax = p3(&def["rotate_axis"]).unwrap_or(Vec3::Z);
        let o = p3(&def["rotate_origin"]).unwrap_or(Vec3::ZERO) * MM;
        Transform::rotation(o, ax, a * PI / 180.0).ok_or("the turning axis has no direction")?
    } else {
        Transform::IDENTITY
    };
    Ok(r.then(&Transform::translation(t)))
}

fn axis_named(v: &Value) -> Option<Vec3> {
    match v.as_str() {
        Some("X") | Some("x") => Some(Vec3::X),
        Some("Y") | Some("y") => Some(Vec3::Y),
        Some("Z") | Some("z") => Some(Vec3::Z),
        _ => p3(v),
    }
}

/// The moves of a pattern's copies (not the original): rows and columns, or round an axis.
pub fn pattern_of(def: &Value, circular: bool) -> Result<Vec<Transform>, String> {
    let p = &def["pattern"];
    let mut out = vec![];
    if circular {
        let n = need(p, "count")?.round() as usize;
        let total = num(&p["angle"]).unwrap_or(360.0);
        let ax = axis_named(&p["axis"]).ok_or("the pattern's axis must be X, Y, Z or a direction")?;
        let o = p3(&p["origin"]).unwrap_or(Vec3::ZERO) * MM;
        if n < 2 {
            return Err("a pattern needs at least two copies (the original included)".into());
        }
        let step = if (total - 360.0).abs() < 1e-9 { total / n as f64 } else { total / (n - 1) as f64 };
        for k in 1..n {
            out.push(Transform::rotation(o, ax, step * k as f64 * PI / 180.0).ok_or("the pattern's axis has no direction")?);
        }
    } else {
        let d1 = axis_named(&p["dir1"]).and_then(|d| d.unit()).ok_or("the first direction must be a direction")?;
        let (n1, s1) = (need(p, "count1")?.round() as usize, need(p, "spacing1")? * MM);
        let (d2, n2, s2) = match axis_named(&p["dir2"]).and_then(|d| d.unit()) {
            Some(d) => (d, num(&p["count2"]).unwrap_or(1.0).round() as usize, num(&p["spacing2"]).unwrap_or(0.0) * MM),
            None => (Vec3::Y, 1, 0.0),
        };
        if n1 * n2 < 2 {
            return Err("a pattern needs at least two copies (the original included)".into());
        }
        for j in 0..n2.max(1) {
            for i in 0..n1.max(1) {
                if i + j > 0 {
                    out.push(Transform::translation(d1 * (s1 * i as f64) + d2 * (s2 * j as f64)));
                }
            }
        }
    }
    Ok(out)
}

/// A construction plane: `{"type": "offset", "base", "offset"}` (mm; base an origin plane, a
/// plane's name or a flat face `{"face": [x, y, z]}`), `{"type": "three_points", "points"}` or
/// `{"type": "angle", "base", "axis": "x" | "y", "angle"}` (turned about the base plane's x or y
/// axis), `{"type": "midplane", "a", "b"}` (halfway between two parallel flat faces).
pub fn plane_of(b: &Built, def: &Value) -> Result<Frame, String> {
    let base = |v: &Value| -> Result<Frame, String> {
        match v {
            Value::String(s) => named_plane(b, s).ok_or(format!("there is no plane {s}")),
            v => {
                let at = p3(&v["face"]).ok_or("the base must be a plane's name or a face")? * MM;
                flat_face_at(b, at, v["body"].as_str()).map(|x| Frame { o: at - x.2.z * x.2.local(at).z, ..x.2 }).ok_or("the face picked is not flat".into())
            }
        }
    };
    match def["type"].as_str().unwrap_or("offset") {
        "offset" => {
            let f = base(&def["base"])?;
            Ok(Frame { o: f.o + f.z * (num(&def["offset"]).unwrap_or(0.0) * MM), ..f })
        }
        "three_points" => {
            let pts: Vec<Vec3> = def["points"].as_array().map(|a| a.iter().filter_map(p3).map(|p| p * MM).collect()).unwrap_or_default();
            let [a, p, q] = pts[..] else { return Err("a plane through three points needs three points".into()) };
            let z = (p - a).cross(q - a);
            if z.norm() <= 1e-12 * (p - a).norm().max(1e-300) * (q - a).norm().max(1e-300) {
                return Err("the three points are on one line".into());
            }
            Frame::new(a, z, p - a).ok_or("the three points are on one line".into())
        }
        "angle" => {
            let f = base(&def["base"])?;
            let ax = if def["axis"].as_str() == Some("y") { f.y } else { f.x };
            let t = Transform::rotation(f.o, ax, need(def, "angle")? * PI / 180.0).ok_or("no axis")?;
            Ok(f.transformed(&t))
        }
        "midplane" => {
            let (fa, fb) = (base(&def["a"])?, base(&def["b"])?);
            if fa.z.cross(fb.z).norm() > 1e-9 {
                return Err("the two faces are not parallel".into());
            }
            let d = fb.local(fa.o).z;
            Ok(Frame { o: fa.o - fb.z * (d / 2.0), ..fa })
        }
        t => Err(format!("a plane of type {t} is not built by this engine yet")),
    }
}

/// A construction axis: `{"type": "two_points", "a", "b"}` (mm), `{"type": "edge", "edge":
/// [x, y, z]}` (a straight edge at that point) or `{"type": "cylinder", "face": [x, y, z]}` (the
/// axis of a round face there).
pub fn axis_of(b: &Built, def: &Value) -> Result<(Point3, Vec3), String> {
    match def["type"].as_str().unwrap_or("two_points") {
        "two_points" => {
            let (a, c) = (p3(&def["a"]).ok_or("`a` must be a point")? * MM, p3(&def["b"]).ok_or("`b` must be a point")? * MM);
            Ok((a, (c - a).unit().ok_or("the two points are the same")?))
        }
        "edge" | "cylinder" => {
            let at = p3(if def["type"] == "edge" { &def["edge"] } else { &def["face"] }).ok_or("the place picked must be [x, y, z]")? * MM;
            let mut best: Option<(f64, Point3, Vec3)> = None;
            for bd in &b.bodies {
                let s = &bd.solid;
                let tol = s.tol();
                if def["type"] == "edge" {
                    for e in s.edge_ids() {
                        if let Some(CurveGeom::Line(l)) = &s.e(e).curve {
                            let t = (at - l.o).dot(l.d).clamp(l.t0, l.t1);
                            let d = (l.o + l.d * t).dist(at);
                            if best.is_none_or(|x| d < x.0) {
                                best = Some((d, l.o + l.d * l.t0, l.d));
                            }
                        }
                    }
                } else {
                    for f in s.face_ids() {
                        if let Some(SurfGeom::Cylinder(c)) = &s.f(f).surface {
                            let l = c.frame.local(at);
                            let d = (l.x.hypot(l.y) - c.r).abs();
                            if best.is_none_or(|x| d < x.0) {
                                best = Some((d, c.frame.o, c.frame.z));
                            }
                        }
                    }
                }
                let _ = tol;
            }
            let (d, o, z) = best.ok_or("nothing straight or round there")?;
            if d > 1e-6 {
                return Err("the place picked is not on a straight edge or a round face".into());
            }
            Ok((o, z))
        }
        t => Err(format!("an axis of type {t} is not built by this engine yet")),
    }
}
