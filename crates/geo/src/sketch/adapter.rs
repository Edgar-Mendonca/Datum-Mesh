//! Answers the window's sketch commands (`sketch.*`, and `parameters.change` for a dimension's
//! value) with this engine, and describes the sketches the way the window draws them (curves as
//! points, the points to snap to, the marks for constraints and dimensions, the closed regions,
//! the status and the degrees of freedom), so that the window can later switch to it. Lengths
//! are the window's millimetres, angles degrees, as the window sends them. Not wired into the
//! window yet (docs/PLAN-GEOMETRY.md: the old engine answers until ours passes every test).

use super::cons::{Ent, Kind};
use super::geom2::{ang, seg_of};
use super::tools::Made;
use super::{positive, regions, Geom, Sketch};
use crate::basics::{v2, Vec2};
use serde_json::{json, Value};
use std::f64::consts::PI;

/// One sketch with the names the window knows its parts by.
#[derive(Clone, Debug)]
pub struct Doc {
    pub id: u64,
    pub name: String,
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub sk: Sketch,
    pt_name: Vec<String>,
    cv_name: Vec<String>,
    con_name: Vec<String>,
    con_param: Vec<Option<String>>,
    /// What a constraint's mark lists, where the command named it so.
    con_ents: Vec<Option<Vec<String>>>,
    counters: [usize; 8],
}

/// A drag in progress: the points moved and where each was when it began.
#[derive(Clone, Debug)]
struct Drag {
    key: String,
    from: Vec2,
    start: Vec<(usize, Vec2)>,
}

/// The sketches of a design, and which is being edited.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub docs: Vec<Doc>,
    pub active: Option<usize>,
    /// What Cancel goes back to: the sketch as it was when editing began (none: it was new).
    before: Option<Option<Doc>>,
    drag: Option<Drag>,
    /// The id the next sketch gets, less one (the features number their sketches with the rest
    /// of the history).
    pub(crate) next_id: u64,
}

const L: usize = 0;
const C: usize = 1;
const A: usize = 2;
const E: usize = 3;
const S: usize = 4;
const P: usize = 5;
const K: usize = 6;
const D: usize = 7;

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => {
            let t = s.trim().trim_end_matches("mm").trim_end_matches("deg").trim_end_matches('°').trim();
            t.parse().ok()
        }
        _ => None,
    }
}
fn pt2(v: &Value) -> Option<Vec2> {
    Some(v2(v.get(0)?.as_f64()?, v.get(1)?.as_f64()?))
}
fn need<'a>(p: &'a Value, k: &str) -> Result<&'a Value, String> {
    p.get(k).filter(|v| !v.is_null()).ok_or(format!("missing parameter `{k}`"))
}
fn need_pt(p: &Value, k: &str) -> Result<Vec2, String> {
    pt2(need(p, k)?).ok_or(format!("`{k}` must be a point [x, y]"))
}
fn need_num(p: &Value, k: &str) -> Result<f64, String> {
    num(need(p, k)?).ok_or(format!("`{k}` must be a number"))
}
fn ids(p: &Value, k: &str) -> Result<Vec<String>, String> {
    need(p, k)?.as_array().ok_or(format!("`{k}` must be a list of ids"))?.iter().map(|v| v.as_str().map(String::from).ok_or(format!("`{k}` must be a list of ids"))).collect()
}
fn s(p: &Value, k: &str) -> Result<String, String> {
    need(p, k)?.as_str().map(String::from).ok_or(format!("`{k}` must be an id"))
}
fn xy(v: Vec2) -> Value {
    json!([v.x, v.y])
}

impl Doc {
    fn new(id: u64, origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Doc {
        let mut d = Doc { id, name: format!("Sketch{id}"), origin, x, y, sk: Sketch::new(), pt_name: vec![], cv_name: vec![], con_name: vec![], con_param: vec![], con_ents: vec![], counters: [0; 8] };
        let o = d.sk.lone_point(v2(0.0, 0.0));
        let p = match d.sk.curves[o].geom {
            Geom::Point { p } => p,
            _ => unreachable!(),
        };
        d.sk.ground.push(p);
        d.sync();
        d.pt_name[p] = "origin".into();
        d.cv_name[o] = String::new();
        d.sk.solve();
        d
    }
    /// The name the window knows curve k by (l1, c2, …).
    pub fn curve_name(&self, k: usize) -> &str {
        self.cv_name.get(k).map(String::as_str).unwrap_or("")
    }
    fn next(&mut self, k: usize, prefix: &str) -> String {
        self.counters[k] += 1;
        format!("{prefix}{}", self.counters[k])
    }
    /// Grows the name lists to the sketch's size.
    fn sync(&mut self) {
        self.pt_name.resize(self.sk.points.len(), String::new());
        self.cv_name.resize(self.sk.curves.len(), String::new());
        self.con_name.resize(self.sk.cons.len(), String::new());
        self.con_param.resize(self.sk.cons.len(), None);
        self.con_ents.resize(self.sk.cons.len(), None);
    }
    /// Names what an operation made: curves by kind (l, c, a, e, s), points by their curve and
    /// role when `own` (l1.start, a1.center), else p1, p2 … with the centres of new circles and
    /// arcs named after them (unless `copies`), constraints k1 …, dimensions' values d1 ….
    fn name(&mut self, m: &Made, own: bool, copies: bool) {
        self.sync();
        for &c in &m.curves {
            let (k, pre) = match self.sk.curves[c].geom {
                Geom::Line { .. } => (L, "l"),
                Geom::Circle { .. } => (C, "c"),
                Geom::Arc { .. } => (A, "a"),
                Geom::Ellipse { .. } => (E, "e"),
                Geom::Spline { .. } => (S, "s"),
                Geom::Point { .. } => continue,
            };
            self.cv_name[c] = self.next(k, pre);
        }
        for &p in &m.points {
            if !self.pt_name[p].is_empty() {
                continue;
            }
            let role = m.curves.iter().find_map(|&c| {
                let g = &self.sk.curves[c].geom;
                let r = match *g {
                    Geom::Line { a, b } => (a == p).then_some("start").or((b == p).then_some("end")),
                    Geom::Circle { c, .. } => (c == p).then_some("center"),
                    Geom::Arc { c, s, e } => (c == p).then_some("center").or((s == p).then_some("start")).or((e == p).then_some("end")),
                    _ => None,
                };
                r.map(|r| (c, r))
            });
            self.pt_name[p] = match role {
                Some((c, r)) if own && !self.cv_name[c].is_empty() => format!("{}.{r}", self.cv_name[c]),
                Some((c, "center")) if !copies && !self.cv_name[c].is_empty() => format!("{}.center", self.cv_name[c]),
                _ => self.next(P, "p"),
            };
        }
        for &k in &m.cons {
            self.con_name[k] = self.next(K, "k");
            if self.sk.cons[k].kind.is_dimension() && !self.sk.cons[k].hidden {
                self.con_param[k] = Some(self.next(D, "d"));
            }
        }
        // Constraints the engine made on its own (a split's ties) get names too.
        for k in 0..self.sk.cons.len() {
            if self.con_name[k].is_empty() {
                self.con_name[k] = self.next(K, "k");
            }
        }
    }
    fn curve(&self, id: &str) -> Option<usize> {
        self.cv_name.iter().enumerate().find(|(i, n)| n.as_str() == id && self.sk.curves[*i].alive).map(|(i, _)| i)
    }
    fn point(&self, id: &str) -> Option<usize> {
        if let Some((c, role)) = id.rsplit_once('.') {
            if let Some(ci) = self.curve(c) {
                let g = &self.sk.curves[ci].geom;
                return match (g, role) {
                    (Geom::Line { a, .. }, "start") => Some(*a),
                    (Geom::Line { b, .. }, "end") => Some(*b),
                    (Geom::Arc { s, .. }, "start") => Some(*s),
                    (Geom::Arc { e, .. }, "end") => Some(*e),
                    (Geom::Arc { c, .. } | Geom::Circle { c, .. } | Geom::Ellipse { c, .. }, "center") => Some(*c),
                    _ => None,
                };
            }
        }
        self.pt_name.iter().enumerate().find(|(i, n)| n.as_str() == id && self.sk.point_alive(*i)).map(|(i, _)| i)
    }
    fn ent(&self, id: &str) -> Result<Ent, String> {
        self.curve(id).map(Ent::C).or(self.point(id).map(Ent::P)).ok_or(format!("unknown sketch entity `{id}`"))
    }
    fn con(&self, id: &str) -> Option<usize> {
        self.con_name.iter().enumerate().find(|(i, n)| n.as_str() == id && self.sk.cons[*i].alive).map(|(i, _)| i)
    }
    fn ent_name(&self, e: Ent) -> String {
        match e {
            Ent::C(c) => self.cv_name[c].clone(),
            Ent::P(p) => self.pt_name[p].clone(),
        }
    }
    /// The size a tolerance is judged against.
    fn eps(&self) -> f64 {
        1e-9 * self.sk.size().max(1.0)
    }
    /// New points that land on a point already there are held to it (Coincident).
    fn snap(&mut self, m: &mut Made) {
        let eps = self.eps() * 10.0;
        let old: Vec<usize> = (0..self.sk.points.len()).filter(|p| !m.points.contains(p) && self.sk.point_alive(*p)).collect();
        for &p in &m.points.clone() {
            if let Some(&q) = old.iter().find(|&&q| (self.sk.pt(q) - self.sk.pt(p)).norm() <= eps) {
                let k = self.sk.constrain(Kind::Coincident(q, p));
                m.cons.push(k);
            }
        }
    }
    fn label(&self, k: usize) -> String {
        format!("{} ({})", self.con_name[k], self.mark_name(k))
    }
    fn mark_name(&self, k: usize) -> &'static str {
        match self.sk.cons[k].kind {
            Kind::OnCurve(..) => "Coincident",
            Kind::Distance(..) | Kind::HDistance(..) | Kind::VDistance(..) | Kind::PointLine(..) => "LinearDimension",
            Kind::Radius(..) => "RadialDimension",
            Kind::Diameter(..) => "DiameterDimension",
            Kind::Angle { .. } | Kind::LineAngle(..) => "AngularDimension",
            ref o => o.name(),
        }
    }
    /// What a mark lists: the ids, in the order the window expects.
    fn mark_ents(&self, k: usize) -> Vec<String> {
        if let Some(e) = &self.con_ents[k] {
            return e.clone();
        }
        let kind = &self.sk.cons[k].kind;
        let e = kind.ents();
        let ord: Vec<Ent> = match kind {
            Kind::OnCurve(..) | Kind::Midpoint(..) => vec![e[1], e[0]],
            Kind::Symmetric(..) => vec![e[2], e[0], e[1]],
            _ => e,
        };
        ord.into_iter().map(|x| self.ent_name(x)).collect()
    }
    /// Adds a constraint the user asked for: refused if it conflicts with the others, or (a
    /// dimension) if the others already fix what it would.
    fn add_checked(&mut self, kind: Kind, driven: bool, ents: Option<Vec<String>>, text: Option<[f64; 2]>) -> Result<Made, String> {
        kind.check(&self.sk)?;
        let before = self.sk.clone();
        if !kind.is_dimension() {
            self.sk.pre_place(&kind);
        }
        let is_dim = kind.is_dimension();
        let k = self.sk.constrain(kind);
        self.sk.cons[k].driven = driven;
        self.sk.cons[k].text = text;
        let r = self.sk.solve();
        let names = |d: &Doc, v: &[usize]| v.iter().map(|&i| d.label(i)).collect::<Vec<_>>().join(", ");
        self.sync();
        if !driven {
            if let Some((_, with)) = r.conflicts.iter().find(|x| x.0 == k) {
                let msg = format!("that would over-constrain the sketch (conflicts with {})", names(self, with));
                self.restore(before);
                return Err(msg);
            }
            if !r.converged && r.failing.contains(&k) {
                self.restore(before);
                return Err("the sketch cannot be solved with that constraint: no shape meets it with the others".into());
            }
            if is_dim {
                if let Some((_, with)) = r.implied_by.iter().find(|x| x.0 == k) {
                    let msg = format!("that dimension is already determined by {}; add it as a driven (reference) dimension with driven: true", names(self, with));
                    self.restore(before);
                    return Err(msg);
                }
            }
        }
        let mut m = Made { cons: vec![k], ..Made::default() };
        if is_dim {
            m.dims.push(k);
        }
        self.name(&m, false, false);
        self.con_ents[k] = ents;
        Ok(m)
    }
    fn restore(&mut self, before: Sketch) {
        self.sk = before;
        self.sync();
    }

    /// A dimension from the window's picks: `entities` (one or two ids), `type` (auto,
    /// horizontal, vertical, angle, radius, diameter), `value` (mm or degrees; none: as drawn),
    /// `driven`, `text_at` (where its value is placed; it also chooses a line's level, upright or
    /// aligned size, and which of the four angles between two lines).
    fn dimension(&mut self, p: &Value) -> Result<Made, String> {
        let ents = ids(p, "entities")?;
        let ty = p.get("type").and_then(Value::as_str).unwrap_or("auto");
        let driven = p.get("driven").and_then(Value::as_bool).unwrap_or(false);
        let at = p.get("text_at").and_then(pt2);
        let value = p.get("value").and_then(num);
        let es: Vec<Ent> = ents.iter().map(|e| self.ent(e)).collect::<Result<_, _>>()?;
        let sk = &self.sk;
        let line = |e: Ent| match e {
            Ent::C(c) if sk.curves[c].geom.is_line() => Some(c),
            _ => None,
        };
        let as_pt = |e: Ent| match e {
            Ent::P(p) => Some(p),
            Ent::C(c) => match sk.curves[c].geom {
                Geom::Circle { c, .. } | Geom::Arc { c, .. } => Some(c),
                _ => None,
            },
        };
        // Level, upright or along, as the window's preview decides by where the value goes.
        let way = |a: Vec2, b: Vec2| -> &'static str {
            match ty {
                "horizontal" => return "h",
                "vertical" => return "v",
                _ => {}
            }
            let Some(at) = at else { return "a" };
            let l = (b - a).norm();
            let (level, upright) = ((b.y - a.y).abs() <= 1e-9 * l, (b.x - a.x).abs() <= 1e-9 * l);
            let in_x = a.x.min(b.x) <= at.x && at.x <= a.x.max(b.x);
            let in_y = a.y.min(b.y) <= at.y && at.y <= a.y.max(b.y);
            if !level && !upright && in_x && !in_y {
                "h"
            } else if !level && !upright && in_y && !in_x {
                "v"
            } else {
                "a"
            }
        };
        let pp = |p: usize, q: usize, w: &str| -> Kind {
            let (a, b) = (sk.pt(p), sk.pt(q));
            match w {
                "h" => Kind::HDistance(p, q, (b.x - a.x).abs(), if b.x >= a.x { 1.0 } else { -1.0 }),
                "v" => Kind::VDistance(p, q, (b.y - a.y).abs(), if b.y >= a.y { 1.0 } else { -1.0 }),
                _ => Kind::Distance(p, q, (b - a).norm()),
            }
        };
        let pl = |p: usize, l: usize| -> Kind {
            let (a, b) = sk.ends(l).unwrap();
            let s = (b - a).cross(sk.pt(p) - a) / (b - a).norm();
            Kind::PointLine(p, l, s.abs(), if s >= 0.0 { 1.0 } else { -1.0 })
        };
        let (mut kind, mark): (Kind, Option<Vec<String>>) = match es.as_slice() {
            [Ent::C(c)] if line(Ent::C(*c)).is_some() => {
                let Geom::Line { a, b } = sk.curves[*c].geom else { unreachable!() };
                if ty == "angle" {
                    let d = sk.pt(b) - sk.pt(a);
                    (Kind::LineAngle(*c, d.y.atan2(d.x)), None)
                } else if ty == "radius" || ty == "diameter" {
                    return Err("Pick a circle or an arc for a radius or a diameter.".into());
                } else {
                    let w = way(sk.pt(a), sk.pt(b));
                    let k = pp(a, b, w);
                    let m = if w == "a" { Some(vec![ents[0].clone()]) } else { Some(vec![self.pt_name[a].clone(), self.pt_name[b].clone()]) };
                    (k, m)
                }
            }
            [Ent::C(c)] if sk.curves[*c].geom.is_round() => {
                let (_, r) = sk.round(*c).unwrap();
                let dia = ty == "diameter" || (ty != "radius" && matches!(sk.curves[*c].geom, Geom::Circle { .. }));
                (if dia { Kind::Diameter(*c, 2.0 * r) } else { Kind::Radius(*c, r) }, None)
            }
            [e0, e1] => {
                if let (Some(l0), Some(l1)) = (line(*e0), line(*e1)) {
                    let (a0, b0) = sk.ends(l0).unwrap();
                    let (a1, b1) = sk.ends(l1).unwrap();
                    let (u0, u1) = ((b0 - a0).unit().unwrap_or(v2(1.0, 0.0)), (b1 - a1).unit().unwrap_or(v2(1.0, 0.0)));
                    if u0.cross(u1).abs() < 1e-9 && ty != "angle" {
                        let Geom::Line { a, .. } = sk.curves[l1].geom else { unreachable!() };
                        (pl(a, l0), None)
                    } else if u0.cross(u1).abs() < 1e-9 {
                        return Err("Pick two lines that are not parallel for an angle.".into());
                    } else {
                        // Where they cross, and the angle the value is placed in.
                        let t = u1.perp().dot(a1 - a0) / u1.perp().dot(u0);
                        let v = a0 + u0 * t;
                        let signed = |a: Vec2, b: Vec2| a.cross(b).atan2(a.dot(b));
                        let mut pick = (1.0, 1.0, signed(u0, u1));
                        if let Some(at) = at {
                            let w = at - v;
                            for (s0, s1) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                                let (aa, bb) = (u0 * s0, u1 * s1);
                                let (sw, aw) = (signed(aa, bb), signed(aa, w));
                                if aw.signum() == sw.signum() && aw.abs() <= sw.abs() {
                                    pick = (s0, s1, sw);
                                    break;
                                }
                            }
                        }
                        (Kind::Angle { a: l0, b: l1, fa: pick.0, fb: pick.1, theta: pick.2 }, None)
                    }
                } else if let (Some(q), Some(l)) = (as_pt(*e0), line(*e1)) {
                    (pl(q, l), None)
                } else if let (Some(l), Some(q)) = (line(*e0), as_pt(*e1)) {
                    (pl(q, l), None)
                } else if let (Some(p0), Some(p1)) = (as_pt(*e0), as_pt(*e1)) {
                    let w = way(sk.pt(p0), sk.pt(p1));
                    (pp(p0, p1, w), Some(vec![ents[0].clone(), ents[1].clone()]))
                } else {
                    return Err("These cannot be dimensioned together.".into());
                }
            }
            _ => return Err("Dimension one line, circle or arc, or two items.".into()),
        };
        if let Some(v) = value {
            if !(v > 0.0 && v.is_finite()) {
                return Err("A dimension's value must be more than 0.".into());
            }
            kind.set_value(if kind.is_angle() { v * PI / 180.0 } else { v });
        }
        let text = at.and_then(|a| self.encode_text(&kind, a));
        self.add_checked(kind, driven, mark, text)
    }
    /// Where a value placed at `at` is kept relative to its dimension (the window's encoding).
    fn encode_text(&self, k: &Kind, at: Vec2) -> Option<[f64; 2]> {
        match self.frame(k)? {
            Value::Object(f) => {
                let g = |n: &str| pt2(&f[n]);
                match f["k"].as_str()? {
                    "linear" => {
                        let (p0, p1, d) = (g("p0")?, g("p1")?, g("dir")?);
                        let r = at - (p0 + p1) * 0.5;
                        Some([r.dot(d), r.dot(d.perp())])
                    }
                    "angular" => {
                        let v = g("v")?;
                        Some([at.x - v.x, at.y - v.y])
                    }
                    _ => {
                        let c = g("c")?;
                        Some([at.x - c.x, at.y - c.y])
                    }
                }
            }
            _ => None,
        }
    }
    /// What a dimension measures, for the window to draw it.
    fn frame(&self, k: &Kind) -> Option<Value> {
        let sk = &self.sk;
        let lin = |p0: Vec2, p1: Vec2, d: Vec2| json!({"k": "linear", "p0": xy(p0), "p1": xy(p1), "dir": xy(d)});
        Some(match *k {
            Kind::Distance(a, b, _) => lin(sk.pt(a), sk.pt(b), (sk.pt(b) - sk.pt(a)).unit().unwrap_or(v2(1.0, 0.0))),
            Kind::HDistance(a, b, ..) => lin(sk.pt(a), sk.pt(b), v2(1.0, 0.0)),
            Kind::VDistance(a, b, ..) => lin(sk.pt(a), sk.pt(b), v2(0.0, 1.0)),
            Kind::PointLine(p, l, ..) => {
                let (a, b) = sk.ends(l)?;
                let u = (b - a).unit()?;
                let q = sk.pt(p);
                let f = a + u * (q - a).dot(u);
                lin(q, f, (f - q).unit().unwrap_or(u.perp()))
            }
            Kind::Radius(c, _) | Kind::Diameter(c, _) => {
                let (cc, r) = sk.round(c)?;
                json!({"k": "radial", "c": xy(cc), "r": r, "dia": matches!(k, Kind::Diameter(..))})
            }
            Kind::Angle { a, b, fa, fb, .. } => {
                let (a0, a1) = sk.ends(a)?;
                let (b0, b1) = sk.ends(b)?;
                let (u0, u1) = ((a1 - a0) * fa, (b1 - b0) * fb);
                let t = u1.perp().dot(b0 - a0) / u1.perp().dot(u0);
                let v = a0 + u0 * t;
                json!({"k": "angular", "v": xy(v), "d0": xy(u0.unit()?), "sweep": u0.cross(u1).atan2(u0.dot(u1))})
            }
            Kind::LineAngle(l, _) => {
                let (a, b) = sk.ends(l)?;
                json!({"k": "angular", "v": xy(a), "d0": [1.0, 0.0], "sweep": ang(b - a)})
            }
            _ => return None,
        })
    }

    /// The sketch as the window draws it.
    pub fn view(&self) -> Value {
        let sk = &self.sk;
        let mut curves = vec![];
        for (i, c) in sk.alive() {
            if matches!(c.geom, Geom::Point { .. }) {
                continue;
            }
            let Some(seg) = seg_of(sk, i) else { continue };
            let (t0, t1) = seg.range();
            let pts: Vec<Value> = seg.sample(t0, t1, 0.04).into_iter().map(xy).collect();
            let nm = |p: usize| Value::String(self.pt_name[p].clone());
            let (st, en, ce) = match c.geom {
                Geom::Line { a, b } => (nm(a), nm(b), Value::Null),
                Geom::Arc { c, s, e } => (nm(s), nm(e), nm(c)),
                Geom::Circle { c, .. } | Geom::Ellipse { c, .. } => (Value::Null, Value::Null, nm(c)),
                _ => (Value::Null, Value::Null, Value::Null),
            };
            curves.push(json!({"id": self.cv_name[i], "pts": pts, "construction": c.construction, "kind": c.geom.kind(), "start": st, "end": en, "center": ce, "fixed": sk.curve_fixed(i)}));
        }
        let mut order: Vec<usize> = sk.ground.clone();
        order.extend((0..sk.points.len()).filter(|p| !sk.ground.contains(p) && sk.point_alive(*p)));
        let points: Vec<Value> = order.iter().map(|&p| json!({"id": self.pt_name[p], "at": xy(sk.pt(p)), "fixed": sk.point_fixed(p)})).collect();
        let r = &sk.report;
        let mut marks = vec![];
        for (k, c) in sk.cons.iter().enumerate() {
            if !c.alive || c.hidden {
                continue;
            }
            let value = if c.kind.is_dimension() {
                let v = if c.driven { c.kind.measure(sk).map(f64::abs) } else { c.kind.value() };
                v.map(|v| if c.kind.is_angle() { v * 180.0 / PI } else { v })
            } else {
                None
            };
            marks.push(json!({
                "id": self.con_name[k], "name": self.mark_name(k), "value": value, "at": xy(self.mark_at(k)),
                "ents": self.mark_ents(k), "driven": c.driven, "param": if c.driven { None } else { self.con_param[k].clone() },
                "failing": r.failing.contains(&k), "redundant": r.redundant.contains(&k),
                "frame": self.frame(&c.kind), "text": c.text,
            }));
        }
        let regs = regions(sk);
        let regions: Vec<Value> = regs.iter().map(|g| json!({"outer": g.outer.iter().map(|p| xy(*p)).collect::<Vec<_>>(), "holes": g.holes.iter().map(|h| h.iter().map(|p| xy(*p)).collect::<Vec<_>>()).collect::<Vec<_>>(), "area": g.area, "material": g.material})).collect();
        let status = if !r.failing.is_empty() {
            sk.status()
        } else if r.dof == 0 {
            "Solved".to_string()
        } else {
            format!("Solved, {} free", r.dof)
        };
        let conflicts: Vec<String> = r.conflicts.iter().map(|(k, with)| if with.is_empty() { format!("{} cannot be met", self.label(*k)) } else { format!("{} conflicts with {}", self.label(*k), with.iter().map(|&w| self.label(w)).collect::<Vec<_>>().join(", ")) }).collect();
        json!({
            "id": self.id, "name": self.name, "origin": self.origin, "x": self.x, "y": self.y,
            "curves": curves, "points": points, "marks": marks, "profiles": regs.len(), "regions": regions,
            "status": status, "dof": r.dof, "conflicts": conflicts,
        })
    }
    /// Where a mark's label goes: the middle of the first curve or the point it ties.
    fn mark_at(&self, k: usize) -> Vec2 {
        let sk = &self.sk;
        match sk.cons[k].kind.ents().first() {
            Some(Ent::P(p)) => sk.pt(*p),
            Some(Ent::C(c)) => seg_of(sk, *c).map(|s| s.point(0.5 * (s.range().0 + s.range().1))).unwrap_or(v2(0.0, 0.0)),
            None => v2(0.0, 0.0),
        }
    }
    fn reply(&self, m: &Made) -> Value {
        let n = |v: &[usize], f: &dyn Fn(usize) -> String| v.iter().map(|&i| f(i)).filter(|s| !s.is_empty()).collect::<Vec<_>>();
        let cons: Vec<usize> = m.cons.iter().copied().filter(|k| !m.dims.contains(k)).collect();
        json!({
            "created": {"curves": n(&m.curves, &|c| self.cv_name[c].clone()), "points": n(&m.points, &|p| self.pt_name[p].clone()), "constraints": n(&cons, &|k| self.con_name[k].clone()), "dimensions": n(&m.dims, &|k| self.con_name[k].clone())},
            "curves": n(&m.curves, &|c| self.cv_name[c].clone()),
            "sketch": {"dof": self.sk.report.dof, "solved": self.sk.report.failing.is_empty()},
        })
    }
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }
    pub fn active(&self) -> Option<&Doc> {
        self.active.map(|i| &self.docs[i])
    }
    fn doc(&mut self) -> Result<&mut Doc, String> {
        let i = self.active.ok_or("No sketch is being edited: start or edit a sketch first.")?;
        Ok(&mut self.docs[i])
    }
    /// Every sketch, as the window draws them, and which is active.
    pub fn scene(&self) -> Value {
        json!({"sketches": self.docs.iter().map(Doc::view).collect::<Vec<_>>(), "active": self.active.map(|i| self.docs[i].id)})
    }

    /// Runs one window command; its reply, or a message for the user.
    pub fn run(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        match id {
            "sketch.create" => {
                if self.active.is_some() {
                    return Err("Finish the sketch being edited first.".into());
                }
                let plane = need(p, "plane")?;
                let (o, x, y) = match plane {
                    Value::String(s) if s == "XY" => ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                    // The front plane as the window has it: x along X, y down Z (its normal +Y).
                    Value::String(s) if s == "XZ" => ([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
                    Value::String(s) if s == "YZ" => ([0.0; 3], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
                    Value::Object(m) if m.contains_key("x_dir") => {
                        let v3 = |k: &str| -> Result<[f64; 3], String> {
                            let a = m.get(k).and_then(Value::as_array).ok_or(format!("the plane needs `{k}`"))?;
                            let g = |i: usize| a.get(i).and_then(Value::as_f64).ok_or(format!("the plane's `{k}` must be [x, y, z]"));
                            Ok([g(0)?, g(1)?, g(2)?])
                        };
                        (v3("origin")?, v3("x_dir")?, v3("y_dir")?)
                    }
                    _ => return Err("This engine sketches on the origin planes and planes given by origin and axes; a face or a named plane needs the solids (stage G3).".into()),
                };
                self.next_id += 1;
                let d = Doc::new(self.next_id, o, x, y);
                self.docs.push(d);
                self.active = Some(self.docs.len() - 1);
                self.before = Some(None);
                let d = self.docs.last().unwrap();
                return Ok(json!({"sketch": d.id, "name": d.name, "created": {"constraints": [], "curves": [], "dimensions": [], "points": []}}));
            }
            "sketch.edit" => {
                let want = need(p, "sketch")?.as_u64().ok_or("`sketch` must be a sketch id")?;
                let i = self.docs.iter().position(|d| d.id == want).ok_or("No such sketch.")?;
                self.active = Some(i);
                self.before = Some(Some(self.docs[i].clone()));
                return Ok(json!({"sketch": want}));
            }
            "sketch.finish" => {
                let d = self.doc()?.id;
                self.active = None;
                self.before = None;
                return Ok(json!({"sketch": d}));
            }
            "sketch.cancel" => {
                let i = self.active.ok_or("No sketch is being edited.")?;
                match self.before.take() {
                    Some(Some(d)) => self.docs[i] = d,
                    _ => {
                        self.docs.remove(i);
                    }
                }
                self.active = None;
                return Ok(json!({}));
            }
            "sketch.drag_end" => {
                self.drag = None;
                let d = self.doc()?;
                d.sk.solve();
                return Ok(json!({"constraint": null, "sketch": {"dof": d.sk.report.dof, "solved": true}}));
            }
            "sketch.drag" => return self.drag(p),
            _ => {}
        }
        let d = self.doc()?;
        let cons = p.get("construction").and_then(Value::as_bool).unwrap_or(false);
        let made = |d: &mut Doc, r: Result<Made, String>, own: bool, draw: bool| -> Result<Value, String> {
            let mut m = r?;
            if draw {
                d.snap(&mut m);
                d.sk.solve();
            }
            d.name(&m, own, false);
            Ok(d.reply(&m))
        };
        match id {
            "sketch.line" => {
                let pts: Vec<Vec2> = need(p, "points")?.as_array().ok_or("`points` must be a list")?.iter().filter_map(pt2).collect();
                if pts.len() < 2 || pts.windows(2).any(|w| (w[1] - w[0]).norm() <= 0.0) {
                    return Err("A line needs two different points.".into());
                }
                let mut m = d.sk.polyline(&pts, cons);
                if p.get("infer").and_then(Value::as_bool).unwrap_or(false) {
                    for &c in &m.curves.clone() {
                        let (a, b) = d.sk.ends(c).unwrap();
                        let l = (b - a).norm();
                        if (b.y - a.y).abs() <= 1e-9 * l {
                            m.cons.push(d.sk.constrain(Kind::Horizontal(c)));
                        } else if (b.x - a.x).abs() <= 1e-9 * l {
                            m.cons.push(d.sk.constrain(Kind::Vertical(c)));
                        }
                    }
                }
                made(d, Ok(m), true, true)
            }
            "sketch.arc.three_point" => {
                let r = d.sk.arc_three(need_pt(p, "start")?, need_pt(p, "end")?, need_pt(p, "through")?, cons);
                made(d, r, true, true)
            }
            "sketch.arc.center_point" => {
                let r = d.sk.arc_at(need_pt(p, "center")?, need_pt(p, "start")?, need_pt(p, "end")?, cons);
                made(d, r, true, true)
            }
            "sketch.arc.tangent" => {
                let c = d.curve(&s(p, "curve")?).ok_or("unknown curve")?;
                let st = d.point(&s(p, "start")?).ok_or("unknown start point")?;
                let r = d.sk.arc_tangent(c, st, need_pt(p, "end")?, cons);
                let out = made(d, r, true, false);
                d.sk.solve();
                out
            }
            "sketch.circle.center" => {
                let r = d.sk.circle_at(need_pt(p, "center")?, need_num(p, "radius")?, cons);
                made(d, r, true, true)
            }
            "sketch.circle.two_point" => {
                let (a, b) = (need_pt(p, "p0")?, need_pt(p, "p1")?);
                let r = d.sk.circle_at((a + b) * 0.5, (b - a).norm() / 2.0, cons);
                made(d, r, true, true)
            }
            "sketch.circle.three_point" => {
                let r = d.sk.circle_three(need_pt(p, "p0")?, need_pt(p, "p1")?, need_pt(p, "p2")?, cons);
                made(d, r, true, true)
            }
            "sketch.circle.two_tangent" => {
                let cs = ids(p, "curves")?;
                if cs.len() != 2 {
                    return Err("Pick two curves for the circle to touch.".into());
                }
                let a = d.curve(&cs[0]).ok_or("unknown curve")?;
                let b = d.curve(&cs[1]).ok_or("unknown curve")?;
                let r = d.sk.circle_two_tangent(a, b, need_num(p, "radius")?, need_pt(p, "near")?, cons);
                let out = made(d, r, true, false);
                d.sk.solve();
                out
            }
            "sketch.ellipse" => {
                let r = d.sk.ellipse_with_axes(need_pt(p, "center")?, need_pt(p, "major")?, need_num(p, "minor_radius")?, cons);
                made(d, r, false, true)
            }
            "sketch.rectangle.two_point" => {
                let m = d.sk.rect_two_point(need_pt(p, "p0")?, need_pt(p, "p1")?, cons);
                made(d, Ok(m), false, true)
            }
            "sketch.rectangle.center" => {
                let m = d.sk.rect_center(need_pt(p, "center")?, need_pt(p, "corner")?, cons);
                made(d, Ok(m), false, true)
            }
            "sketch.rectangle.three_point" => {
                let r = d.sk.rect_three_point(need_pt(p, "p0")?, need_pt(p, "p1")?, need_pt(p, "p2")?, cons);
                made(d, r, false, true)
            }
            "sketch.rectangle.rounded" => {
                let r = d.sk.rect_rounded(need_pt(p, "p0")?, need_pt(p, "p1")?, need_num(p, "radius")?, cons);
                made(d, r, false, true)
            }
            "sketch.polygon.inscribed" | "sketch.polygon.circumscribed" => {
                let n = need_num(p, "sides")? as usize;
                let r = need_num(p, "radius")?;
                let a = p.get("angle").and_then(num).unwrap_or(0.0) * PI / 180.0;
                let c = need_pt(p, "center")?;
                let res = if id.ends_with("circumscribed") { d.sk.polygon_around(c, r, n, a, cons) } else { d.sk.polygon(c, r, n, a, cons) };
                made(d, res, false, true)
            }
            "sketch.polygon.edge" => {
                let r = d.sk.polygon_edge(need_pt(p, "p0")?, need_pt(p, "p1")?, need_num(p, "sides")? as usize, cons);
                made(d, r, false, true)
            }
            "sketch.slot.center_to_center" | "sketch.slot.overall" => {
                let (mut a, mut b, w) = (need_pt(p, "p0")?, need_pt(p, "p1")?, need_num(p, "width")?);
                if id.ends_with("overall") {
                    let u = (b - a).unit().ok_or("The slot's ends are at one place.")?;
                    if (b - a).norm() <= w {
                        return Err("The slot is shorter than it is wide.".into());
                    }
                    a += u * (w / 2.0);
                    b -= u * (w / 2.0);
                }
                let r = d.sk.slot(a, b, w, cons);
                made(d, r, false, true)
            }
            "sketch.spline.fit_point" => {
                let pts: Vec<Vec2> = need(p, "points")?.as_array().ok_or("`points` must be a list")?.iter().filter_map(pt2).collect();
                if pts.len() < 2 || super::geom2::interpolate(&pts).is_none() {
                    return Err("A spline needs at least two different points in turn.".into());
                }
                let c = d.sk.spline(&pts);
                d.sk.curves[c].construction = cons;
                let pts = d.sk.curves[c].geom.points();
                made(d, Ok(Made { curves: vec![c], points: pts, ..Made::default() }), false, true)
            }
            "sketch.constraint.coincident" => {
                let (a, b) = (d.ent(&s(p, "a")?)?, d.ent(&s(p, "b")?)?);
                let (k, ents) = match (a, b) {
                    (Ent::P(x), Ent::P(y)) => (Kind::Coincident(x, y), None),
                    (Ent::P(x), Ent::C(c)) | (Ent::C(c), Ent::P(x)) => (Kind::OnCurve(x, c), None),
                    _ => return Err("Coincident ties a point to a point or to a curve.".into()),
                };
                let m = d.add_checked(k, false, ents, None)?;
                Ok(d.reply(&m))
            }
            "sketch.constraint.horizontal_vertical" => {
                let l = d.curve(&s(p, "line")?).filter(|&c| d.sk.curves[c].geom.is_line()).ok_or("Pick a line.")?;
                let (a, b) = d.sk.ends(l).unwrap();
                let k = if (b.x - a.x).abs() >= (b.y - a.y).abs() { Kind::Horizontal(l) } else { Kind::Vertical(l) };
                let m = d.add_checked(k, false, None, None)?;
                Ok(d.reply(&m))
            }
            "sketch.constraint.fix" => {
                let e = d.ent(&s(p, "entity")?)?;
                let vars: Vec<usize> = match e {
                    Ent::P(q) => vec![d.sk.points[q], d.sk.points[q] + 1],
                    Ent::C(c) => {
                        let g = &d.sk.curves[c].geom;
                        let mut v: Vec<usize> = g.points().iter().flat_map(|&q| [d.sk.points[q], d.sk.points[q] + 1]).collect();
                        v.extend(g.scalars().iter().map(|&x| d.sk.scalars[x]));
                        v
                    }
                };
                let k = Kind::Fix(e, vars.iter().map(|&v| (v, d.sk.vars[v])).collect());
                let m = d.add_checked(k, false, None, None)?;
                Ok(d.reply(&m))
            }
            "sketch.constraint.midpoint" => {
                let (a, b) = (d.ent(&s(p, "a")?)?, d.ent(&s(p, "b")?)?);
                let k = match (a, b) {
                    (Ent::P(x), Ent::C(c)) | (Ent::C(c), Ent::P(x)) => Kind::Midpoint(x, c),
                    _ => return Err("Midpoint puts a point at the middle of a line.".into()),
                };
                let m = d.add_checked(k, false, None, None)?;
                Ok(d.reply(&m))
            }
            "sketch.constraint.symmetry" => {
                let (a, b) = (d.ent(&s(p, "a")?)?, d.ent(&s(p, "b")?)?);
                let l = d.curve(&s(p, "line")?).filter(|&c| d.sk.curves[c].geom.is_line()).ok_or("Symmetry is about a line.")?;
                let names = Some(vec![s(p, "line")?, s(p, "a")?, s(p, "b")?]);
                match (a, b) {
                    (Ent::P(x), Ent::P(y)) => {
                        let m = d.add_checked(Kind::Symmetric(x, y, l), false, names, None)?;
                        Ok(d.reply(&m))
                    }
                    (Ent::C(x), Ent::C(y)) => {
                        // Lines by their ends (each end with the nearer mirrored end), round
                        // curves by their centres and sizes.
                        let (gx, gy) = (d.sk.curves[x].geom.clone(), d.sk.curves[y].geom.clone());
                        let ks: Vec<Kind> = match (gx, gy) {
                            (Geom::Line { a: a0, b: b0 }, Geom::Line { a: a1, b: b1 }) => {
                                let (p, q) = d.sk.ends(l).unwrap();
                                let u = (q - p).unit().unwrap();
                                let mir = |x: Vec2| p + u * (2.0 * (x - p).dot(u)) - (x - p);
                                let straight = (mir(d.sk.pt(a0)) - d.sk.pt(a1)).norm() + (mir(d.sk.pt(b0)) - d.sk.pt(b1)).norm() <= (mir(d.sk.pt(a0)) - d.sk.pt(b1)).norm() + (mir(d.sk.pt(b0)) - d.sk.pt(a1)).norm();
                                if straight { vec![Kind::Symmetric(a0, a1, l), Kind::Symmetric(b0, b1, l)] } else { vec![Kind::Symmetric(a0, b1, l), Kind::Symmetric(b0, a1, l)] }
                            }
                            (gx, gy) if gx.is_round() && gy.is_round() => {
                                let (cx, cy) = (gx.points()[0], gy.points()[0]);
                                vec![Kind::Symmetric(cx, cy, l), Kind::Equal(x, y)]
                            }
                            _ => return Err("Symmetry pairs two points, two lines or two circles or arcs.".into()),
                        };
                        let before = d.sk.clone();
                        let mut all = Made::default();
                        for k in ks {
                            match d.add_checked(k, false, names.clone(), None) {
                                Ok(m) => all.cons.extend(m.cons),
                                Err(e) => {
                                    d.restore(before);
                                    return Err(e);
                                }
                            }
                        }
                        Ok(d.reply(&all))
                    }
                    _ => Err("Symmetry pairs two points or two curves.".into()),
                }
            }
            "sketch.constraint.tangent" | "sketch.constraint.parallel" | "sketch.constraint.perpendicular" | "sketch.constraint.equal" | "sketch.constraint.concentric" | "sketch.constraint.collinear" => {
                let (a, b) = (d.curve(&s(p, "a")?).ok_or("Pick curves for this constraint.")?, d.curve(&s(p, "b")?).ok_or("Pick curves for this constraint.")?);
                let k = match id.rsplit('.').next().unwrap() {
                    "tangent" => d.sk.tangent_kind(a, b)?,
                    "parallel" => Kind::Parallel(a, b),
                    "perpendicular" => Kind::Perpendicular(a, b),
                    "equal" => Kind::Equal(a, b),
                    "concentric" => Kind::Concentric(a, b),
                    _ => Kind::Collinear(a, b),
                };
                let m = d.add_checked(k, false, None, None)?;
                Ok(d.reply(&m))
            }
            "sketch.dimension" => {
                let m = d.dimension(p)?;
                let k = m.cons[0];
                let mut r = d.reply(&m);
                r["param"] = json!(d.con_param[k]);
                r["measured"] = json!(d.sk.cons[k].kind.measure(&d.sk).map(f64::abs).map(|v| if d.sk.cons[k].kind.is_angle() { v * 180.0 / PI } else { v }));
                r["type"] = json!(d.mark_name(k));
                Ok(r)
            }
            "parameters.change" => {
                let name = s(p, "name")?;
                let v = need(p, "expression").ok().and_then(num).or(p.get("value").and_then(num)).ok_or("The value must be a number.")?;
                let k = d.con_param.iter().position(|x| x.as_deref() == Some(name.as_str())).filter(|&k| d.sk.cons[k].alive).ok_or(format!("unknown parameter `{name}`"))?;
                if !positive(v) {
                    return Err("A dimension's value must be more than 0.".into());
                }
                let before = d.sk.clone();
                let kind = &mut d.sk.cons[k].kind;
                let is_angle = kind.is_angle();
                kind.set_value(if is_angle { v * PI / 180.0 } else { v });
                let r = d.sk.solve();
                if !r.converged || r.failing.contains(&k) {
                    d.restore(before);
                    return Err(format!("the sketch cannot take {name} = {v}: no shape meets it with the others"));
                }
                Ok(json!({"name": name, "value": v}))
            }
            "sketch.toggle_driven" => {
                let k = d.con(&s(p, "constraint")?).filter(|&k| d.sk.cons[k].kind.is_dimension()).ok_or("Pick a dimension.")?;
                let before = d.sk.clone();
                if d.sk.cons[k].driven {
                    let v = d.sk.cons[k].kind.measure(&d.sk).map(f64::abs).unwrap_or(0.0);
                    d.sk.cons[k].kind.set_value(v);
                    d.sk.cons[k].driven = false;
                    let r = d.sk.solve();
                    if r.failing.contains(&k) || r.redundant.contains(&k) {
                        d.restore(before);
                        return Err("the others already fix that size: it stays a reference".into());
                    }
                    if d.con_param[k].is_none() {
                        d.con_param[k] = Some(d.next(D, "d"));
                    }
                } else {
                    d.sk.cons[k].driven = true;
                    d.sk.solve();
                }
                Ok(json!({"constraint": d.con_name[k], "driven": d.sk.cons[k].driven, "sketch": {"dof": d.sk.report.dof}}))
            }
            "sketch.dimension_text" => {
                let k = d.con(&s(p, "dimension")?).ok_or("Pick a dimension.")?;
                if p.get("reset").and_then(Value::as_bool).unwrap_or(false) {
                    d.sk.cons[k].text = None;
                } else {
                    let at = need_pt(p, "at")?;
                    let kind = d.sk.cons[k].kind.clone();
                    d.sk.cons[k].text = d.encode_text(&kind, at);
                }
                Ok(json!({"dimension": d.con_name[k]}))
            }
            "sketch.draw.dimensioned" => {
                let cmd = s(p, "command")?;
                let params = need(p, "params")?.clone();
                let dims = need(p, "dimensions")?.as_object().ok_or("`dimensions` must name sizes")?.clone();
                let before = d.clone();
                let r = self.run(&cmd, &params)?;
                let d = self.doc()?;
                let curves: Vec<String> = r["curves"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                let created_pts: Vec<String> = r["created"]["points"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
                let mut out = r.clone();
                let mut fail = None;
                for (k, v) in &dims {
                    let Some(v) = num(v) else {
                        fail = Some(format!("the size `{k}` must be a number"));
                        break;
                    };
                    let (ents, ty) = match (cmd.as_str(), k.as_str()) {
                        ("sketch.line", "length") => (vec![curves.first().cloned()], "auto"),
                        ("sketch.line", "angle") => (vec![curves.first().cloned()], "angle"),
                        (c, "width") if c.starts_with("sketch.rectangle") => (vec![curves.first().cloned()], "auto"),
                        (c, "height") if c.starts_with("sketch.rectangle") => (vec![curves.get(1).cloned()], "auto"),
                        ("sketch.circle.center", "diameter") => (vec![curves.first().cloned()], "diameter"),
                        (c, "radius") if c.starts_with("sketch.polygon") => {
                            let circ = created_pts.iter().find(|n| n.ends_with(".center")).map(|n| n.trim_end_matches(".center").to_string());
                            (vec![circ], "radius")
                        }
                        _ => {
                            fail = Some(format!("`{cmd}` takes no size `{k}`"));
                            break;
                        }
                    };
                    let ents: Vec<String> = ents.into_iter().flatten().collect();
                    if let Err(e) = d.dimension(&json!({"entities": ents, "type": ty, "value": v})) {
                        fail = Some(e);
                        break;
                    }
                }
                if let Some(e) = fail {
                    *self.doc()? = before;
                    return Err(e);
                }
                let d = self.doc()?;
                out["sketch"] = json!({"dof": d.sk.report.dof, "solved": d.sk.report.failing.is_empty()});
                Ok(out)
            }
            "sketch.construction" => {
                for c in ids(p, "curves")? {
                    let i = d.curve(&c).ok_or(format!("unknown curve `{c}`"))?;
                    d.sk.curves[i].construction = !d.sk.curves[i].construction;
                }
                Ok(json!({}))
            }
            "sketch.delete" => {
                let mut n = 0;
                for e in ids(p, "entities")? {
                    if let Some(k) = d.con(&e) {
                        d.sk.cons[k].alive = false;
                        n += 1;
                    } else if let Some(c) = d.curve(&e) {
                        d.sk.delete_curve(c);
                        n += 1;
                    } else if let Some(q) = d.point(&e).filter(|q| !d.sk.ground.contains(q)) {
                        let users: Vec<usize> = d.sk.alive().filter(|(_, c)| c.geom.points().contains(&q)).map(|(i, _)| i).collect();
                        for c in users {
                            d.sk.delete_curve(c);
                        }
                        n += 1;
                    } else {
                        return Err(format!("unknown sketch entity `{e}`"));
                    }
                }
                d.sk.prune();
                d.sk.solve();
                Ok(json!({"deleted": n}))
            }
            "sketch.trim" => {
                let c = d.curve(&s(p, "curve")?).ok_or("unknown curve")?;
                let r = d.sk.trim(c, need_pt(p, "at")?);
                made(d, r, false, false)
            }
            "sketch.extend" => {
                let c = d.curve(&s(p, "curve")?).ok_or("unknown curve")?;
                let r = d.sk.extend(c, need_pt(p, "at")?);
                made(d, r, false, false)
            }
            "sketch.offset" => {
                let cs = ids(p, "curves")?;
                let c = d.curve(cs.first().ok_or("Pick a curve to offset.")?).ok_or("unknown curve")?;
                let r = d.sk.offset(c, need_num(p, "distance")?, need_pt(p, "side")?);
                made(d, r, false, false)
            }
            "sketch.fillet" => {
                let (a, b) = (d.curve(&s(p, "a")?).ok_or("unknown curve")?, d.curve(&s(p, "b")?).ok_or("unknown curve")?);
                let r = d.sk.fillet(a, b, need_num(p, "radius")?);
                made(d, r, false, false)
            }
            "sketch.chamfer.equal_distance" => {
                let (a, b) = (d.curve(&s(p, "a")?).ok_or("unknown curve")?, d.curve(&s(p, "b")?).ok_or("unknown curve")?);
                let r = d.sk.chamfer(a, b, need_num(p, "distance")?);
                made(d, r, false, false)
            }
            "sketch.mirror" => {
                let line = d.curve(&s(p, "line")?).ok_or("unknown line")?;
                let src: Vec<usize> = ids(p, "entities")?.iter().filter_map(|e| d.curve(e)).collect();
                let mut m = d.sk.mirror(&src, line)?;
                d.name(&m, false, true);
                m.dims.clear();
                Ok(d.reply(&m))
            }
            "sketch.pattern.rectangular" => {
                let src: Vec<usize> = ids(p, "entities")?.iter().filter_map(|e| d.curve(e)).collect();
                let n1 = need_num(p, "count")? as usize;
                let s1 = need_num(p, "spacing")?;
                let n2 = p.get("count2").and_then(num).unwrap_or(1.0) as usize;
                let s2 = p.get("spacing2").and_then(num).unwrap_or(0.0);
                let m = d.sk.pattern_rect(&src, n1, s1, n2, s2)?;
                d.name(&m, false, true);
                Ok(d.reply(&m))
            }
            "sketch.pattern.circular" => {
                let src: Vec<usize> = ids(p, "entities")?.iter().filter_map(|e| d.curve(e)).collect();
                let m = d.sk.pattern_circ(&src, need_pt(p, "center")?, need_num(p, "count")? as usize, p.get("angle").and_then(num).unwrap_or(360.0) * PI / 180.0)?;
                d.name(&m, false, true);
                let mut r = d.reply(&m);
                r["center"] = json!(d.pt_name[m.points[0]]);
                Ok(r)
            }
            "sketch.inspect" => {
                let cons: Vec<Value> = d.sk.cons.iter().enumerate().filter(|(_, c)| c.alive && !c.hidden).map(|(k, c)| json!({"id": d.con_name[k], "name": d.mark_name(k), "value": c.kind.value().map(|v| if c.kind.is_angle() { v * 180.0 / PI } else { v }), "param": d.con_param[k], "driven": c.driven})).collect();
                Ok(json!({"dof": d.sk.report.dof, "status": d.view()["status"], "constraints": cons}))
            }
            "sketch.project" => Err("Project brings in the solids' outlines; this engine has no solids yet (stage G3).".into()),
            _ => Err(format!("unknown command `{id}`")),
        }
    }

    /// A drag: the point or curve picked at `from` follows the pointer to `to` as far as the
    /// constraints let it; each call of one drag starts from where the drag began.
    fn drag(&mut self, p: &Value) -> Result<Value, String> {
        let ent = s(p, "entity")?;
        let (from, to) = (need_pt(p, "from")?, need_pt(p, "to")?);
        let key = format!("{ent}@{from:?}");
        let d = self.doc()?;
        let pts: Vec<usize> = match d.ent(&ent)? {
            Ent::P(q) => vec![q],
            Ent::C(c) => d.sk.curves[c].geom.points(),
        };
        let pts: Vec<usize> = pts.into_iter().filter(|q| !d.sk.ground.contains(q)).collect();
        let fresh = self.drag.as_ref().is_none_or(|g| g.key != key);
        if fresh {
            let start = pts.iter().map(|&q| (q, self.docs[self.active.unwrap()].sk.pt(q))).collect();
            self.drag = Some(Drag { key, from, start });
        }
        let g = self.drag.clone().unwrap();
        let d = self.doc()?;
        let delta = to - g.from;
        let targets: Vec<(usize, Vec2)> = g.start.iter().map(|&(q, at)| (q, at + delta)).collect();
        let r = d.sk.solve_toward(&targets);
        let reached = if let Some(&(q, want)) = targets.first() {
            let moved = (d.sk.pt(q) - g.start[0].1).norm();
            let asked = (want - g.start[0].1).norm();
            if asked > 0.0 { (moved / asked).min(1.0) } else { 1.0 }
        } else {
            0.0
        };
        Ok(json!({"at": xy(to), "reached": reached, "sketch": {"dof": r.dof, "solved": r.converged}}))
    }
}
