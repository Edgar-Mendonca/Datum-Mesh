//! Current flow, electrostatics and Joule heating (0.11.13). Each is a scalar potential problem
//! of the same form as steady heat conduction, so each is solved by the heat elements and solver
//! (`heat`, `tet`), on a copy of the model whose conductivity, fixed values and loads are the
//! electric ones (Zienkiewicz, Taylor and Zhu, The Finite Element Method: Its Basis and
//! Fundamentals, §3.10 and ch. 7: quasi-harmonic equations):
//!
//! - current flow, ∇·(σ∇V) = 0: σ for k, a fixed voltage for a fixed temperature, a current into
//!   a face for a heat flux; the current density J = −σ∇V for the heat flux, the current into
//!   each terminal for the heat into each fixed temperature;
//! - electrostatics, ∇·(ε∇V) = −ρ: εᵣ for k (ε₀ taken out, so the matrices are of order one), a
//!   surface charge for a heat flux and a charge density for the heat made, each over ε₀; the
//!   charge on each conductor for the heat into each fixed temperature, times ε₀;
//! - Joule heating, one way: the current flow's power σ|∇V|² at each element's nodes is the heat
//!   made in steady heat conduction, element by element, with the model's own temperatures,
//!   fluxes and convection; in a part or meshed solid in stress the temperatures then drive the
//!   linear thermal stress, as for fixed temperatures. Every conductivity is constant: σ does not
//!   change with the temperature in this release.
//!
//! The checks: the current (or charge) into the body balances (the heat balance, unchanged), and
//! the power uᵀKu = ∫ σ|∇V|² dV (energy ½ uᵀKu = ½ ∫ D·E dV) equals the terminals' Σ V I plus
//! the currents set times their voltages (½ Σ V Q with the charges set).

use crate::heat::{Flow, HeatResults};
use crate::model::{Analysis, LoadKind, Model, StepKind, SupportKind, Target};
use crate::solid::SolidHeatResults;
use crate::Results;
use serde::Serialize;

/// The permittivity of free space (F/m), CODATA 2018.
pub const EPS0: f64 = 8.8541878128e-12;

/// What an electric solve found, besides its fields.
#[derive(Clone, Debug, Serialize)]
pub struct Electric {
    /// "current" (current flow, and the current flow of Joule heating) or "electrostatic".
    pub kind: &'static str,
    /// Current flow: the power turned into heat, ∫ σ|∇V|² dV (W). Electrostatics: the energy
    /// stored, ½ ∫ D·E dV (J).
    pub power: f64,
    /// The same from the boundary: Σ V I over the fixed voltages and the currents set (W), or
    /// ½ (Σ V Q + the charges set times their potential) (J).
    pub boundary: f64,
    /// With fixed voltages at two levels: the voltage between them (V), the current into the
    /// higher one (A) or its charge (C), and the resistance (Ω) or capacitance (F) between them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub between: Option<[f64; 3]>,
    /// Joule heating: the current into each fixed voltage (A).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terminals: Vec<Flow>,
}

/// Does the model hold electric items (fixed voltages, currents, charges)?
fn has_electric(m: &Model) -> bool {
    m.supports.iter().any(|s| matches!(s.kind, SupportKind::Voltage { .. })) || m.loads.iter().any(|l| matches!(l.kind, LoadKind::Current { .. } | LoadKind::Charge { .. }))
}

pub(crate) const LEFT_OUT: &str = "Fixed voltages, currents and charges act only in an electric step (current flow, electrostatics or Joule heating, Solve › Steps); they were left out.";

/// The model without its electric items, for every other solve (None: it has none).
pub(crate) fn strip(m: &Model) -> Option<Model> {
    if !has_electric(m) {
        return None;
    }
    let mut x = m.clone();
    x.supports.retain(|s| !matches!(s.kind, SupportKind::Voltage { .. }));
    x.loads.retain(|l| !matches!(l.kind, LoadKind::Current { .. } | LoadKind::Charge { .. }));
    Some(x)
}

/// Add a warning to any results.
pub(crate) fn warn(r: &mut Results, w: &str) {
    let ws = match r {
        Results::Frame(x) => &mut x.warnings,
        Results::Plane(x) => &mut x.warnings,
        Results::Heat(x) => &mut x.warnings,
        Results::Space(x) => &mut x.warnings,
        Results::Solid(x) => &mut x.warnings,
        Results::SolidHeat(x) => &mut x.warnings,
    };
    if !ws.iter().any(|x| x == w) {
        ws.push(w.into());
    }
}

/// The model's electric problem as a heat conduction one of `analysis` (2D heat, axisymmetric or
/// a 3D solid), with the warnings for what does not act in it.
fn as_heat(m: &Model, es: bool, analysis: Analysis) -> Result<(Model, Vec<String>), String> {
    let mut h = m.clone();
    h.analysis = analysis;
    h.steps.clear();
    for mt in h.materials.iter_mut() {
        mt.k = if es { mt.eps_r } else { mt.sigma };
    }
    let mut warnings = vec![];
    h.supports = m.supports.iter().filter_map(|s| if let SupportKind::Voltage { v } = s.kind { Some(crate::model::Support { kind: SupportKind::Temperature { t: v }, ..s.clone() }) } else { None }).collect();
    if h.supports.is_empty() {
        return Err(format!("Fix a voltage on {} (0 V for ground): without one the voltages have no level to settle at (Loads tab).", if analysis == Analysis::SolidHeat { "a face" } else { "an edge" }));
    }
    h.loads = vec![];
    for l in &m.loads {
        let kind = match (&l.kind, &l.at, es) {
            (LoadKind::Current { .. }, _, false) => l.kind.clone(),
            (LoadKind::Charge { q }, Target::Body, true) => LoadKind::Heat { q: q / EPS0 },
            (LoadKind::Charge { q }, _, true) => LoadKind::Flux { q: q / EPS0 },
            (LoadKind::Current { .. }, _, true) => {
                warnings.push("A current does not act in electrostatics (a current flow step takes it); it was left out.".into());
                continue;
            }
            (LoadKind::Charge { .. }, _, false) => {
                warnings.push("A charge does not act in current flow (an electrostatics step takes it); it was left out.".into());
                continue;
            }
            _ => continue,
        };
        h.loads.push(crate::model::Load { kind, ..l.clone() });
    }
    Ok((h, warnings))
}

/// The heat solver's words for a material without a conductivity, in the step's terms.
fn named(e: String, es: bool) -> String {
    e.replace("heat conduction needs a thermal conductivity above zero", if es { "electrostatics needs a relative permittivity above zero" } else { "current flow needs an electrical conductivity above zero" })
}

/// The two voltage levels of the fixed voltages, if there are exactly two (low, high).
fn levels(m: &Model) -> Option<[f64; 2]> {
    let mut v: Vec<f64> = m.supports.iter().filter_map(|s| if let SupportKind::Voltage { v } = s.kind { Some(v) } else { None }).collect();
    v.sort_by(f64::total_cmp);
    let (lo, hi) = (*v.first()?, *v.last()?);
    let tol = 1e-9 * hi.abs().max(lo.abs()).max(1e-300);
    (hi - lo > tol && v.iter().all(|x| (x - lo).abs() <= tol || (x - hi).abs() <= tol)).then_some([lo, hi])
}

/// The summary: power or energy both ways, and what is between two levels.
fn summary(m: &Model, es: bool, flows: &[Flow], work: [f64; 2]) -> Electric {
    let volt = |id: u32| m.supports.iter().find(|s| s.id == id).and_then(|s| if let SupportKind::Voltage { v } = s.kind { Some(v) } else { None }).unwrap_or(0.0);
    let vi: f64 = flows.iter().map(|f| volt(f.id) * f.q).sum();
    let half = if es { 0.5 } else { 1.0 };
    let between = levels(m).map(|[lo, hi]| {
        let q: f64 = flows.iter().filter(|f| (volt(f.id) - hi).abs() <= 1e-9 * hi.abs().max(lo.abs())).map(|f| f.q).sum();
        let dv = hi - lo;
        [dv, q, if es { q / dv } else { dv / q }]
    });
    Electric { kind: if es { "electrostatic" } else { "current" }, power: half * work[0], boundary: half * (vi + work[1]), between, terminals: vec![] }
}

/// Which mesh an electric step is solved on.
enum On {
    /// Plane (2D heat, plane stress or strain, with the thickness) or axisymmetric.
    Plane(Analysis),
    /// A meshed solid (or an assembly, as one mesh).
    Solid(Box<Model>),
}

fn on(m: &Model, what: &str) -> Result<On, String> {
    Ok(match m.analysis {
        Analysis::Heat | Analysis::Stress | Analysis::Strain => On::Plane(Analysis::Heat),
        Analysis::Axi => {
            crate::plane::check_part(m)?;
            On::Plane(Analysis::Axi)
        }
        Analysis::Solid | Analysis::SolidHeat if !m.parts.is_empty() => On::Solid(Box::new(super::assembly::as_tet(m)?)),
        Analysis::Solid | Analysis::SolidHeat if m.volume.is_some() => On::Solid(Box::new(m.clone())),
        Analysis::Solid | Analysis::SolidHeat => return Err(format!("{what} is solved on meshed solids (tetrahedra and bricks) and assemblies, not yet on a swept solid (a section extruded or revolved): model the solid as a part and mesh it.")),
        _ => return Err(format!("{what} is for parts (2D, axisymmetric) and 3D solids, not frames.")),
    })
}

/// A plane electric solve: the heat results with the voltage's fields, and the conductivity (or
/// permittivity) of each element.
fn plane(m: &Model, es: bool, a: Analysis) -> Result<(HeatResults, Vec<f64>), String> {
    let (h, warnings) = as_heat(m, es, a)?;
    let ms = crate::mesh::mesh(&h)?;
    let mut r = crate::heat::solve_mesh(&h, ms).map_err(|e| named(e, es))?;
    let prop: Vec<f64> = r.mesh.mat.iter().map(|id| h.materials.iter().find(|x| x.id == *id).map_or(0.0, |x| x.k)).collect();
    let scale = if es { EPS0 } else { 1.0 };
    for f in r.supports.iter_mut().chain(r.loads.iter_mut()) {
        f.q *= scale;
    }
    r.work = r.work.map(|w| w * scale);
    r.warnings.retain(|w| !w.starts_with("No heat flows"));
    r.warnings.extend(warnings);
    if r.supports.iter().chain(&r.loads).all(|f| f.q == 0.0) {
        r.warnings.push(format!("No {} flows: every voltage is the same. Fix a second voltage{}.", if es { "field" } else { "current" }, if es { " or add a charge" } else { " or add a current into a face" }));
    }
    Ok((r, prop))
}

/// The plane fields of a voltage: (nodal, per element) with their keys.
fn plane_fields(r: &HeatResults, prop: &[f64], es: bool) -> (Vec<crate::plane::Field>, Vec<crate::plane::Field>) {
    let v = r.field("t").v.clone();
    let g = crate::heat::elem_grads(&r.mesh, &v);
    let centres: Vec<[f64; 2]> = g.iter().map(|e| e.1).collect();
    let s = |k: usize| prop[k];
    // Current: J = σE, |J|, |E|, σ|E|². Electrostatics: E, |E|, |D| = ε₀εᵣ|E|.
    let (keys, nodal, el): (&[&'static str], Vec<[f64; 4]>, Vec<[f64; 4]>) = if es {
        let (n, e) = crate::heat::smooth(&r.mesh, &g, |k, d| { let e = d[0].hypot(d[1]); [d[0], d[1], e, EPS0 * s(k) * e] });
        (&["ex", "ey", "emag", "dmag"], n, e)
    } else {
        let (n, e) = crate::heat::smooth(&r.mesh, &g, |k, d| { let e2 = d[0] * d[0] + d[1] * d[1]; [s(k) * d[0], s(k) * d[1], e2.sqrt(), s(k) * e2] });
        (&["jx", "jy", "emag", "pd"], n, e)
    };
    let mk = |rows: &[[f64; 4]], at: &[[f64; 2]], with_mag: bool| {
        let mut out = vec![];
        for (c, key) in keys.iter().enumerate() {
            out.push(crate::plane::field(key, rows.iter().map(|x| x[c]).collect(), at));
            if c == 1 && with_mag {
                out.push(crate::plane::field("jmag", rows.iter().map(|x| x[0].hypot(x[1])).collect(), at));
            }
        }
        out
    };
    (mk(&nodal, &r.mesh.nodes, !es), mk(&el, &centres, !es))
}

/// A 3D electric solve, its fields (keys and nodal values) and each element's property.
fn solid(t: &Model, es: bool) -> Result<(SolidHeatResults, Vec<f64>), String> {
    let (h, warnings) = as_heat(t, es, Analysis::SolidHeat)?;
    let ms = h.volume.as_deref().ok_or("This 3D solid has no mesh.")?;
    let prop = (0..ms.tets.len()).map(|e| super::tet::material(&h, super::tet::mat_of(ms, e)).map(|x| x.k)).collect::<Result<Vec<f64>, String>>()?;
    let mut r = super::tet::heat_src(&h, None).map_err(|e| named(e, es))?;
    let scale = if es { EPS0 } else { 1.0 };
    for f in r.supports.iter_mut().chain(r.loads.iter_mut()) {
        f.q *= scale;
    }
    r.work = r.work.map(|w| w * scale);
    r.warnings.retain(|w| !w.starts_with("No heat flows"));
    r.warnings.extend(warnings);
    Ok((r, prop))
}

fn solid_fields(t: &Model, v: &[f64], prop: &[f64], es: bool) -> (Vec<&'static str>, Vec<Vec<f64>>) {
    let ms = t.volume.as_deref().expect("a mesh");
    let g = super::tet::elem_grads(ms, v);
    let s = |k: usize| prop[k];
    let norm = |d: [f64; 3]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if es {
        let (n, _) = super::tet::smooth3(ms, &g, |k, d| [d[0], d[1], d[2], norm(d), EPS0 * s(k) * norm(d)]);
        (vec!["v", "ex", "ey", "ez", "emag", "dmag"], std::iter::once(v.to_vec()).chain((0..5).map(|c| n.iter().map(|x| x[c]).collect())).collect())
    } else {
        let (n, _) = super::tet::smooth3(ms, &g, |k, d| [s(k) * d[0], s(k) * d[1], s(k) * d[2], s(k) * norm(d), norm(d), s(k) * norm(d).powi(2)]);
        (vec!["v", "jx", "jy", "jz", "jmag", "emag", "pd"], std::iter::once(v.to_vec()).chain((0..6).map(|c| n.iter().map(|x| x[c]).collect())).collect())
    }
}

/// The Joule heat σ|∇V|² at each element's nodes (W/m³).
fn joule_plane(r: &HeatResults, prop: &[f64]) -> Vec<Vec<f64>> {
    crate::heat::elem_grads(&r.mesh, &r.field("t").v).iter().enumerate().map(|(k, (_, _, at))| at.iter().map(|d| prop[k] * (d[0] * d[0] + d[1] * d[1])).collect()).collect()
}

fn joule_solid(t: &Model, v: &[f64], prop: &[f64]) -> Vec<Vec<f64>> {
    super::tet::elem_grads(t.volume.as_deref().expect("a mesh"), v).iter().enumerate().map(|(k, (_, at))| at.iter().map(|d| prop[k] * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2])).collect()).collect()
}

/// The model's heat problem alone (fixed temperatures, fluxes, convection, heat made).
fn heat_only(m: &Model, analysis: Analysis) -> Model {
    let mut h = m.clone();
    h.analysis = analysis;
    h.steps.clear();
    h.supports.retain(|s| matches!(s.kind, SupportKind::Temperature { .. }));
    h.loads.retain(|l| matches!(l.kind, LoadKind::Flux { .. } | LoadKind::Convection { .. } | LoadKind::Heat { .. }));
    h
}

/// Current flow or electrostatics on the model (its load already chosen and scaled).
pub fn solve(m: &Model, kind: StepKind) -> Result<Results, String> {
    let es = kind == StepKind::Electrostatic;
    let what = if es { "Electrostatics" } else { "Current flow" };
    crate::model::refuse_repairs(m)?;
    match on(m, what)? {
        On::Plane(a) => {
            let (mut r, prop) = plane(m, es, a)?;
            let (fields, elem) = plane_fields(&r, &prop, es);
            let mut v = r.field("t").clone();
            v.key = "v";
            r.elec = Some(Box::new(summary(m, es, &r.supports.iter().chain(&r.loads).cloned().collect::<Vec<_>>(), r.work)));
            r.fields = std::iter::once(v).chain(fields).collect();
            r.elem = elem;
            Ok(Results::Heat(r))
        }
        On::Solid(t) => {
            let (mut r, prop) = solid(&t, es)?;
            let v = r.volume.v[0].clone();
            let (keys, all) = solid_fields(&t, &v, &prop, es);
            let ms = t.volume.as_deref().expect("a mesh");
            let (surface, fields, volume) = super::tet::fields3(ms, &keys, all);
            (r.surface, r.fields, r.volume) = (surface, fields, volume);
            r.elec = Some(Box::new(summary(&t, es, &r.supports.iter().chain(&r.loads).cloned().collect::<Vec<_>>(), r.work)));
            Ok(Results::SolidHeat(r))
        }
    }
}

/// Joule heating (one way) on the model: current flow, its heat made in steady heat conduction,
/// and in a part or solid in stress the thermal stress. `id` names the Joule heat in the heat
/// balance (the step's id).
pub fn joule(m: &Model, id: u32) -> Result<Results, String> {
    crate::model::refuse_repairs(m)?;
    let need_t = |h: &Model| {
        let ok = h.supports.iter().any(|s| matches!(s.kind, SupportKind::Temperature { .. })) || h.loads.iter().any(|l| matches!(l.kind, LoadKind::Convection { h, .. } if h > 0.0));
        if ok { Ok(()) } else { Err("Joule heating: fix a temperature or add convection to a fluid as well, so the heat made has somewhere to go (Loads tab).".to_string()) }
    };
    let mech = |x: &Model| strip(x).unwrap_or_else(|| x.clone());
    match on(m, "Joule heating")? {
        On::Plane(a) => {
            let (cur, prop) = plane(m, false, a)?;
            let src = joule_plane(&cur, &prop);
            let hm = heat_only(m, a);
            need_t(&hm)?;
            let mut hr = crate::heat::solve_src(&hm, cur.mesh.clone(), Some((id, &src)))?;
            let mut el = summary(m, false, &cur.supports.iter().chain(&cur.loads).cloned().collect::<Vec<_>>(), cur.work);
            el.terminals = cur.supports.clone();
            if matches!(m.analysis, Analysis::Heat) {
                let (fields, elem) = plane_fields(&cur, &prop, false);
                let mut v = cur.field("t").clone();
                v.key = "v";
                hr.fields.push(v);
                hr.fields.extend(fields);
                hr.elem.extend(elem);
                hr.warnings.extend(cur.warnings);
                hr.elec = Some(Box::new(el));
                return Ok(Results::Heat(hr));
            }
            let temps = hr.field("t").v.clone();
            let mut r = crate::plane::solve_temps(&mech(m), cur.mesh, &temps)?;
            r.warnings.extend(cur.warnings);
            r.warnings.extend(hr.warnings);
            Ok(Results::Plane(r))
        }
        On::Solid(t) => {
            let (cur, prop) = solid(&t, false)?;
            let v = cur.volume.v[0].clone();
            let src = joule_solid(&t, &v, &prop);
            let hm = heat_only(&t, Analysis::SolidHeat);
            need_t(&hm)?;
            let mut hr = super::tet::heat_src(&hm, Some((id, &src)))?;
            let mut el = summary(&t, false, &cur.supports.iter().chain(&cur.loads).cloned().collect::<Vec<_>>(), cur.work);
            el.terminals = cur.supports.clone();
            if m.analysis == Analysis::SolidHeat {
                let (keys, all) = solid_fields(&t, &v, &prop, false);
                let mut k: Vec<&'static str> = vec!["t", "qx", "qy", "qz", "qmag"];
                k.extend(keys);
                let mut a = std::mem::take(&mut hr.volume.v);
                a.extend(all);
                let (surface, fields, volume) = super::tet::fields3(t.volume.as_deref().expect("a mesh"), &k, a);
                (hr.surface, hr.fields, hr.volume) = (surface, fields, volume);
                hr.warnings.extend(cur.warnings);
                hr.elec = Some(Box::new(el));
                return Ok(Results::SolidHeat(hr));
            }
            let temps = hr.volume.v[0].clone();
            let mut r = super::tet::solve_temps(&mech(&t), &temps)?;
            r.warnings.extend(cur.warnings);
            r.warnings.extend(hr.warnings);
            Ok(Results::Solid(r))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Step, Support};

    fn with(id: &str, kind: StepKind) -> Model {
        let mut m = crate::examples::get(id).unwrap();
        m.steps.clear();
        m.next += 1;
        m.steps.push(Step { id: m.next - 1, name: "Electric".into(), kind, ..Default::default() });
        m
    }

    /// 0.11.13: the bus bar example: its current balances, its resistance and heat as the
    /// closed forms near enough (the holes take a little of the section), its temperatures above
    /// the terminals', and the electric items left out (with a word) of any other solve.
    #[test]
    fn the_bus_bar_carries_its_current_and_warms() {
        let m = crate::examples::get("busbar").unwrap();
        let Ok(Results::Heat(r)) = crate::solve_for(&m, None) else { panic!("busbar") };
        let e = r.elec.as_deref().unwrap();
        assert!(r.imbalance < 1e-9 && r.warnings.is_empty(), "{:?}", r.warnings);
        let r0 = 0.3 / (58e6 * 0.04 * 0.01);
        assert!(e.power > 2000.0f64.powi(2) * r0 && e.power < 1.2 * 2000.0f64.powi(2) * r0, "{}", e.power);
        assert!((e.boundary / e.power - 1.0).abs() < 1e-9 && e.terminals.len() == 1 && (e.terminals[0].q + 2000.0).abs() < 1e-6);
        assert!(r.field("t").max > 313.2 && r.field("t").min > 298.15 && r.fields.iter().any(|f| f.key == "jmag") && r.fields.iter().any(|f| f.key == "v"));
        // Current flow alone on the same model: the voltage, the field and the current.
        let Ok(Results::Heat(c)) = crate::solve_for(&with("busbar", StepKind::Current), None) else { panic!("current") };
        assert!(c.elec.as_deref().is_some_and(|e| e.kind == "current") && c.field("jmag").max > 2000.0 / (0.04 * 0.01));
        // A steady heat solve leaves the voltages and the current out, and says so.
        let mut steady = m.clone();
        steady.steps.clear();
        let Ok(Results::Heat(h)) = crate::solve_for(&steady, None) else { panic!("steady") };
        assert!(h.warnings.iter().any(|w| w == LEFT_OUT) && h.elec.is_none(), "{:?}", h.warnings);
    }

    /// What each electric step refuses, with the reason.
    #[test]
    fn electric_steps_say_why_not() {
        let err = |m: &Model| crate::solve_for(m, None).unwrap_err();
        // No fixed voltage; no conductivity; a frame; a swept solid; a second step.
        let mut m = with("busbar", StepKind::Current);
        m.supports.retain(|s| !matches!(s.kind, SupportKind::Voltage { .. }));
        assert!(err(&m).contains("Fix a voltage on an edge"));
        let mut m = with("busbar", StepKind::Current);
        m.materials[0].sigma = 0.0;
        assert!(err(&m).contains("current flow needs an electrical conductivity above zero"), "{}", err(&m));
        let m = with("busbar", StepKind::Electrostatic);
        assert!(err(&m).contains("electrostatics needs a relative permittivity above zero"), "{}", err(&m));
        assert!(err(&with("portal", StepKind::Current)).contains("not frames"));
        assert!(err(&with("bracket3d", StepKind::Joule)).contains("not yet on a swept solid"));
        let mut m = with("busbar", StepKind::Joule);
        let mut st = m.steps[0].clone();
        st.id = m.next;
        m.next += 1;
        m.steps.push(st);
        assert!(err(&m).contains("stands on its own"));
        // Joule heating with nowhere for the heat to go.
        let mut m = with("busbar", StepKind::Joule);
        m.supports.retain(|s| !matches!(s.kind, SupportKind::Temperature { .. }));
        m.loads.retain(|l| !matches!(l.kind, LoadKind::Convection { .. }));
        assert!(err(&m).contains("so the heat made has somewhere to go"));
        // A current in electrostatics is left out with a word; a voltage and a temperature share an edge.
        let mut m = with("busbar", StepKind::Electrostatic);
        m.materials[0].eps_r = 1.0;
        m.supports.push(Support { id: m.next, at: Target::Edge { shape: m.shapes[0].id, edge: 3 }, kind: SupportKind::Voltage { v: 10.0 } });
        m.next += 1;
        let Ok(Results::Heat(r)) = crate::solve_for(&m, None) else { panic!("electrostatic") };
        assert!(r.warnings.iter().any(|w| w.contains("A current does not act in electrostatics")) && r.elec.as_deref().unwrap().between.is_some());
        let mut d = crate::doc::Doc::new(crate::examples::get("busbar").unwrap());
        let n = d.m.supports.len();
        d.apply(crate::doc::Op::Add { item: crate::doc::Item::Support(Support { id: 0, at: Target::Edge { shape: d.m.shapes[0].id, edge: 3 }, kind: SupportKind::Voltage { v: 1.0 } }) }).unwrap();
        assert_eq!(d.m.supports.len(), n + 1, "a voltage beside the end's temperature");
    }

    /// Joule heating in 3D stress (a meshed solid): a current through the elbow from end to end
    /// warms it above its held outside, the temperatures drive the stress, and the electric items
    /// do not reach the stress solve.
    #[test]
    fn joule_heating_drives_the_stress_of_a_meshed_solid() {
        let mut m = crate::examples::get("elbow").unwrap();
        let vol = m.volume.as_ref().unwrap();
        let (e0, e1) = (vol.face_where(|p| p[1].abs() < 1e-9).unwrap(), vol.face_where(|p| p[0].abs() < 1e-9).unwrap());
        let outside = vol.face_where(|p| ((p[0].hypot(p[1]) - 0.3).hypot(p[2]) - 0.06).abs() < 1e-6).unwrap();
        m.materials[0].sigma = 1.0e6;
        m.t_ref = 293.15;
        let mut add = |at: u32, kind: SupportKind| {
            m.supports.push(Support { id: m.next, at: Target::Face { face: at }, kind });
            m.next += 1;
        };
        add(e0, SupportKind::Voltage { v: 0.1 });
        add(e1, SupportKind::Voltage { v: 0.0 });
        add(outside, SupportKind::Temperature { t: 293.15 });
        m.steps.push(Step { id: m.next, name: "Joule".into(), kind: StepKind::Joule, ..Default::default() });
        m.next += 1;
        let r = crate::solve_for(&m, None);
        let Ok(Results::Solid(r)) = r else { panic!("{:?}", r.err()) };
        assert!(r.imbalance < 1e-6 && r.field("t").max > 293.2 && r.field("vm").max > 0.0 && r.warnings.is_empty(), "{:?}", r.warnings);
        // The same as a 3D heat model: temperatures, the voltage and the current, and the heat balance.
        m.analysis = Analysis::SolidHeat;
        m.supports.retain(|s| !matches!(s.kind, SupportKind::Fixed | SupportKind::Symmetry | SupportKind::Pinned));
        m.loads.clear();
        let Ok(Results::SolidHeat(h)) = crate::solve_for(&m, None) else { panic!("3D heat") };
        assert!(h.imbalance < 1e-9 && ["t", "v", "jmag", "pd"].iter().all(|k| h.fields.iter().any(|f| f.key == *k)) && h.volume.v.len() == h.fields.len(), "{:?}", h.warnings);
        assert!((h.field("t").max - r.field("t").max).abs() < 1e-9 * h.field("t").max);
    }
}
