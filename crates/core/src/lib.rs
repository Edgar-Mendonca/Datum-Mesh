//! Datum Mesh engine: the model and its edits, sections, meshing, finite elements, the solver,
//! results and the verification benchmarks. Pure Rust; the window only shows what this computes.

// Numerical code reads best with index loops and explicit NaN-rejecting comparisons.
#![allow(clippy::needless_range_loop, clippy::too_many_arguments, clippy::type_complexity, clippy::neg_cmp_op_on_partial_ord)]

pub mod bench;
#[cfg(test)]
mod ccx;
pub mod doc;
pub mod dxf;
pub mod engine;
pub mod examples;
pub mod jobs;
pub mod export;
pub mod frames;
pub mod link;
mod hardening;
pub mod model;
pub mod progress;
pub mod sets;
pub mod sketch;
pub mod solids;
pub mod steps;
pub mod wire;

// The modules' files by their old names, so every path that worked before still does.
pub use engine::{cases, modal, sparse};
pub use frames::{frame, sections, space, steel};
pub(crate) use frames::release;
pub use solids::{heat, materials, mesh, plane, solid};

use serde::Serialize;

/// The results of any analysis, tagged by kind for the window.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Results {
    Frame(frame::FrameResults),
    Plane(plane::PlaneResults),
    Heat(heat::HeatResults),
    Space(space::SpaceResults),
    Solid(solid::SolidResults),
    /// 3D heat conduction (0.3.4).
    SolidHeat(solid::SolidHeatResults),
}

/// Natural frequencies of a frame or a part (0.2.2), or a frame's buckling (0.2.3), tagged by
/// kind for the window.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
// One per solve, sent straight to the window: its size does not matter (0.10.3: a mesh's
// statistics made the part variant bigger).
#[allow(clippy::large_enum_variant)]
pub enum Modes {
    Frame(frame::FrameModes),
    Plane(plane::PartModes),
    Buckle(frame::FrameBuckling),
    /// 3D frames (0.2.6): natural frequencies, and buckling.
    Space(space::SpaceModes),
    Buckle3(space::SpaceBuckling),
    /// 3D solids (0.3.4).
    Solid(solid::SolidModes),
}

/// 0.11.1: reference points and springs are solved on meshed solids only; sets on frames are
/// turned into what they hold.
fn prepared(m: &model::Model) -> Result<std::borrow::Cow<'_, model::Model>, String> {
    model::refuse_repairs(m)?;
    if !m.refs.is_empty() && (m.volume.is_none() || !m.parts.is_empty()) {
        return Err("Reference points, springs and point masses act on meshed solids: mesh the solid (step 4) first.".into());
    }
    sets::refuse_empty(m)?;
    // 0.11.13: fixed voltages, currents and charges act only in an electric step.
    Ok(match (solids::electric::strip(m), sets::expand(m)) {
        (Some(x), _) => std::borrow::Cow::Owned(sets::expand(&x).unwrap_or(x)),
        (None, Some(x)) => std::borrow::Cow::Owned(x),
        (None, None) => std::borrow::Cow::Borrowed(m),
    })
}

/// 0.11.3: thermal loads on a 3D solid in stress were left out with a warning; the solve refused
/// them until thermal stress in 3D. 0.11.10: meshed solids (tetrahedra and bricks, and
/// assemblies) solve it; a swept solid (a section extruded or revolved, wedge elements) still
/// refuses it.
pub(crate) fn refuse_thermal_on_solids(m: &model::Model) -> Result<(), String> {
    use model::{LoadKind, SupportKind};
    if m.analysis != model::Analysis::Solid || m.volume.is_some() || !m.parts.is_empty() {
        return Ok(());
    }
    let mut items: Vec<String> = m.supports.iter().filter(|s| matches!(s.kind, SupportKind::Temperature { .. })).map(|s| format!("support {} (a temperature)", s.id)).collect();
    items.extend(m.loads.iter().filter_map(|l| {
        let what = match l.kind {
            LoadKind::Warming { .. } => "a temperature change",
            LoadKind::Convection { .. } => "convection",
            LoadKind::Flux { .. } => "a heat flux",
            LoadKind::Heat { .. } => "heat generation",
            _ => return None,
        };
        Some(format!("load {} ({what})", l.id))
    }));
    if items.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Thermal stress is solved on meshed solids (tetrahedra and bricks) and assemblies, not on a swept solid (a section extruded or revolved, not yet built for it), so a solve with {} would leave {} out: model the solid as a part and mesh it, delete {}, or solve the temperatures as a 3D solid in heat conduction.",
        items.join(", "),
        if items.len() == 1 { "it" } else { "them" },
        if items.len() == 1 { "it" } else { "them" }
    ))
}

/// The lowest `count` natural frequencies and mode shapes of the model.
pub fn modes(m: &model::Model, count: usize) -> Result<Modes, String> {
    let asked = count;
    let count = count.clamp(1, MOST_MODES);
    let m = &*prepared(m)?;
    solids::elastic::refuse_orthotropic(m)?;
    let r = match m.analysis {
        model::Analysis::Frame => frame::modes(m, count).map(Modes::Frame),
        model::Analysis::Space => space::modes(m, count).map(Modes::Space),
        model::Analysis::Solid if !m.parts.is_empty() => solids::assembly::modes(m, count).map(Modes::Solid),
        model::Analysis::Solid if m.volume.is_some() => solids::tet::modes(m, count).map(Modes::Solid),
        model::Analysis::Solid => solid::modes(m, count).map(Modes::Solid),
        model::Analysis::SolidHeat => Err("Natural frequencies are for 3D solids in stress, not heat conduction.".into()),
        model::Analysis::Heat => Err("Natural frequencies are for frames and for parts in stress (plane stress, plane strain or axisymmetric), not heat conduction.".into()),
        _ => plane::modes(m, count).map(Modes::Plane),
    }?;
    Ok(r.counted(asked))
}

/// The lowest `count` buckling load factors of a frame, plane (0.2.3) or 3D (0.2.6): every load
/// times λ buckles it.
pub fn buckling(m: &model::Model, count: usize) -> Result<Modes, String> {
    let asked = count;
    let count = count.clamp(1, MOST_MODES);
    let m = &*prepared(m)?;
    solids::elastic::refuse_orthotropic(m)?;
    let r = match m.analysis {
        model::Analysis::Frame => frame::buckling(m, count).map(Modes::Buckle),
        model::Analysis::Space => space::buckling(m, count).map(Modes::Buckle3),
        _ => Err("Buckling is for frames and trusses in this release; parts come later.".into()),
    }?;
    Ok(r.counted(asked))
}

/// The most modes or buckling shapes one solve finds.
pub const MOST_MODES: usize = 30;

impl Modes {
    /// How many shapes were found, and the result's warnings.
    fn found(&mut self) -> (usize, &mut Vec<String>) {
        match self {
            Modes::Frame(x) => (x.modes.len(), &mut x.warnings),
            Modes::Plane(x) => (x.modes.len(), &mut x.warnings),
            Modes::Buckle(x) => (x.modes.len(), &mut x.warnings),
            Modes::Space(x) => (x.modes.len(), &mut x.warnings),
            Modes::Buckle3(x) => (x.modes.len(), &mut x.warnings),
            Modes::Solid(x) => (x.modes.len(), &mut x.warnings),
        }
    }

    /// 0.11.6: the count asked for was clamped to 1–30 and the solvers return fewer shapes than
    /// asked when the model has fewer ways to move; both now say so instead of passing quietly.
    fn counted(mut self, asked: usize) -> Self {
        let buckle = matches!(self, Modes::Buckle(_) | Modes::Buckle3(_));
        let (n, warn) = self.found();
        let what = if buckle { "buckling shapes" } else { "natural frequencies" };
        if asked == 0 {
            warn.push(format!("No {what} were asked for; the lowest is given."));
        } else if asked > MOST_MODES {
            warn.push(format!("{asked} {what} were asked for; at most {MOST_MODES} are found in one solve, so {n} are given."));
        } else if n < asked && !buckle {
            warn.push(format!("{asked} natural frequencies were asked for; the model has only {n} ways to move that carry mass, so {n} are given."));
        } else if n < asked && n > 0 {
            warn.push(format!("{asked} buckling shapes were asked for; {n} were found under these loads."));
        }
        self
    }
}

/// Solve one load case or combination (0.3.3; None: every load as it is).
pub fn solve_for(m: &model::Model, which: Option<cases::Which>) -> Result<Results, String> {
    let r = steps::run(m, which);
    // The factor's memory kept between the solves of one analysis is handed back (0.11.0).
    engine::chol::release();
    r
}

/// Buckling under one load case or combination (0.3.3).
pub fn buckling_for(m: &model::Model, count: usize, which: Option<cases::Which>) -> Result<Modes, String> {
    buckling(&cases::select(m, which)?, count)
}

/// Solve the model as its analysis says: frames, plane stress or strain, or heat conduction.
pub fn solve(m: &model::Model) -> Result<Results, String> {
    refuse_thermal_on_solids(m)?;
    solids::elastic::refuse_orthotropic(m)?;
    let m = &*prepared(m)?;
    match m.analysis {
        model::Analysis::Frame if m.members.iter().any(|b| b.only != model::Only::Both) => frames::only::frame(m).map(Results::Frame),
        model::Analysis::Frame => frame::solve(m).map(Results::Frame),
        model::Analysis::Space if m.members.iter().any(|b| b.only != model::Only::Both) => frames::only::space(m).map(Results::Space),
        model::Analysis::Stress | model::Analysis::Strain | model::Analysis::Axi => plane::solve(m).map(Results::Plane),
        model::Analysis::Heat => heat::solve(m).map(Results::Heat),
        model::Analysis::Space => space::solve(m).map(Results::Space),
        model::Analysis::Solid if !m.parts.is_empty() => solids::assembly::solve_with(m, None).map(Results::Solid),
        model::Analysis::Solid if m.volume.is_some() => solids::tet::solve(m).map(Results::Solid),
        model::Analysis::Solid => solid::solve(m).map(Results::Solid),
        model::Analysis::SolidHeat if !m.parts.is_empty() => solids::assembly::heat(m).map(Results::SolidHeat),
        model::Analysis::SolidHeat if m.volume.is_some() => solids::tet::heat(m).map(Results::SolidHeat),
        model::Analysis::SolidHeat => solid::heat(m).map(Results::SolidHeat),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_mode_count_that_was_cut_says_so() {
        use crate::Modes;
        // 0.11.6: more than 30 asked for, or more than the model has, came back fewer with no word.
        let portal = crate::examples::get("portal").unwrap();
        let mut r = crate::modes(&portal, 40).unwrap();
        let (n, w) = r.found();
        assert_eq!(n, crate::MOST_MODES);
        assert!(w.iter().any(|x| x.contains("40 natural frequencies were asked for; at most 30")), "{w:?}");
        let mut r = crate::modes(&portal, 3).unwrap();
        let (n, w) = r.found();
        assert_eq!(n, 3);
        assert!(!w.iter().any(|x| x.contains("asked for")), "{w:?}");
        // A truss of few joints has fewer ways to move than 30.
        let truss = crate::examples::get("truss").unwrap();
        let mut r = crate::modes(&truss, 30).unwrap();
        let (n, w) = r.found();
        assert!(n < 30, "{n}");
        assert!(w.iter().any(|x| x.contains(&format!("the model has only {n} ways to move that carry mass"))), "{w:?}");
        // 0.11.7: thirty shapes of the portal failed ("a matrix that should be positive is not").
        let mut r = crate::buckling(&portal, 30).unwrap();
        let (n, _) = r.found();
        let Modes::Buckle(b) = &r else { panic!("a frame's buckling") };
        assert!(n >= 1 && b.residuals.iter().all(|x| *x < 1e-6), "{n} {:?}", b.residuals);
        let low = crate::buckling(&portal, 1).unwrap();
        let Modes::Buckle(b1) = &low else { panic!() };
        assert!((b.modes[0].lambda - b1.modes[0].lambda).abs() <= 1e-8 * b1.modes[0].lambda, "the lowest factor is the same however many are asked for");
        let mut r = crate::buckling(&portal, 0).unwrap();
        let (n, w) = r.found();
        assert_eq!(n, 1);
        assert!(w.iter().any(|x| x.contains("No buckling shapes were asked for; the lowest is given")), "{w:?}");
    }

    #[test]
    fn every_example_solves_and_balances() {
        // The crushed tube (0.10.7) is solved in time and checked in benchmark 42, with its own warnings.
        for e in crate::examples::list().into_iter().filter(|e| !e.id.starts_with("blank") && e.id != "crushtube" && e.id != "rubberpipe") {
            let m = crate::examples::get(e.id).unwrap();
            let r = crate::solve_for(&m, None).unwrap_or_else(|x| panic!("{}: {x}", e.id));
            let (imb, warnings) = match &r {
                crate::Results::Frame(r) => (r.imbalance, &r.warnings),
                crate::Results::Plane(r) => (r.imbalance, &r.warnings),
                crate::Results::Heat(r) => (r.imbalance, &r.warnings),
                crate::Results::Space(r) => (r.imbalance, &r.warnings),
                crate::Results::Solid(r) => (r.imbalance, &r.warnings),
                crate::Results::SolidHeat(r) => (r.imbalance, &r.warnings),
            };
            assert!(imb < 1e-6, "{}: imbalance {imb:e}", e.id);
            assert!(warnings.is_empty(), "{}: {warnings:?}", e.id);
        }
    }

    /// 0.11.3: a temperature change on a 3D solid in stress was left out with only a warning;
    /// the solve refused it, naming it. 0.11.10: a meshed solid solves it (benchmark 55); a swept
    /// solid still refuses it, naming it.
    #[test]
    fn thermal_loads_on_a_3d_solid_in_stress_are_refused_not_dropped() {
        use crate::model::{Load, LoadKind, Target};
        for id in ["bracket3d", "elbow"] {
            let mut m = crate::examples::get(id).unwrap();
            let lid = m.next;
            m.next += 1;
            m.loads.push(Load { case: 0, id: lid, at: Target::Body, kind: LoadKind::Warming { dt: 50.0 } });
            assert!(m.check().is_ok(), "{id}");
            if id == "elbow" {
                let Ok(crate::Results::Solid(r)) = crate::solve_for(&m, None) else { panic!("{id}") };
                assert!(r.imbalance < 1e-6 && r.field("vm").max > 1e6 && r.warnings.is_empty(), "{id}: {} {:?}", r.imbalance, r.warnings);
                continue;
            }
            let e = crate::solve_for(&m, None).unwrap_err();
            assert!(e.contains(&format!("load {lid} (a temperature change)")) && e.contains("not on a swept solid"), "{id}: {e}");
            assert!(crate::solve(&m).is_err(), "{id}");
        }
        // A 2D part still solves its thermal stress.
        assert!(crate::solve_for(&crate::examples::get("hotplate").unwrap(), None).is_ok());
    }

    /// 0.11.3: solves that never measure ‖Ku − f‖ / ‖f‖ (elastic-plastic, explicit)
    /// reported 0, shown as if exact; they say None now, and the linear solves keep their number.
    #[test]
    fn a_residual_not_measured_is_none_not_zero() {
        let stats = |id: &str| match crate::solve_for(&crate::examples::get(id).unwrap(), None).unwrap() {
            crate::Results::Plane(r) => r.stats,
            crate::Results::Solid(r) => r.stats,
            _ => unreachable!(),
        };
        assert!(stats("tube").residual.is_none() && stats("yield3d").residual.is_none());
        assert!(stats("bracket").residual.is_some_and(|r| r < 1e-8) && stats("elbow").residual.is_some_and(|r| r < 1e-8));
    }

    #[test]
    fn every_example_vibrates_with_rising_frequencies() {
        for e in crate::examples::list().into_iter().filter(|e| !e.id.starts_with("blank") && e.id != "crushtube" && !matches!(e.analysis, crate::model::Analysis::Heat | crate::model::Analysis::SolidHeat)) {
            let m = crate::examples::get(e.id).unwrap();
            if m.volume.is_some() {
                // Imported meshes (0.5.6): the tetrahedra's own frequencies, rising.
                let Ok(crate::Modes::Solid(r)) = crate::modes(&m, 4) else { panic!("{}: modes", e.id) };
                assert!(r.modes.windows(2).all(|w| w[1].f >= w[0].f * (1.0 - 1e-9)) && r.modes[0].f > 0.0, "{}", e.id);
                continue;
            }
            let r = crate::modes(&m, 4).unwrap_or_else(|x| panic!("{}: {x}", e.id));
            let f: Vec<f64> = match &r { crate::Modes::Frame(x) => x.modes.iter().map(|m| m.f).collect(), crate::Modes::Plane(x) => x.modes.iter().map(|m| m.f).collect(), crate::Modes::Space(x) => x.modes.iter().map(|m| m.f).collect(), crate::Modes::Solid(x) => x.modes.iter().map(|m| m.f).collect(), crate::Modes::Buckle(_) | crate::Modes::Buckle3(_) => unreachable!() };
            assert_eq!(f.len(), 4, "{}", e.id);
            assert!(f[0] > 0.0 && f.windows(2).all(|w| w[1] >= w[0] * (1.0 - 1e-9)), "{}: {f:?}", e.id);
        }
        // A heat model has no frequencies, and says why.
        assert!(crate::modes(&crate::examples::get("fin").unwrap(), 3).unwrap_err().contains("heat"));
    }

    #[test]
    fn the_frame_examples_buckle_with_rising_factors() {
        for id in ["portal", "truss"] {
            let Ok(crate::Modes::Buckle(b)) = crate::buckling(&crate::examples::get(id).unwrap(), 3) else { panic!("{id}") };
            let all: Vec<f64> = b.modes.iter().map(|x| x.lambda).chain(b.bars.iter().map(|x| x.lambda)).collect();
            assert!(!all.is_empty() && all.iter().all(|l| *l > 0.0 && l.is_finite()), "{id}: {all:?}");
            assert!(b.modes.windows(2).all(|w| w[1].lambda >= w[0].lambda * (1.0 - 1e-9)), "{id}");
        }
        assert!(crate::buckling(&crate::examples::get("bracket").unwrap(), 3).unwrap_err().contains("frames"));
        // The 3D platform buckles too, with positive rising factors.
        let Ok(crate::Modes::Buckle3(b)) = crate::buckling(&crate::examples::get("platform").unwrap(), 3) else { panic!("platform") };
        assert!(!b.modes.is_empty() && b.modes.iter().all(|x| x.lambda > 0.0) && b.modes.windows(2).all(|w| w[1].lambda >= w[0].lambda * (1.0 - 1e-9)));
    }

    #[test]
    fn the_examples_agree_with_hand_checks() {
        // L-bracket: bending in the horizontal leg just past the fillet (x = 30 mm): 1.5 kN × 70 mm
        // over Z = t h²/6 = 10 × 20² / 6 mm³ is 158 MPa; the fillet raises the peak above that.
        let Ok(crate::Results::Plane(r)) = crate::solve(&crate::examples::get("bracket").unwrap()) else { panic!() };
        let vm = r.field("vm").max;
        assert!(vm > 158e6 && vm < 400e6, "bracket peak {vm:e}");
        // Lifting lug: 60 kN through a 120 × 20 mm base is 25 MPa on average.
        let Ok(crate::Results::Plane(r)) = crate::solve(&crate::examples::get("lug").unwrap()) else { panic!() };
        let fy: f64 = r.reactions.iter().map(|x| x.fy).sum();
        assert!((fy + 60e3).abs() < 1e-6 * 60e3, "{fy}");
        // Through the hole's centre the net section is (120 − 40) × 20 mm: 37.5 MPa on average;
        // the pin's bearing raises the peak well above that, but not to yield (355 MPa).
        let vm = r.field("vm").max;
        assert!(vm > 37.5e6 && vm < 355e6, "lug peak {vm:e}");
        // Heated plate: temperatures between the wall (20 °C) and the hot edge (220 °C); the stress
        // is below EαΔT = 504 MPa (the stress if the whole 200 K rise were held back) but not zero.
        let Ok(crate::Results::Plane(r)) = crate::solve(&crate::examples::get("hotplate").unwrap()) else { panic!() };
        let t = r.field("t");
        assert!((t.min - 293.15).abs() < 1e-6 && (t.max - 493.15).abs() < 1e-6, "{} {}", t.min, t.max);
        let vm = r.field("vm").max;
        assert!(vm > 10e6 && vm < 504e6, "hot plate peak {vm:e}");
        // Pressure vessel: halfway along the cylinder the hoop stress is close to the membrane value
        // pr/t at the mid radius (2 MPa × 105 mm / 10 mm = 21 MPa); the axial forces balance.
        let Ok(crate::Results::Plane(r)) = crate::solve(&crate::examples::get("vessel").unwrap()) else { panic!() };
        let mid = r.mesh.nodes.iter().enumerate().filter(|(_, p)| (p[1] - 0.1).abs() < 0.01).map(|(i, _)| r.field("sz").v[i]).collect::<Vec<_>>();
        let avg = mid.iter().sum::<f64>() / mid.len() as f64;
        assert!((avg - 21e6).abs() < 0.05 * 21e6, "vessel hoop {avg:e}");
        assert!(r.imbalance < 1e-6);
        // Heat sink: every temperature between the air (25 °C) and the base (80 °C).
        let Ok(crate::Results::Heat(h)) = crate::solve(&crate::examples::get("fin").unwrap()) else { panic!() };
        let t = h.field("t");
        assert!(t.min > 298.15 && t.max <= 353.15 + 1e-9, "{} {}", t.min, t.max);
    }
}
