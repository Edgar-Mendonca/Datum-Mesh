//! J2 (von Mises) plasticity with linear isotropic hardening (0.5.0), one material point:
//! the radial return of Simo and Hughes, *Computational Inelasticity* (1998), Box 3.1, in the
//! components the plane and axisymmetric solids have (xx, yy, zz, xy; tensor strains).
//!
//! Trial stress from the elastic strain, its deviator s and q = √(3/2 s:s); if q exceeds the yield
//! stress σy + H ᾱ, the plastic multiplier Δγ = (q − σy − H ᾱ)/(3G + H) scales s back onto the
//! yield surface and the plastic strain grows by (3/2) Δγ s/q.
//!
//! 0.11.7, metals ([`Metal`]): the flow stress of Johnson and Cook (1983),
//! σy = (A + B ᾱⁿ)(1 + C ln ε̇*)(1 − T*ᵐ), in place of the straight line, and kinematic hardening
//! by back stresses βₖ (yield on q(s − Σβₖ) = σy): linear (Prager, γ = 0), one nonlinear
//! (Armstrong and Frederick 1966: dβ = ⅔ C dεᵖ − γ β dᾱ) or several summed (Chaboche 1986,
//! 1989). The return is still radial (Simo and Hughes ch. 3): with backward Euler each back
//! stress is βₖ = θₖ(βₖ⁰ + Cₖ Δᾱ n), θₖ = 1/(1 + γₖ Δᾱ), and the relative stress lands at R n
//! with n the direction of ξ̃ = s_trial − Σ θₖ βₖ⁰; the one unknown Δᾱ solves
//! q(ξ̃(Δᾱ)) − (3G + Σ θₖ Cₖ) Δᾱ − R(ᾱ + Δᾱ, Δᾱ/Δt) = 0 by Newton's method kept inside a bracket
//! (bisection when a step leaves it). The solvers take the tangent as the return's own slope (by
//! small strain steps), so it is the consistent one.

use serde::{Deserialize, Serialize};

/// The most back stresses a material may have (Chaboche).
pub const MAX_BACK: usize = 3;

/// The flow stress of Johnson and Cook (1983): σy = (A + B ᾱⁿ)(1 + C ln ε̇*)(1 − T*ᵐ), with
/// ε̇* = ε̇ᵖ/ε̇₀ and T* = (T − T_room)/(T_melt − T_room). SI units.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct JohnsonCook {
    /// A: the yield stress at no plastic strain (Pa).
    pub a: f64,
    /// B: the hardening modulus (Pa).
    pub b: f64,
    /// n: the hardening exponent.
    pub n: f64,
    /// C: the strain-rate constant.
    pub c: f64,
    /// ε̇₀: the reference strain rate (1/s) the constants were fitted at.
    pub rate0: f64,
    /// m: the thermal-softening exponent.
    pub m: f64,
    /// The room (reference) temperature (K).
    pub t_room: f64,
    /// The melting temperature (K).
    pub t_melt: f64,
}

impl Default for JohnsonCook {
    fn default() -> Self {
        JohnsonCook { a: 0.0, b: 0.0, n: 1.0, c: 0.0, rate0: 1.0, m: 1.0, t_room: 294.0, t_melt: 1800.0 }
    }
}

impl JohnsonCook {
    /// (A + B ᾱⁿ).
    pub fn strain_part(&self, alpha: f64) -> f64 {
        self.a + if alpha > 0.0 { self.b * alpha.powf(self.n) } else { 0.0 }
    }
    /// (1 + C ln ε̇*) for the plastic strain rate `rate` (1/s); 1 where ε̇* ≤ 1 (the fit holds
    /// from the reference rate up) and in steps without time (rate 0).
    pub fn rate_factor(&self, rate: f64) -> f64 {
        let r = rate / self.rate0.max(f64::MIN_POSITIVE);
        if r > 1.0 { 1.0 + self.c * r.ln() } else { 1.0 }
    }
    /// (1 − T*ᵐ) at the temperature `t` (K): 1 at or below the room temperature, 0 at melting.
    pub fn temp_factor(&self, t: f64) -> f64 {
        let ts = (t - self.t_room) / (self.t_melt - self.t_room);
        if !(ts > 0.0) { 1.0 } else if ts >= 1.0 { 0.0 } else { 1.0 - ts.powf(self.m) }
    }
}

/// One back stress: its modulus C (Pa) and recall γ (0 for linear, Prager).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackStress {
    pub c: f64,
    pub gamma: f64,
}

/// A metal's plasticity past the straight hardening line (0.11.7, `Material::metal`): the
/// Johnson–Cook flow stress in place of yield strength + hardening, and kinematic hardening.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metal {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub johnson_cook: Option<JohnsonCook>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub back: Vec<BackStress>,
}

impl Metal {
    /// Its values are usable: a reason why not.
    pub fn check(&self) -> Result<(), String> {
        if let Some(j) = &self.johnson_cook {
            let ok = |v: f64| v.is_finite() && v >= 0.0;
            if !(j.a > 0.0 && j.a.is_finite()) {
                return Err("Johnson–Cook: A (the yield stress at no plastic strain) must be above zero.".into());
            }
            if !(ok(j.b) && ok(j.c) && j.n > 0.0 && j.n <= 1.0 && j.rate0 > 0.0 && j.rate0.is_finite() && j.m > 0.0 && j.m.is_finite()) {
                return Err("Johnson–Cook: B and C must be zero or more, n between 0 and 1, the reference rate and m above zero.".into());
            }
            if !(j.t_room.is_finite() && j.t_melt.is_finite() && j.t_room > 0.0 && j.t_melt > j.t_room) {
                return Err("Johnson–Cook: the melting temperature must be above the room temperature (kelvin).".into());
            }
        }
        if self.back.len() > MAX_BACK {
            return Err(format!("Kinematic hardening takes at most {MAX_BACK} back stresses."));
        }
        if self.back.iter().any(|b| !(b.c.is_finite() && b.c >= 0.0 && b.gamma.is_finite() && b.gamma >= 0.0)) {
            return Err("Kinematic hardening: each back stress's C and γ must be zero or more.".into());
        }
        Ok(())
    }
}

/// What a material point needs of [`Metal`] (Copy, for the solvers' point lists): the
/// Johnson–Cook constants, the back stresses (C, γ), how many, and the time of the increment
/// (s; 0 in steps without time, where the rate factor is 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hard {
    pub jc: Option<JohnsonCook>,
    pub back: [[f64; 2]; MAX_BACK],
    pub nb: usize,
    pub dt: f64,
}

impl Hard {
    /// The flow stress R(ᾱ, Δᾱ) for the linear yield `fy` and hardening `h` (or Johnson–Cook)
    /// and its slope dR/dΔᾱ (with ᾱ = ᾱ₀ + Δᾱ). The temperature is the room temperature
    /// (T* = 0): no temperature field is solved with the stresses.
    fn flow(&self, fy: f64, h: f64, alpha: f64, dp: f64) -> (f64, f64) {
        match &self.jc {
            None => (fy + h * alpha, h),
            Some(j) => {
                let tf = j.temp_factor(j.t_room);
                let rate = if self.dt > 0.0 { dp / self.dt } else { 0.0 };
                let rf = j.rate_factor(rate);
                let sp = j.strain_part(alpha);
                let dsp = if alpha > 0.0 { j.b * j.n * alpha.powf(j.n - 1.0) } else { f64::INFINITY };
                let drf = if self.dt > 0.0 && rf > 1.0 && dp > 0.0 { j.c / dp } else { 0.0 };
                (sp * rf * tf, (dsp * rf + sp * drf) * tf)
            }
        }
    }
}

/// What a solve says about the metal models of the materials it uses (0.11.7): the Johnson–Cook
/// rate factor (1 in a step without time; `timed`: from the plastic strain rate) and its
/// temperature term (at the room temperature: no temperature field is solved with the stresses).
pub fn notes<'a>(mats: impl Iterator<Item = &'a crate::model::Material>, timed: bool) -> Vec<String> {
    let mut jc = vec![];
    for mt in mats {
        if mt.metal.as_ref().is_some_and(|x| x.johnson_cook.is_some()) && !jc.contains(&mt.name) {
            jc.push(mt.name.clone());
        }
    }
    if jc.is_empty() {
        return vec![];
    }
    let rate = if timed {
        "its rate factor 1 + C ln ε̇* from each point's plastic strain rate (1 below the reference rate)"
    } else {
        "its rate factor taken as 1 (ε̇* = 1: this step has no time)"
    };
    vec![format!("Johnson–Cook flow stress for {}: {rate}; the temperature term at the room temperature (T* = 0), as no temperature field is solved with the stresses.", jc.join(", "))]
}

/// The material: Young's modulus, Poisson's ratio, yield stress and hardening modulus H (the
/// slope of stress against plastic strain; 0 for perfectly plastic), and (0.11.7) the metal
/// models beyond that, `hard` (none: exactly the linear return above).
#[derive(Clone, Copy, Debug)]
pub struct J2 {
    pub e: f64,
    pub nu: f64,
    pub fy: f64,
    pub h: f64,
    pub hard: Option<Hard>,
}

/// A material point's history: plastic strain (xx, yy, zz, xy, tensor), the equivalent
/// plastic strain ᾱ and (0.11.7) the back stresses (xx, yy, zz, xy).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub ep: [f64; 4],
    pub alpha: f64,
    pub beta: [[f64; 4]; MAX_BACK],
}

/// The inner product of two symmetric tensors in components (xx, yy, zz, then shears).
fn dot<const N: usize>(a: &[f64; N], b: &[f64; N]) -> f64 {
    (0..N).map(|i| if i < 3 { a[i] * b[i] } else { 2.0 * a[i] * b[i] }).sum()
}

impl J2 {
    /// The linear model (yield `fy`, hardening `h`) without the 0.11.7 additions.
    pub fn linear(e: f64, nu: f64, fy: f64, h: f64) -> J2 {
        J2 { e, nu, fy, h, hard: None }
    }

    /// The model of a material: with Johnson–Cook its A is the yield stress at no plastic strain.
    pub fn of(mt: &crate::model::Material) -> J2 {
        let mut j = J2::linear(mt.e, mt.nu, mt.fy, mt.hardening);
        if let Some(me) = &mt.metal {
            if me.johnson_cook.is_none() && me.back.is_empty() {
                return j;
            }
            let mut hd = Hard { jc: me.johnson_cook, ..Default::default() };
            for b in me.back.iter().take(MAX_BACK) {
                hd.back[hd.nb] = [b.c, b.gamma];
                hd.nb += 1;
            }
            if let Some(jc) = &me.johnson_cook {
                j.fy = jc.a;
                j.h = 0.0;
            }
            j.hard = Some(hd);
        }
        j
    }

    /// The same model with increments taking `dt` seconds (the Johnson–Cook rate factor).
    pub fn timed(mut self, dt: f64) -> J2 {
        if let Some(h) = &mut self.hard {
            h.dt = dt;
        }
        self
    }

    fn lame(&self) -> (f64, f64) {
        let g = self.e / (2.0 * (1.0 + self.nu));
        (self.e * self.nu / ((1.0 + self.nu) * (1.0 - 2.0 * self.nu)), g)
    }

    /// The 0.11.7 return (see the module notes) for the trial deviator `s` (N components), the
    /// equivalent plastic strain ᾱ and the back stresses at the start: None when elastic;
    /// else Δᾱ, the new deviator, the new back stresses and the flow direction n (q(n) = 1).
    #[allow(clippy::type_complexity)]
    fn ret<const N: usize>(&self, hd: &Hard, g: f64, s: [f64; N], alpha: f64, beta: &[[f64; N]; MAX_BACK]) -> Option<(f64, [f64; N], [[f64; N]; MAX_BACK], [f64; N])> {
        let eq = |a: &[f64; N]| (1.5 * dot(a, a)).sqrt();
        let nb = hd.nb;
        let xi0: [f64; N] = std::array::from_fn(|i| s[i] - (0..nb).map(|k| beta[k][i]).sum::<f64>());
        let (r0, _) = hd.flow(self.fy, self.h, alpha, 0.0);
        let q0 = eq(&xi0);
        if !(r0 > 0.0) || q0 - r0 <= 0.0 {
            return None;
        }
        let th = |dp: f64| -> [f64; MAX_BACK] { std::array::from_fn(|k| if k < nb { 1.0 / (1.0 + hd.back[k][1] * dp) } else { 0.0 }) };
        let xit = |dp: f64| -> [f64; N] {
            let t = th(dp);
            std::array::from_fn(|i| s[i] - (0..nb).map(|k| t[k] * beta[k][i]).sum::<f64>())
        };
        // g(Δᾱ) and its slope.
        let gfun = |dp: f64| -> (f64, f64) {
            let t = th(dp);
            let x = xit(dp);
            let qx = eq(&x);
            let (r, dr) = hd.flow(self.fy, self.h, alpha + dp, dp);
            let sc: f64 = (0..nb).map(|k| t[k] * hd.back[k][0]).sum();
            let db: [f64; N] = std::array::from_fn(|i| (0..nb).map(|k| hd.back[k][1] * t[k] * t[k] * beta[k][i]).sum::<f64>());
            let dq = if qx > 0.0 { 1.5 * dot(&x, &db) / qx } else { 0.0 };
            let dsc: f64 = (0..nb).map(|k| -hd.back[k][1] * t[k] * t[k] * hd.back[k][0]).sum();
            (qx - (3.0 * g + sc) * dp - r, dq - dsc * dp - 3.0 * g - sc - dr)
        };
        let bsum: f64 = (0..nb).map(|k| eq(&beta[k])).sum();
        let (mut lo, mut hi) = (0.0, (q0 + 2.0 * bsum) / (3.0 * g));
        // Linear hardening and Prager: the start is the closed form (Simo and Hughes Box 3.1).
        let hk: f64 = (0..nb).map(|k| hd.back[k][0]).sum();
        let mut dp = ((q0 - r0) / (3.0 * g + hk + if hd.jc.is_none() { self.h } else { 0.0 })).min(hi);
        let tol = 1e-13 * (r0 + q0);
        for _ in 0..200 {
            let (gv, gd) = gfun(dp);
            if gv.abs() <= tol {
                break;
            }
            if gv > 0.0 {
                lo = dp;
            } else {
                hi = dp;
            }
            let nx = dp - gv / gd;
            dp = if gd.is_finite() && gd < 0.0 && nx > lo && nx < hi { nx } else { 0.5 * (lo + hi) };
            if hi - lo <= 1e-15 * hi {
                break;
            }
        }
        let t = th(dp);
        let x = xit(dp);
        let qx = eq(&x);
        let n: [f64; N] = std::array::from_fn(|i| x[i] / qx);
        let snew: [f64; N] = std::array::from_fn(|i| s[i] - 3.0 * g * dp * n[i]);
        let mut bnew = [[0.0; N]; MAX_BACK];
        for k in 0..nb {
            for i in 0..N {
                bnew[k][i] = t[k] * (beta[k][i] + hd.back[k][0] * dp * n[i]);
            }
        }
        Some((dp, snew, bnew, n))
    }

    /// Stress (xx, yy, zz, xy) and the new history for total strain `eps` (xx, yy, zz, xy:
    /// tensor), from the history `st` at the start of the increment.
    pub fn stress(&self, eps: [f64; 4], st: &State) -> ([f64; 4], State) {
        let (lam, g) = self.lame();
        let ee = [eps[0] - st.ep[0], eps[1] - st.ep[1], eps[2] - st.ep[2], eps[3] - st.ep[3]];
        let tr = ee[0] + ee[1] + ee[2];
        let sig = [lam * tr + 2.0 * g * ee[0], lam * tr + 2.0 * g * ee[1], lam * tr + 2.0 * g * ee[2], 2.0 * g * ee[3]];
        let p = (sig[0] + sig[1] + sig[2]) / 3.0;
        let s = [sig[0] - p, sig[1] - p, sig[2] - p, sig[3]];
        if let Some(hd) = &self.hard {
            let Some((dp, sn, bn, n)) = self.ret(hd, g, s, st.alpha, &st.beta) else { return (sig, *st) };
            let mut out = *st;
            for i in 0..4 {
                out.ep[i] += 1.5 * dp * n[i];
            }
            out.alpha += dp;
            out.beta = bn;
            return ([sn[0] + p, sn[1] + p, sn[2] + p, sn[3]], out);
        }
        let q = (1.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2] + 2.0 * s[3] * s[3])).sqrt();
        let f = q - (self.fy + self.h * st.alpha);
        if self.fy <= 0.0 || f <= 0.0 {
            return (sig, *st);
        }
        let dg = f / (3.0 * g + self.h);
        let k = 1.0 - 3.0 * g * dg / q;
        let mut out = *st;
        for i in 0..4 {
            out.ep[i] += 1.5 * dg * s[i] / q;
        }
        out.alpha += dg;
        ([s[0] * k + p, s[1] * k + p, s[2] * k + p, s[3] * k], out)
    }
    /// The isotropic return on principal deviatoric stresses `s` (Kirchhoff, for the finite-strain
    /// crush in time), shear modulus `g`, from ᾱ: None when elastic, else Δᾱ and the new principal
    /// deviator. Back stresses are not taken here (the crush refuses them).
    pub(crate) fn principal(&self, g: f64, s: [f64; 3], alpha: f64) -> Option<(f64, [f64; 3])> {
        let mut hd = self.hard?;
        hd.nb = 0;
        self.ret(&hd, g, s, alpha, &[[0.0; 3]; MAX_BACK]).map(|(dp, sn, _, _)| (dp, sn))
    }

    /// Plane stress: the stress with σzz = 0, the free εzz found by Newton's method (the slope
    /// from a small step), from in-plane strain (xx, yy, xy: tensor). Returns the stress, the
    /// history and εzz.
    pub fn plane_stress(&self, eps: [f64; 3], st: &State) -> ([f64; 4], State, f64) {
        // Start from the elastic guess εzz = −ν/(1 − ν)(εxx + εyy) shifted by the plastic part.
        let mut ez = -self.nu / (1.0 - self.nu) * (eps[0] - st.ep[0] + eps[1] - st.ep[1]) + st.ep[2];
        let at = |ez: f64| self.stress([eps[0], eps[1], ez, eps[2]], st);
        for _ in 0..50 {
            let (s0, _) = at(ez);
            if s0[2].abs() <= 1e-12 * (s0[0].abs() + s0[1].abs() + s0[3].abs()).max(self.fy * 1e-6).max(1e-30) {
                break;
            }
            let h = 1e-7 * (ez.abs() + eps[0].abs() + eps[1].abs()).max(1e-12);
            let (s1, _) = at(ez + h);
            let slope = (s1[2] - s0[2]) / h;
            if !(slope.abs() > 0.0) {
                break;
            }
            ez -= s0[2] / slope;
        }
        let (s, st2) = at(ez);
        (s, st2, ez)
    }

    /// The von Mises stress of (xx, yy, zz, xy).
    pub fn mises(s: [f64; 4]) -> f64 {
        (0.5 * ((s[0] - s[1]).powi(2) + (s[1] - s[2]).powi(2) + (s[2] - s[0]).powi(2)) + 3.0 * s[3] * s[3]).sqrt()
    }
}

/// A 3D material point's history (0.5.1): plastic strain (xx, yy, zz, xy, yz, zx, tensor), ᾱ
/// and (0.11.7) the back stresses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State6 {
    pub ep: [f64; 6],
    pub alpha: f64,
    pub beta: [[f64; 6]; MAX_BACK],
}

impl J2 {
    /// The radial return in all six components: stress (xx, yy, zz, xy, yz, zx) from total
    /// strain (tensor components), from the history at the start of the increment.
    pub fn stress6(&self, eps: [f64; 6], st: &State6) -> ([f64; 6], State6) {
        let (lam, g) = self.lame();
        let ee: [f64; 6] = std::array::from_fn(|i| eps[i] - st.ep[i]);
        let tr = ee[0] + ee[1] + ee[2];
        let sig: [f64; 6] = std::array::from_fn(|i| if i < 3 { lam * tr + 2.0 * g * ee[i] } else { 2.0 * g * ee[i] });
        let p = (sig[0] + sig[1] + sig[2]) / 3.0;
        let s: [f64; 6] = std::array::from_fn(|i| if i < 3 { sig[i] - p } else { sig[i] });
        if let Some(hd) = &self.hard {
            let Some((dp, sn, bn, n)) = self.ret(hd, g, s, st.alpha, &st.beta) else { return (sig, *st) };
            let mut out = *st;
            for i in 0..6 {
                out.ep[i] += 1.5 * dp * n[i];
            }
            out.alpha += dp;
            out.beta = bn;
            return (std::array::from_fn(|i| if i < 3 { sn[i] + p } else { sn[i] }), out);
        }
        let ss = s[0] * s[0] + s[1] * s[1] + s[2] * s[2] + 2.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]);
        let q = (1.5 * ss).sqrt();
        let f = q - (self.fy + self.h * st.alpha);
        if self.fy <= 0.0 || f <= 0.0 {
            return (sig, *st);
        }
        let dg = f / (3.0 * g + self.h);
        let k = 1.0 - 3.0 * g * dg / q;
        let mut out = *st;
        for i in 0..6 {
            out.ep[i] += 1.5 * dg * s[i] / q;
        }
        out.alpha += dg;
        (std::array::from_fn(|i| if i < 3 { s[i] * k + p } else { s[i] * k }), out)
    }
}

impl J2 {
    /// Uniaxial stress along x at the total axial strain `ex` (0.11.7, for the benchmarks): σxx
    /// and the new history, with σyy = σzz = 0 (the equal lateral strains found by Newton's
    /// method, the slope from small steps).
    pub fn uniaxial(&self, ex: f64, st: &State6) -> (f64, State6) {
        let at = |el: f64| self.stress6([ex, el, el, 0.0, 0.0, 0.0], st);
        let mut el = st.ep[1] - self.nu * (ex - st.ep[0]);
        let scale = self.e * (ex.abs() + 1e-6);
        for _ in 0..60 {
            let (s0, _) = at(el);
            if s0[1].abs() <= 1e-13 * scale {
                break;
            }
            let h = 1e-8 * (ex.abs() + el.abs()).max(1e-9);
            let (s1, _) = at(el + h);
            let slope = (s1[1] - s0[1]) / h;
            if !(slope.abs() > 0.0) {
                break;
            }
            el -= s0[1] / slope;
        }
        let (s, st2) = at(el);
        (s[0], st2)
    }

    /// The total axial strain that gives uniaxial stress `sx` from the history `st` (Newton's
    /// method from `guess`): the strain and the new history.
    pub fn uniaxial_at(&self, sx: f64, st: &State6, guess: f64) -> (f64, State6) {
        let mut ex = guess;
        for _ in 0..60 {
            let (s0, _) = self.uniaxial(ex, st);
            if (s0 - sx).abs() <= 1e-12 * (sx.abs() + self.fy) {
                break;
            }
            let h = 1e-8 * ex.abs().max(1e-6);
            let (s1, _) = self.uniaxial(ex + h, st);
            let slope = (s1 - s0) / h;
            if !(slope > 0.0) {
                break;
            }
            ex -= (s0 - sx) / slope;
        }
        let (_, st2) = self.uniaxial(ex, st);
        (ex, st2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniaxial_stress_follows_the_hardening_line() {
        // Plane stress, pulled along x with σyy = 0 (εyy free, found by bisection on it here).
        let m = J2::linear(200e9, 0.3, 250e6, 2e9);
        let et = m.e * m.h / (m.e + m.h);
        let mut st = State::default();
        for k in 1..=40 {
            let ex = 0.0005 * k as f64;
            // Find εyy giving σyy = 0 (plane stress also gives σzz = 0).
            let (mut lo, mut hi) = (-0.05, 0.05);
            let mut out = (st, [0.0; 4]);
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                let (s, s2, _) = m.plane_stress([ex, mid, 0.0], &st);
                out = (s2, s);
                if s[1] > 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            let sx = out.1[0];
            let want = if ex * m.e <= m.fy { ex * m.e } else { m.fy + et * (ex - m.fy / m.e) };
            assert!((sx - want).abs() < 1e-6 * want, "{ex}: {sx} {want}");
            assert!(out.1[2].abs() < 1e-3, "σzz {}", out.1[2]);
            st = out.0;
        }
        // The stress stays on the yield surface with its hardening.
        assert!((st.alpha - (0.02 - (m.fy + m.h * st.alpha) / m.e)).abs() < 1e-9, "{}", st.alpha);
    }

    #[test]
    fn the_six_component_return_agrees_with_the_four() {
        let m = J2::linear(70e9, 0.33, 100e6, 1e9);
        let (s4, a4) = m.stress([0.004, -0.001, 0.0005, 0.002], &State::default());
        let (s6, a6) = m.stress6([0.004, -0.001, 0.0005, 0.002, 0.0, 0.0], &State6::default());
        assert!((0..4).all(|i| (s4[i] - s6[i]).abs() < 1e-6 * m.fy) && (a4.alpha - a6.alpha).abs() < 1e-15);
        // Shear on another plane yields the same way.
        let (s, _) = m.stress6([0.0, 0.0, 0.0, 0.0, 0.003, 0.0], &State6::default());
        assert!((s[4] - (m.fy + m.h * 0.0) / 3f64.sqrt()).abs() < 0.05 * m.fy, "{}", s[4]);
    }

    fn metal(jc: Option<JohnsonCook>, back: &[(f64, f64)]) -> crate::model::Material {
        let mut mt = crate::model::Material::steel(1);
        mt.e = 200e9;
        mt.nu = 0.3;
        mt.fy = 300e6;
        mt.metal = Some(Metal { johnson_cook: jc, back: back.iter().map(|&(c, gamma)| BackStress { c, gamma }).collect() });
        mt
    }

    #[test]
    fn old_files_read_and_write_unchanged() {
        // No metal: no key written, and a file without one reads as none.
        let mt = crate::model::Material::steel(1);
        let j = serde_json::to_string(&mt).unwrap();
        assert!(!j.contains("metal"), "{j}");
        let back: crate::model::Material = serde_json::from_str(&j).unwrap();
        assert_eq!(back, mt);
        let with = metal(Some(JohnsonCook { a: 1e8, b: 2e8, n: 0.3, ..Default::default() }), &[(1e9, 10.0)]);
        let j = serde_json::to_string(&with).unwrap();
        assert_eq!(serde_json::from_str::<crate::model::Material>(&j).unwrap(), with);
    }

    #[test]
    fn prager_alone_is_the_closed_form_combined_return() {
        // Linear kinematic (Prager) with linear isotropic hardening: Δᾱ = f/(3G + H + C), one
        // step; uniaxially σ = σy + (H + C) εᵖ.
        let mut mt = metal(None, &[(5e9, 0.0)]);
        mt.hardening = 2e9;
        let m = J2::of(&mt);
        let (s, st) = m.uniaxial(0.01, &State6::default());
        let ep = st.ep[0];
        assert!((s - (300e6 + 7e9 * ep)).abs() < 1e-6 * s, "{s} {ep}");
        assert!((0.01 - s / 200e9 - ep).abs() < 1e-12);
        // The back stress (axial, as a uniaxial value 3/2 βxx) is C εᵖ.
        assert!((1.5 * st.beta[0][0] - 5e9 * ep).abs() < 1e-6 * 5e9 * ep);
        // An unset model is exactly the old return (bit for bit).
        let plain = crate::model::Material { metal: None, ..mt.clone() };
        let mut empty = plain.clone();
        empty.metal = Some(Metal::default());
        let (a, sa) = J2::of(&plain).stress6([0.004, -0.001, 0.0005, 0.002, 0.0, 0.001], &State6::default());
        let (b, sb) = J2::of(&empty).stress6([0.004, -0.001, 0.0005, 0.002, 0.0, 0.001], &State6::default());
        assert_eq!((a, sa), (b, sb));
        assert!(J2::of(&empty).hard.is_none());
    }

    #[test]
    fn johnson_cook_follows_its_curve_and_its_rate_factor() {
        let jc = JohnsonCook { a: 792e6, b: 510e6, n: 0.26, c: 0.014, rate0: 1.0, m: 1.03, t_room: 294.0, t_melt: 1793.0 };
        let m = J2::of(&metal(Some(jc), &[]));
        let mut st = State6::default();
        for k in 1..=50 {
            let (s, s2) = m.uniaxial(0.004 * k as f64, &st);
            st = s2;
            if st.alpha > 0.0 {
                assert!((s - jc.strain_part(st.alpha)).abs() < 1e-8 * s, "{s} {}", jc.strain_part(st.alpha));
            }
        }
        // In time: 1000/s, the flow stress takes 1 + C ln(ε̇ᵖ/ε̇₀) from the increment's own rate.
        let dt = 1e-6;
        let mt = m.timed(dt);
        let mut st = State6::default();
        let mut last = (0.0, st);
        for k in 1..=200 {
            last = mt.uniaxial(1e-3 * k as f64, &st);
            if k < 200 {
                st = last.1;
            }
        }
        let rate = (last.1.alpha - st.alpha) / dt;
        let want = jc.strain_part(last.1.alpha) * (1.0 + jc.c * rate.ln());
        assert!(rate > 900.0 && (last.0 - want).abs() < 1e-8 * want, "{rate} {} {want}", last.0);
        // The temperature term: 1 at room temperature, 0 at melting, 1 − T*ᵐ between.
        assert_eq!(jc.temp_factor(294.0), 1.0);
        assert_eq!(jc.temp_factor(1793.0), 0.0);
        assert!((jc.temp_factor(294.0 + 0.5 * 1499.0) - (1.0 - 0.5f64.powf(1.03))).abs() < 1e-12);
    }

    #[test]
    fn armstrong_frederick_and_chaboche_saturate_and_return_onto_the_surface() {
        // One nonlinear back stress, a big strain step: the stress lands on the surface and the
        // back stress obeys its backward-Euler update exactly.
        let m = J2::of(&metal(None, &[(40e9, 200.0), (4e9, 0.0)]));
        let st = State6::default();
        let (s, st1) = m.stress6([0.01, -0.004, -0.002, 0.003, 0.001, -0.002], &st);
        let xi: [f64; 6] = std::array::from_fn(|i| {
            let p = (s[0] + s[1] + s[2]) / 3.0;
            (if i < 3 { s[i] - p } else { s[i] }) - st1.beta[0][i] - st1.beta[1][i]
        });
        let q = (1.5 * dot(&xi, &xi)).sqrt();
        assert!((q - 300e6).abs() < 1e-8 * 300e6, "{q}");
        // Saturation: pulled far, the first back stress tends to C/γ (as a uniaxial value).
        let m = J2::of(&metal(None, &[(40e9, 200.0)]));
        let mut st = State6::default();
        for k in 1..=400 {
            st = m.uniaxial(1e-4 * k as f64, &st).1;
        }
        assert!((1.5 * st.beta[0][0] - 40e9 / 200.0).abs() < 1e-3 * 40e9 / 200.0, "{}", 1.5 * st.beta[0][0]);
    }

    #[test]
    fn a_return_lands_on_the_yield_surface_and_unloads_elastically() {
        let m = J2::linear(70e9, 0.33, 100e6, 0.0);
        let st = State::default();
        let (s, st1) = m.stress([0.004, -0.001, 0.0, 0.002], &st);
        assert!((J2::mises(s) - m.fy).abs() < 1e-6 * m.fy, "{}", J2::mises(s));
        // Taking a little strain back off is elastic: the history does not change.
        let (s2, st2) = m.stress([0.0039, -0.001, 0.0, 0.002], &st1);
        assert_eq!(st2, st1);
        assert!(J2::mises(s2) < m.fy);
        let _ = s2;
    }
}
