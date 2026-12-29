//! STEP files: a solid written as the text of ISO 10303-21 (the clear-text encoding of the
//! exchange structure) in the AP214 schema (AUTOMOTIVE_DESIGN), and a small reader of that text
//! for checking a file and reading our own solids back.
//!
//! Written: the product and its shape representation, the units (millimetre, radian, steradian) and
//! the length uncertainty; each shell as a MANIFOLD_SOLID_BREP of a CLOSED_SHELL of ADVANCED_FACEs
//! (with FACE_OUTER_BOUND, FACE_BOUND, EDGE_LOOP, ORIENTED_EDGE, EDGE_CURVE, VERTEX_POINT), on
//! PLANE, CYLINDRICAL_SURFACE, CONICAL_SURFACE, SPHERICAL_SURFACE, TOROIDAL_SURFACE and
//! B_SPLINE_SURFACE_WITH_KNOTS (rational: the complex instance with RATIONAL_B_SPLINE_SURFACE),
//! edges on LINE, CIRCLE, ELLIPSE and B_SPLINE_CURVE_WITH_KNOTS. Faces and edges carry their
//! lasting names ("feature/role"). Reals are written with 17 significant figures, so a file read
//! back gives the same numbers.
//!
//! The reader splits the DATA section into instances, simple (`#1=NAME(…);`) or complex
//! (`#1=(A(…)B(…));`), with their parameters (strings, numbers, enumerations, references, lists,
//! typed values, `$` and `*`), as ISO 10303-21 §§ 6–12 define them; `read_solids` rebuilds a
//! solid from the B-rep entities above (and SURFACE_CURVE and SEAM_CURVE, by their curves in
//! space), in metres whatever SI length unit the file declares.

use super::{CurveGeom, EId, FId, Face, HalfEdge, Loop, Name, Solid, SurfGeom, VId, Vertex};
use crate::basics::{Frame, Point3, Vec3};
use crate::curve::{Circle, Ellipse, Line};
use crate::nurbs::{NurbsCurve, NurbsSurface};
use crate::surface::{Cone, Cylinder, Plane, Sphere, Torus};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;

/// A real in Part 21 form: a digit, a point and an exponent (1.0000000000000000E0).
fn real(x: f64) -> String {
    if x == 0.0 { "0.".into() } else { format!("{x:.16E}") }
}
fn text(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
fn refs(v: &[usize]) -> String {
    v.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
}
fn reals(v: &[f64]) -> String {
    v.iter().map(|&x| real(x)).collect::<Vec<_>>().join(",")
}
fn boolean(b: bool) -> &'static str {
    if b { ".T." } else { ".F." }
}

struct Writer {
    out: String,
    n: usize,
    /// File units per metre (1000: the file is in millimetres).
    k: f64,
}

impl Writer {
    fn add(&mut self, body: &str) -> usize {
        self.n += 1;
        let _ = writeln!(self.out, "#{}={};", self.n, body);
        self.n
    }
    fn point(&mut self, p: Point3) -> usize {
        let k = self.k;
        self.add(&format!("CARTESIAN_POINT('',({},{},{}))", real(p.x * k), real(p.y * k), real(p.z * k)))
    }
    fn dir(&mut self, d: Vec3) -> usize {
        self.add(&format!("DIRECTION('',({},{},{}))", real(d.x), real(d.y), real(d.z)))
    }
    fn placement(&mut self, f: &Frame) -> usize {
        let (o, z, x) = (self.point(f.o), self.dir(f.z), self.dir(f.x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }
    /// Knots as distinct values and their multiplicities.
    fn knots(k: &[f64]) -> (Vec<usize>, Vec<f64>) {
        let (mut m, mut v): (Vec<usize>, Vec<f64>) = (vec![], vec![]);
        for &x in k {
            if v.last() == Some(&x) {
                *m.last_mut().unwrap() += 1;
            } else {
                v.push(x);
                m.push(1);
            }
        }
        (m, v)
    }
    fn curve(&mut self, c: &CurveGeom) -> usize {
        match c {
            CurveGeom::Line(l) => {
                let p = self.point(l.o);
                let d = self.dir(l.d);
                let v = self.add(&format!("VECTOR('',#{d},1.)"));
                self.add(&format!("LINE('',#{p},#{v})"))
            }
            CurveGeom::Circle(ci) => {
                let a = self.placement(&ci.frame);
                self.add(&format!("CIRCLE('',#{a},{})", real(ci.r * self.k)))
            }
            CurveGeom::Ellipse(e) => {
                let a = self.placement(&e.frame);
                self.add(&format!("ELLIPSE('',#{a},{},{})", real(e.a * self.k), real(e.b * self.k)))
            }
            CurveGeom::Nurbs(n) => {
                let pts: Vec<usize> = n.points().into_iter().map(|p| self.point(p)).collect();
                let (m, k) = Writer::knots(&n.knots);
                let ms = m.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                let w = n.weights();
                if w.iter().all(|&x| x == 1.0) {
                    self.add(&format!("B_SPLINE_CURVE_WITH_KNOTS('',{},({}),.UNSPECIFIED.,.F.,.F.,({ms}),({}),.UNSPECIFIED.)", n.degree, refs(&pts), reals(&k)))
                } else {
                    self.add(&format!(
                        "(BOUNDED_CURVE()B_SPLINE_CURVE({},({}),.UNSPECIFIED.,.F.,.F.)B_SPLINE_CURVE_WITH_KNOTS(({ms}),({}),.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_CURVE(({}))REPRESENTATION_ITEM(''))",
                        n.degree,
                        refs(&pts),
                        reals(&k),
                        reals(&w)
                    ))
                }
            }
        }
    }
    fn surface(&mut self, s: &SurfGeom) -> usize {
        match s {
            SurfGeom::Plane(p) => {
                let a = self.placement(&p.frame);
                self.add(&format!("PLANE('',#{a})"))
            }
            SurfGeom::Cylinder(c) => {
                let a = self.placement(&c.frame);
                self.add(&format!("CYLINDRICAL_SURFACE('',#{a},{})", real(c.r * self.k)))
            }
            SurfGeom::Cone(c) => {
                // Placed where the radius is not zero (at the far end of the face's range).
                let (mut f, mut r) = (c.frame, c.r0);
                if r <= 0.0 {
                    let v = c.v.1;
                    f.o += f.z * (v * c.alpha.cos());
                    r = c.radius_at(v);
                }
                let a = self.placement(&f);
                self.add(&format!("CONICAL_SURFACE('',#{a},{},{})", real(r * self.k), real(c.alpha)))
            }
            SurfGeom::Sphere(sp) => {
                let a = self.placement(&sp.frame);
                self.add(&format!("SPHERICAL_SURFACE('',#{a},{})", real(sp.r * self.k)))
            }
            SurfGeom::Torus(t) => {
                let a = self.placement(&t.frame);
                self.add(&format!("TOROIDAL_SURFACE('',#{a},{},{})", real(t.big_r * self.k), real(t.r * self.k)))
            }
            SurfGeom::Nurbs(n) => {
                let rows: Vec<String> = n.pw.iter().map(|row| {
                    let ids: Vec<usize> = row.iter().map(|h| self.point(crate::basics::v3(h[0] / h[3], h[1] / h[3], h[2] / h[3]))).collect();
                    format!("({})", refs(&ids))
                }).collect();
                let (mu, ku) = Writer::knots(&n.knots_u);
                let (mv, kv) = Writer::knots(&n.knots_v);
                let ints = |m: &[usize]| m.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                let wrows: Vec<String> = n.pw.iter().map(|row| format!("({})", reals(&row.iter().map(|h| h[3]).collect::<Vec<_>>()))).collect();
                self.add(&format!(
                    "(BOUNDED_SURFACE()B_SPLINE_SURFACE({},{},({}),.UNSPECIFIED.,.F.,.F.,.F.)B_SPLINE_SURFACE_WITH_KNOTS(({}),({}),({}),({}),.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()RATIONAL_B_SPLINE_SURFACE(({}))REPRESENTATION_ITEM('')SURFACE())",
                    n.degree.0,
                    n.degree.1,
                    rows.join(","),
                    ints(&mu),
                    ints(&mv),
                    reals(&ku),
                    reals(&kv),
                    wrows.join(",")
                ))
            }
        }
    }
}

/// The UTC date and time now, as Part 21 writes it.
fn stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem / 60 % 60, rem % 60)
}

/// The solid as the text of a STEP file (AP214), named `name`, in millimetres (the unit the file
/// declares; the engine's metres times 1000): the unit Gmsh and most readers work in, so no
/// reader has to scale the solid (scaling by the reader made Gmsh mesh a cone's apex badly).
pub fn to_step(s: &Solid, name: &str) -> String {
    to_step_in(s, name, true)
}

/// As `to_step`, in millimetres or (`mm` false) in metres.
pub fn to_step_in(s: &Solid, name: &str, mm: bool) -> String {
    let mut w = Writer { out: String::new(), n: 0, k: if mm { 1000.0 } else { 1.0 } };
    let ac = w.add("APPLICATION_CONTEXT('automotive design')");
    w.add(&format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{ac})"));
    let pc = w.add(&format!("PRODUCT_CONTEXT('',#{ac},'mechanical')"));
    let pr = w.add(&format!("PRODUCT({},{},'',(#{pc}))", text(name), text(name)));
    w.add(&format!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{pr}))"));
    let pf = w.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{pr})"));
    let pdc = w.add(&format!("PRODUCT_DEFINITION_CONTEXT('part definition',#{ac},'design')"));
    let pd = w.add(&format!("PRODUCT_DEFINITION('design','',#{pf},#{pdc})"));
    let pds = w.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    let len = w.add(if mm { "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))" } else { "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT($,.METRE.))" });
    let ang = w.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
    let sol = w.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
    let tol = s.tol();
    let unc = w.add(&format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{len},'distance_accuracy_value','confusion accuracy')", real(tol.linear * w.k)));
    let ctx = w.add(&format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol}))REPRESENTATION_CONTEXT('Context3D','3D'))"));
    // Topology and geometry.
    let mut vp: HashMap<VId, usize> = HashMap::new();
    for v in s.vertex_ids() {
        let p = w.point(s.v(v).p);
        vp.insert(v, w.add(&format!("VERTEX_POINT('',#{p})")));
    }
    let mut ec: HashMap<EId, usize> = HashMap::new();
    for e in s.edge_ids() {
        let ed = s.e(e);
        let Some(c) = &ed.curve else { continue };
        let ci = w.curve(c);
        let (a, b) = (vp[&s.h(ed.he[0]).origin], vp[&s.h(ed.he[1]).origin]);
        ec.insert(e, w.add(&format!("EDGE_CURVE({},#{a},#{b},#{ci},.T.)", text(&ed.name.to_string()))));
    }
    let mut breps = vec![];
    for shell in s.shells() {
        let mut faces = vec![];
        for f in shell {
            let fc = s.f(f);
            let Some(sf) = &fc.surface else { continue };
            let mut bounds = vec![];
            for (k, &l) in fc.loops.iter().enumerate() {
                // A loop with a seam starts at it: Gmsh meshes a cone's apex badly otherwise.
                let mut hs = s.loop_hes(l);
                if let Some(k) = hs.iter().position(|&h| s.h(h).edge.is_some() && s.face_of(s.mate(h)) == f) {
                    hs.rotate_left(k);
                }
                let oes: Vec<usize> = hs.iter().filter_map(|&h| {
                    let e = s.h(h).edge?;
                    Some(w.add(&format!("ORIENTED_EDGE('',*,*,#{},{})", ec.get(&e)?, boolean(s.along(h)))))
                }).collect();
                let lp = w.add(&format!("EDGE_LOOP('',({}))", refs(&oes)));
                bounds.push(w.add(&format!("{}('',#{lp},.T.)", if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" })));
            }
            let si = w.surface(sf);
            faces.push(w.add(&format!("ADVANCED_FACE({},({}),#{si},{})", text(&fc.name.to_string()), refs(&bounds), boolean(fc.sense))));
        }
        let sh = w.add(&format!("CLOSED_SHELL('',({}))", refs(&faces)));
        breps.push(w.add(&format!("MANIFOLD_SOLID_BREP({},#{sh})", text(name))));
    }
    let origin = w.placement(&Frame::WORLD);
    let mut items = breps.clone();
    items.push(origin);
    let rep = w.add(&format!("ADVANCED_BREP_SHAPE_REPRESENTATION({},({}),#{ctx})", text(name), refs(&items)));
    w.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    let mut out = String::new();
    out.push_str("ISO-10303-21;\nHEADER;\n");
    let _ = writeln!(out, "FILE_DESCRIPTION(('A solid from Datum Mesh'),'2;1');");
    let _ = writeln!(out, "FILE_NAME({},'{}',(''),(''),'Datum Mesh','Datum Mesh','');", text(&format!("{name}.step")), stamp());
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
    out.push_str(&w.out);
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    out
}

/// A parameter of an instance.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Str(String),
    Num(f64),
    Enum(String),
    Ref(usize),
    List(Vec<Param>),
    /// A typed value, such as LENGTH_MEASURE(1.E-9).
    Typed(String, Vec<Param>),
    /// `$`: no value.
    Null,
    /// `*`: the value is derived.
    Derived,
}

impl Param {
    pub fn num(&self) -> Option<f64> {
        match self {
            Param::Num(x) => Some(*x),
            Param::Typed(_, v) => v.first()?.num(),
            _ => None,
        }
    }
    pub fn id(&self) -> Option<usize> {
        if let Param::Ref(i) = self { Some(*i) } else { None }
    }
    pub fn list(&self) -> Option<&[Param]> {
        if let Param::List(v) = self { Some(v) } else { None }
    }
    pub fn flag(&self) -> Option<bool> {
        match self {
            Param::Enum(e) if e == "T" => Some(true),
            Param::Enum(e) if e == "F" => Some(false),
            _ => None,
        }
    }
    pub fn text(&self) -> Option<&str> {
        if let Param::Str(s) = self { Some(s) } else { None }
    }
}

/// An instance: its parts, one (name, parameters) for a simple instance, several for a complex.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    pub parts: Vec<(String, Vec<Param>)>,
}

impl Instance {
    pub fn name(&self) -> &str {
        self.parts.first().map(|p| p.0.as_str()).unwrap_or("")
    }
    /// The parameters of the part with this name.
    pub fn part(&self, name: &str) -> Option<&[Param]> {
        self.parts.iter().find(|p| p.0 == name).map(|p| p.1.as_slice())
    }
}

struct Lex<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lex<'_> {
    fn skip(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"/*") {
                match self.s[self.i + 2..].windows(2).position(|w| w == b"*/") {
                    Some(k) => self.i += k + 4,
                    None => self.i = self.s.len(),
                }
            } else {
                return;
            }
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.s.get(self.i).copied()
    }
    fn eat(&mut self, c: u8) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at byte {}", c as char, self.i))
        }
    }
    fn word(&mut self) -> String {
        self.skip();
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_' || self.s[self.i] == b'-') {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[st..self.i]).into_owned()
    }
    fn params(&mut self) -> Result<Vec<Param>, String> {
        self.eat(b'(')?;
        let mut out = vec![];
        if self.peek() == Some(b')') {
            self.i += 1;
            return Ok(out);
        }
        loop {
            out.push(self.param()?);
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b')') => {
                    self.i += 1;
                    return Ok(out);
                }
                _ => return Err(format!("expected ',' or ')' at byte {}", self.i)),
            }
        }
    }
    fn param(&mut self) -> Result<Param, String> {
        match self.peek().ok_or("the file ends inside an instance")? {
            b'\'' => {
                self.i += 1;
                let mut v = vec![];
                loop {
                    let c = *self.s.get(self.i).ok_or("a string is not closed")?;
                    self.i += 1;
                    if c == b'\'' {
                        if self.s.get(self.i) == Some(&b'\'') {
                            v.push(b'\'');
                            self.i += 1;
                        } else {
                            break;
                        }
                    } else {
                        v.push(c);
                    }
                }
                Ok(Param::Str(String::from_utf8_lossy(&v).into_owned()))
            }
            b'#' => {
                self.i += 1;
                let w = self.word();
                w.parse().map(Param::Ref).map_err(|_| format!("a bad reference #{w}"))
            }
            b'.' => {
                self.i += 1;
                let w = self.word();
                self.eat(b'.')?;
                Ok(Param::Enum(w))
            }
            b'$' => {
                self.i += 1;
                Ok(Param::Null)
            }
            b'*' => {
                self.i += 1;
                Ok(Param::Derived)
            }
            b'(' => Ok(Param::List(self.params()?)),
            c if c == b'-' || c == b'+' || c.is_ascii_digit() => {
                let st = self.i;
                self.i += 1;
                while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || b".eE+-".contains(&self.s[self.i])) {
                    self.i += 1;
                }
                let t = String::from_utf8_lossy(&self.s[st..self.i]).into_owned();
                let t2 = t.replace(".E", ".0E").replace(".e", ".0e");
                let t2 = if t2.ends_with('.') { format!("{t2}0") } else { t2 };
                t2.parse().map(Param::Num).map_err(|_| format!("a bad number {t}"))
            }
            c if c.is_ascii_alphabetic() => {
                let w = self.word();
                Ok(Param::Typed(w, self.params()?))
            }
            c => Err(format!("unexpected '{}' at byte {}", c as char, self.i)),
        }
    }
}

/// The instances of a Part 21 file's DATA section, by number.
pub fn parse(src: &str) -> Result<HashMap<usize, Instance>, String> {
    let start = src.find("DATA;").ok_or("no DATA section")? + 5;
    let mut lx = Lex { s: src.as_bytes(), i: start };
    let mut out = HashMap::new();
    loop {
        match lx.peek() {
            Some(b'#') => {}
            Some(_) => {
                let w = lx.word();
                if w == "ENDSEC" {
                    break;
                }
                return Err(format!("unexpected {w} in the DATA section"));
            }
            None => return Err("the DATA section is not closed".into()),
        }
        lx.i += 1;
        let id: usize = lx.word().parse().map_err(|_| "a bad instance number")?;
        lx.eat(b'=')?;
        let mut parts = vec![];
        if lx.peek() == Some(b'(') {
            lx.i += 1;
            while lx.peek() != Some(b')') {
                let n = lx.word();
                if n.is_empty() {
                    return Err(format!("a bad complex instance #{id}"));
                }
                parts.push((n, lx.params()?));
            }
            lx.i += 1;
        } else {
            let n = lx.word();
            parts.push((n, lx.params()?));
        }
        lx.eat(b';')?;
        out.insert(id, Instance { parts });
    }
    Ok(out)
}

/// How many of each kind of instance a file holds (for a complex instance, each part counts).
pub fn census(map: &HashMap<usize, Instance>) -> HashMap<String, usize> {
    let mut c = HashMap::new();
    for inst in map.values() {
        for (n, _) in &inst.parts {
            *c.entry(n.clone()).or_default() += 1;
        }
    }
    c
}

struct Reader<'a> {
    m: &'a HashMap<usize, Instance>,
    /// Metres per unit of length in the file.
    k: f64,
}

/// Metres per unit of length the file declares (an SI length unit with its prefix; metres if
/// it declares none).
fn length_unit(m: &HashMap<usize, Instance>) -> f64 {
    for inst in m.values() {
        if inst.part("LENGTH_UNIT").is_some() {
            if let Some(si) = inst.part("SI_UNIT") {
                return match si.first() {
                    Some(Param::Enum(p)) => match p.as_str() {
                        "MILLI" => 1e-3,
                        "CENTI" => 1e-2,
                        "DECI" => 1e-1,
                        "KILO" => 1e3,
                        "MICRO" => 1e-6,
                        _ => 1.0,
                    },
                    _ => 1.0,
                };
            }
        }
    }
    1.0
}

impl Reader<'_> {
    fn get(&self, p: &Param) -> Result<&Instance, String> {
        let i = p.id().ok_or("a reference was expected")?;
        self.m.get(&i).ok_or(format!("#{i} is not in the file"))
    }
    fn simple(&self, p: &Param, name: &str) -> Result<&[Param], String> {
        let inst = self.get(p)?;
        inst.part(name).ok_or(format!("#{} is not a {name}", p.id().unwrap_or(0)))
    }
    fn point(&self, p: &Param) -> Result<Point3, String> {
        let a = self.simple(p, "CARTESIAN_POINT")?;
        let c = a.get(1).and_then(|x| x.list()).ok_or("a point without coordinates")?;
        let n = |k: usize| c.get(k).and_then(|x| x.num()).unwrap_or(0.0);
        Ok(crate::basics::v3(n(0), n(1), n(2)) * self.k)
    }
    fn len(&self, p: &Param, what: &str) -> Result<f64, String> {
        p.num().map(|x| x * self.k).ok_or(format!("no {what}"))
    }
    fn dir(&self, p: &Param) -> Result<Vec3, String> {
        let a = self.simple(p, "DIRECTION")?;
        let c = a.get(1).and_then(|x| x.list()).ok_or("a direction without components")?;
        let n = |k: usize| c.get(k).and_then(|x| x.num()).unwrap_or(0.0);
        crate::basics::v3(n(0), n(1), n(2)).unit().ok_or("a direction of no length".into())
    }
    fn frame(&self, p: &Param) -> Result<Frame, String> {
        let a = self.simple(p, "AXIS2_PLACEMENT_3D")?;
        let o = self.point(&a[1])?;
        let z = if a.get(2) == Some(&Param::Null) { Vec3::Z } else { self.dir(&a[2])? };
        let x = match a.get(3) {
            Some(Param::Null) | None => z.any_perpendicular(),
            Some(d) => self.dir(d)?,
        };
        Frame::new(o, z, x).ok_or("a placement without an axis".into())
    }
    fn knots(mults: &[Param], vals: &[Param]) -> Vec<f64> {
        let mut k = vec![];
        for (m, v) in mults.iter().zip(vals) {
            for _ in 0..m.num().unwrap_or(0.0) as usize {
                k.push(v.num().unwrap_or(0.0));
            }
        }
        k
    }
    /// The curve of an edge, trimmed to its vertices a → b.
    fn curve(&self, p: &Param, a: Point3, b: Point3) -> Result<CurveGeom, String> {
        let inst = self.get(p)?;
        if let Some(x) = inst.part("SURFACE_CURVE").or(inst.part("SEAM_CURVE")) {
            return self.curve(&x[1], a, b);
        }
        let same = a.dist(b) <= 1e-9 * (1.0 + a.norm());
        if let Some(x) = inst.part("LINE") {
            let o = self.point(&x[1])?;
            let v = self.simple(&x[2], "VECTOR")?;
            let d = self.dir(&v[1])?;
            return Ok(CurveGeom::Line(Line { o, d, t0: (a - o).dot(d), t1: (b - o).dot(d) }));
        }
        let angles = |f: &Frame, sa: f64, sb: f64| {
            let (la, lb) = (f.local(a), f.local(b));
            let t0 = (la.y / sb).atan2(la.x / sa);
            let mut t1 = (lb.y / sb).atan2(lb.x / sa);
            while t1 <= t0 + 1e-12 {
                t1 += 2.0 * PI;
            }
            if same {
                t1 = t0 + 2.0 * PI;
            }
            (t0, t1)
        };
        if let Some(x) = inst.part("CIRCLE") {
            let f = self.frame(&x[1])?;
            let r = self.len(&x[2], "radius")?;
            let (t0, t1) = angles(&f, r, r);
            return Ok(CurveGeom::Circle(Circle { frame: f, r, t0, t1 }));
        }
        if let Some(x) = inst.part("ELLIPSE") {
            let f = self.frame(&x[1])?;
            let (ea, eb) = (self.len(&x[2], "semi-axis")?, self.len(&x[3], "semi-axis")?);
            let (t0, t1) = angles(&f, ea, eb);
            return Ok(CurveGeom::Ellipse(Ellipse { frame: f, a: ea, b: eb, t0, t1 }));
        }
        let (deg, pts, mults, vals) = if let Some(x) = inst.part("B_SPLINE_CURVE_WITH_KNOTS") {
            if x.len() >= 8 {
                (x[1].num(), x[2].list(), x[5].list(), x[6].list())
            } else {
                let b = inst.part("B_SPLINE_CURVE").ok_or("a B-spline curve without its degree")?;
                (b[0].num(), b[1].list(), x[0].list(), x[1].list())
            }
        } else {
            return Err(format!("the curve #{} ({}) is not read", p.id().unwrap_or(0), inst.name()));
        };
        let (deg, pts, mults, vals) = (deg.ok_or("no degree")? as usize, pts.ok_or("no points")?, mults.ok_or("no knots")?, vals.ok_or("no knots")?);
        let pts: Vec<Point3> = pts.iter().map(|q| self.point(q)).collect::<Result<_, _>>()?;
        let w = match inst.part("RATIONAL_B_SPLINE_CURVE") {
            Some(r) => r[0].list().ok_or("no weights")?.iter().map(|x| x.num().unwrap_or(1.0)).collect(),
            None => vec![1.0; pts.len()],
        };
        Ok(CurveGeom::Nurbs(NurbsCurve::new(deg, Reader::knots(mults, vals), &pts, &w)?))
    }
    fn surface(&self, p: &Param) -> Result<SurfGeom, String> {
        let inst = self.get(p)?;
        let full = (0.0, 2.0 * PI);
        if let Some(x) = inst.part("PLANE") {
            return Ok(SurfGeom::Plane(Plane::new(self.frame(&x[1])?, (0.0, 0.0), (0.0, 0.0))));
        }
        if let Some(x) = inst.part("CYLINDRICAL_SURFACE") {
            return Ok(SurfGeom::Cylinder(Cylinder { frame: self.frame(&x[1])?, r: self.len(&x[2], "radius")?, u: full, v: (0.0, 0.0) }));
        }
        if let Some(x) = inst.part("CONICAL_SURFACE") {
            return Ok(SurfGeom::Cone(Cone { frame: self.frame(&x[1])?, r0: self.len(&x[2], "radius")?, alpha: x[3].num().ok_or("no angle")?, u: full, v: (0.0, 0.0) }));
        }
        if let Some(x) = inst.part("SPHERICAL_SURFACE") {
            return Ok(SurfGeom::Sphere(Sphere::new(self.frame(&x[1])?, self.len(&x[2], "radius")?)));
        }
        if let Some(x) = inst.part("TOROIDAL_SURFACE") {
            return Ok(SurfGeom::Torus(Torus::new(self.frame(&x[1])?, self.len(&x[2], "radius")?, self.len(&x[3], "radius")?)));
        }
        let (du, dv, net, k) = if let Some(k) = inst.part("B_SPLINE_SURFACE_WITH_KNOTS") {
            if k.len() >= 12 {
                (k[1].num(), k[2].num(), k[3].list(), &k[8..12])
            } else {
                let b = inst.part("B_SPLINE_SURFACE").ok_or("a B-spline surface without its degrees")?;
                (b[0].num(), b[1].num(), b[2].list(), &k[0..4])
            }
        } else {
            return Err(format!("the surface #{} ({}) is not read", p.id().unwrap_or(0), inst.name()));
        };
        let net = net.ok_or("no control net")?;
        let pts: Vec<Vec<Point3>> = net.iter().map(|row| row.list().unwrap_or(&[]).iter().map(|q| self.point(q)).collect::<Result<Vec<_>, _>>()).collect::<Result<_, _>>()?;
        let w: Vec<Vec<f64>> = match inst.part("RATIONAL_B_SPLINE_SURFACE") {
            Some(r) => r[0].list().ok_or("no weights")?.iter().map(|row| row.list().unwrap_or(&[]).iter().map(|x| x.num().unwrap_or(1.0)).collect()).collect(),
            None => pts.iter().map(|r| vec![1.0; r.len()]).collect(),
        };
        let l = |i: usize| k[i].list().unwrap_or(&[]);
        let s = NurbsSurface::new((du.ok_or("no degree")? as usize, dv.ok_or("no degree")? as usize), Reader::knots(l(0), l(2)), Reader::knots(l(1), l(3)), &pts, &w)?;
        Ok(SurfGeom::Nurbs(s))
    }
}

fn name_of(s: &str) -> Name {
    match s.split_once('/') {
        Some((f, r)) => Name::new(f, r),
        None => Name::new("", s),
    }
}

/// The solids (each MANIFOLD_SOLID_BREP's shell, as one solid) in the text of a STEP file.
pub fn read_solids(src: &str) -> Result<Vec<Solid>, String> {
    let m = parse(src)?;
    let r = Reader { m: &m, k: length_unit(&m) };
    let mut ids: Vec<usize> = m.iter().filter(|(_, i)| i.name() == "MANIFOLD_SOLID_BREP").map(|(k, _)| *k).collect();
    ids.sort();
    let mut out = vec![];
    for id in ids {
        let msb = m[&id].part("MANIFOLD_SOLID_BREP").unwrap();
        let shell = r.simple(&msb[1], "CLOSED_SHELL")?;
        let faces = shell.get(1).and_then(|x| x.list()).ok_or("a shell without faces")?;
        let mut s = Solid::default();
        let mut vmap: HashMap<usize, VId> = HashMap::new();
        let mut emap: HashMap<usize, EId> = HashMap::new();
        for fp in faces {
            let af = r.simple(fp, "ADVANCED_FACE")?;
            let surf = r.surface(&af[2])?;
            let f: FId = s.faces.len();
            s.faces.push(Some(Face { loops: vec![], surface: Some(surf), sense: af[3].flag().unwrap_or(true), name: name_of(af[0].text().unwrap_or("")) }));
            let mut bounds: Vec<(bool, &Param)> = vec![];
            for b in af[1].list().ok_or("a face without bounds")? {
                let inst = r.get(b)?;
                let (outer, x) = match (inst.part("FACE_OUTER_BOUND"), inst.part("FACE_BOUND")) {
                    (Some(x), _) => (true, x),
                    (None, Some(x)) => (false, x),
                    _ => return Err("a face bound of an unknown kind".into()),
                };
                if x.get(2).and_then(|p| p.flag()) == Some(false) {
                    return Err("a reversed face bound is not read".into());
                }
                bounds.push((outer, &x[1]));
            }
            bounds.sort_by_key(|b| !b.0);
            for (_, lp) in bounds {
                let el = r.simple(lp, "EDGE_LOOP")?;
                let oes = el.get(1).and_then(|x| x.list()).ok_or("an edge loop without edges")?;
                let l = s.loops.len();
                let first = s.hes.len();
                let n = oes.len();
                s.loops.push(Some(Loop { he: first, face: f }));
                s.faces[f].as_mut().unwrap().loops.push(l);
                for (k, oe) in oes.iter().enumerate() {
                    let o = r.simple(oe, "ORIENTED_EDGE")?;
                    let fwd = o[4].flag().ok_or("an oriented edge without its orientation")?;
                    let eid = o[3].id().ok_or("an oriented edge without its edge")?;
                    let ecp = r.simple(&o[3], "EDGE_CURVE")?;
                    let mut vert = |p: &Param| -> Result<VId, String> {
                        let i = p.id().ok_or("an edge without its vertex")?;
                        if let Some(v) = vmap.get(&i) {
                            return Ok(*v);
                        }
                        let vp = r.simple(p, "VERTEX_POINT")?;
                        let pt = r.point(&vp[1])?;
                        s.verts.push(Some(Vertex { p: pt }));
                        vmap.insert(i, s.verts.len() - 1);
                        Ok(s.verts.len() - 1)
                    };
                    let (va, vb) = (vert(&ecp[1])?, vert(&ecp[2])?);
                    let e = match emap.get(&eid) {
                        Some(e) => *e,
                        None => {
                            let (pa, pb) = (s.v(va).p, s.v(vb).p);
                            let same = ecp[4].flag().unwrap_or(true);
                            let c = if same { r.curve(&ecp[3], pa, pb)? } else { r.curve(&ecp[3], pb, pa)?.reversed() };
                            s.edges.push(Some(super::Edge { he: [usize::MAX, usize::MAX], curve: Some(c), name: name_of(ecp[0].text().unwrap_or("")) }));
                            emap.insert(eid, s.edges.len() - 1);
                            s.edges.len() - 1
                        }
                    };
                    let h = first + k;
                    s.hes.push(Some(HalfEdge { origin: if fwd { va } else { vb }, edge: Some(e), next: first + (k + 1) % n, prev: first + (k + n - 1) % n, lp: l }));
                    let slot = if fwd { 0 } else { 1 };
                    s.edges[e].as_mut().unwrap().he[slot] = h;
                }
            }
        }
        out.push(s);
    }
    Ok(out)
}
