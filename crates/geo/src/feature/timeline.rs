//! The feature timeline: an ordered history of features, each with its parameters (as the
//! window shows and edits them), replayed from the start to build the solids. Rolling back
//! replays only the features before the marker; a suppressed feature is passed over; editing a
//! feature's parameters, or a sketch it uses, replays the history again. Every face and edge is
//! named by the feature that made it ("F<id>") and its role there, so a replay with the same
//! topology gives the same names whatever the sizes: what supports and loads hang on.
//!
//! Lengths in the parameters are the window's millimetres and angles its degrees; the solids
//! are built in metres.

use super::cut::{cut, face_under, Depth};
use crate::boolean::{self, boolean, Op};
use super::place::{copy_named, glue, mirrored, reflection, rename};
use super::profile::region_profile;
use super::sweep::{moved, sweep, Path};
use crate::basics::{v2, v3, Bbox, Frame, Point3, Transform, Vec3};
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
    /// Move, Mirror, RectangularPattern, CircularPattern, ConstructionPlane, ConstructionAxis,
    /// and (G5) Sphere, Cone, Combine, SplitBody, SplitFace.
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
    /// The name a further piece of `base` gets: "base (1)", "base (2)", … the first not taken.
    fn lump_name(&self, base: &str, taken: &[String]) -> String {
        (1..).map(|k| format!("{base} ({k})")).find(|n| self.body(n).is_none() && !taken.contains(n)).unwrap()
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

    /// An extrusion or a turn (as a new solid, joined, intersected or cut), its profiles moved
    /// by `t` and the names of its faces followed by `sfx` (a copy in a pattern).
    #[allow(clippy::too_many_arguments)]
    fn extrude(&self, b: &mut Built, kind: &str, def: &Value, fname: &str, sfx: &str, t: &Transform, made: &mut Vec<String>, given: &[String], mut tools: Option<&mut Vec<Solid>>) -> Result<(), String> {
        let add = |b: &mut Built, s: Solid, made: &mut Vec<String>| {
            let name = given.get(made.len()).filter(|n| b.body(n).is_none()).cloned().unwrap_or_else(|| b.fresh_name(made));
            made.push(name.clone());
            b.bodies.push(Body { name, solid: s });
        };
        let d = self.doc(get(def, "sketch").as_u64().ok_or("`sketch` must be a sketch id")?)?;
        let ps: Vec<Profile> = profiles(d, &def["profiles"])?.iter().map(|p| tagged(&moved(p, t), sfx)).collect();
        let n = t.vector(sketch_frame(d).z);
        let op = get(def, "operation").as_str().unwrap_or("new_body");
        let cutting = op == "cut";
        for p in ps {
            let s = if kind == "Extrude" {
                let dir = get(def, "extent.direction").as_str().unwrap_or("positive");
                if cutting {
                    let depth = if get(def, "extent.type").as_str() == Some("through_all") { Depth::Through } else { Depth::Blind(need(def, "extent.distance")? * MM) };
                    // The cut's far face named as an extrusion's end the same way would be.
                    let (start, far) = match dir {
                        "negative" => ("start", "bottom"),
                        "symmetric" | "two_sided" => ("bottom", "top"),
                        _ => ("start", "top"),
                    };
                    // Exactly by Euler operators where that is proven; else by the Boolean.
                    let under = b.bodies.iter().enumerate().find_map(|(i, bd)| face_under(&bd.solid, &p).map(|f| (i, f)));
                    if let Some(ts) = tools.as_deref_mut() {
                        ts.push(cut_tool(b, &p, under, depth, dir, fname, &format!("{start}{sfx}"), &format!("{far}{sfx}"))?);
                        continue;
                    }
                    if let Some((bi, face)) = under {
                        if let Ok(s) = cut(&b.bodies[bi].solid, face, &p, depth, fname, &format!("{far}{sfx}")) {
                            b.bodies[bi].solid = s;
                            continue;
                        }
                    }
                    let tool = cut_tool(b, &p, under, depth, dir, fname, &format!("{start}{sfx}"), &format!("{far}{sfx}"))?;
                    subtract_tool(b, &tool, fname)?;
                    continue;
                }
                let h = need(def, "extent.distance")? * MM;
                if h.is_nan() || h <= 0.0 {
                    return Err("the distance must be a positive length".into());
                }
                match dir {
                    "negative" => sweep(&p, &Path::Line(-n * h), fname, &format!("start{sfx}"), &format!("bottom{sfx}"))?,
                    "symmetric" => sweep(&moved(&p, &Transform::translation(-n * (h / 2.0))), &Path::Line(n * h), fname, &format!("bottom{sfx}"), &format!("top{sfx}"))?,
                    "two_sided" => {
                        let h2 = need(def, "extent.distance2")? * MM;
                        sweep(&moved(&p, &Transform::translation(-n * h2)), &Path::Line(n * (h + h2)), fname, &format!("bottom{sfx}"), &format!("top{sfx}"))?
                    }
                    _ => sweep(&p, &Path::Line(n * h), fname, &format!("start{sfx}"), &format!("top{sfx}"))?,
                }
            } else {
                let sf = sketch_frame(d).transformed(t);
                let ax = match get(def, "axis.axis").as_str() {
                    Some("x") => sf.x,
                    _ => sf.y,
                };
                let a = need(def, "angle")?;
                if !(a > 0.0 && a <= 360.0) {
                    return Err("the angle must be more than 0° and at most 360°".into());
                }
                let s = if (a - 360.0).abs() < 1e-9 {
                    revolve(&p, sf.o, ax, fname)?
                } else {
                    // Turned so the profile sets off along the sketch's normal.
                    let q = p.loops[0].iter().map(|x| x.curve.point(0.5 * (x.curve.range().0 + x.curve.range().1))).max_by(|u, v| (*u - sf.o).cross(ax).norm().total_cmp(&(*v - sf.o).cross(ax).norm())).unwrap_or(sf.o);
                    let z = if ax.cross(q - sf.o).dot(n) >= 0.0 { ax } else { -ax };
                    let axis = Frame::with_z(sf.o, z).ok_or("the axis has no direction")?;
                    sweep(&p, &Path::Turn { axis, angle: a * PI / 180.0 }, fname, &format!("start{sfx}"), &format!("end{sfx}"))?
                };
                if cutting {
                    match tools.as_deref_mut() {
                        Some(ts) => ts.push(s),
                        None => subtract_tool(b, &s, fname)?,
                    }
                    continue;
                }
                s
            };
            match op {
                "join" | "intersect" => combine_into(b, s, op, fname, made, given)?,
                _ => add(b, s, made),
            }
        }
        Ok(())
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
            "Extrude" | "Revolve" => self.extrude(b, &f.kind, def, &fname, "", &Transform::IDENTITY, &mut made, &given, None)?,
            "Sphere" => {
                let c = p3(&def["center"]).unwrap_or(Vec3::ZERO) * MM;
                let r = need(def, "radius")? * MM;
                let mut s = crate::brep::build::sphere(&Frame { o: c, ..Frame::WORLD }, r, &fname)?;
                rename_roles(&mut s, &[("surface", "face:0")], &fname);
                add(b, s, &mut made);
            }
            "Cone" => {
                let c = p3(&def["base"]).unwrap_or(Vec3::ZERO) * MM;
                let (r, rt, h) = (need(def, "radius")? * MM, num(&def["top_radius"]).unwrap_or(0.0) * MM, need(def, "height")? * MM);
                let mut s = crate::brep::build::cone(&Frame { o: c, ..Frame::WORLD }, r, rt, h, &fname)?;
                rename_roles(&mut s, &[("side", "face:0"), ("bottom", "face:1"), ("top", "face:2")], &fname);
                add(b, s, &mut made);
            }
            "Combine" => {
                let target = def["target"].as_str().ok_or("`target` must be a solid's name")?;
                let tools = strs(&def["tools"]);
                if tools.is_empty() {
                    return Err("pick at least one other solid to combine with".into());
                }
                let op = match def["operation"].as_str().unwrap_or("join") {
                    "join" => Op::Union,
                    "cut" => Op::Subtract,
                    "intersect" => Op::Intersect,
                    o => return Err(format!("there is no operation {o}: join, cut or intersect")),
                };
                let ti = b.bodies.iter().position(|x| x.name == target).ok_or(format!("there is no solid {target}"))?;
                let before = b.bodies[ti].solid.clone();
                let mut s = before.clone();
                let others: Vec<&Solid> = tools.iter().filter(|t| *t != target).map(|t| b.body(t).map(|x| &x.solid).ok_or(format!("there is no solid {t}"))).collect::<Result<_, _>>()?;
                if op == Op::Intersect {
                    // What all of them share.
                    for t in others {
                        s = boolean(&s, t, op, &fname)?;
                    }
                } else if let Some((first, rest)) = others.split_first() {
                    // The tools as one solid, then one Boolean with the target.
                    let mut tool = (*first).clone();
                    for t in rest {
                        tool = boolean(&tool, t, Op::Union, &fname)?;
                    }
                    s = boolean(&s, &tool, op, &fname)?;
                }
                b.bodies.retain(|x| x.name == target || !tools.contains(&x.name));
                // A result in pieces: each a solid, "Body1", "Body1 (1)", …
                let ls = boolean::lumps(&s, &before);
                let ti = b.bodies.iter().position(|x| x.name == target).unwrap();
                b.bodies[ti].solid = ls[0].clone();
                for (k, l) in ls.into_iter().enumerate().skip(1) {
                    let nm = given.get(made.len()).cloned().filter(|n| b.body(n).is_none()).unwrap_or_else(|| b.lump_name(target, &made));
                    made.push(nm.clone());
                    b.bodies.insert(ti + k, Body { name: nm, solid: l });
                }
            }
            "SplitBody" => {
                let name = def["body"].as_str().ok_or("`body` must be a solid's name")?;
                let (o, nrm) = split_plane(b, &def["plane"])?;
                let i = b.bodies.iter().position(|x| x.name == name).ok_or(format!("there is no solid {name}"))?;
                // The piece the normal points to keeps the name, the other is "… (1)".
                let (lo, hi) = boolean::split_by_plane(&b.bodies[i].solid, o, nrm, &fname)?;
                b.bodies[i].solid = hi;
                let nm = given.first().cloned().filter(|n| b.body(n).is_none()).unwrap_or_else(|| b.lump_name(name, &made));
                made.push(nm.clone());
                b.bodies.insert(i + 1, Body { name: nm, solid: lo });
            }
            "SplitFace" => {
                let name = def["body"].as_str();
                let (o, nrm) = split_plane(b, &def["plane"])?;
                let at = def["faces"].as_array().and_then(|a| a.first()).and_then(p3).ok_or("`faces` must list a point on the face")? * MM;
                let (i, face) = b.bodies.iter().enumerate().filter(|(_, x)| name.is_none_or(|n| n == x.name)).find_map(|(i, x)| boolean::face_at(&x.solid, at).map(|f| (i, f.0))).ok_or("there is no face at the point picked")?;
                b.bodies[i].solid = boolean::split_face(&b.bodies[i].solid, face, o, nrm, &fname)?;
            }
            "Hole" => hole(b, def, &fname, "")?,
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
                        let joined = glue(&b.bodies[i].solid, &s, pl.o, pl.z).or_else(|_| boolean(&b.bodies[i].solid, &s, Op::Union, &fname))?;
                        b.bodies[i].solid = joined;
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
                // Features patterned: each hole, cut or boss again where the pattern moves it,
                // its new faces named after the pattern ("@F5.1").
                for id in def["features"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
                    let src = self.features.iter().find(|x| x.id == id).ok_or(format!("feature {id} does not exist"))?;
                    let sname = format!("F{}", src.id);
                    // The copies of a cut taken away together, as one solid.
                    if matches!(src.kind.as_str(), "Extrude" | "Revolve") && get(&src.def, "operation").as_str() == Some("cut") {
                        let mut ts = vec![];
                        for (k, t) in moves.iter().enumerate() {
                            self.extrude(b, &src.kind, &src.def, &sname, &format!("@{fname}.{}", k + 1), t, &mut made, &given, Some(&mut ts)).map_err(|e| format!("copy {} of {}: {e}", k + 1, src.name))?;
                        }
                        let Some((first, rest)) = ts.split_first() else { continue };
                        let mut tool = first.clone();
                        for x in rest {
                            tool = boolean(&tool, x, Op::Union, &fname)?;
                        }
                        subtract_tool(b, &tool, &fname)?;
                        continue;
                    }
                    for (k, t) in moves.iter().enumerate() {
                        let tag = format!("@{fname}.{}", k + 1);
                        let r = match src.kind.as_str() {
                            "Hole" => {
                                let at = p3(&src.def["position"]).ok_or("the hole has no position")?;
                                let mut d2 = src.def.clone();
                                let q = t.point(at * MM) / MM;
                                d2["position"] = json!([q.x, q.y, q.z]);
                                d2.as_object_mut().unwrap().remove("face");
                                hole(b, &d2, &sname, &tag)
                            }
                            "Extrude" | "Revolve" if get(&src.def, "operation").as_str() == Some("join") => self.extrude(b, &src.kind, &src.def, &sname, &tag, t, &mut made, &given, None),
                            other => return Err(format!("a pattern of a {other} feature is not built by this engine yet; holes, cuts, joined extrusions and solids can be patterned")),
                        };
                        r.map_err(|e| format!("copy {} of {}: {e}", k + 1, src.name))?;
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

/// A hole of radius r at c (on face `face`, flat), drilled square to the face to `depth`, with a
/// counterbore (radius, depth) first: exactly by Euler operators, or refused (the caller then
/// uses the Boolean).
#[allow(clippy::too_many_arguments)]
fn exact_hole(s: &Solid, face: FId, at: Point3, r: f64, depth: Depth, cb: Option<(f64, f64)>, fname: &str, sfx: &str) -> Result<Solid, String> {
    let nm = |r: &str| format!("{r}{sfx}");
    let Some(SurfGeom::Plane(pl)) = &s.f(face).surface else { return Err("a curved face".into()) };
    let z = if s.f(face).sense { pl.frame.z } else { -pl.frame.z };
    let fr = Frame { o: pl.frame.o, x: pl.frame.x, y: z.cross(pl.frame.x), z };
    let c = at - fr.z * fr.local(at).z;
    let mut s = s.clone();
    let (mut fc, mut c0) = (face, c);
    if let Some((cr, cdp)) = cb {
        s = cut(&s, fc, &circle(&fr, c0, cr, &nm("cbore:side:0")), Depth::Blind(cdp), fname, &nm("cbore:base"))?;
        fc = s.face_ids().find(|&x| s.f(x).name == Name::new(fname, &nm("cbore:base"))).ok_or("the counterbore has no floor")?;
        c0 = c - fr.z * cdp;
    }
    cut(&s, fc, &circle(&fr, c0, r, &nm("bore:side:0")), depth, fname, &nm("bore:base"))
}

/// The solid a hole takes away: a cylinder of radius r from `lift` outside the face at c (its
/// outward normal n) down to `depth` below c, or right through the solid; its wall named
/// `side`, its floor `base`.
#[allow(clippy::too_many_arguments)]
fn hole_tool(c: Point3, n: Vec3, r: f64, depth: Depth, lift: f64, s: &Solid, fname: &str, side: &str, base: &str) -> Result<Solid, String> {
    let fr = Frame::with_z(c + n * lift, n).ok_or("the face has no normal")?;
    let len = match depth {
        Depth::Blind(d) if d > 0.0 && d.is_finite() => d + lift,
        Depth::Blind(_) => return Err("the depth must be a positive length".into()),
        Depth::Through => lift + 2.0 * s.bbox().diagonal() + (c - s.bbox().centre()).norm(),
    };
    sweep(&circle(&fr, fr.o, r, side), &Path::Line(-n * len), fname, "bore:top", base)
}

/// The solid an extruded cut takes away: the profile swept into the solid square to the flat
/// face it lies on, or (on no face) the way the extent says, to the depth or right through; its
/// ends named `start` and `far`.
#[allow(clippy::too_many_arguments)]
fn cut_tool(b: &Built, p: &Profile, under: Option<(usize, FId)>, depth: Depth, dir: &str, fname: &str, start: &str, far: &str) -> Result<Solid, String> {
    let mut all = Bbox::default();
    for bd in &b.bodies {
        all = all.union(&bd.solid.bbox());
    }
    if all.is_empty() {
        return Err("there is no solid to cut".into());
    }
    let reach = 2.0 * all.diagonal() + (p.frame.o - all.centre()).norm();
    let n = p.frame.z;
    let (from, len, along) = match under {
        Some((bi, f)) => {
            let s = &b.bodies[bi].solid;
            let Some(SurfGeom::Plane(pl)) = &s.f(f).surface else { return Err("the face is not flat".into()) };
            let out = if s.f(f).sense { pl.frame.z } else { -pl.frame.z };
            let l = match depth {
                Depth::Blind(d) => d,
                Depth::Through => reach,
            };
            (0.0, l, -out)
        }
        None => match (depth, dir) {
            (Depth::Through, _) | (_, "symmetric") => {
                let l = match depth {
                    Depth::Blind(d) => d,
                    Depth::Through => 2.0 * reach,
                };
                (-l / 2.0, l, n)
            }
            (Depth::Blind(d), "negative") => (0.0, d, -n),
            (Depth::Blind(d), _) => (0.0, d, n),
        },
    };
    if !(len > 0.0 && len.is_finite()) {
        return Err("the depth must be a positive length".into());
    }
    let q = moved(p, &Transform::translation(along * from));
    sweep(&q, &Path::Line(along * len), fname, start, far)
}

/// A profile with `sfx` after each piece's tag.
fn tagged(p: &Profile, sfx: &str) -> Profile {
    if sfx.is_empty() {
        return p.clone();
    }
    Profile { frame: p.frame, loops: p.loops.iter().map(|l| l.iter().map(|q| ProfilePiece { curve: q.curve.clone(), tag: format!("{}{sfx}", q.tag) }).collect()).collect() }
}

/// A hole (`def` as the Hole feature has it) into the face at its place, by its lasting name if
/// it is still there, else the face at the point: exactly by Euler operators on a flat face where
/// that is proven, else by the Boolean (a curved face, across an edge, breaking into other
/// faces). Its faces are named "bore:side:0", "bore:base" (and "cbore:…") followed by `sfx`.
fn hole(b: &mut Built, def: &Value, fname: &str, sfx: &str) -> Result<(), String> {
    let at = p3(&def["position"]).ok_or("`position` must be [x, y, z]")? * MM;
    let dia = need(def, "diameter")? * MM;
    if dia.is_nan() || dia <= 0.0 {
        return Err("the diameter must be a positive length".into());
    }
    let hit = def["face"].as_str().and_then(|nm| b.bodies.iter().enumerate().find_map(|(i, bd)| face_by_name(&bd.solid, nm).map(|f| (i, f)))).or_else(|| b.bodies.iter().enumerate().find_map(|(i, bd)| boolean::face_at(&bd.solid, at).map(|f| (i, f.0))));
    let (bi, face) = hit.ok_or("the hole's place is not on a face of a solid")?;
    let depth = match num(get(def, "depth")) {
        Some(d) => Depth::Blind(d * MM),
        None => Depth::Through,
    };
    let cb = match (num(get(def, "hole.cb_diameter")), num(get(def, "hole.cb_depth"))) {
        (Some(cd), Some(cdp)) => Some((cd * MM / 2.0, cdp * MM)),
        _ => None,
    };
    let nm = |r: &str| format!("{r}{sfx}");
    if let Ok(s) = exact_hole(&b.bodies[bi].solid, face, at, dia / 2.0, depth, cb, fname, sfx) {
        b.bodies[bi].solid = s;
        return Ok(());
    }
    let s = &b.bodies[bi].solid;
    let (c, nout) = boolean::face_point(s, face, at).ok_or("the hole's place is not on its face")?;
    let mut s = s.clone();
    let lift = dia + s.bbox().diagonal() * 1e-3;
    let (mut c0, mut extra) = (c, 0.0);
    if let Some((cr, cdp)) = cb {
        let t = hole_tool(c, nout, cr, Depth::Blind(cdp), lift, &s, fname, &nm("cbore:side:0"), &nm("cbore:base"))?;
        s = boolean(&s, &t, Op::Subtract, fname)?;
        c0 = c - nout * cdp;
        extra = cdp;
    }
    let t = hole_tool(c0, nout, dia / 2.0, depth, lift + extra, &s, fname, &nm("bore:side:0"), &nm("bore:base"))?;
    b.bodies[bi].solid = boolean(&s, &t, Op::Subtract, fname)?;
    Ok(())
}

/// Takes `tool` away from every solid it overlaps; refused if it meets none.
fn subtract_tool(b: &mut Built, tool: &Solid, fname: &str) -> Result<(), String> {
    let tb = tool.bbox();
    let mut hit = false;
    for bd in b.bodies.iter_mut() {
        if !bd.solid.bbox().overlaps(&tb, 0.0) {
            continue;
        }
        let v0 = bd.solid.mass().map_or(0.0, |m| m.volume);
        let s = boolean(&bd.solid, tool, Op::Subtract, fname)?;
        if s.mass().is_some_and(|m| m.volume < v0 * (1.0 - 1e-12)) {
            bd.solid = s;
            hit = true;
        }
    }
    if hit { Ok(()) } else { Err("the cut does not meet any solid".into()) }
}

/// A new solid joined to (or intersected with) the solids it overlaps; a new body if it meets
/// none (join) .
fn combine_into(b: &mut Built, s: Solid, op: &str, fname: &str, made: &mut Vec<String>, given: &[String]) -> Result<(), String> {
    let sb = s.bbox();
    let tol = crate::tol::Tolerance::for_size(sb.diagonal()).linear * 64.0;
    let hits: Vec<usize> = (0..b.bodies.len()).filter(|&i| b.bodies[i].solid.bbox().overlaps(&sb, tol)).collect();
    if hits.is_empty() {
        if op == "intersect" {
            return Err("the extrusion does not meet any solid: nothing would be left".into());
        }
        let name = given.get(made.len()).filter(|n| b.body(n).is_none()).cloned().unwrap_or_else(|| b.fresh_name(made));
        made.push(name.clone());
        b.bodies.push(Body { name, solid: s });
        return Ok(());
    }
    let first = hits[0];
    let mut acc = b.bodies[first].solid.clone();
    if op == "intersect" {
        acc = boolean(&acc, &s, Op::Intersect, fname)?;
        b.bodies[first].solid = acc;
        return Ok(());
    }
    acc = boolean(&acc, &s, Op::Union, fname)?;
    for &i in &hits[1..] {
        acc = boolean(&acc, &b.bodies[i].solid, Op::Union, fname)?;
    }
    b.bodies[first].solid = acc;
    let gone: Vec<String> = hits[1..].iter().map(|&i| b.bodies[i].name.clone()).collect();
    b.bodies.retain(|x| !gone.contains(&x.name));
    Ok(())
}

/// Faces renamed (the primitives' roles as the window names them), the edges after them.
fn rename_roles(s: &mut Solid, map: &[(&str, &str)], fname: &str) {
    for f in s.faces.iter_mut().flatten() {
        if let Some((_, to)) = map.iter().find(|(from, _)| *from == f.name.role) {
            f.name.role = to.to_string();
        }
    }
    s.name_edges(fname);
}

/// A splitting plane: `{"origin", "normal"}` (mm) or a plane's name; (a point, the normal), m.
fn split_plane(b: &Built, v: &Value) -> Result<(Point3, Vec3), String> {
    match v {
        Value::String(n) => named_plane(b, n).map(|f| (f.o, f.z)).ok_or(format!("there is no plane {n}")),
        v => {
            if let Some(n) = v["name"].as_str() {
                return named_plane(b, n).map(|f| (f.o, f.z)).ok_or(format!("there is no plane {n}"));
            }
            let o = p3(&v["origin"]).unwrap_or(Vec3::ZERO) * MM;
            let n = p3(&v["normal"]).and_then(|n| n.unit()).ok_or("the plane's normal must be a direction")?;
            Ok((o, n))
        }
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
