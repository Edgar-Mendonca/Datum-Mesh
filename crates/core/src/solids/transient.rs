//! Heat in time (0.11.10): transient conduction, C Ṫ + K T = f, on any mesh a heat solve
//! assembles (2D parts, axisymmetric parts, meshed solids). C is the consistent capacity
//! ∫ ρ c Nᵢ Nⱼ dV; K the conduction with the convection on the faces; f the fluxes, generation
//! and the convection's fluid temperatures. Stepped by the generalized trapezoidal rule
//! (Bathe, Finite Element Procedures, §9.6; Lewis, Nithiarasu and Seetharamu, The Finite Element
//! Method in Heat Transfer Analysis, ch. 6):
//!
//!   (C + θ Δt K) Tₙ₊₁ = (C − (1 − θ) Δt K) Tₙ + Δt (θ fₙ₊₁ + (1 − θ) fₙ),
//!
//! θ = 1 backward Euler (first order in time, no oscillation), θ = ½ Crank–Nicolson (second
//! order); every θ ≥ ½ is unconditionally stable. The matrix on the left is factorised once.
//!
//! Heat loads and fixed temperatures follow the step's curve λ(t): each is λ of the way from
//! "at rest" (every temperature, fixed or of a fluid, at the starting temperature, no flux or
//! generation) to its value as set. Everything is linear in the load values, so the loads at λ
//! are exactly the two assemblies, at rest and as set, mixed by λ.

use crate::engine::frames::{Frames, Snap};
use crate::model::{LoadKind, Model, Step, SupportKind};
use crate::sparse::{Stats, System};
use serde::Serialize;

/// The settings of a step in time.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The starting temperature (K).
    pub start: f64,
    pub duration: f64,
    pub dt: f64,
    pub theta: f64,
    /// The factor on the heat loads against time (empty: 1, held).
    pub curve: Vec<[f64; 2]>,
    /// How many times to keep (besides the start).
    pub keep: usize,
}

impl Settings {
    pub fn of(m: &Model, st: &Step) -> Settings {
        Settings { start: st.start.unwrap_or(m.t_ref), duration: st.duration, dt: st.dt, theta: st.theta, curve: st.time.clone(), keep: (st.increments as usize).clamp(1, crate::engine::frames::MAX - 1) }
    }
    /// The factor at time t.
    pub fn factor(&self, t: f64) -> f64 {
        super::tet::factor_at(&self.curve, t)
    }
}

/// What a heat solve in time says about it, for the results.
#[derive(Clone, Debug, Serialize)]
pub struct TimeInfo {
    /// Time steps taken and their length (s).
    pub steps: usize,
    pub dt: f64,
    pub theta: f64,
    /// The starting temperature (K) and the length of time (s).
    pub start: f64,
    pub duration: f64,
    /// Heat stored in the body since the start (J): ∫ ρ c (T − T₀) dV.
    pub energy: f64,
    /// Heat going into storage over the last time step (W): the flows shown are over that step,
    /// at its θ point, and balance with it.
    pub stored: f64,
}

/// The model with its heat loads λ of the way from rest (everything at `start`) to as set.
pub(crate) fn at_factor(m: &Model, start: f64, lam: f64) -> Model {
    let mut x = m.clone();
    let mix = |v: f64| start + lam * (v - start);
    for s in x.supports.iter_mut() {
        if let SupportKind::Temperature { t } = &mut s.kind {
            *t = mix(*t);
        }
    }
    for l in x.loads.iter_mut() {
        match &mut l.kind {
            LoadKind::Flux { q } | LoadKind::Heat { q } => *q *= lam,
            LoadKind::Convection { t_inf, .. } => *t_inf = mix(*t_inf),
            _ => {}
        }
    }
    x
}

/// One assembled heat problem: K T = f with the temperatures in `held` fixed at `fixed`.
pub(crate) struct Lin<'a> {
    pub sys: &'a System,
    pub held: &'a [bool],
    pub fixed: &'a [f64],
}

/// A heat solve stepped in time.
pub(crate) struct Run {
    /// The times kept (from 0) and every node's temperature at each.
    pub at: Vec<f64>,
    pub temps: Vec<Vec<f64>>,
    /// The temperatures at the start and end of the last time step.
    pub prev: Vec<f64>,
    pub last: Vec<f64>,
    /// The loads' factor at the last step's θ point.
    pub lam_theta: f64,
    pub steps: usize,
    pub dt: f64,
    pub stats: Stats,
    pub warnings: Vec<String>,
}

/// y = A x for entries kept as in `half` (the lower triangle only, the upper implied) or in full.
pub(crate) fn mul(n: usize, k: &[(usize, usize, f64)], half: bool, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; n];
    for &(i, j, v) in k {
        y[i] += v * x[j];
        if half && i != j {
            y[j] += v * x[i];
        }
    }
    y
}

/// Step the problem through time. `set` is assembled with the loads as set, `rest` at rest;
/// `cap` is C kept as `set.sys` keeps K (half or full).
pub(crate) fn run(set: Lin, rest: Lin, cap: &[(usize, usize, f64)], s: &Settings) -> Result<Run, String> {
    let t0 = std::time::Instant::now();
    let n = set.sys.n;
    if rest.sys.n != n || set.held != rest.held {
        return Err("Heat in time: the problem at rest and as set differ (an internal error).".into());
    }
    if !(s.duration.is_finite() && s.duration > 0.0 && s.dt.is_finite() && s.dt > 0.0) {
        return Err("Heat in time needs a length of time and a time step above zero (Solve › Steps).".into());
    }
    if !(s.theta.is_finite() && (0.5..=1.0).contains(&s.theta)) {
        return Err("Heat in time weighs the end of each time step from 0.5 (Crank–Nicolson) to 1 (backward Euler).".into());
    }
    let mut warnings = vec![];
    let steps = (s.duration / s.dt).round().max(1.0) as usize;
    if steps > 200_000 {
        return Err("Heat in time takes at most 200 000 time steps: lengthen the time step.".into());
    }
    let dt = s.duration / steps as f64;
    if (dt - s.dt).abs() > 1e-9 * s.dt {
        warnings.push(format!("The time step was set to {dt:.6e} s so that {steps} steps end at {:.6e} s.", s.duration));
    }
    let th = s.theta;
    let half = set.sys.half;
    // A = C + θ Δt K, factorised once (the fixed temperatures removed).
    let a = System { n, k: set.sys.k.iter().map(|&(i, j, v)| (i, j, th * dt * v)).collect(), f: vec![], half, general: false };
    let fa = a.factor(set.held, cap).map_err(|_| "Heat in time: the capacity and conduction matrix is not positive; check that every material has a density, a specific heat and a conductivity above zero.".to_string())?;
    let load = |lam: f64| -> Vec<f64> { (0..n).map(|i| rest.sys.f[i] + lam * (set.sys.f[i] - rest.sys.f[i])).collect() };
    let fixed = |lam: f64| -> Vec<f64> { (0..n).map(|i| if set.held[i] { rest.fixed[i] + lam * (set.fixed[i] - rest.fixed[i]) } else { 0.0 }).collect() };
    let mut t = vec![s.start; n];
    for (i, v) in fixed(s.factor(0.0)).into_iter().enumerate() {
        if set.held[i] {
            t[i] = v;
        }
    }
    let every = steps.div_ceil(s.keep.max(1)).max(1);
    let mut at = vec![0.0];
    let mut temps = vec![t.clone()];
    let mut prev = t.clone();
    let (mut f_a, mut lam_a) = (load(s.factor(0.0)), s.factor(0.0));
    let mut lam_theta = lam_a;
    let mut residual = 0.0f64;
    for k in 0..steps {
        let tb = (k + 1) as f64 * dt;
        let lam_b = s.factor(tb);
        let f_b = load(lam_b);
        let ct = mul(n, cap, half, &t);
        let kt = mul(n, &set.sys.k, half, &t);
        let mut rhs: Vec<f64> = (0..n).map(|i| ct[i] + dt * (th * f_b[i] + (1.0 - th) * (f_a[i] - kt[i]))).collect();
        // The fixed temperatures at the step's end, moved to the right-hand side.
        let tf = fixed(lam_b);
        let at_fixed = {
            let mut y = mul(n, cap, half, &tf);
            for (yi, v) in y.iter_mut().zip(mul(n, &a.k, half, &tf)) {
                *yi += v;
            }
            y
        };
        for i in 0..n {
            rhs[i] -= at_fixed[i];
        }
        let x = fa.solve(&rhs);
        prev = std::mem::replace(&mut t, (0..n).map(|i| if set.held[i] { tf[i] } else { x[i] }).collect());
        if k + 1 == steps {
            // ‖A x − b‖ / ‖b‖ on the free temperatures of the last step.
            let mut ax = mul(n, cap, half, &x);
            for (v, w) in ax.iter_mut().zip(mul(n, &a.k, half, &x)) {
                *v += w;
            }
            let (mut r2, mut b2) = (0.0, 0.0);
            for i in (0..n).filter(|&i| !set.held[i]) {
                r2 += (ax[i] - rhs[i]).powi(2);
                b2 += rhs[i].powi(2);
            }
            residual = if b2 > 0.0 { (r2 / b2).sqrt() } else { r2.sqrt() };
            lam_theta = th * lam_b + (1.0 - th) * lam_a;
        }
        f_a = f_b;
        lam_a = lam_b;
        if (k + 1) % every == 0 || k + 1 == steps {
            at.push(tb);
            temps.push(t.clone());
        }
    }
    let free = set.held.iter().filter(|h| !**h).count();
    let stats = Stats { equations: free, nonzeros: 0, residual: Some(residual), ms: t0.elapsed().as_secs_f64() * 1e3 };
    Ok(Run { at, temps, prev, last: t, lam_theta, steps, dt, stats, warnings })
}

/// The times kept and every node's temperature at each (for the stress solves).
pub struct Kept {
    pub at: Vec<f64>,
    pub temps: Vec<Vec<f64>>,
}

impl Run {
    pub fn kept(&self) -> Kept {
        Kept { at: self.at.clone(), temps: self.temps.clone() }
    }
    /// The temperatures at the last step's θ point, and the heat going into storage at each node
    /// over that step, C (Tₙ₊₁ − Tₙ) / Δt.
    pub fn theta_point(&self, cap: &[(usize, usize, f64)], half: bool, theta: f64) -> (Vec<f64>, Vec<f64>) {
        let n = self.last.len();
        let u: Vec<f64> = (0..n).map(|i| theta * self.last[i] + (1.0 - theta) * self.prev[i]).collect();
        let d: Vec<f64> = (0..n).map(|i| (self.last[i] - self.prev[i]) / self.dt).collect();
        (u, mul(n, cap, half, &d))
    }
    /// Heat stored since the start (J): 1ᵀ C (T − T₀).
    pub fn energy(&self, cap: &[(usize, usize, f64)], half: bool) -> f64 {
        let n = self.last.len();
        let d: Vec<f64> = (0..n).map(|i| self.last[i] - self.temps[0][i]).collect();
        mul(n, cap, half, &d).iter().sum()
    }
    /// The temperatures as frames for the player: no movement, the temperature at the drawn
    /// points `ids` (node numbers).
    pub fn frames(&self, ids: &[usize]) -> Option<Frames> {
        let snaps: Vec<Snap> = self.at.iter().zip(&self.temps).map(|(&at, t)| Snap { at, u: vec![], v: t.iter().map(|v| *v as f32).collect() }).collect();
        Frames::from_snaps("time", "t", &snaps, ids, 3)
    }
    pub fn info(&self, s: &Settings, cap: &[(usize, usize, f64)], half: bool, stored: f64) -> TimeInfo {
        TimeInfo { steps: self.steps, dt: self.dt, theta: s.theta, start: s.start, duration: s.duration, energy: self.energy(cap, half), stored }
    }
}

/// The heat loads a step in time needs: refuses materials without a capacity.
pub(crate) fn capacity_of(mt: &crate::model::Material) -> Result<f64, String> {
    let c = mt.rho * mt.cp;
    if !(c > 0.0 && c.is_finite()) {
        return Err(format!("{}: heat in time needs a density and a specific heat above zero (Home › Materials).", mt.name));
    }
    Ok(c)
}

/// The model's heat problem alone: fixed temperatures and the heat loads, as a heat model of
/// its kind (2D heat or axisymmetric, or a 3D solid in heat conduction).
fn heat_only(m: &Model, analysis: crate::model::Analysis) -> Model {
    let mut h = m.clone();
    h.analysis = analysis;
    h.supports.retain(|s| matches!(s.kind, SupportKind::Temperature { .. }));
    h.loads.retain(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }));
    h
}

/// Heat in time (0.11.10) on the model's mesh: 2D heat, an axisymmetric part's heat alone, or a
/// meshed solid (or assembly) in heat conduction.
pub fn heat_in_time(m: &Model, st: &Step) -> Result<crate::Results, String> {
    use crate::model::Analysis;
    let s = Settings::of(m, st);
    match m.analysis {
        Analysis::Heat => Ok(crate::Results::Heat(crate::heat::solve_time(m, crate::mesh::mesh(m)?, &s)?.0)),
        Analysis::Axi => {
            crate::plane::check_part(m)?;
            let h = heat_only(m, Analysis::Axi);
            Ok(crate::Results::Heat(crate::heat::solve_time(&h, crate::mesh::mesh(m)?, &s)?.0))
        }
        Analysis::SolidHeat if !m.parts.is_empty() => Ok(crate::Results::SolidHeat(super::tet::heat_time(&super::assembly::as_tet(m)?, &s)?.0)),
        Analysis::SolidHeat if m.volume.is_some() => Ok(crate::Results::SolidHeat(super::tet::heat_time(m, &s)?.0)),
        Analysis::SolidHeat => Err(swept("Heat in time")),
        _ => Err("Heat in time is for heat models (2D or 3D) and axisymmetric parts; for a part or solid in stress, use Heat and Stress Together (Solve › Steps).".into()),
    }
}

fn swept(what: &str) -> String {
    format!("{what} is solved on meshed solids (tetrahedra and bricks) and assemblies, not yet on a swept solid (a section extruded or revolved): model the solid as a part and mesh it.")
}

/// A note for the results: what the stress solve leaves out.
fn elastic_note(m: &Model) -> Option<String> {
    m.materials.iter().any(|x| x.metal.is_some() || x.hardening > 0.0).then(|| "Heat and stress together is elastic in this release: plasticity and Johnson–Cook softening with temperature are not used, so where the stress passes the yield strength (the safety factor below 1) the answer is not valid there.".into())
}

/// Heat and stress together (0.11.10): heat in time on the mesh, then at each time kept a linear
/// static stress solve with those temperatures (sequential, one way: the movements do not change
/// the heat). The mechanical loads are on at every time, held. The result shown is the last time;
/// every time kept is a frame (movements, von Mises stress, temperature).
pub fn coupled(m: &Model, st: &Step) -> Result<crate::Results, String> {
    use crate::model::Analysis;
    use crate::engine::frames::{FrameField, Frames};
    let s = Settings::of(m, st);
    if m.materials.iter().any(|x| x.elastic.is_some()) {
        return Err("Heat and stress together takes isotropic elastic materials in this release: an orthotropic or rubber material is not used here (Home › Materials).".into());
    }
    let mut frames = Frames { what: "time", field: "vm", ..Default::default() };
    let mut tf = FrameField { key: "t", v: vec![] };
    let mut warn: Vec<String> = vec![];
    let push = |w: &mut Vec<String>, more: &[String]| {
        for x in more {
            if !w.contains(x) {
                w.push(x.clone());
            }
        }
    };
    match m.analysis {
        Analysis::Stress | Analysis::Strain | Analysis::Axi => {
            crate::plane::check_part(m)?;
            let ms = crate::mesh::mesh(m)?;
            let h = heat_only(m, if m.analysis == Analysis::Axi { Analysis::Axi } else { Analysis::Heat });
            let (hr, kept) = crate::heat::solve_time(&h, ms.clone(), &s)?;
            let mut last = None;
            for (at, t) in kept.at.iter().zip(&kept.temps) {
                let r = crate::plane::solve_temps(m, ms.clone(), t)?;
                frames.at.push(*at);
                frames.disp.push(r.disp.iter().map(|d| [d[0] as f32, d[1] as f32, 0.0]).collect());
                frames.v.push(r.field("vm").v.iter().map(|x| *x as f32).collect());
                tf.v.push(r.field("t").v.iter().map(|x| *x as f32).collect());
                push(&mut warn, &r.warnings);
                last = Some(r);
            }
            let mut r = last.ok_or("Heat and stress together kept no time.")?;
            frames.more.push(tf);
            r.frames = Some(frames);
            r.time = hr.time.map(Box::new);
            push(&mut warn, &hr.warnings);
            warn.extend(elastic_note(m));
            r.warnings = warn;
            Ok(crate::Results::Plane(r))
        }
        Analysis::Solid if m.volume.is_some() || !m.parts.is_empty() => {
            let t = if m.parts.is_empty() { m.clone() } else { super::assembly::as_tet(m)? };
            let h = heat_only(&t, Analysis::SolidHeat);
            let (hr, kept) = super::tet::heat_time(&h, &s)?;
            let mut last = None;
            for (at, temps) in kept.at.iter().zip(&kept.temps) {
                let r = super::tet::solve_temps(&t, temps)?;
                frames.at.push(*at);
                frames.disp.push(r.disp.iter().map(|d| d.map(|x| x as f32)).collect());
                frames.v.push(r.field("vm").v.iter().map(|x| *x as f32).collect());
                tf.v.push(r.field("t").v.iter().map(|x| *x as f32).collect());
                push(&mut warn, &r.warnings);
                last = Some(r);
            }
            let mut r = last.ok_or("Heat and stress together kept no time.")?;
            frames.more.push(tf);
            r.frames = Some(frames);
            r.time = hr.time.map(Box::new);
            push(&mut warn, &hr.warnings);
            warn.extend(elastic_note(m));
            r.warnings = warn;
            Ok(crate::Results::Solid(r))
        }
        Analysis::Solid => Err(swept("Heat and stress together")),
        _ => Err("Heat and stress together is for parts (plane stress, plane strain, axisymmetric) and 3D solids in stress; a heat model takes Heat in Time.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One node of capacity C joined to a fixed temperature through conductance G: the exact
    /// answer is T∞ + (T₀ − T∞) e^(−t G/C); backward Euler and Crank–Nicolson give their known
    /// amplification factors 1/(1 + r) and (1 − r/2)/(1 + r/2), r = Δt G/C, step by step.
    #[test]
    fn one_node_steps_by_the_known_amplification() {
        let (g, c, t_inf, t0) = (2.0, 5.0, 300.0, 400.0);
        let mut sys = System::new(2);
        sys.add(0, 0, g);
        sys.add(1, 1, g);
        sys.add(0, 1, -g);
        sys.add(1, 0, -g);
        let held = [false, true];
        let fixed = [0.0, t_inf];
        let cap = [(0, 0, c), (1, 1, 1.0)];
        for th in [1.0, 0.5] {
            let s = Settings { start: t0, duration: 10.0, dt: 0.5, theta: th, curve: vec![], keep: 20 };
            let r = run(Lin { sys: &sys, held: &held, fixed: &fixed }, Lin { sys: &sys, held: &held, fixed: &fixed }, &cap, &s).unwrap();
            let x = 0.5 * g / c;
            let amp = (1.0 - (1.0 - th) * x) / (1.0 + th * x);
            assert_eq!(r.steps, 20);
            assert!((r.last[0] - (t_inf + (t0 - t_inf) * amp.powi(20))).abs() < 1e-10, "{th}: {}", r.last[0]);
            assert_eq!(r.at.len(), 21);
        }
    }

    fn with_step(id: &str, kind: crate::model::StepKind) -> Model {
        let mut m = crate::examples::get(id).unwrap();
        let sid = m.next;
        m.next += 1;
        m.steps.push(Step { id: sid, name: "In time".into(), kind, duration: 200.0, dt: 10.0, increments: 4, start: Some(293.15), time: vec![], ..Default::default() });
        m
    }

    /// 0.11.10: what each step in time is for, and what it refuses with the reason.
    #[test]
    fn steps_in_time_go_where_they_are_built_and_say_why_not_elsewhere() {
        use crate::model::StepKind::{Coupled, HeatTime};
        use crate::Results;
        // 2D heat and a meshed solid's heat in time: temperatures at the start and 4 times.
        let Ok(Results::Heat(r)) = crate::solve_for(&with_step("fin", HeatTime), None) else { panic!("fin") };
        assert!(r.frames.as_ref().is_some_and(|f| f.at.len() == 5 && f.field == "t") && r.time.is_some() && r.imbalance < 1e-9, "{:?}", r.warnings);
        let Ok(Results::SolidHeat(r)) = crate::solve_for(&with_step("elbowheat", HeatTime), None) else { panic!("elbowheat") };
        assert!(r.frames.as_ref().is_some_and(|f| f.at.len() == 5) && r.imbalance < 1e-9);
        // An axisymmetric part's heat alone, in time: heat results.
        let mut v = with_step("vessel", HeatTime);
        let s = v.shapes[0].id;
        v.next += 1;
        v.supports.push(crate::model::Support { id: v.next - 1, at: crate::model::Target::Edge { shape: s, edge: 5 }, kind: SupportKind::Temperature { t: 373.15 } });
        let r = crate::solve_for(&v, None);
        assert!(matches!(r, Ok(Results::Heat(_))), "{:?}", r.err());
        // Heat and stress together on a part and on a meshed solid: stress at every time kept,
        // the temperature kept with it; no warnings.
        let Ok(Results::Plane(r)) = crate::solve_for(&with_step("hotplate", Coupled), None) else { panic!("hotplate") };
        let f = r.frames.as_ref().unwrap();
        assert!(f.at.len() == 5 && f.field == "vm" && f.more.len() == 1 && f.more[0].v.len() == 5 && r.time.is_some() && r.warnings.is_empty(), "{:?}", r.warnings);
        // At the start the inside is at the starting temperature and the held edges at theirs (a
        // sudden change, applied at t = 0); then the heat spreads in.
        let (t0, t4) = (&f.more[0].v[0], &f.more[0].v[4]);
        let mean = |v: &[f32]| v.iter().map(|x| *x as f64).sum::<f64>() / v.len() as f64;
        assert!((t0.iter().cloned().fold(f32::MAX, f32::min) - 293.15).abs() < 1e-3 && (t0.iter().cloned().fold(f32::MIN, f32::max) - 493.15).abs() < 1e-3 && mean(t4) > mean(t0) + 1.0, "{} {}", mean(t0), mean(t4));
        assert!(f.v[4].iter().any(|x| *x > 1e6));
        let mut e = with_step("elbow", Coupled);
        let face = e.volume.as_ref().unwrap().face_where(|_| true).unwrap();
        e.next += 1;
        e.supports.push(crate::model::Support { id: e.next - 1, at: crate::model::Target::Face { face }, kind: SupportKind::Temperature { t: 393.15 } });
        let Ok(Results::Solid(r)) = crate::solve_for(&e, None) else { panic!("elbow") };
        assert!(r.frames.as_ref().is_some_and(|f| f.at.len() == 5 && f.more[0].key == "t") && r.imbalance < 1e-6 && r.warnings.is_empty(), "{:?}", r.warnings);
        // Refused with the reason: a frame, a swept solid, a heat model asked for stress, a part asked
        // for heat alone, a second step, a material without a specific heat.
        assert!(crate::solve_for(&with_step("portal", Coupled), None).unwrap_err().contains("Heat and stress together is for parts"));
        assert!(crate::solve_for(&with_step("bracket3d", Coupled), None).unwrap_err().contains("not yet on a swept solid"));
        assert!(crate::solve_for(&with_step("fin3d", HeatTime), None).unwrap_err().contains("not yet on a swept solid"));
        assert!(crate::solve_for(&with_step("fin", Coupled), None).unwrap_err().contains("a heat model takes Heat in Time"));
        assert!(crate::solve_for(&with_step("bracket", HeatTime), None).unwrap_err().contains("use Heat and Stress Together"));
        let mut two = with_step("fin", HeatTime);
        let mut st = two.steps[0].clone();
        st.id = two.next;
        two.next += 1;
        two.steps.push(st);
        assert!(crate::solve_for(&two, None).unwrap_err().contains("stands on its own"));
        let mut nocp = with_step("fin", HeatTime);
        nocp.materials[0].cp = 0.0;
        assert!(crate::solve_for(&nocp, None).unwrap_err().contains("specific heat above zero"));
    }
}
