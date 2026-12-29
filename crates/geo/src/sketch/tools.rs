//! The shape helpers (rectangles, polygons, slots, ellipses, arcs and circles by points or
//! tangents) as curves with the constraints that keep their shape, and the edit tools: trim,
//! extend, offset, fillet, chamfer, mirror and patterns. Each says what it made; every
//! construction is analytic geometry worked out by hand (the fillet's tangent points at
//! r / tan(φ/2) from the corner, its centre at r / sin(φ/2) along the bisector; a circle through
//! three points at the intersection of two perpendicular bisectors; an arc tangent to a direction
//! t at P through E has its centre at P + n|E − P|² / 2(E − P)·n, n ⊥ t).

use super::cons::Kind;
use super::geom2::{ang, ccw_from, circle_circle, intersect, line_circle, seg_of, Seg};
use super::{Geom, Sketch};
use crate::basics::{v2, Vec2};
use std::f64::consts::PI;

/// What an operation made, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub curves: Vec<usize>,
    pub points: Vec<usize>,
    pub cons: Vec<usize>,
    /// Dimensions among `cons`.
    pub dims: Vec<usize>,
}

fn rot(v: Vec2, a: f64) -> Vec2 {
    v2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
}

/// The centre of the circle through three points, `None` if they are on a line.
pub fn circumcentre(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec2> {
    let (ab, ac) = (b - a, c - a);
    let d = 2.0 * ab.cross(ac);
    if d.abs() <= 1e-14 * ab.norm() * ac.norm() {
        return None;
    }
    let (b2, c2) = (ab.dot(ab), ac.dot(ac));
    Some(a + v2(ac.y * b2 - ab.y * c2, ab.x * c2 - ac.x * b2) / d)
}

impl Sketch {
    fn pt_new(&mut self, m: &mut Made, p: Vec2) -> usize {
        let i = self.add_point(p);
        m.points.push(i);
        i
    }
    fn curve_new(&mut self, m: &mut Made, g: Geom, construction: bool) -> usize {
        self.curves.push(super::Curve { geom: g, construction, alive: true });
        let i = self.curves.len() - 1;
        m.curves.push(i);
        i
    }
    fn con_new(&mut self, m: &mut Made, k: Kind) -> usize {
        let dim = k.is_dimension();
        let i = self.constrain(k);
        m.cons.push(i);
        if dim {
            m.dims.push(i);
        }
        i
    }
    fn hid_new(&mut self, m: &mut Made, k: Kind) -> usize {
        let i = self.hidden(k);
        m.cons.push(i);
        i
    }
    /// The sign that makes a tangency hold where the curves are now.
    pub fn tangent_kind(&self, a: usize, b: usize) -> Result<Kind, String> {
        let (ga, gb) = (&self.curves[a].geom, &self.curves[b].geom);
        if ga.is_line() && gb.is_round() || ga.is_round() && gb.is_line() {
            let (l, r) = if ga.is_line() { (a, b) } else { (b, a) };
            let (p, q) = self.ends(l).unwrap();
            let (c, _) = self.round(r).unwrap();
            let s = if (q - p).cross(c - p) >= 0.0 { 1.0 } else { -1.0 };
            Ok(Kind::Tangent(a, b, [s, 0.0]))
        } else if ga.is_round() && gb.is_round() {
            let ((c1, r1), (c2, r2)) = (self.round(a).unwrap(), self.round(b).unwrap());
            let d = (c2 - c1).norm();
            let s = if (d - (r1 + r2)).abs() <= (d - (r1 - r2).abs()).abs() { [1.0, 1.0] } else if r1 >= r2 { [1.0, -1.0] } else { [-1.0, 1.0] };
            Ok(Kind::Tangent(a, b, s))
        } else {
            Err("Tangent goes between a line and a circle or arc, or two circles or arcs.".into())
        }
    }

    // ------------------------------------------------------------ shapes

    /// Lines through the points in turn, each starting where the last ended.
    pub fn polyline(&mut self, pts: &[Vec2], construction: bool) -> Made {
        let mut m = Made::default();
        let mut prev = self.pt_new(&mut m, pts[0]);
        for &q in &pts[1..] {
            let p = self.pt_new(&mut m, q);
            self.curve_new(&mut m, Geom::Line { a: prev, b: p }, construction);
            prev = p;
        }
        m
    }
    /// A closed loop of lines through the corners (shared corners).
    fn closed_loop(&mut self, m: &mut Made, corners: &[Vec2], construction: bool) -> Vec<usize> {
        let ps: Vec<usize> = corners.iter().map(|&c| self.pt_new(m, c)).collect();
        (0..ps.len()).map(|i| self.curve_new(m, Geom::Line { a: ps[i], b: ps[(i + 1) % ps.len()] }, construction)).collect()
    }
    /// A rectangle by two opposite corners: bottom, right, top, left, level and upright.
    pub fn rect_two_point(&mut self, p0: Vec2, p1: Vec2, construction: bool) -> Made {
        let mut m = Made::default();
        let (lo, hi) = (v2(p0.x.min(p1.x), p0.y.min(p1.y)), v2(p0.x.max(p1.x), p0.y.max(p1.y)));
        let l = self.closed_loop(&mut m, &[lo, v2(hi.x, lo.y), hi, v2(lo.x, hi.y)], construction);
        for k in [Kind::Horizontal(l[0]), Kind::Horizontal(l[2]), Kind::Vertical(l[1]), Kind::Vertical(l[3])] {
            self.con_new(&mut m, k);
        }
        m
    }
    /// A rectangle about its centre, with construction diagonals and the centre point at the
    /// middle of one.
    pub fn rect_center(&mut self, c: Vec2, corner: Vec2, construction: bool) -> Made {
        let h = v2((corner.x - c.x).abs(), (corner.y - c.y).abs());
        let mut m = self.rect_two_point(c - h, c + h, construction);
        let p = m.points.clone();
        let d1 = self.curve_new(&mut m, Geom::Line { a: p[0], b: p[2] }, true);
        self.curve_new(&mut m, Geom::Line { a: p[1], b: p[3] }, true);
        let cp = self.pt_new(&mut m, c);
        let lone = self.curves.len();
        self.curves.push(super::Curve { geom: Geom::Point { p: cp }, construction: true, alive: true });
        let _ = lone;
        self.con_new(&mut m, Kind::Midpoint(cp, d1));
        m
    }
    /// A rectangle on the side p0–p1, as wide as p2 is from it.
    pub fn rect_three_point(&mut self, p0: Vec2, p1: Vec2, p2: Vec2, construction: bool) -> Result<Made, String> {
        let u = (p1 - p0).unit().ok_or("The first side has no length.")?;
        let h = u.perp() * (p2 - p1).dot(u.perp());
        if h.norm() <= 1e-12 * (p1 - p0).norm() {
            return Err("The third point is on the first side: the rectangle has no height.".into());
        }
        let mut m = Made::default();
        let l = self.closed_loop(&mut m, &[p0, p1, p1 + h, p0 + h], construction);
        for k in [Kind::Perpendicular(l[0], l[1]), Kind::Parallel(l[0], l[2]), Kind::Parallel(l[1], l[3])] {
            self.con_new(&mut m, k);
        }
        Ok(m)
    }
    /// A rectangle with its corners rounded to radius r: four sides and four arcs, tangent, one
    /// radius dimension and the other arcs equal to it.
    pub fn rect_rounded(&mut self, p0: Vec2, p1: Vec2, r: f64, construction: bool) -> Result<Made, String> {
        let (lo, hi) = (v2(p0.x.min(p1.x), p0.y.min(p1.y)), v2(p0.x.max(p1.x), p0.y.max(p1.y)));
        if !(r > 0.0) || 2.0 * r >= (hi.x - lo.x).min(hi.y - lo.y) {
            return Err("The corner radius must be more than 0 and less than half the shorter side.".into());
        }
        let mut m = Made::default();
        let mut p = |sk: &mut Sketch, x: f64, y: f64| sk.pt_new(&mut m, v2(x, y));
        // Bottom, right, top and left sides, each between two tangent points.
        let b0 = p(self, lo.x + r, lo.y);
        let l0 = p(self, lo.x, lo.y + r);
        let b1 = p(self, hi.x - r, lo.y);
        let r0 = p(self, hi.x, lo.y + r);
        let r1 = p(self, hi.x, hi.y - r);
        let t0 = p(self, hi.x - r, hi.y);
        let t1 = p(self, lo.x + r, hi.y);
        let l1 = p(self, lo.x, hi.y - r);
        let cs = [v2(lo.x + r, lo.y + r), v2(hi.x - r, lo.y + r), v2(hi.x - r, hi.y - r), v2(lo.x + r, hi.y - r)];
        let bot = self.curve_new(&mut m, Geom::Line { a: b0, b: b1 }, construction);
        let right = self.curve_new(&mut m, Geom::Line { a: r0, b: r1 }, construction);
        let top = self.curve_new(&mut m, Geom::Line { a: t0, b: t1 }, construction);
        let left = self.curve_new(&mut m, Geom::Line { a: l1, b: l0 }, construction);
        let mut arcs = vec![];
        for (k, (s, e)) in [(l0, b0), (b1, r0), (r1, t0), (t1, l1)].into_iter().enumerate() {
            let c = self.pt_new(&mut m, cs[k]);
            arcs.push(self.curve_new(&mut m, Geom::Arc { c, s, e }, construction));
        }
        for k in [Kind::Horizontal(bot), Kind::Horizontal(top), Kind::Vertical(right), Kind::Vertical(left)] {
            self.con_new(&mut m, k);
        }
        let sides = [(bot, left), (bot, right), (right, top), (top, left)];
        for (k, &(a, b)) in sides.iter().enumerate() {
            let t1 = self.tangent_kind(a, arcs[k])?;
            self.con_new(&mut m, t1);
            let t2 = self.tangent_kind(b, arcs[k])?;
            self.con_new(&mut m, t2);
            if k == 0 {
                self.con_new(&mut m, Kind::Radius(arcs[0], r));
            } else {
                self.con_new(&mut m, Kind::Equal(arcs[0], arcs[k]));
            }
        }
        Ok(m)
    }
    /// A regular polygon with its corners on a construction circle of radius `r` about `c`, the
    /// first corner at `angle` (radians).
    pub fn polygon(&mut self, c: Vec2, r: f64, sides: usize, angle: f64, construction: bool) -> Result<Made, String> {
        if !(3..=200).contains(&sides) || !(r > 0.0) {
            return Err("A polygon needs 3 to 200 sides and a size.".into());
        }
        let mut m = Made::default();
        let corners: Vec<Vec2> = (0..sides).map(|k| c + rot(v2(r, 0.0), angle + 2.0 * PI * k as f64 / sides as f64)).collect();
        let l = self.closed_loop(&mut m, &corners, construction);
        let cp = self.pt_new(&mut m, c);
        let rs = self.add_scalar(r);
        let circ = self.curve_new(&mut m, Geom::Circle { c: cp, r: rs }, true);
        for k in 0..sides - 1 {
            self.con_new(&mut m, Kind::Equal(l[k], l[k + 1]));
        }
        for k in 0..sides {
            let p = m.points[k];
            self.con_new(&mut m, Kind::OnCurve(p, circ));
        }
        Ok(m)
    }
    /// A regular polygon round a construction circle of radius `r` (the middle of its first
    /// side at `angle`): its corners on a second construction circle r / cos(π/n), concentric,
    /// the first side tangent to the inner one.
    pub fn polygon_around(&mut self, c: Vec2, r: f64, sides: usize, angle: f64, construction: bool) -> Result<Made, String> {
        if !(3..=200).contains(&sides) || !(r > 0.0) {
            return Err("A polygon needs 3 to 200 sides and a size.".into());
        }
        let half = PI / sides as f64;
        let big = r / half.cos();
        let mut m = Made::default();
        let corners: Vec<Vec2> = (0..sides).map(|k| c + rot(v2(big, 0.0), angle + half + 2.0 * half * k as f64)).collect();
        let l = self.closed_loop(&mut m, &corners, construction);
        let ci = self.pt_new(&mut m, c);
        let ri = self.add_scalar(r);
        let inner = self.curve_new(&mut m, Geom::Circle { c: ci, r: ri }, true);
        let co = self.pt_new(&mut m, c);
        let ro = self.add_scalar(big);
        let outer = self.curve_new(&mut m, Geom::Circle { c: co, r: ro }, true);
        for k in 0..sides - 1 {
            self.con_new(&mut m, Kind::Equal(l[k], l[k + 1]));
        }
        self.con_new(&mut m, Kind::Concentric(inner, outer));
        for k in 0..sides {
            let p = m.points[k];
            self.con_new(&mut m, Kind::OnCurve(p, outer));
        }
        let t = self.tangent_kind(l[0], inner)?;
        self.con_new(&mut m, t);
        Ok(m)
    }
    /// A regular polygon on the side p0–p1 (it lies to the left of p0 → p1).
    pub fn polygon_edge(&mut self, p0: Vec2, p1: Vec2, sides: usize, construction: bool) -> Result<Made, String> {
        let s = (p1 - p0).norm();
        if s <= 0.0 || sides < 3 {
            return Err("A polygon needs a side with length and at least 3 sides.".into());
        }
        let half = PI / sides as f64;
        let r = s / (2.0 * half.sin());
        let mid = (p0 + p1) * 0.5;
        let c = mid + (p1 - p0).perp() / s * (s / 2.0 / half.tan());
        self.polygon(c, r, sides, ang(p0 - c), construction)
    }
    /// A slot about two end centres, `w` wide: two sides and two half circles, tangent, equal.
    pub fn slot(&mut self, c0: Vec2, c1: Vec2, w: f64, construction: bool) -> Result<Made, String> {
        let u = (c1 - c0).unit().ok_or("The slot's ends are at one place.")?;
        if !(w > 0.0) {
            return Err("The slot needs a width.".into());
        }
        let n = u.perp() * (w / 2.0);
        let mut m = Made::default();
        let p7 = self.pt_new(&mut m, c0 - n);
        let p8 = self.pt_new(&mut m, c1 - n);
        let p9 = self.pt_new(&mut m, c1 + n);
        let p10 = self.pt_new(&mut m, c0 + n);
        let s0 = self.curve_new(&mut m, Geom::Line { a: p7, b: p8 }, construction);
        let k1 = self.pt_new(&mut m, c1);
        let a1 = self.curve_new(&mut m, Geom::Arc { c: k1, s: p8, e: p9 }, construction);
        let s1 = self.curve_new(&mut m, Geom::Line { a: p9, b: p10 }, construction);
        let k0 = self.pt_new(&mut m, c0);
        let a2 = self.curve_new(&mut m, Geom::Arc { c: k0, s: p10, e: p7 }, construction);
        for (l, a) in [(s0, a1), (s1, a1), (s0, a2), (s1, a2)] {
            let t = self.tangent_kind(l, a)?;
            self.con_new(&mut m, t);
        }
        self.con_new(&mut m, Kind::Equal(a2, a1));
        Ok(m)
    }
    /// An ellipse with its axes as construction lines (the centre at the middle of each, the
    /// axes square, the minor axis's end on the ellipse).
    pub fn ellipse_with_axes(&mut self, c: Vec2, major: Vec2, b: f64, construction: bool) -> Result<Made, String> {
        let u = major - c;
        if u.norm() <= 0.0 || !(b > 0.0) {
            return Err("The ellipse needs a major axis and a minor radius.".into());
        }
        let mut m = Made::default();
        let pc = self.pt_new(&mut m, c);
        let pm = self.pt_new(&mut m, major);
        let po = self.pt_new(&mut m, c - u);
        let n = u.perp().unit().unwrap() * b;
        let pn = self.pt_new(&mut m, c + n);
        let ps = self.pt_new(&mut m, c - n);
        let bs = self.add_scalar(b);
        let e = self.curve_new(&mut m, Geom::Ellipse { c: pc, m: pm, b: bs }, construction);
        let ax = self.curve_new(&mut m, Geom::Line { a: po, b: pm }, true);
        let mi = self.curve_new(&mut m, Geom::Line { a: ps, b: pn }, true);
        self.con_new(&mut m, Kind::Midpoint(pc, ax));
        self.con_new(&mut m, Kind::Midpoint(pc, mi));
        self.con_new(&mut m, Kind::Perpendicular(mi, ax));
        self.con_new(&mut m, Kind::OnCurve(pn, e));
        Ok(m)
    }
    pub fn circle_at(&mut self, c: Vec2, r: f64, construction: bool) -> Result<Made, String> {
        if !(r > 0.0 && r.is_finite()) {
            return Err("The circle needs a radius.".into());
        }
        let mut m = Made::default();
        let cp = self.pt_new(&mut m, c);
        let rs = self.add_scalar(r);
        self.curve_new(&mut m, Geom::Circle { c: cp, r: rs }, construction);
        Ok(m)
    }
    pub fn circle_three(&mut self, a: Vec2, b: Vec2, c: Vec2, construction: bool) -> Result<Made, String> {
        let o = circumcentre(a, b, c).ok_or("The three points are on a line: no circle passes through them.")?;
        self.circle_at(o, (a - o).norm(), construction)
    }
    /// An arc from `s` to `e` (anticlockwise) about `c`.
    pub fn arc_at(&mut self, c: Vec2, s: Vec2, e: Vec2, construction: bool) -> Result<Made, String> {
        let r = (s - c).norm();
        if r <= 0.0 || (e - c).norm() <= 0.0 {
            return Err("The arc needs a radius.".into());
        }
        let mut m = Made::default();
        let cp = self.pt_new(&mut m, c);
        let sp = self.pt_new(&mut m, s);
        let ep = self.pt_new(&mut m, c + (e - c).unit().unwrap() * r);
        self.curve_new(&mut m, Geom::Arc { c: cp, s: sp, e: ep }, construction);
        Ok(m)
    }
    /// An arc from `a` to `b` through `t`.
    pub fn arc_three(&mut self, a: Vec2, b: Vec2, t: Vec2, construction: bool) -> Result<Made, String> {
        let o = circumcentre(a, b, t).ok_or("The three points are on a line: no arc passes through them.")?;
        // Anticlockwise from a it reaches t before b, or the arc runs from b to a.
        let (aa, ab, at) = (ang(a - o), ang(b - o), ang(t - o));
        if ccw_from(aa, at) < ccw_from(aa, ab) { self.arc_at(o, a, b, construction) } else { self.arc_at(o, b, a, construction) }
    }
    /// An arc leaving point `p` of curve `cv` along its tangent and ending at `e`, tangent to it.
    pub fn arc_tangent(&mut self, cv: usize, p: usize, e: Vec2, construction: bool) -> Result<Made, String> {
        let at = self.pt(p);
        let t = match self.curves[cv].geom {
            Geom::Line { a, b } => {
                if b == p { self.pt(b) - self.pt(a) } else { self.pt(a) - self.pt(b) }
            }
            Geom::Arc { c, s, e: ee } => {
                let r = self.pt(p) - self.pt(c);
                if ee == p { r.perp() } else if s == p { -r.perp() } else { return Err("Start the arc at an end of the curve.".into()) }
            }
            _ => return Err("A tangent arc goes on from the end of a line or an arc.".into()),
        }
        .unit()
        .ok_or("The curve has no direction there.")?;
        let n = t.perp();
        let d = e - at;
        let k = d.dot(n);
        if k.abs() <= 1e-9 * d.norm() {
            return Err("The end is straight ahead: that is a line, not an arc.".into());
        }
        let rho = d.dot(d) / (2.0 * k);
        let c = at + n * rho;
        let mut m = Made::default();
        let cp = self.pt_new(&mut m, c);
        let ep = self.pt_new(&mut m, e);
        let g = if rho > 0.0 { Geom::Arc { c: cp, s: p, e: ep } } else { Geom::Arc { c: cp, s: ep, e: p } };
        let arc = self.curve_new(&mut m, g, construction);
        let tk = self.tangent_kind(cv, arc)?;
        self.con_new(&mut m, tk);
        Ok(m)
    }
    /// A circle of radius r tangent to two curves (lines, circles or arcs), the solution nearest
    /// `near`: its centre is where the curves' offsets by r meet.
    pub fn circle_two_tangent(&mut self, a: usize, b: usize, r: f64, near: Vec2, construction: bool) -> Result<Made, String> {
        if !(r > 0.0) {
            return Err("The circle needs a radius.".into());
        }
        enum Locus {
            L(Vec2, Vec2),
            C(Vec2, f64),
        }
        let loci = |c: usize| -> Result<Vec<Locus>, String> {
            match self.curves[c].geom {
                Geom::Line { a, b } => {
                    let (p, q) = (self.pt(a), self.pt(b));
                    let n = (q - p).perp().unit().ok_or("A line has no length.")? * r;
                    Ok(vec![Locus::L(p + n, q + n), Locus::L(p - n, q - n)])
                }
                _ => {
                    let (c, rr) = self.round(c).ok_or("A tangent circle touches lines, circles or arcs.")?;
                    let mut v = vec![Locus::C(c, rr + r)];
                    if (rr - r).abs() > 0.0 {
                        v.push(Locus::C(c, (rr - r).abs()));
                    }
                    Ok(v)
                }
            }
        };
        let eps = 1e-9 * self.size();
        let mut best: Option<Vec2> = None;
        for la in loci(a)? {
            for lb in loci(b)? {
                let pts = match (&la, &lb) {
                    (Locus::L(p, q), Locus::L(s, t)) => intersect(&Seg::Line { a: *p, b: *q }, &Seg::Line { a: *s, b: *t }, f64::INFINITY).iter().map(|x| Seg::Line { a: *p, b: *q }.point(x.0)).collect(),
                    (Locus::L(p, q), Locus::C(c, rr)) | (Locus::C(c, rr), Locus::L(p, q)) => line_circle(*p, *q, *c, *rr, eps),
                    (Locus::C(c1, r1), Locus::C(c2, r2)) => circle_circle(*c1, *r1, *c2, *r2, eps),
                };
                for p in pts {
                    if best.is_none_or(|b| (p - near).norm() < (b - near).norm()) {
                        best = Some(p);
                    }
                }
            }
        }
        let c = best.ok_or("No circle of that radius touches both curves.")?;
        let mut m = self.circle_at(c, r, construction)?;
        let circ = m.curves[0];
        for k in [a, b] {
            let t = self.tangent_kind(k, circ)?;
            self.con_new(&mut m, t);
        }
        self.con_new(&mut m, Kind::Radius(circ, r));
        Ok(m)
    }

    // ------------------------------------------------------------ edits

    /// Where the other curves cross curve `c`: (parameter on c, the other curve).
    fn crossings(&self, c: usize, seg: &Seg) -> Vec<(f64, usize)> {
        let eps = 1e-9 * self.size();
        let mut v = vec![];
        for (k, _) in self.alive() {
            if k == c {
                continue;
            }
            let Some(o) = seg_of(self, k) else { continue };
            for (t, _) in intersect(seg, &o, eps) {
                v.push((t, k));
            }
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }

    /// Cuts away the piece of a line, arc or circle that `at` is on, up to the nearest curves
    /// that cross it either side; a curve nothing crosses is deleted. Each new end is held on the
    /// curve that cut it.
    pub fn trim(&mut self, c: usize, at: Vec2) -> Result<Made, String> {
        let seg = seg_of(self, c).ok_or("Nothing to trim.")?;
        let geom = self.curves[c].geom.clone();
        let mut m = Made::default();
        let (t0, t1) = seg.range();
        let ta = match &seg {
            Seg::Arc { c: cc, a0, .. } if seg.full() => a0 + ccw_from(*a0, ang(at - *cc)),
            Seg::Line { .. } | Seg::Arc { .. } => seg.project(at),
            _ => return Err("Trim works on lines, arcs and circles.".into()),
        };
        let speed = seg.deriv(ta).norm().max(1e-300);
        let tiny = 1e-9 * self.size() / speed;
        let xs: Vec<(f64, usize)> = self.crossings(c, &seg).into_iter().filter(|x| seg.full() || (x.0 > t0 + tiny && x.0 < t1 - tiny)).collect();
        if seg.full() {
            let mut ang_x: Vec<(f64, usize)> = xs.iter().map(|&(t, k)| (t.rem_euclid(2.0 * PI), k)).collect();
            ang_x.sort_by(|a, b| a.0.total_cmp(&b.0));
            ang_x.dedup_by(|a, b| (a.0 - b.0).abs() <= tiny);
            if ang_x.len() < 2 {
                self.delete_curve(c);
                return Ok(m);
            }
            let tn = ta.rem_euclid(2.0 * PI);
            let hi = ang_x.iter().find(|x| x.0 > tn).copied().unwrap_or(ang_x[0]);
            let lo = ang_x.iter().rev().find(|x| x.0 < tn).copied().unwrap_or(*ang_x.last().unwrap());
            let Geom::Circle { c: cp, .. } = geom else { unreachable!() };
            let s = self.pt_new(&mut m, seg.point(hi.0));
            let e = self.pt_new(&mut m, seg.point(lo.0));
            let arc = self.curve_new(&mut m, Geom::Arc { c: cp, s, e }, self.curves[c].construction);
            for k in self.cons.iter_mut().filter(|k| k.alive) {
                k.kind.map_curve(c, arc);
            }
            // A circle's radius and diameter carry over; a Fix on it does not.
            self.curves[c].alive = false;
            self.prune();
            self.con_new(&mut m, Kind::OnCurve(s, hi.1));
            self.con_new(&mut m, Kind::OnCurve(e, lo.1));
            self.solve();
            return Ok(m);
        }
        let lo = xs.iter().rev().find(|x| x.0 < ta).copied();
        let hi = xs.iter().find(|x| x.0 > ta).copied();
        let (first, last) = match geom {
            Geom::Line { a, b } => (a, b),
            Geom::Arc { s, e, .. } => (s, e),
            _ => unreachable!(),
        };
        match (lo, hi) {
            (None, None) => {
                self.delete_curve(c);
                return Ok(m);
            }
            (None, Some((t, k))) => {
                let np = self.split_point(c, first, seg.point(t));
                m.points.push(np);
                self.prune();
                self.con_new(&mut m, Kind::OnCurve(np, k));
            }
            (Some((t, k)), None) => {
                let np = self.split_point(c, last, seg.point(t));
                m.points.push(np);
                self.prune();
                self.con_new(&mut m, Kind::OnCurve(np, k));
            }
            (Some((tl, kl)), Some((th, kh))) => {
                // The curve keeps the piece before; a new one takes the piece after.
                let np = self.split_point(c, last, seg.point(tl));
                m.points.push(np);
                let q = self.pt_new(&mut m, seg.point(th));
                let g = match geom {
                    Geom::Line { .. } => Geom::Line { a: q, b: last },
                    Geom::Arc { c: cp, .. } => Geom::Arc { c: cp, s: q, e: last },
                    _ => unreachable!(),
                };
                let nc = self.curve_new(&mut m, g, self.curves[c].construction);
                self.prune();
                self.con_new(&mut m, Kind::OnCurve(np, kl));
                self.con_new(&mut m, Kind::OnCurve(q, kh));
                if self.curves[c].geom.is_line() {
                    self.con_new(&mut m, Kind::Collinear(c, nc));
                } else {
                    self.con_new(&mut m, Kind::Equal(c, nc));
                }
            }
        }
        self.solve();
        Ok(m)
    }

    /// Runs the end of a line or arc nearest `at` on to the first curve it meets.
    pub fn extend(&mut self, c: usize, at: Vec2) -> Result<Made, String> {
        let seg = seg_of(self, c).ok_or("Nothing to extend.")?;
        let geom = self.curves[c].geom.clone();
        let size = self.size();
        let eps = 1e-9 * size;
        let mut m = Made::default();
        let (end_pt, hit) = match geom {
            Geom::Line { a, b } => {
                let (pa, pb) = (self.pt(a), self.pt(b));
                let (from, dir, p) = if (at - pa).norm() < (at - pb).norm() { (pa, pa - pb, a) } else { (pb, pb - pa, b) };
                let ray = Seg::Line { a: from, b: from + dir.unit().ok_or("The line has no length.")? * (1e3 * size) };
                let mut best: Option<(f64, Vec2, usize)> = None;
                for (k, _) in self.alive() {
                    if k == c {
                        continue;
                    }
                    let Some(o) = seg_of(self, k) else { continue };
                    for (t, _) in intersect(&ray, &o, eps) {
                        let q = ray.point(t);
                        let d = (q - from).norm();
                        if d > eps * 10.0 && best.is_none_or(|b| d < b.0) {
                            best = Some((d, q, k));
                        }
                    }
                }
                (p, best.map(|b| (b.1, b.2)))
            }
            Geom::Arc { c: cp, s, e } => {
                let Seg::Arc { a0, sw, r, .. } = seg else { unreachable!() };
                let centre = self.pt(cp);
                let at_end = (at - self.pt(e)).norm() < (at - self.pt(s)).norm();
                let circle = Seg::Arc { c: centre, r, a0: 0.0, sw: 2.0 * PI };
                let mut best: Option<(f64, Vec2, usize)> = None;
                for (k, _) in self.alive() {
                    if k == c {
                        continue;
                    }
                    let Some(o) = seg_of(self, k) else { continue };
                    for (t, _) in intersect(&circle, &o, eps) {
                        let gap = if at_end { ccw_from(a0 + sw, t) } else { ccw_from(t, a0) };
                        if gap * r > eps * 10.0 && gap < 2.0 * PI - sw && best.is_none_or(|b| gap < b.0) {
                            best = Some((gap, circle.point(t), k));
                        }
                    }
                }
                (if at_end { e } else { s }, best.map(|b| (b.1, b.2)))
            }
            _ => return Err("Extend works on lines and arcs.".into()),
        };
        let (q, k) = hit.ok_or("No curve lies ahead of that end to extend it to.")?;
        let np = self.split_point(c, end_pt, q);
        m.points.push(np);
        self.prune();
        self.con_new(&mut m, Kind::OnCurve(np, k));
        self.solve();
        Ok(m)
    }

    /// The corner of two lines: the point they meet at (shared, or where they would cross), and
    /// each line's (corner end, far end).
    fn corner(&self, a: usize, b: usize) -> Result<(Vec2, (usize, Vec2), (usize, Vec2)), String> {
        let (Geom::Line { a: a0, b: a1 }, Geom::Line { a: b0, b: b1 }) = (self.curves[a].geom.clone(), self.curves[b].geom.clone()) else {
            return Err("Pick two lines that meet at a corner.".into());
        };
        for (pa, fa) in [(a0, a1), (a1, a0)] {
            for (pb, fb) in [(b0, b1), (b1, b0)] {
                if pa == pb {
                    return Ok((self.pt(pa), (pa, self.pt(fa)), (pb, self.pt(fb))));
                }
            }
        }
        let (sa, sb) = (Seg::Line { a: self.pt(a0), b: self.pt(a1) }, Seg::Line { a: self.pt(b0), b: self.pt(b1) });
        let x = intersect(&sa, &sb, f64::INFINITY);
        let (t, _) = *x.first().ok_or("The lines are parallel: they make no corner.")?;
        let v = sa.point(t);
        let near = |p: usize, q: usize| if (self.pt(p) - v).norm() <= (self.pt(q) - v).norm() { (p, self.pt(q)) } else { (q, self.pt(p)) };
        Ok((v, near(a0, a1), near(b0, b1)))
    }

    /// Rounds the corner of two lines with an arc of radius r, tangent to both; the lines are
    /// cut back to the tangent points and a radius dimension holds the size.
    pub fn fillet(&mut self, a: usize, b: usize, r: f64) -> Result<Made, String> {
        let (v, (pa, fa), (pb, fb)) = self.corner(a, b)?;
        let (ua, ub) = ((fa - v).unit().ok_or("A line has no length.")?, (fb - v).unit().ok_or("A line has no length.")?);
        let phi = ua.cross(ub).abs().atan2(ua.dot(ub));
        if !(r > 0.0) || phi < 1e-6 || phi > PI - 1e-6 {
            return Err("The lines must meet at an angle, and the radius be more than 0.".into());
        }
        let t = r / (phi / 2.0).tan();
        if t >= (fa - v).norm() || t >= (fb - v).norm() {
            return Err("The radius is too large for these lines.".into());
        }
        let (ta, tb) = (v + ua * t, v + ub * t);
        let c = v + (ua + ub).unit().unwrap() * (r / (phi / 2.0).sin());
        let mut m = Made::default();
        let na = self.split_point(a, pa, ta);
        m.points.push(na);
        let nb = self.split_point(b, pb, tb);
        m.points.push(nb);
        let cp = self.pt_new(&mut m, c);
        let g = if (ta - c).cross(tb - c) > 0.0 { Geom::Arc { c: cp, s: na, e: nb } } else { Geom::Arc { c: cp, s: nb, e: na } };
        let arc = self.curve_new(&mut m, g, self.curves[a].construction && self.curves[b].construction);
        self.prune();
        for l in [a, b] {
            let k = self.tangent_kind(l, arc)?;
            self.con_new(&mut m, k);
        }
        self.con_new(&mut m, Kind::Radius(arc, r));
        self.solve();
        Ok(m)
    }

    /// Cuts the corner of two lines with a line `d` from the corner along each.
    pub fn chamfer(&mut self, a: usize, b: usize, d: f64) -> Result<Made, String> {
        let (v, (pa, fa), (pb, fb)) = self.corner(a, b)?;
        if !(d > 0.0) || d >= (fa - v).norm() || d >= (fb - v).norm() {
            return Err("The distance must be more than 0 and shorter than both lines.".into());
        }
        let (ta, tb) = (v + (fa - v).unit().unwrap() * d, v + (fb - v).unit().unwrap() * d);
        let mut m = Made::default();
        let na = self.split_point(a, pa, ta);
        m.points.push(na);
        let nb = self.split_point(b, pb, tb);
        m.points.push(nb);
        self.curve_new(&mut m, Geom::Line { a: na, b: nb }, self.curves[a].construction && self.curves[b].construction);
        self.prune();
        self.solve();
        Ok(m)
    }

    /// A copy of curves with every point moved by `f`, sharing points as the originals do;
    /// arcs run the other way when `flip` (a mirror reverses the sense). Returns the map from
    /// source points to copies and the copies.
    fn copy_curves(&mut self, m: &mut Made, src: &[usize], f: &dyn Fn(Vec2) -> Vec2, flip: bool) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
        let mut map: Vec<(usize, usize)> = vec![];
        let mut copies = vec![];
        for &c in src {
            let g = self.curves[c].geom.clone();
            let mut get = |sk: &mut Sketch, p: usize| -> usize {
                if let Some(x) = map.iter().find(|x| x.0 == p) {
                    return x.1;
                }
                let q = sk.pt_new(m, f(sk.pt(p)));
                map.push((p, q));
                q
            };
            let ng = match g {
                Geom::Line { a, b } => Geom::Line { a: get(self, a), b: get(self, b) },
                Geom::Circle { c, r } => {
                    let cc = get(self, c);
                    let rr = self.add_scalar(self.sc(r));
                    Geom::Circle { c: cc, r: rr }
                }
                Geom::Arc { c, s, e } => {
                    let (cc, ss, ee) = (get(self, c), get(self, s), get(self, e));
                    if flip { Geom::Arc { c: cc, s: ee, e: ss } } else { Geom::Arc { c: cc, s: ss, e: ee } }
                }
                Geom::Ellipse { c, m: mm, b } => {
                    let (cc, m2) = (get(self, c), get(self, mm));
                    let bb = self.add_scalar(self.sc(b));
                    Geom::Ellipse { c: cc, m: m2, b: bb }
                }
                Geom::Spline { pts } => Geom::Spline { pts: pts.iter().map(|&p| get(self, p)).collect() },
                Geom::Point { p } => Geom::Point { p: get(self, p) },
            };
            let cons = self.curves[c].construction;
            let nc = self.curve_new(m, ng, cons);
            copies.push((c, nc));
        }
        (map, copies)
    }

    /// Mirror images of curves in a line, each point held symmetric to its original.
    pub fn mirror(&mut self, src: &[usize], line: usize) -> Result<Made, String> {
        let (p, q) = self.ends(line).filter(|_| self.curves[line].geom.is_line()).ok_or("Mirror in a line.")?;
        let u = (q - p).unit().ok_or("The mirror line has no length.")?;
        let f = move |x: Vec2| {
            let d = x - p;
            p + u * (2.0 * d.dot(u)) - d
        };
        let src: Vec<usize> = src.iter().copied().filter(|&c| c != line && self.curves[c].alive).collect();
        if src.is_empty() {
            return Err("Select the curves to mirror (not the mirror line itself).".into());
        }
        let mut m = Made::default();
        let (map, copies) = self.copy_curves(&mut m, &src, &f, true);
        for (a, b) in map {
            self.con_new(&mut m, Kind::Symmetric(a, b, line));
        }
        for (a, b) in copies {
            if matches!(self.curves[a].geom, Geom::Circle { .. } | Geom::Ellipse { .. }) {
                self.con_new(&mut m, Kind::SameScalar(a, b));
            }
        }
        self.solve();
        Ok(m)
    }

    /// Copies of curves in a grid: `n1` along x every `s1`, `n2` along y every `s2`, each copy
    /// tied to its original by a fixed shift (and its sizes held equal).
    pub fn pattern_rect(&mut self, src: &[usize], n1: usize, s1: f64, n2: usize, s2: f64) -> Result<Made, String> {
        if n1 * n2 < 2 || n1 * n2 > 10_000 {
            return Err("A pattern needs 2 to 10 000 copies in all.".into());
        }
        let mut m = Made::default();
        for i in 0..n1 {
            for j in 0..n2 {
                if i == 0 && j == 0 {
                    continue;
                }
                let d = v2(i as f64 * s1, j as f64 * s2);
                let (map, copies) = self.copy_curves(&mut m, src, &move |x| x + d, false);
                for (a, b) in map {
                    self.hid_new(&mut m, Kind::Translated(a, b, [d.x, d.y]));
                }
                for (a, b) in copies {
                    if matches!(self.curves[a].geom, Geom::Circle { .. } | Geom::Ellipse { .. }) {
                        self.hid_new(&mut m, Kind::SameScalar(a, b));
                    }
                }
            }
        }
        self.solve();
        Ok(m)
    }

    /// `n` copies (the original included) round a centre point, through `total` radians (a full
    /// turn: evenly round; less: the last copy at `total`), each tied by a rotation about the
    /// centre, which is a point of the sketch.
    pub fn pattern_circ(&mut self, src: &[usize], centre: Vec2, n: usize, total: f64) -> Result<Made, String> {
        if !(2..=10_000).contains(&n) {
            return Err("A pattern needs 2 to 10 000 copies.".into());
        }
        let full = (total.abs() - 2.0 * PI).abs() < 1e-9 || total.abs() > 2.0 * PI;
        let step = if full { total.signum() * 2.0 * PI / n as f64 } else { total / (n - 1) as f64 };
        let mut m = Made::default();
        let cp = self.pt_new(&mut m, centre);
        self.curves.push(super::Curve { geom: Geom::Point { p: cp }, construction: true, alive: true });
        for k in 1..n {
            let a = step * k as f64;
            let (map, copies) = self.copy_curves(&mut m, src, &move |x| centre + rot(x - centre, a), false);
            for (s, d) in map {
                self.hid_new(&mut m, Kind::Rotated { src: s, dst: d, centre: cp, angle: a });
            }
            for (s, d) in copies {
                if matches!(self.curves[s].geom, Geom::Circle { .. } | Geom::Ellipse { .. }) {
                    self.hid_new(&mut m, Kind::SameScalar(s, d));
                }
            }
        }
        self.solve();
        Ok(m)
    }

    /// Offsets the chain of lines and arcs joined end to end through curve `c` (or a circle) by
    /// `d` to the side `side` is on: lines move along their normals, arcs change radius about the
    /// same centre, and neighbours meet again where their offsets cross. Each new curve is tied to
    /// its original (parallel and a distance, or a radius `d` larger or smaller).
    pub fn offset(&mut self, c: usize, d: f64, side: Vec2) -> Result<Made, String> {
        if !(d > 0.0) {
            return Err("The offset distance must be more than 0.".into());
        }
        let eligible = |sk: &Sketch, k: usize| sk.curves[k].alive && matches!(sk.curves[k].geom, Geom::Line { .. } | Geom::Arc { .. });
        let mut m = Made::default();
        if let Geom::Circle { .. } = self.curves[c].geom {
            let (cc, r) = self.round(c).unwrap();
            let delta = if (side - cc).norm() > r { d } else { -d };
            if r + delta <= 0.0 {
                return Err("The offset would turn the circle inside out.".into());
            }
            let made = self.circle_at(cc, r + delta, self.curves[c].construction)?;
            let nc = made.curves[0];
            m.points.extend(made.points);
            m.curves.push(nc);
            self.con_new(&mut m, Kind::Concentric(c, nc));
            self.hid_new(&mut m, Kind::RadiusOffset(c, nc, delta));
            self.solve();
            return Ok(m);
        }
        if !eligible(self, c) {
            return Err("Offset works on lines, arcs and circles.".into());
        }
        // Each curve's ends in its own direction.
        let ends = |sk: &Sketch, k: usize| match sk.curves[k].geom {
            Geom::Line { a, b } => (a, b),
            Geom::Arc { s, e, .. } => (s, e),
            _ => unreachable!(),
        };
        // Walk the chain both ways through points shared by exactly two eligible curves.
        let others_at = |sk: &Sketch, p: usize, not: usize| -> Vec<usize> { sk.alive().map(|(i, _)| i).filter(|&i| i != not && eligible(sk, i) && { let (a, b) = ends(sk, i); a == p || b == p }).collect() };
        let mut chain: Vec<(usize, bool)> = vec![(c, true)];
        let mut closed = false;
        // Forward from c's end.
        let mut cur = (c, true);
        loop {
            let (a, b) = ends(self, cur.0);
            let tip = if cur.1 { b } else { a };
            let next = others_at(self, tip, cur.0);
            if next.len() != 1 {
                break;
            }
            let n = next[0];
            if n == c {
                closed = true;
                break;
            }
            if chain.iter().any(|x| x.0 == n) {
                break;
            }
            let (na, _) = ends(self, n);
            cur = (n, na == tip);
            chain.push(cur);
        }
        if !closed {
            let mut cur = (c, true);
            loop {
                let (a, b) = ends(self, cur.0);
                let tail = if cur.1 { a } else { b };
                let prev = others_at(self, tail, cur.0);
                if prev.len() != 1 || chain.iter().any(|x| x.0 == prev[0]) {
                    break;
                }
                let p = prev[0];
                let (_, pb) = ends(self, p);
                cur = (p, pb == tail);
                chain.insert(0, cur);
            }
        }
        // The side: left (+1) or right (−1) of the walk, judged at the curve nearest `side`.
        let mut best = (f64::INFINITY, 1.0);
        for &(k, fwd) in &chain {
            let s = seg_of(self, k).unwrap();
            let t = s.project(side);
            let mut tan = s.deriv(t);
            if !fwd {
                tan = -tan;
            }
            let q = s.point(t);
            let dist = (side - q).norm();
            if dist < best.0 {
                best = (dist, if tan.cross(side - q) >= 0.0 { 1.0 } else { -1.0 });
            }
        }
        let sgn = best.1;
        // The offset carriers, in walk order: lines (p, q) and circles (centre, radius).
        #[derive(Clone, Copy)]
        enum Car {
            L(Vec2, Vec2),
            C(Vec2, f64),
        }
        let mut cars = vec![];
        let mut starts = vec![];
        let mut stops = vec![];
        for &(k, fwd) in &chain {
            let (a, b) = ends(self, k);
            let (p, q) = if fwd { (self.pt(a), self.pt(b)) } else { (self.pt(b), self.pt(a)) };
            match self.curves[k].geom {
                Geom::Line { .. } => {
                    let n = (q - p).perp().unit().ok_or("A line in the chain has no length.")? * (sgn * d);
                    cars.push(Car::L(p + n, q + n));
                    starts.push(p + n);
                    stops.push(q + n);
                }
                _ => {
                    let (cc, r) = self.round(k).unwrap();
                    // Walking anticlockwise, the left is toward the centre.
                    let rr = if fwd { r - sgn * d } else { r + sgn * d };
                    if rr <= 0.0 {
                        return Err("The offset is larger than an arc's radius on that side.".into());
                    }
                    cars.push(Car::C(cc, rr));
                    starts.push(cc + (p - cc).unit().unwrap() * rr);
                    stops.push(cc + (q - cc).unit().unwrap() * rr);
                }
            }
        }
        let eps = 1e-9 * self.size();
        let nk = chain.len();
        let joins = if closed { nk } else { nk - 1 };
        for j in 0..joins {
            let (i, k) = (j, (j + 1) % nk);
            let (e, s) = (stops[i], starts[k]);
            if (e - s).norm() <= eps {
                continue;
            }
            let near = (e + s) * 0.5;
            let cand: Vec<Vec2> = match (cars[i], cars[k]) {
                (Car::L(p, q), Car::L(r, t)) => {
                    let (a, b) = (Seg::Line { a: p, b: q }, Seg::Line { a: r, b: t });
                    intersect(&a, &b, f64::INFINITY).iter().map(|x| a.point(x.0)).collect()
                }
                (Car::L(p, q), Car::C(c, r)) | (Car::C(c, r), Car::L(p, q)) => line_circle(p, q, c, r, eps),
                (Car::C(c1, r1), Car::C(c2, r2)) => circle_circle(c1, r1, c2, r2, eps),
            };
            let x = cand.into_iter().min_by(|a, b| (*a - near).norm().total_cmp(&(*b - near).norm())).ok_or("The offset pieces no longer meet at a corner.")?;
            stops[i] = x;
            starts[k] = x;
        }
        // The new curves, sharing their joins.
        let mut first_pt: Option<usize> = None;
        let mut prev_pt: Option<usize> = None;
        let mut news = vec![];
        for (j, &(k, fwd)) in chain.iter().enumerate() {
            let a = match prev_pt {
                Some(p) => p,
                None => self.pt_new(&mut m, starts[j]),
            };
            if first_pt.is_none() {
                first_pt = Some(a);
            }
            let b = if closed && j == nk - 1 { first_pt.unwrap() } else { self.pt_new(&mut m, stops[j]) };
            let (s, e) = if fwd { (a, b) } else { (b, a) };
            let cons = self.curves[k].construction;
            let nc = match self.curves[k].geom {
                Geom::Line { .. } => self.curve_new(&mut m, Geom::Line { a: s, b: e }, cons),
                Geom::Arc { c: cp, .. } => {
                    let cc = self.pt_new(&mut m, self.pt(cp));
                    self.curve_new(&mut m, Geom::Arc { c: cc, s, e }, cons)
                }
                _ => unreachable!(),
            };
            news.push(nc);
            prev_pt = Some(b);
        }
        for (j, &(k, fwd)) in chain.iter().enumerate() {
            let nc = news[j];
            match self.curves[k].geom {
                Geom::Line { .. } => {
                    self.con_new(&mut m, Kind::Parallel(k, nc));
                    let Geom::Line { a, .. } = self.curves[nc].geom else { unreachable!() };
                    let (p, q) = self.ends(k).unwrap();
                    let s = if (q - p).cross(self.pt(a) - p) >= 0.0 { 1.0 } else { -1.0 };
                    self.hid_new(&mut m, Kind::PointLine(a, k, d, s));
                }
                _ => {
                    self.con_new(&mut m, Kind::Concentric(k, nc));
                    let (r0, r1) = (self.round(k).unwrap().1, self.round(nc).unwrap().1);
                    self.hid_new(&mut m, Kind::RadiusOffset(k, nc, r1 - r0));
                }
            }
            // The free ends of an open chain stay square across from the original ends.
            if !closed && (j == 0 || j == nk - 1) {
                let (oa, ob) = ends(self, k);
                let (na, nb) = ends(self, nc);
                if j == 0 {
                    let (o, n) = if fwd { (oa, na) } else { (ob, nb) };
                    self.hid_new(&mut m, Kind::Across(o, n, k));
                }
                if j == nk - 1 {
                    let (o, n) = if fwd { (ob, nb) } else { (oa, na) };
                    self.hid_new(&mut m, Kind::Across(o, n, k));
                }
            }
        }
        self.solve();
        Ok(m)
    }

    /// Before a new constraint between two curves is solved, the second is moved so that it
    /// holds (a line turned about its middle, a circle or line slid square to the first), when it
    /// is free to move; the solve then settles the rest with as little change as it can.
    pub fn pre_place(&mut self, k: &Kind) {
        let free = |sk: &Sketch, c: usize| sk.curves[c].geom.points().iter().all(|&p| !sk.point_fixed(p) && !sk.ground.contains(&p));
        let turn_to = |sk: &mut Sketch, b: usize, dir: Vec2| {
            let Geom::Line { a: p, b: q } = sk.curves[b].geom else { return };
            let (pa, pb) = (sk.pt(p), sk.pt(q));
            let (mid, half) = ((pa + pb) * 0.5, (pb - pa).norm() / 2.0);
            let d = if dir.dot(pb - pa) >= 0.0 { dir } else { -dir };
            sk.set_pt(p, mid - d * half);
            sk.set_pt(q, mid + d * half);
        };
        let slide = |sk: &mut Sketch, c: usize, by: Vec2| {
            for p in sk.curves[c].geom.points() {
                let q = sk.pt(p);
                sk.set_pt(p, q + by);
            }
        };
        match *k {
            Kind::Parallel(a, b) | Kind::Perpendicular(a, b) if free(self, b) => {
                let (p, q) = self.ends(a).unwrap();
                let Some(u) = (q - p).unit() else { return };
                turn_to(self, b, if matches!(k, Kind::Parallel(..)) { u } else { u.perp() });
            }
            Kind::Tangent(a, b, s) if free(self, b) && super::cons::shared_end(&self.curves[a].geom, &self.curves[b].geom).is_none() => {
                let (ga, gb) = (self.curves[a].geom.clone(), self.curves[b].geom.clone());
                if ga.is_line() && gb.is_round() {
                    let (p, q) = self.ends(a).unwrap();
                    let (c, r) = self.round(b).unwrap();
                    let n = (q - p).perp().unit().unwrap();
                    let off = (c - p).dot(n);
                    slide(self, b, n * (s[0] * r - off));
                } else if ga.is_round() && gb.is_line() {
                    let (p, q) = self.ends(b).unwrap();
                    let (c, r) = self.round(a).unwrap();
                    let n = (q - p).perp().unit().unwrap();
                    let off = (c - p).dot(n);
                    slide(self, b, n * (off - s[0] * r));
                } else if ga.is_round() && gb.is_round() {
                    let ((c1, r1), (c2, r2)) = (self.round(a).unwrap(), self.round(b).unwrap());
                    let Some(u) = (c2 - c1).unit() else { return };
                    let want = s[0] * r1 + s[1] * r2;
                    slide(self, b, u * (want - (c2 - c1).norm()));
                }
            }
            Kind::Collinear(a, b) if free(self, b) => {
                let (p, q) = self.ends(a).unwrap();
                let Some(u) = (q - p).unit() else { return };
                turn_to(self, b, u);
                let (r, t) = self.ends(b).unwrap();
                let m = (r + t) * 0.5;
                let foot = p + u * (m - p).dot(u);
                slide(self, b, foot - m);
            }
            Kind::Symmetric(p, q, l) if !self.point_fixed(q) && !self.ground.contains(&q) => {
                let (a, b) = self.ends(l).unwrap();
                let Some(u) = (b - a).unit() else { return };
                let d = self.pt(p) - a;
                self.set_pt(q, a + u * (2.0 * d.dot(u)) - d);
            }
            Kind::Concentric(a, b) if free(self, b) => {
                let (ca, cb) = (self.pt(self.curves[a].geom.points()[0]), self.pt(self.curves[b].geom.points()[0]));
                slide(self, b, ca - cb);
            }
            _ => {}
        }
    }

    /// Moves a point (or every point of a curve) toward `to`, as the constraints allow.
    pub fn drag(&mut self, pts: &[usize], delta: Vec2) -> super::Report {
        let targets: Vec<(usize, Vec2)> = pts.iter().map(|&p| (p, self.pt(p) + delta)).collect();
        self.solve_toward(&targets)
    }
}
