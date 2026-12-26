//! Frames and trusses in 2D: Euler–Bernoulli beam and truss elements, member loads as consistent
//! nodal loads, self-weight, supports and springs, the solve, and the results engineers read:
//! deflections, reactions, axial, shear and moment diagrams, stresses and utilisation, and the
//! equilibrium check.
//!
//! Signs: global x right, y up, moments counter-clockwise. Member local x runs from end a to end b,
//! local y is x turned 90° counter-clockwise. Axial force is positive in tension; the bending
//! moment is positive when it bends the member concave towards local +y (sagging for a beam drawn
//! left to right); shear V = dM/dx.

use crate::model::{Dir, LoadKind, MemberKind, Model, SupportKind, Target};
use crate::sections;
use crate::release::Release;
use crate::sparse::{Stats, System};
use serde::Serialize;

/// Pieces each beam is cut into for natural frequencies and buckling (one cubic element is exact
/// for a static beam, not for its vibration or buckling shapes).
pub const SPLIT: usize = 8;

/// Points along each member where diagrams are given (ends included).
pub const STATIONS: usize = 41;

#[derive(Clone, Debug, Serialize)]
pub struct MemberResult {
    pub id: u32,
    pub length: f64,
    /// Positions along the member (m) and the internal forces there.
    pub x: Vec<f64>,
    pub n: Vec<f64>,
    pub v: Vec<f64>,
    pub m: Vec<f64>,
    /// Displacement (global x, y) at each station.
    pub d: Vec<[f64; 2]>,
    /// Largest |N|/A + |M|/Z along the member (Pa), and that over the yield strength.
    pub stress: f64,
    pub util: f64,
    /// Forces the nodes put on the member at end a and end b, local axes: [Fx, Fy, M] each.
    pub ends: [f64; 6],
}

#[derive(Clone, Debug, Serialize)]
pub struct Reaction {
    pub node: u32,
    pub fx: f64,
    pub fy: f64,
    pub m: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FrameResults {
    /// Node displacements in model order: ux, uy (m), rotation (rad).
    pub disp: Vec<[f64; 3]>,
    pub reactions: Vec<Reaction>,
    pub members: Vec<MemberResult>,
    /// The sum of every applied load (Fx, Fy, and M about the origin) and of every reaction:
    /// they balance when the solution is right.
    pub applied: [f64; 3],
    pub reacted: [f64; 3],
    /// The size of the loads (forces summed without signs; moments about the origin likewise).
    pub scale: [f64; 2],
    /// The equilibrium check: the largest of |ΣFx|, |ΣFy| over the force scale and |ΣM| over
    /// the moment scale, loads and reactions together. 0 when there are no loads.
    pub imbalance: f64,
    pub stats: Stats,
    pub warnings: Vec<String>,
    /// A nonlinear solution's load–deflection curve (0.4.0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<crate::frames::corot::Curve>,
    /// Frames to play (0.6.4): the members' stations (member after member, as in `members`),
    /// increment by increment or time by time.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub frames: Option<crate::engine::frames::Frames>,
    /// A dynamic solution (0.4.2): the modes of a spectrum, or a time history's record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dynamic: Option<crate::engine::dynamics::DynInfo>,
    /// Tension-only or compression-only members slack under these loads (0.4.3).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slack: Vec<u32>,
}

impl FrameResults {
    /// The largest imbalance between loads and reactions, relative to the loads.
    pub fn imbalance(&self) -> f64 {
        self.imbalance
    }
    pub(crate) fn check_balance(&mut self) {
        let f = if self.scale[0] > 0.0 { (self.applied[0] + self.reacted[0]).abs().max((self.applied[1] + self.reacted[1]).abs()) / self.scale[0] } else { 0.0 };
        let mo = if self.scale[1] > 0.0 { (self.applied[2] + self.reacted[2]).abs() / self.scale[1] } else { 0.0 };
        self.imbalance = f.max(mo);
    }
}

#[derive(Clone)]
pub(crate) struct Elem {
    pub(crate) id: u32,
    pub(crate) kind: MemberKind,
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) l: f64,
    pub(crate) c: f64,
    pub(crate) s: f64,
    pub(crate) ea: f64,
    pub(crate) ei: f64,
    /// Shear rigidity κGA (N, 0.10.24): zero leaves shear deformation out (Euler–Bernoulli).
    pub(crate) gas: f64,
    pub(crate) area: f64,
    pub(crate) z: f64,
    pub(crate) fy: f64,
    /// Distributed load in local axes, linear from end a to end b: (px1, px2, qy1, qy2) in N/m.
    pub(crate) p: [f64; 4],
    /// Free thermal strain αΔT from a uniform temperature change.
    pub(crate) at: f64,
    /// Mass per length ρA (kg/m), for natural frequencies.
    pub(crate) rho_a: f64,
    /// Hinges at the start and end (beams).
    pub(crate) hinge: [bool; 2],
    /// Rigid zones at the ends (m, 0.4.5), and whether this piece is one.
    pub(crate) off: [f64; 2],
    pub(crate) rigid: bool,
    /// Loads over part of the member (0.10.3): from and to as fractions of the length, and the
    /// local (px, qy) per length at each: [px_from, px_to, qy_from, qy_to]. `split` cuts there.
    pub(crate) segs: Vec<(f64, f64, [f64; 4])>,
    /// Point forces on the member (0.10.3): the fraction of the length and the local (px, qy).
    pub(crate) pts: Vec<(f64, [f64; 2])>,
    /// Point forces at the piece's ends after `split`, local axes: [fx_a, fy_a, fx_b, fy_b].
    pub(crate) tip: [f64; 4],
}

/// The condensation of a hinged beam (0.3.3), or None.
fn released(e: &Elem) -> Option<Release<6>> {
    if e.kind != MemberKind::Beam || !(e.hinge[0] || e.hinge[1]) {
        return None;
    }
    let rel: Vec<usize> = [(e.hinge[0], 2), (e.hinge[1], 5)].iter().filter(|x| x.0).map(|x| x.1).collect();
    Some(Release::new(&k_local(e), &equivalent(e), &rel))
}
/// A local matrix with the hinges condensed out.
fn cond(e: &Elem, k: [[f64; 6]; 6]) -> [[f64; 6]; 6] {
    released(e).map_or(k, |r| r.mat(&k))
}
/// The member's own end loads with the hinges condensed out.
pub(crate) fn cond_load(e: &Elem) -> [f64; 6] {
    let f = equivalent(e);
    released(e).map_or(f, |r| r.load(&f))
}
/// The member's local end movements, its hinged ends' own rotations included.
fn ends_of(e: &Elem, ul: [f64; 6], loaded: bool) -> [f64; 6] {
    released(e).map_or(ul, |r| r.full(&ul, loaded))
}
/// Does the member hold the node's rotation at this end (a beam end without a hinge)?
pub(crate) fn holds_turn(e: &Elem, n: usize) -> bool {
    e.kind == MemberKind::Beam && !((n == e.a && e.hinge[0]) || (n == e.b && e.hinge[1]))
}

/// The shear factor Φ = 12EI/(κGA L²) of a beam (0.10.24), zero without shear deformation.
pub(crate) fn phi(e: &Elem) -> f64 {
    if e.gas > 0.0 && e.kind == MemberKind::Beam {
        12.0 * e.ei / (e.gas * e.l * e.l)
    } else {
        0.0
    }
}

/// The 6×6 stiffness in local axes (dofs u_a, v_a, θ_a, u_b, v_b, θ_b).
pub(crate) fn k_local(e: &Elem) -> [[f64; 6]; 6] {
    let mut k = [[0.0; 6]; 6];
    let (l, ea, ei) = (e.l, e.ea, e.ei);
    let a = ea / l;
    k[0][0] = a;
    k[3][3] = a;
    k[0][3] = -a;
    k[3][0] = -a;
    if e.kind == MemberKind::Beam {
        // Timoshenko (0.10.24; Przemieniecki, Theory of Matrix Structural Analysis §5.6): with
        // shear deformation, Φ = 12EI/(κGA L²); Φ = 0 is Euler–Bernoulli.
        let f = phi(e);
        let (k1, k2, k3, k4) = (12.0 * ei / (l.powi(3) * (1.0 + f)), 6.0 * ei / (l.powi(2) * (1.0 + f)), (4.0 + f) * ei / (l * (1.0 + f)), (2.0 - f) * ei / (l * (1.0 + f)));
        let t = [[k1, k2, -k1, k2], [k2, k3, -k2, k4], [-k1, -k2, k1, -k2], [k2, k4, -k2, k3]];
        let idx = [1, 2, 4, 5];
        for i in 0..4 {
            for j in 0..4 {
                k[idx[i]][idx[j]] = t[i][j];
            }
        }
    }
    k
}

/// The geometric stiffness in local axes for an axial force n (tension positive): the consistent
/// matrix of a cubic beam, the string stiffness n/L of a straight truss bar.
fn kg_local(e: &Elem, n: f64) -> [[f64; 6]; 6] {
    let mut k = [[0.0; 6]; 6];
    let l = e.l;
    if e.kind == MemberKind::Beam {
        let t = [[36.0, 3.0 * l, -36.0, 3.0 * l], [3.0 * l, 4.0 * l * l, -3.0 * l, -l * l], [-36.0, -3.0 * l, 36.0, -3.0 * l], [3.0 * l, -l * l, -3.0 * l, 4.0 * l * l]];
        let idx = [1, 2, 4, 5];
        for i in 0..4 {
            for j in 0..4 {
                k[idx[i]][idx[j]] = n / (30.0 * l) * t[i][j];
            }
        }
    } else {
        let a = n / l;
        k[1][1] = a;
        k[4][4] = a;
        k[1][4] = -a;
        k[4][1] = -a;
    }
    k
}

/// A local 6×6 matrix turned into global axes, entry by entry (global dof, global dof, value).
fn scatter(e: &Elem, k: &[[f64; 6]; 6], mut out: impl FnMut(usize, usize, f64)) {
    let t = |i: usize, j: usize| -> f64 {
        if i / 3 != j / 3 {
            return 0.0;
        }
        match (i % 3, j % 3) {
            (0, 0) | (1, 1) => e.c,
            (0, 1) => e.s,
            (1, 0) => -e.s,
            (2, 2) => 1.0,
            _ => 0.0,
        }
    };
    let mut kt = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..6 {
            kt[i][j] = (0..6).map(|q| k[i][q] * t(q, j)).sum();
        }
    }
    let dof = |i: usize| if i < 3 { 3 * e.a + i } else { 3 * e.b + i - 3 };
    for i in 0..6 {
        for j in 0..6 {
            let v: f64 = (0..6).map(|q| t(q, i) * kt[q][j]).sum();
            if v != 0.0 {
                out(dof(i), dof(j), v);
            }
        }
    }
}

/// Cut a beam into `pieces` equal elements, and also where a part-length or point load starts,
/// ends or acts; the inner nodes are numbered from `first`. Its distributed load is shared out
/// along the pieces, and a point load goes to the node at its place. A truss bar is not cut: its
/// part-length and point loads go to its two ends as on a simple span.
pub(crate) fn split(e: &Elem, pieces: usize, first: usize) -> Vec<Elem> {
    const EPS: f64 = 1e-9;
    let beam = e.kind == MemberKind::Beam;
    if !beam {
        let mut c = Elem { off: [0.0; 2], segs: vec![], pts: vec![], ..e.clone() };
        let mut to_ends = |t: f64, f: [f64; 2]| {
            c.tip[0] += f[0] * (1.0 - t);
            c.tip[1] += f[1] * (1.0 - t);
            c.tip[2] += f[0] * t;
            c.tip[3] += f[1] * t;
        };
        for &(s0, s1, [p0, p1, q0, q1]) in &e.segs {
            // A uniform part and a triangle, each a resultant at its centroid.
            let d = (s1 - s0) * e.l;
            to_ends((s0 + s1) / 2.0, [p0 * d, q0 * d]);
            to_ends(s0 + 2.0 * (s1 - s0) / 3.0, [(p1 - p0) * d / 2.0, (q1 - q0) * d / 2.0]);
        }
        for &(t, f) in &e.pts {
            to_ends(t, f);
        }
        return vec![c];
    }
    // The cuts, as fractions of the length: the rigid zones' ends (0.4.5), equal pieces of the
    // flexible part between them, and the loads' places.
    let (oa, ob) = (e.off[0] / e.l, e.off[1] / e.l);
    let n = pieces.max(1);
    let mut cuts = vec![0.0, 1.0, oa, 1.0 - ob];
    for k in 1..n {
        cuts.push(oa + (1.0 - oa - ob) * k as f64 / n as f64);
    }
    for &(s0, s1, _) in &e.segs {
        cuts.extend([s0, s1]);
    }
    cuts.extend(e.pts.iter().map(|p| p.0));
    cuts.retain(|t| (0.0..=1.0).contains(t));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
    let at_cut = |t: f64| cuts.iter().position(|c| (c - t).abs() < EPS).unwrap_or(0);
    let mut tips = vec![[0.0; 2]; cuts.len()];
    for &(t, f) in &e.pts {
        let k = at_cut(t);
        tips[k] = [tips[k][0] + f[0], tips[k][1] + f[1]];
    }
    let [p1, p2, q1, q2] = e.p;
    let last = cuts.len() - 2;
    // A hinge belongs at the flexible part's end, at the face of the rigid zone.
    let (fa, fb) = (at_cut(oa), at_cut(1.0 - ob) - 1);
    (0..=last)
        .map(|k| {
            let (s0, s1) = (cuts[k], cuts[k + 1]);
            let mut c = Elem { segs: vec![], pts: vec![], tip: [0.0; 4], ..e.clone() };
            c.a = if k == 0 { e.a } else { first + k - 1 };
            c.b = if k == last { e.b } else { first + k };
            c.l = e.l * (s1 - s0);
            c.off = [0.0; 2];
            c.rigid = s1 <= oa + EPS || s0 >= 1.0 - ob - EPS;
            if c.rigid {
                c.ea *= 1e5;
                c.ei *= 1e5;
                // Rigid in shear too (0.10.24): no shear deformation in a rigid zone.
                c.gas = 0.0;
                c.at = 0.0;
            }
            c.hinge = [k == fa && e.hinge[0], k == fb && e.hinge[1]];
            c.p = [p1 + (p2 - p1) * s0, p1 + (p2 - p1) * s1, q1 + (q2 - q1) * s0, q1 + (q2 - q1) * s1];
            for &(g0, g1, w) in &e.segs {
                if s0 >= g0 - EPS && s1 <= g1 + EPS {
                    let at = |t: f64, a: f64, b: f64| a + (b - a) * (t - g0) / (g1 - g0);
                    c.p[0] += at(s0, w[0], w[1]);
                    c.p[1] += at(s1, w[0], w[1]);
                    c.p[2] += at(s0, w[2], w[3]);
                    c.p[3] += at(s1, w[2], w[3]);
                }
            }
            // A point load sits on the node at its place: the start of the first piece, else the
            // end of the piece before it.
            if k == 0 {
                c.tip[0] = tips[0][0];
                c.tip[1] = tips[0][1];
            }
            c.tip[2] = tips[k + 1][0];
            c.tip[3] = tips[k + 1][1];
            c
        })
        .collect()
}

/// Rotation from global to local for one node's (x, y, θ).
pub(crate) fn rot(e: &Elem, g: [f64; 3]) -> [f64; 3] {
    [e.c * g[0] + e.s * g[1], -e.s * g[0] + e.c * g[1], g[2]]
}
pub(crate) fn unrot(e: &Elem, l: [f64; 3]) -> [f64; 3] {
    [e.c * l[0] - e.s * l[1], e.s * l[0] + e.c * l[1], l[2]]
}

/// Nodal loads (local axes) equivalent to the member's distributed load: fixed-end values for a
/// beam, simple-span values (no end moments) for a truss bar.
pub(crate) fn equivalent(e: &Elem) -> [f64; 6] {
    let [p1, p2, q1, q2] = e.p;
    let l = e.l;
    // Axial: uniform p1 plus a triangle rising to (p2 − p1) at b.
    let (dp, dq) = (p2 - p1, q2 - q1);
    let fa = p1 * l / 2.0 + dp * l / 6.0;
    let fb = p1 * l / 2.0 + dp * l / 3.0;
    // A warmed member pushes its ends apart with EAαΔT (the force that would hold it at its length).
    let (fa, fb) = (fa - e.ea * e.at, fb + e.ea * e.at);
    if e.kind == MemberKind::Truss {
        return [fa, q1 * l / 2.0 + dq * l / 6.0, 0.0, fb, q1 * l / 2.0 + dq * l / 3.0, 0.0];
    }
    // Transverse: uniform q1 (wL/2, wL²/12, with or without shear deformation) plus a triangle
    // 0 → dq at b (3qL/20, qL²/30; 7qL/20, −qL²/20 for Euler–Bernoulli; with shear deformation
    // (9 + 10Φ)qL/60(1 + Φ), (4 + 5Φ)qL²/120(1 + Φ); (21 + 20Φ)qL/60(1 + Φ), −(6 + 5Φ)qL²/120(1 + Φ),
    // 0.10.24, solved from the Timoshenko beam's equations with both ends held).
    let f = phi(e);
    let va = q1 * l / 2.0 + dq * l * (9.0 + 10.0 * f) / (60.0 * (1.0 + f));
    let ma = q1 * l * l / 12.0 + dq * l * l * (4.0 + 5.0 * f) / (120.0 * (1.0 + f));
    let vb = q1 * l / 2.0 + dq * l * (21.0 + 20.0 * f) / (60.0 * (1.0 + f));
    let mb = -q1 * l * l / 12.0 - dq * l * l * (6.0 + 5.0 * f) / (120.0 * (1.0 + f));
    [fa, va, ma, fb, vb, mb]
}

/// The frame's equations before solving: stiffness and loads, which unknowns are held, the
/// elements and which nodes have beams or members.
pub(crate) struct Assembly {
    pub sys: System,
    pub held: Vec<bool>,
    pub(crate) elems: Vec<Elem>,
    /// The elements solved for: the members, or with beams cut into pieces; `spans[i]` is the
    /// range of `parts` that make up member i. Nodes from `nodes` on are the pieces' inner nodes.
    pub(crate) parts: Vec<Elem>,
    pub spans: Vec<std::ops::Range<usize>>,
    pub free_rot: Vec<bool>,
    pub has_member: Vec<bool>,
    pub has_beam: Vec<bool>,
    pub applied: [f64; 3],
    pub warnings: Vec<String>,
    /// Every node's place (inner nodes of cut beams too), and the springs: (unknown, stiffness).
    pub pos: Vec<[f64; 2]>,
    pub springs: Vec<(usize, f64)>,
    /// Prescribed movements at held unknowns (support settlements, 0.4.3).
    pub fixed: Vec<f64>,
}

pub(crate) fn assemble(m: &Model, pieces: usize) -> Result<Assembly, String> {
    m.check()?;
    if m.members.is_empty() {
        return Err("There are no members to solve. Draw beams or truss bars first (Geometry › Beam).".into());
    }
    let idx: std::collections::HashMap<u32, usize> = m.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let nn = m.nodes.len();
    let mut warnings = vec![];
    if m.nodes.iter().any(|n| n.z != 0.0) {
        return Err("Some nodes are out of the plane (their z is not zero): solve this model as a 3D frame (Home › 3D Frame).".into());
    }
    if m.loads.iter().any(|l| matches!(l.kind, LoadKind::Force { fz, .. } if fz != 0.0) || matches!(l.kind, LoadKind::Moment { mx, my, .. } if mx != 0.0 || my != 0.0) || matches!(l.kind, LoadKind::Gravity { gz, .. } if gz != 0.0)) {
        warnings.push("Loads along z, and moments about x or y, act out of the plane and were left out: solve as a 3D frame.".into());
    }
    // Gravity for self-weight.
    let g = m.loads.iter().filter_map(|l| if let (LoadKind::Gravity { gx, gy, .. }, Target::Body) = (&l.kind, &l.at) { Some([*gx, *gy]) } else { None }).fold([0.0, 0.0], |a, b| [a[0] + b[0], a[1] + b[1]]);
    let warming: f64 = m.loads.iter().filter_map(|l| if let (LoadKind::Warming { dt }, Target::Body) = (&l.kind, &l.at) { Some(*dt) } else { None }).sum();
    let mut elems = Vec::with_capacity(m.members.len());
    let mut deep_said = false;
    for mb in &m.members {
        let (a, b) = (idx[&mb.a], idx[&mb.b]);
        let (na, nb) = (&m.nodes[a], &m.nodes[b]);
        let (dx, dy) = (nb.x - na.x, nb.y - na.y);
        let l = dx.hypot(dy);
        let sec = m.section(mb.section).ok_or("A member's section is missing.")?;
        let mat = m.material(mb.material).ok_or("A member's material is missing.")?;
        let pr = sections::props(&sec.shape)?;
        // 0.10.24: a deep beam's shear deflection matters; say so while it is left out.
        if !m.shear && mb.kind == MemberKind::Beam && l < 5.0 * 2.0 * pr.c && !deep_said {
            deep_said = true;
            warnings.push(format!("Member {} is deep (its span is {:.1} times its depth), and shear deformation is off: its deflection is under-estimated. Turn on Shear deformation in the model's settings.", m.members.iter().position(|x| x.id == mb.id).map_or(0, |k| k + 1), l / (2.0 * pr.c)));
        }
        let mut e = Elem { id: mb.id, kind: mb.kind, a, b, l, c: dx / l, s: dy / l, ea: mat.e * pr.a, ei: mat.e * pr.i, gas: if m.shear { mat.e / (2.0 * (1.0 + mat.nu)) * sections::shear_areas(&sec.shape).0 } else { 0.0 }, area: pr.a, z: pr.z(), fy: mat.fy, p: [0.0; 4], at: mat.alpha * warming, rho_a: mat.rho * pr.a, hinge: mb.hinge, off: mb.offset, rigid: false, segs: vec![], pts: vec![], tip: [0.0; 4] };
        // Self-weight: ρ A g per length, resolved into the member's axes.
        let w = [mat.rho * pr.a * g[0], mat.rho * pr.a * g[1]];
        let (wx, wy) = (e.c * w[0] + e.s * w[1], -e.s * w[0] + e.c * w[1]);
        e.p = [wx, wx, wy, wy];
        elems.push(e);
    }
    for l in &m.loads {
        if let (LoadKind::Dist { w1, w2, dir }, Target::Member { id }) = (&l.kind, &l.at) {
            let e = elems.iter_mut().find(|e| e.id == *id).ok_or("A load is on a member that does not exist.")?;
            // Global loads are per length of the member; resolve them into its axes.
            let (gx, gy) = match dir {
                Dir::X => (1.0, 0.0),
                Dir::Y => (0.0, 1.0),
                Dir::Local => (-e.s, e.c),
                Dir::Z => {
                    warnings.push("A member load along z acts out of the plane and was left out: solve as a 3D frame.".into());
                    continue;
                }
            };
            let (ax, ay) = (e.c * gx + e.s * gy, -e.s * gx + e.c * gy);
            e.p[0] += w1 * ax;
            e.p[1] += w2 * ax;
            e.p[2] += w1 * ay;
            e.p[3] += w2 * ay;
        }
    }
    // Part-length and point loads (0.10.3), resolved into the member's axes.
    for l in &m.loads {
        let (Target::Member { id }, LoadKind::Patch { dir, .. } | LoadKind::Concentrated { dir, .. }) = (&l.at, &l.kind) else { continue };
        let e = elems.iter_mut().find(|e| e.id == *id).ok_or("A load is on a member that does not exist.")?;
        let (gx, gy) = match dir {
            Dir::X => (1.0, 0.0),
            Dir::Y => (0.0, 1.0),
            Dir::Local => (-e.s, e.c),
            Dir::Z => {
                warnings.push("A member load along z acts out of the plane and was left out: solve as a 3D frame.".into());
                continue;
            }
        };
        let (ax, ay) = (e.c * gx + e.s * gy, -e.s * gx + e.c * gy);
        match l.kind {
            LoadKind::Patch { w1, w2, from, to, projected, dir } => {
                // Per length of the projection across the load: the member's length times |sin| of
                // the angle between them.
                let k = if projected && dir != Dir::Local { (e.c * gy - e.s * gx).abs() } else { 1.0 };
                let (s0, s1) = ((from / e.l).clamp(0.0, 1.0), (to / e.l).clamp(0.0, 1.0));
                if s1 > s0 {
                    e.segs.push((s0, s1, [k * w1 * ax, k * w2 * ax, k * w1 * ay, k * w2 * ay]));
                }
            }
            LoadKind::Concentrated { f, at, .. } => e.pts.push(((at / e.l).clamp(0.0, 1.0), [f * ax, f * ay])),
            _ => {}
        }
    }
    let mut parts = vec![];
    let mut spans = vec![];
    let mut nt = nn;
    let mut pos: Vec<[f64; 2]> = m.nodes.iter().map(|n| [n.x, n.y]).collect();
    for e in &elems {
        if e.kind == MemberKind::Beam && !(e.off[0] >= 0.0 && e.off[1] >= 0.0 && e.off[0] + e.off[1] < e.l) {
            return Err(format!("Member {}'s rigid ends are as long as the member: make them shorter.", m.members.iter().position(|b| b.id == e.id).map_or(0, |k| k + 1)));
        }
        let pcs = split(e, pieces, nt);
        let (a, b) = (pos[e.a], pos[e.b]);
        let mut along = 0.0;
        for pc in &pcs[..pcs.len() - 1] {
            along += pc.l;
            let t = along / e.l;
            pos.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
        nt += pcs.len() - 1;
        spans.push(parts.len()..parts.len() + pcs.len());
        parts.extend(pcs);
    }
    // Unknowns: ux, uy, θ for every node (and every inner node of a cut beam).
    let mut sys = System::new(3 * nt);
    let mut applied = [0.0; 3];
    let mut add_load = |sys: &mut System, node: usize, f: [f64; 3]| {
        let [x, y] = pos[node];
        for k in 0..3 {
            sys.f[3 * node + k] += f[k];
        }
        applied[0] += f[0];
        applied[1] += f[1];
        applied[2] += f[2] + x * f[1] - y * f[0];
    };
    for e in &parts {
        // Global stiffness T' k T, with T the block rotation.
        scatter(e, &cond(e, k_local(e)), |i, j, v| sys.add(i, j, v));
        let f = cond_load(e);
        add_load(&mut sys, e.a, unrot(e, [f[0] + e.tip[0], f[1] + e.tip[1], f[2]]));
        add_load(&mut sys, e.b, unrot(e, [f[3] + e.tip[2], f[4] + e.tip[3], f[5]]));
    }
    for l in &m.loads {
        match (&l.kind, &l.at) {
            (LoadKind::Force { fx, fy, .. }, Target::Node { id }) => add_load(&mut sys, idx[id], [*fx, *fy, 0.0]),
            (LoadKind::Moment { m: mz, mx: 0.0, my: 0.0 }, Target::Node { id }) => add_load(&mut sys, idx[id], [0.0, 0.0, *mz]),
            (LoadKind::Dist { .. } | LoadKind::Patch { .. } | LoadKind::Concentrated { .. } | LoadKind::Gravity { .. } | LoadKind::Warming { .. } | LoadKind::Mass { .. } | LoadKind::Settlement { .. }, _) => {}
            (k, _) => warnings.push(format!("A {} load does not act on frames and was left out.", load_name(k))),
        }
    }
    // Supports.
    let mut held = vec![false; 3 * nt];
    let mut springs = vec![];
    for s in &m.supports {
        let Target::Node { id } = s.at else {
            warnings.push("A support that is not on a node was left out.".into());
            continue;
        };
        let i = idx[&id];
        match &s.kind {
            SupportKind::Fixed => held[3 * i..3 * i + 3].iter_mut().for_each(|h| *h = true),
            SupportKind::Pinned => held[3 * i..3 * i + 2].iter_mut().for_each(|h| *h = true),
            SupportKind::RollerX => held[3 * i + 1] = true,
            SupportKind::RollerY => held[3 * i] = true,
            SupportKind::Spring { kx, ky, kr, .. } => {
                springs.extend([(3 * i, *kx), (3 * i + 1, *ky), (3 * i + 2, *kr)].into_iter().filter(|x| x.1 != 0.0));
                sys.add(3 * i, 3 * i, *kx);
                sys.add(3 * i + 1, 3 * i + 1, *ky);
                sys.add(3 * i + 2, 3 * i + 2, *kr);
            }
            k => warnings.push(format!("A {} support does not act on frames and was left out.", k_name(k))),
        }
    }
    // Rotations of nodes no beam holds (truss joints, loose nodes) are not unknowns; a node no
    // member reaches has no unknowns at all.
    let mut has_beam = vec![false; nt];
    let mut has_member = vec![false; nt];
    for e in &parts {
        for n in [e.a, e.b] {
            has_member[n] = true;
            has_beam[n] |= holds_turn(e, n);
        }
    }
    let mut free_rot = vec![false; nt];
    for i in 0..nn {
        if !has_beam[i] {
            if sys.f[3 * i + 2].abs() > 0.0 {
                warnings.push(format!("Node {} has a moment on it but no beam to take it; the moment was left out.", i + 1));
                applied[2] -= sys.f[3 * i + 2];
                sys.f[3 * i + 2] = 0.0;
            }
            free_rot[i] = !held[3 * i + 2];
            held[3 * i + 2] = true;
        }
        if !has_member[i] {
            if sys.f[3 * i].abs() + sys.f[3 * i + 1].abs() + sys.f[3 * i + 2].abs() > 0.0 {
                warnings.push(format!("Node {} has a load on it but no member reaches it; the load was left out.", i + 1));
                let (x, y) = (m.nodes[i].x, m.nodes[i].y);
                applied[0] -= sys.f[3 * i];
                applied[1] -= sys.f[3 * i + 1];
                applied[2] -= sys.f[3 * i + 2] + x * sys.f[3 * i + 1] - y * sys.f[3 * i];
                sys.f[3 * i..3 * i + 3].iter_mut().for_each(|f| *f = 0.0);
            }
            held[3 * i] = true;
            held[3 * i + 1] = true;
        }
    }
    // Support settlements (0.4.3): the held directions of a node move by the amount given.
    let mut fixed = vec![0.0; 3 * nt];
    for l in &m.loads {
        if let (LoadKind::Settlement { dx, dy, dz }, Target::Node { id }) = (&l.kind, &l.at) {
            let i = idx[id];
            let mut used = false;
            for (k, v) in [(0, *dx), (1, *dy)] {
                if v != 0.0 {
                    if held[3 * i + k] && has_member[i] {
                        fixed[3 * i + k] += v;
                        used = true;
                    } else {
                        warnings.push(format!("A settlement at node {} moves it along {} where no support holds it; that part was left out.", i + 1, ["x", "y"][k]));
                    }
                }
            }
            if *dz != 0.0 {
                warnings.push("A settlement along z is out of the plane and was left out: solve as a 3D frame.".into());
            }
            let _ = used;
        }
    }
    Ok(Assembly { sys, held, elems, parts, spans, free_rot, has_member, has_beam, applied, warnings, pos, springs, fixed })
}

/// Solve a frame or truss model.
pub fn solve(m: &Model) -> Result<FrameResults, String> {
    let Assembly { sys, held, elems, free_rot, has_member, has_beam, applied, mut warnings, fixed, parts: assembled_parts, spans: assembled_spans, .. } = assemble(m, 1)?;
    let nn = m.nodes.len();
    // The size of the loads, for judging the equilibrium check: forces added up without their
    // signs, and moments about the origin likewise (so loads that cancel still give a scale).
    let reach = m.nodes.iter().map(|n| n.x.hypot(n.y)).fold(0.0, f64::max) + m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(0.0);
    // Every node: point and part-length loads (0.10.3) sit on the inner nodes of a cut beam.
    let n_all = sys.f.len() / 3;
    let fscale: f64 = (0..n_all).map(|i| sys.f[3 * i].abs() + sys.f[3 * i + 1].abs()).sum();
    let scale = [fscale, fscale * reach + (0..n_all).map(|i| sys.f[3 * i + 2].abs()).sum::<f64>()];
    let settles = fixed.iter().any(|v| *v != 0.0);
    if scale[0] == 0.0 && scale[1] == 0.0 && !settles {
        warnings.push("There are no loads on the model, so nothing moves. Add loads on the Loads tab.".into());
    }
    let (u, stats) = sys.solve(&held, &fixed)?;
    // Reactions: K u − f at the held unknowns, and the spring forces.
    let ku = sys.mul(&u);
    let mut reactions = vec![];
    let mut reacted = [0.0; 3];
    for (i, n) in m.nodes.iter().enumerate() {
        let mut r = [0.0; 3];
        let sp = m.supports.iter().find(|s| s.at == Target::Node { id: n.id });
        for k in 0..3 {
            if held[3 * i + k] && !(k == 2 && free_rot[i]) && has_member[i] {
                r[k] = ku[3 * i + k] - sys.f[3 * i + k];
            }
        }
        if let Some(SupportKind::Spring { kx, ky, kr, .. }) = sp.map(|s| &s.kind) {
            r = [-kx * u[3 * i], -ky * u[3 * i + 1], -kr * u[3 * i + 2]];
        }
        if sp.is_some() {
            // Tiny round-off is not a reaction.
            reactions.push(Reaction { node: n.id, fx: r[0], fy: r[1], m: r[2] });
            reacted[0] += r[0];
            reacted[1] += r[1];
            reacted[2] += r[2] + n.x * r[1] - n.y * r[0];
        }
    }
    // With only settlements the reactions balance each other: judge them by their own size.
    let scale = if scale[0] == 0.0 && settles { let s: f64 = reactions.iter().map(|r| r.fx.abs() + r.fy.abs()).sum(); [s, s * reach + reactions.iter().map(|r| r.m.abs()).sum::<f64>()] } else { scale };
    let disp: Vec<[f64; 3]> = (0..nn).map(|i| [u[3 * i], u[3 * i + 1], if free_rot[i] || !has_beam[i] { 0.0 } else { u[3 * i + 2] }]).collect();
    let parts_all = &assembled_parts;
    let members = elems.iter().zip(&assembled_spans).map(|(e, sp)| stitch(e, &parts_all[sp.clone()], &u)).collect();
    let span = m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(1.0);
    let umax = disp.iter().map(|d| d[0].hypot(d[1])).fold(0.0, f64::max);
    if umax > 0.1 * span {
        warnings.push(format!("The largest movement is {:.0} % of the model's size: far beyond small deflections, so this linear answer is not reliable. Check the supports, sections and units.", umax / span * 100.0));
    }
    let mut r = FrameResults { disp, reactions, members, applied, reacted, scale, imbalance: 0.0, stats, warnings, path: None, frames: None, dynamic: None, slack: vec![] };
    r.check_balance();
    // An answer that does not balance and moves further than the model is big is no answer:
    // rounding hid a mechanism from the solver (0.10.3).
    if r.imbalance > 1e-6 && umax > span {
        return Err(MECHANISM.into());
    }
    Ok(r)
}

/// What a solve says when the frame can move without resistance.
pub(crate) const MECHANISM: &str = "The model can move without resistance: add supports so it cannot slide or turn as a whole, and check that every part is connected (a truss needs triangles).";

/// The consistent mass matrix in local axes (u_a, v_a, θ_a, u_b, v_b, θ_b): cubic bending for a
/// beam, linear for a truss bar (no rotary inertia).
fn m_local(e: &Elem) -> [[f64; 6]; 6] {
    let (l, m) = (e.l, e.rho_a * e.l);
    let mut k = [[0.0; 6]; 6];
    let lin = [[2.0, 1.0], [1.0, 2.0]];
    for (i, a) in [0, 3].iter().enumerate() {
        for (j, b) in [0, 3].iter().enumerate() {
            k[*a][*b] = m / 6.0 * lin[i][j];
        }
    }
    if e.kind == MemberKind::Beam {
        let t = [[156.0, 22.0 * l, 54.0, -13.0 * l], [22.0 * l, 4.0 * l * l, 13.0 * l, -3.0 * l * l], [54.0, 13.0 * l, 156.0, -22.0 * l], [-13.0 * l, -3.0 * l * l, -22.0 * l, 4.0 * l * l]];
        let idx = [1, 2, 4, 5];
        for i in 0..4 {
            for j in 0..4 {
                k[idx[i]][idx[j]] = m / 420.0 * t[i][j];
            }
        }
    } else {
        for (i, a) in [1, 4].iter().enumerate() {
            for (j, b) in [1, 4].iter().enumerate() {
                k[*a][*b] = m / 6.0 * lin[i][j];
            }
        }
    }
    k
}

/// One natural mode of a frame: its frequency, node movements and the shape along each member.
#[derive(Clone, Debug, Serialize)]
pub struct FrameMode {
    /// Hz.
    pub f: f64,
    /// ux, uy, θ at every node, scaled so the largest movement is 1.
    pub disp: Vec<[f64; 3]>,
    /// The mode's shape at the stations of each member (global x, y movements).
    pub members: Vec<MemberShape>,
}
#[derive(Clone, Debug, Serialize)]
pub struct MemberShape {
    pub id: u32,
    pub d: Vec<[f64; 2]>,
}
#[derive(Clone, Debug, Serialize)]
pub struct FrameModes {
    pub modes: Vec<FrameMode>,
    /// Unknowns solved for, and subspace iterations taken.
    pub equations: usize,
    pub iterations: usize,
    pub ms: f64,
    pub warnings: Vec<String>,
    /// 0.10.14: each mode's residual ‖Kφ − λMφ‖/‖Kφ‖.
    pub residuals: Vec<f64>,
}

/// The lowest natural frequencies of a frame, with consistent masses (members' density × area).
pub fn modes(m: &Model, count: usize) -> Result<FrameModes, String> {
    let t0 = std::time::Instant::now();
    let Assembly { sys, held, elems, parts, spans, free_rot, has_beam, .. } = assemble(m, SPLIT)?;
    let mut mass = vec![];
    for e in &parts {
        scatter(e, &cond(e, m_local(e)), |i, j, v| mass.push((i, j, v)));
    }
    mass.extend(point_masses(m, 3, 2));
    let (found, iterations) = crate::modal::lowest(&sys, &mass, &held, count)?;
    let residuals: Vec<f64> = found.iter().map(|md| md.residual).collect();
    let nn = m.nodes.len();
    let equations = held.iter().filter(|h| !**h).count();
    let modes = found
        .into_iter()
        .map(|md| {
            let u = md.shape;
            let disp = (0..nn).map(|i| [u[3 * i], u[3 * i + 1], if free_rot[i] || !has_beam[i] { 0.0 } else { u[3 * i + 2] }]).collect();
            let members = elems.iter().zip(&spans).map(|(e, r)| MemberShape { id: e.id, d: shape_along(&parts[r.clone()], &u) }).collect();
            FrameMode { f: md.f, disp, members }
        })
        .collect();
    let warnings = crate::modal::note("natural frequencies", iterations, &residuals).into_iter().collect();
    Ok(FrameModes { modes, equations, iterations, ms: t0.elapsed().as_secs_f64() * 1e3, warnings, residuals })
}

/// A shape along a member from the movements of its pieces' ends: cubic (Hermite) across each
/// beam piece, straight across a truss bar, straight along both.
fn shape_along(pieces: &[Elem], u: &[f64]) -> Vec<[f64; 2]> {
    let np = pieces.len();
    (0..STATIONS)
        .map(|k| {
            let t = k as f64 / (STATIONS - 1) as f64 * np as f64;
            let e = &pieces[(t.floor() as usize).min(np - 1)];
            let s = t - (t.floor()).min(np as f64 - 1.0);
            let (la, lb) = (rot(e, [u[3 * e.a], u[3 * e.a + 1], u[3 * e.a + 2]]), rot(e, [u[3 * e.b], u[3 * e.b + 1], u[3 * e.b + 2]]));
            let full = ends_of(e, [la[0], la[1], la[2], lb[0], lb[1], lb[2]], false);
            let (la, lb) = ([full[0], full[1], full[2]], [full[3], full[4], full[5]]);
            let ux = la[0] * (1.0 - s) + lb[0] * s;
            let vy = if e.kind == MemberKind::Beam {
                let (h1, h2, h3, h4) = (1.0 - 3.0 * s * s + 2.0 * s.powi(3), e.l * (s - 2.0 * s * s + s.powi(3)), 3.0 * s * s - 2.0 * s.powi(3), e.l * (-s * s + s.powi(3)));
                h1 * la[1] + h2 * la[2] + h3 * lb[1] + h4 * lb[2]
            } else {
                la[1] * (1.0 - s) + lb[1] * s
            };
            let g = unrot(e, [ux, vy, 0.0]);
            [g[0], g[1]]
        })
        .collect()
}

/// One buckling mode of a frame: its load factor (the loads as applied times λ buckle it), node
/// movements and the shape along each member, scaled so the largest movement is 1.
#[derive(Clone, Debug, Serialize)]
pub struct FrameBuckle {
    pub lambda: f64,
    pub disp: Vec<[f64; 3]>,
    pub members: Vec<MemberShape>,
}
/// A truss bar in compression checked on its own as a pinned strut: N_cr = π²EI/L².
#[derive(Clone, Debug, Serialize)]
pub struct BarBuckle {
    pub id: u32,
    /// Axial force under the loads as applied (N, negative in compression), and the bar's own
    /// buckling load and load factor.
    pub n: f64,
    pub ncr: f64,
    pub lambda: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct FrameBuckling {
    pub modes: Vec<FrameBuckle>,
    pub bars: Vec<BarBuckle>,
    pub equations: usize,
    pub iterations: usize,
    pub ms: f64,
    pub warnings: Vec<String>,
    /// 0.10.14: each mode's residual.
    pub residuals: Vec<f64>,
}

/// Linear (eigenvalue) buckling of a frame: the lowest load factors λ at which the loads as
/// applied, every one of them times λ, make the frame buckle. The axial forces come from a static
/// solve; the geometric stiffness they give is set against the stiffness.
pub fn buckling(m: &Model, count: usize) -> Result<FrameBuckling, String> {
    let t0 = std::time::Instant::now();
    let Assembly { sys, held, elems, parts, spans, free_rot, has_beam, mut warnings, .. } = assemble(m, SPLIT)?;
    if sys.f.iter().all(|f| *f == 0.0) {
        return Err("There are no loads on the model, so nothing is squeezed and nothing can buckle. Add loads on the Loads tab.".into());
    }
    let (u, _) = sys.solve(&held, &vec![0.0; sys.n])?;
    let axial = |e: &Elem| {
        let (la, lb) = (rot(e, [u[3 * e.a], u[3 * e.a + 1], u[3 * e.a + 2]]), rot(e, [u[3 * e.b], u[3 * e.b + 1], u[3 * e.b + 2]]));
        let ul = ends_of(e, [la[0], la[1], la[2], lb[0], lb[1], lb[2]], true);
        let (k, eq) = (k_local(e), equivalent(e));
        let end = |i: usize| (0..6).map(|j| k[i][j] * ul[j]).sum::<f64>() - eq[i];
        (-end(0) + end(3)) / 2.0
    };
    let mut g = vec![];
    for e in &parts {
        scatter(e, &cond(e, kg_local(e, axial(e))), |i, j, v| g.push((i, j, v)));
    }
    let bars: Vec<BarBuckle> = elems
        .iter()
        .filter(|e| e.kind == MemberKind::Truss)
        .map(|e| (e, axial(e)))
        .filter(|(e, n)| *n < 0.0 && e.ei > 0.0)
        .map(|(e, n)| {
            let ncr = std::f64::consts::PI.powi(2) * e.ei / (e.l * e.l);
            BarBuckle { id: e.id, n, ncr, lambda: ncr / -n }
        })
        .collect();
    // Bars squeezed in a frame that cannot sway still buckle on their own: report those.
    let (found, iterations) = match crate::modal::buckling(&sys, &g, &held, count) {
        Err(x) if x.contains("squeezed") && !bars.is_empty() => (vec![], 0),
        r => r?,
    };
    let residuals = crate::modal::buckling_residuals(&sys, &g, &held, &found);
    warnings.extend(crate::modal::note("buckling modes", iterations, &residuals));
    let nn = m.nodes.len();
    let equations = held.iter().filter(|h| !**h).count();
    let modes: Vec<FrameBuckle> = found
        .into_iter()
        .map(|(lambda, u)| {
            let disp = (0..nn).map(|i| [u[3 * i], u[3 * i + 1], if free_rot[i] || !has_beam[i] { 0.0 } else { u[3 * i + 2] }]).collect();
            let members = elems.iter().zip(&spans).map(|(e, r)| MemberShape { id: e.id, d: shape_along(&parts[r.clone()], &u) }).collect();
            FrameBuckle { lambda, disp, members }
        })
        .collect();
    let first = modes.first().map(|b| b.lambda).unwrap_or(f64::INFINITY);
    if let Some(b) = bars.iter().filter(|b| b.lambda < first).min_by(|a, b| a.lambda.total_cmp(&b.lambda)) {
        // Named as the window names members: by their place in the list.
        let k = elems.iter().position(|e| e.id == b.id).map_or(0, |k| k + 1);
        warnings.push(format!("Member {k}, a truss bar, buckles on its own at a load factor of {:.3}, before the frame as a whole{}.", b.lambda, if first.is_finite() { format!(" ({first:.3})") } else { String::new() }));
    }
    if first.min(bars.iter().map(|b| b.lambda).fold(f64::INFINITY, f64::min)) < 1.0 {
        warnings.push("A load factor is below 1: the model buckles before the loads reach the size given.".into());
    }
    if modes.is_empty() {
        warnings.push("The frame as a whole found no buckling mode under these loads.".into());
    }
    Ok(FrameBuckling { modes, bars, equations, iterations, ms: t0.elapsed().as_secs_f64() * 1e3, warnings, residuals })
}

/// Point masses (0.4.2) as mass entries: each node's mass on its first `dims` movements, the
/// model's nodes having `per` unknowns each.
pub(crate) fn point_masses(m: &Model, per: usize, dims: usize) -> Vec<(usize, usize, f64)> {
    let mut out = vec![];
    for l in &m.loads {
        if let (LoadKind::Mass { m: mass, .. }, Target::Node { id }) = (&l.kind, &l.at) {
            if let Some(i) = m.nodes.iter().position(|n| n.id == *id) {
                for d in 0..dims {
                    out.push((per * i + d, per * i + d, *mass));
                }
            }
        }
    }
    out
}

fn load_name(k: &LoadKind) -> &'static str {
    match k {
        LoadKind::Pressure { .. } => "pressure",
        LoadKind::Traction { .. } => "edge",
        LoadKind::Bearing { .. } => "pin",
        LoadKind::Flux { .. } => "heat flux",
        LoadKind::Convection { .. } => "convection",
        LoadKind::Heat { .. } => "heat generation",
        _ => "misplaced",
    }
}
fn k_name(k: &SupportKind) -> &'static str {
    match k {
        SupportKind::Roller => "roller-on-an-edge",
        SupportKind::Symmetry => "symmetry",
        SupportKind::Temperature { .. } => "temperature",
        _ => "misplaced",
    }
}

/// End forces, diagrams, deflected shape and stresses of one member.
pub(crate) fn member_result(e: &Elem, u: &[f64]) -> MemberResult {
    let ga = [u[3 * e.a], u[3 * e.a + 1], u[3 * e.a + 2]];
    let gb = [u[3 * e.b], u[3 * e.b + 1], u[3 * e.b + 2]];
    let (la, lb) = (rot(e, ga), rot(e, gb));
    let ul = ends_of(e, [la[0], la[1], la[2], lb[0], lb[1], lb[2]], true);
    let k = k_local(e);
    let eq = equivalent(e);
    let mut ends = [0.0; 6];
    for i in 0..6 {
        ends[i] = (0..6).map(|j| k[i][j] * ul[j]).sum::<f64>() - eq[i];
    }
    let [p1, p2, q1, q2] = e.p;
    let l = e.l;
    let n_st = STATIONS;
    let x: Vec<f64> = (0..n_st).map(|i| l * i as f64 / (n_st - 1) as f64).collect();
    // Internal forces from the free body [0, x] (linear loads integrate exactly).
    let px = |s: f64| p1 * s + (p2 - p1) * s * s / (2.0 * l);
    let qv = |s: f64| q1 * s + (q2 - q1) * s * s / (2.0 * l);
    let qm = |s: f64| q1 * s * s / 2.0 + (q2 - q1) * s.powi(3) / (6.0 * l);
    let n: Vec<f64> = x.iter().map(|&s| -ends[0] - px(s)).collect();
    let v: Vec<f64> = x.iter().map(|&s| ends[1] + qv(s)).collect();
    let mut mm: Vec<f64> = x.iter().map(|&s| -ends[2] + ends[1] * s + qm(s)).collect();
    if e.kind == MemberKind::Truss {
        // A pinned bar carries end moments of zero; only its own span load bends it.
        mm = x.iter().map(|&s| ends[1] * s + qm(s)).collect();
    }
    // Deflection: with linear loads M is a cubic, so v'' = M/EI integrates exactly:
    // v(s) = v_a + θ_a s + (−M_a s²/2 + V_a s³/6 + q1 s⁴/24 + dq s⁵/120L) / EI, and the axial
    // movement u(s) = u_a + (−F_a s − p1 s²/2 − dp s³/6L) / EA. A truss bar's end rotation is not
    // an unknown: it is the one that brings the curve to v_b.
    let ma = if e.kind == MemberKind::Truss { 0.0 } else { -ends[2] };
    let (dq, dp) = (q2 - q1, p2 - p1);
    let vp = |s: f64| if e.ei > 0.0 { (ma * s * s / 2.0 + ends[1] * s.powi(3) / 6.0 + q1 * s.powi(4) / 24.0 + dq * s.powi(5) / (120.0 * l)) / e.ei } else { 0.0 };
    let (va, vb) = (ul[1], ul[4]);
    let theta_a = if e.kind == MemberKind::Beam { ul[2] } else { (vb - va - vp(l)) / l };
    // Shear deformation (0.10.24): the slope is the section's turn less the shear strain V/κGA,
    // so the movement takes −∫V/κGA (V = V_a + ∫q, as in the moment above).
    let vs = |s: f64| if e.gas > 0.0 && e.kind == MemberKind::Beam { -(ends[1] * s + q1 * s * s / 2.0 + dq * s.powi(3) / (6.0 * l)) / e.gas } else { 0.0 };
    let d: Vec<[f64; 2]> = x
        .iter()
        .map(|&s| {
            let vy = va + theta_a * s + vp(s) + vs(s);
            let ux = ul[0] + (-ends[0] * s - p1 * s * s / 2.0 - dp * s.powi(3) / (6.0 * l)) / e.ea + e.at * s;
            let g = unrot(e, [ux, vy, 0.0]);
            [g[0], g[1]]
        })
        .collect();
    let stress = (0..n_st).map(|i| n[i].abs() / e.area + mm[i].abs() / e.z).fold(0.0, f64::max);
    let util = if e.fy > 0.0 { stress / e.fy } else { 0.0 };
    MemberResult { id: e.id, length: l, x, n, v, m: mm, d, stress, util, ends }
}

// ---------- dynamics (0.4.2) ----------

/// A plane frame for the dynamics: its stiffness and mass with beams cut into pieces, and its
/// results from any movements.
pub struct Dyn {
    m: Model,
    asm: Assembly,
    mass: Vec<(usize, usize, f64)>,
}

impl Dyn {
    pub fn new(m: &Model, pieces: usize) -> Result<Dyn, String> {
        let asm = assemble(m, pieces.max(1))?;
        let mut mass = vec![];
        for e in &asm.parts {
            scatter(e, &cond(e, m_local(e)), |i, j, v| mass.push((i, j, v)));
        }
        mass.extend(point_masses(m, 3, 2));
        if !mass.iter().any(|x| x.2 > 0.0) {
            return Err("The model has no mass: give the materials a density, or put masses on nodes (Loads › Mass).".into());
        }
        Ok(Dyn { m: m.clone(), asm, mass })
    }
    /// The step's loads as nodal loads (members' own loads as their end loads).
    pub fn load(&self) -> &[f64] {
        &self.asm.sys.f
    }
}

impl crate::engine::dynamics::Structure for Dyn {
    type Out = FrameResults;
    fn k(&self) -> &System {
        &self.asm.sys
    }
    fn held(&self) -> &[bool] {
        &self.asm.held
    }
    fn mass(&self) -> &[(usize, usize, f64)] {
        &self.mass
    }
    fn ground(&self, dir: [f64; 3]) -> Vec<f64> {
        let n = self.asm.sys.n;
        (0..n).map(|i| if self.asm.held[i] || i % 3 == 2 { 0.0 } else { dir[i % 3] }).collect()
    }
    fn node(&self, i: usize) -> [usize; 3] {
        [3 * i, 3 * i + 1, usize::MAX]
    }
    fn results(&self, u: &[f64], f: &[f64], p: f64) -> FrameResults {
        let (m, asm) = (&self.m, &self.asm);
        let nn = m.nodes.len();
        let ku = asm.sys.mul(u);
        let mut applied = [0.0; 3];
        for i in 0..asm.pos.len() {
            let [x, y] = asm.pos[i];
            applied[0] += f[3 * i];
            applied[1] += f[3 * i + 1];
            applied[2] += f[3 * i + 2] + x * f[3 * i + 1] - y * f[3 * i];
        }
        let mut reactions = vec![];
        let mut reacted = [0.0; 3];
        for (i, n) in m.nodes.iter().enumerate() {
            let Some(sp) = m.supports.iter().find(|s| s.at == Target::Node { id: n.id }) else { continue };
            let mut r = [0.0; 3];
            for k in 0..3 {
                if asm.held[3 * i + k] && !(k == 2 && asm.free_rot[i]) && asm.has_member[i] {
                    r[k] = ku[3 * i + k] - f[3 * i + k];
                }
            }
            if let SupportKind::Spring { kx, ky, kr, .. } = sp.kind {
                r = [-kx * u[3 * i], -ky * u[3 * i + 1], -kr * u[3 * i + 2]];
            }
            reactions.push(Reaction { node: n.id, fx: r[0], fy: r[1], m: r[2] });
            reacted[0] += r[0];
            reacted[1] += r[1];
            reacted[2] += r[2] + n.x * r[1] - n.y * r[0];
        }
        let reach = asm.pos.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max) + m.bounds().map(|b| (b[2] - b[0]).max(b[3] - b[1])).unwrap_or(0.0);
        let fscale: f64 = (0..asm.pos.len()).map(|i| f[3 * i].abs() + f[3 * i + 1].abs()).sum();
        let scale = [fscale, fscale * reach + (0..asm.pos.len()).map(|i| f[3 * i + 2].abs()).sum::<f64>()];
        let disp = (0..nn).map(|i| [u[3 * i], u[3 * i + 1], if asm.free_rot[i] || !asm.has_beam[i] { 0.0 } else { u[3 * i + 2] }]).collect();
        let members = asm.elems.iter().zip(&asm.spans).map(|(e, sp)| {
            let pcs: Vec<Elem> = asm.parts[sp.clone()].iter().map(|x| Elem { p: x.p.map(|v| v * p), at: x.at * p, ..x.clone() }).collect();
            stitch(e, &pcs, u)
        }).collect();
        let mut r = FrameResults { disp, reactions, members, applied, reacted, scale, imbalance: 0.0, stats: Stats { equations: asm.held.iter().filter(|h| !**h).count(), ..Default::default() }, warnings: vec![], path: None, frames: None, dynamic: None, slack: vec![] };
        r.check_balance();
        r
    }
}

/// A member's results from its pieces, end to end.
fn stitch(e: &Elem, pieces: &[Elem], u: &[f64]) -> MemberResult {
    if pieces.len() == 1 {
        return member_result(&pieces[0], u);
    }
    let mut out = MemberResult { id: e.id, length: e.l, x: vec![], n: vec![], v: vec![], m: vec![], d: vec![], stress: 0.0, util: 0.0, ends: [0.0; 6] };
    let mut at = 0.0;
    // Every piece keeps its ends and its middle: the step divides half the stations.
    let half = (STATIONS - 1) / 2;
    let step = (1..=half).rev().find(|s| half.is_multiple_of(*s) && *s <= (STATIONS - 1) / pieces.len()).unwrap_or(1);
    for (k, p) in pieces.iter().enumerate() {
        let r = member_result(p, u);
        let idx: Vec<usize> = (0..STATIONS).step_by(step).chain(std::iter::once(STATIONS - 1)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        // A piece's first station repeats the last one's place; it is kept where a point load acts
        // (0.10.3), so the shear drops straight down there. Decided by the model, not the values,
        // so every increment of a solve has the same stations.
        let jumps = k > 0 && pieces[k - 1].tip[2..].iter().any(|t| *t != 0.0);
        for &i in idx.iter().skip(usize::from(k > 0 && !jumps)) {
            out.x.push(at + r.x[i]);
            out.n.push(r.n[i]);
            out.v.push(r.v[i]);
            out.m.push(r.m[i]);
            out.d.push(r.d[i]);
        }
        if k == 0 {
            out.ends[..3].copy_from_slice(&r.ends[..3]);
        }
        if k == pieces.len() - 1 {
            out.ends[3..].copy_from_slice(&r.ends[3..]);
        }
        out.stress = out.stress.max(r.stress);
        out.util = out.util.max(r.util);
        at += p.l;
    }
    out
}

impl Dyn {
    /// The modes' results combined, value by value (CQC or SRSS by `rho`): every number is a
    /// peak, without its sign; stresses from the combined forces.
    pub fn combine(&self, outs: &[FrameResults], rho: &[Vec<f64>]) -> FrameResults {
        let c = |f: &dyn Fn(&FrameResults) -> f64| crate::engine::dynamics::combine(&outs.iter().map(f).collect::<Vec<_>>(), rho);
        let mut r = outs[0].clone();
        for i in 0..r.disp.len() {
            for k in 0..3 {
                r.disp[i][k] = c(&|x| x.disp[i][k]);
            }
        }
        for i in 0..r.reactions.len() {
            r.reactions[i].fx = c(&|x| x.reactions[i].fx);
            r.reactions[i].fy = c(&|x| x.reactions[i].fy);
            r.reactions[i].m = c(&|x| x.reactions[i].m);
        }
        for (j, e) in self.asm.elems.iter().enumerate() {
            let mr = &mut r.members[j];
            for i in 0..mr.x.len() {
                mr.n[i] = c(&|x| x.members[j].n[i]);
                mr.v[i] = c(&|x| x.members[j].v[i]);
                mr.m[i] = c(&|x| x.members[j].m[i]);
                for k in 0..2 {
                    mr.d[i][k] = c(&|x| x.members[j].d[i][k]);
                }
            }
            for k in 0..6 {
                mr.ends[k] = c(&|x| x.members[j].ends[k]);
            }
            mr.stress = (0..mr.x.len()).map(|i| mr.n[i] / e.area + mr.m[i] / e.z).fold(0.0, f64::max);
            mr.util = if e.fy > 0.0 { mr.stress / e.fy } else { 0.0 };
        }
        for k in 0..3 {
            r.applied[k] = c(&|x| x.applied[k]);
            r.reacted[k] = c(&|x| x.reacted[k]);
        }
        r.imbalance = 0.0;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{Doc, Item, Op};
    use crate::model::{Analysis, Load, Material, Section, SectionShape, Support};

    /// A model with one material (E = 200 GPa, no weight) and one rectangular section.
    pub(crate) fn base(e: f64) -> Doc {
        let mut d = Doc::new(Model::new(Analysis::Frame));
        let mut mt = Material::steel(1);
        mt.e = e;
        d.m.materials = vec![mt];
        d.m.sections = vec![Section { id: 2, name: "R".into(), shape: SectionShape::Rect { b: 0.1, h: 0.2 } }];
        d
    }
    fn sup(d: &mut Doc, x: f64, y: f64, kind: SupportKind) {
        let id = d.m.nodes.iter().find(|n| n.x == x && n.y == y).unwrap().id;
        d.apply(Op::Add { item: Item::Support(Support { id: 0, at: Target::Node { id }, kind }) }).unwrap();
    }
    fn load(d: &mut Doc, at: Target, kind: LoadKind) {
        d.apply(Op::Add { item: Item::Load(Load { case: 0, id: 0, at, kind }) }).unwrap();
    }

    #[test]
    fn loads_inside_a_member_count_as_loads_and_are_balanced() {
        // 0.10.3: a point load and a part-length load away from both ends act only on inner nodes;
        // the solve must not say there are no loads, and the balance is judged against them.
        let mut d = base(200e9);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [8.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        sup(&mut d, 0.0, 0.0, SupportKind::Pinned);
        sup(&mut d, 8.0, 0.0, SupportKind::RollerX);
        let id = d.m.members[0].id;
        load(&mut d, Target::Member { id }, LoadKind::Concentrated { f: -20e3, dir: Dir::Y, at: 2.5 });
        load(&mut d, Target::Member { id }, LoadKind::Patch { w1: -8e3, w2: -12e3, dir: Dir::Y, from: 4.5, to: 7.5, projected: false });
        let r = solve(&d.m).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert!(r.scale[0] >= 50e3, "{:?}", r.scale);
        assert!((r.applied[1] + 50e3).abs() < 1e-6 && r.imbalance() < 1e-9, "{:?} {}", r.applied, r.imbalance());
    }

    #[test]
    fn a_propped_cantilever_with_a_triangular_load() {
        // Fixed at x = 0, roller at x = L; load rising from 0 at the fixed end to q at the roller.
        // Compatibility (load peaking at the propped end): R_roller = 11qL/40; then statics about the
        // fixed end gives M_fixed = 11qL²/40 − qL²/3 = −7qL²/120 (hogging).
        let (l, q) = (4.0, -10e3);
        let mut d = base(200e9);
        for i in 0..4 {
            d.apply(Op::AddMember { from: [i as f64, 0.0], to: [i as f64 + 1.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        }
        sup(&mut d, 0.0, 0.0, SupportKind::Fixed);
        sup(&mut d, l, 0.0, SupportKind::RollerX);
        for (k, mb) in d.m.members.clone().iter().enumerate() {
            load(&mut d, Target::Member { id: mb.id }, LoadKind::Dist { w1: q * k as f64 / 4.0, w2: q * (k + 1) as f64 / 4.0, dir: Dir::Y });
        }
        let r = solve(&d.m).unwrap();
        let rr = r.reactions.iter().find(|x| x.fy.abs() > 0.0 && x.m == 0.0).unwrap();
        assert!((rr.fy - (-11.0 * q * l / 40.0)).abs() < 1e-6 * q.abs() * l, "{}", rr.fy);
        let m0 = r.members[0].m[0];
        assert!((m0 - 7.0 * q * l * l / 120.0).abs() < 1e-6 * q.abs() * l * l, "{m0}");
        assert!(r.imbalance() < 1e-9);
    }

    #[test]
    fn mechanisms_and_empty_models_say_why() {
        let mut d = base(200e9);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [1.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        assert!(solve(&d.m).unwrap_err().contains("without resistance"));
        // A square of truss bars with no diagonal folds over.
        let mut t = base(200e9);
        for (a, b) in [([0.0, 0.0], [1.0, 0.0]), ([1.0, 0.0], [1.0, 1.0]), ([1.0, 1.0], [0.0, 1.0]), ([0.0, 1.0], [0.0, 0.0])] {
            t.apply(Op::AddMember { from: a, to: b, kind: MemberKind::Truss, section: None, material: None, z: [0.0; 2] }).unwrap();
        }
        sup(&mut t, 0.0, 0.0, SupportKind::Pinned);
        sup(&mut t, 1.0, 0.0, SupportKind::RollerX);
        let n2 = t.m.nodes[2].id;
        load(&mut t, Target::Node { id: n2 }, LoadKind::Force { fx: 1e3, fy: 0.0, fz: 0.0 });
        assert!(solve(&t.m).is_err());
        assert!(solve(&base(200e9).m).unwrap_err().contains("no members"));
    }

    #[test]
    fn loads_that_cancel_still_balance_and_the_moment_is_checked() {
        // 0.1.1 review: a moment alone gave "reactions miss the loads by 6.8e19 %".
        let mut d = base(200e9);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [4.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        sup(&mut d, 0.0, 0.0, SupportKind::Pinned);
        sup(&mut d, 4.0, 0.0, SupportKind::RollerX);
        let n = d.m.nodes[1].id;
        load(&mut d, Target::Node { id: n }, LoadKind::Moment { m: 10e3, mx: 0.0, my: 0.0 });
        let r = solve(&d.m).unwrap();
        assert!(r.imbalance() < 1e-9, "{}", r.imbalance());
        // The reactions form a couple: ±10/4 kN.
        assert!(r.reactions.iter().all(|x| (x.fy.abs() - 2.5e3).abs() < 1e-6));
        // A model with no loads says so.
        let mut e = base(200e9);
        e.apply(Op::AddMember { from: [0.0, 0.0], to: [4.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        sup(&mut e, 0.0, 0.0, SupportKind::Fixed);
        let r = solve(&e.m).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("no loads")) && r.imbalance() == 0.0);
    }

    #[test]
    fn a_load_on_a_loose_node_is_named_not_dropped_silently() {
        let mut d = base(200e9);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [4.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        sup(&mut d, 0.0, 0.0, SupportKind::Fixed);
        d.apply(Op::Add { item: Item::Node(crate::model::Node { id: 0, x: 8.0, y: 0.0, z: 0.0 }) }).unwrap();
        let loose = d.m.nodes.iter().find(|n| n.x == 8.0).unwrap().id;
        load(&mut d, Target::Node { id: loose }, LoadKind::Force { fx: 0.0, fy: -1e3, fz: 0.0 });
        let tip = d.m.nodes.iter().find(|n| n.x == 4.0).unwrap().id;
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -1e3, fz: 0.0 });
        let r = solve(&d.m).unwrap();
        assert!(r.warnings.iter().any(|w| w.contains("no member reaches")), "{:?}", r.warnings);
        assert!(r.imbalance() < 1e-9, "{}", r.imbalance());
    }

    #[test]
    fn finely_divided_members_are_not_mechanisms() {
        // 0.1.1 review: a cantilever in 500 pieces was called a mechanism.
        let mut d = base(200e9);
        let n = 1000;
        let ops = (0..n).map(|i| Op::AddMember { from: [10.0 * i as f64 / n as f64, 0.0], to: [10.0 * (i + 1) as f64 / n as f64, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).collect();
        d.apply(Op::Batch(ops)).unwrap();
        sup(&mut d, 0.0, 0.0, SupportKind::Fixed);
        let tip = d.m.nodes.iter().find(|x| x.x == 10.0).unwrap().id;
        load(&mut d, Target::Node { id: tip }, LoadKind::Force { fx: 0.0, fy: -1e3, fz: 0.0 });
        let r = solve(&d.m).unwrap();
        let i = 0.1 * 0.2f64.powi(3) / 12.0;
        let want = 1e3 * 1000.0 / (3.0 * 200e9 * i);
        let ti = d.m.nodes.iter().position(|x| x.id == tip).unwrap();
        assert!((-r.disp[ti][1] - want).abs() < 1e-6 * want, "{} vs {want}", -r.disp[ti][1]);
    }

    #[test]
    fn a_rigid_movement_gives_no_force() {
        // A support settles by moving the whole (statically determinate) beam: no internal forces.
        // Here: springs instead, and the beam floats on two equal springs under a central load:
        // each spring takes half and the beam moves down rigidly by P/(2k) at its ends.
        let mut d = base(200e9);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [2.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        d.apply(Op::AddMember { from: [2.0, 0.0], to: [4.0, 0.0], kind: MemberKind::Beam, section: None, material: None, z: [0.0; 2] }).unwrap();
        sup(&mut d, 0.0, 0.0, SupportKind::Spring { kx: 1e9, ky: 1e6, kr: 0.0, kz: 0.0, krx: 0.0, kry: 0.0 });
        sup(&mut d, 4.0, 0.0, SupportKind::Spring { kx: 0.0, ky: 1e6, kr: 0.0, kz: 0.0, krx: 0.0, kry: 0.0 });
        let n1 = d.m.nodes[1].id;
        load(&mut d, Target::Node { id: n1 }, LoadKind::Force { fx: 0.0, fy: -2e3, fz: 0.0 });
        let r = solve(&d.m).unwrap();
        assert!((r.disp[0][1] + 1e-3).abs() < 1e-12);
        assert!(r.reactions.iter().all(|x| (x.fy - 1e3).abs() < 1e-6));
        assert!(r.imbalance() < 1e-12);
    }
}
