//! Profiles for the features from a sketch's regions: each piece tagged "side:<curve>" by the
//! name the sketch gives its curve (with ".k" when one curve gives a region several pieces), and
//! a loop that is one round curve cut in pieces made one closed piece again, so a round hole is
//! one face with a seam, as the window names it.

use crate::basics::Frame;
use crate::brep::build::{Profile, ProfilePiece};
use crate::brep::CurveGeom;
use crate::curve::{Circle, Ellipse};
use crate::sketch::Region;
use std::f64::consts::PI;

/// The profile of region `r` of a sketch on `frame`; `name(k)` is curve k's name.
pub fn region_profile(frame: &Frame, r: &Region, name: &dyn Fn(usize) -> String) -> Result<Profile, String> {
    let mut p = Profile::from_region(frame, r)?;
    let mut count: std::collections::HashMap<usize, usize> = Default::default();
    for q in r.loops.iter().flatten() {
        *count.entry(q.curve).or_default() += 1;
    }
    for (lp, rl) in p.loops.iter_mut().zip(&r.loops) {
        let one = rl.iter().all(|x| x.curve == rl[0].curve);
        let whole = match lp.first().map(|q| &q.curve) {
            Some(CurveGeom::Circle(c)) if one => Some(CurveGeom::Circle(Circle { t1: c.t0 + 2.0 * PI, ..*c })),
            Some(CurveGeom::Ellipse(c)) if one => Some(CurveGeom::Ellipse(Ellipse { t1: c.t0 + 2.0 * PI, ..*c })),
            _ => None,
        };
        if let Some(c) = whole {
            *lp = vec![ProfilePiece { curve: c, tag: format!("side:{}", name(rl[0].curve)) }];
            continue;
        }
        let mut k: std::collections::HashMap<usize, usize> = Default::default();
        for (q, x) in lp.iter_mut().zip(rl) {
            q.tag = if count[&x.curve] > 1 {
                let i = k.entry(x.curve).or_default();
                *i += 1;
                format!("side:{}.{}", name(x.curve), *i - 1)
            } else {
                format!("side:{}", name(x.curve))
            };
        }
    }
    Ok(p)
}
