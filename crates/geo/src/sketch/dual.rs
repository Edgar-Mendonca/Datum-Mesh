//! Numbers that carry one derivative (forward-mode automatic differentiation): each constraint's
//! residual is written once, over `Real`, and evaluated with `f64` for its value and with `Dual`
//! (one seed per variable it touches) for its row of the Jacobian, exact to rounding. An exact
//! Jacobian is what lets Newton's method converge quadratically near the solution (Nocedal and
//! Wright, *Numerical Optimization*, 2nd ed., 2006, §11.1 and §8.2).

use std::ops::{Add, Div, Mul, Neg, Sub};

pub trait Real: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self> {
    fn k(v: f64) -> Self;
    fn sqrt(self) -> Self;
    fn val(self) -> f64;
}

impl Real for f64 {
    fn k(v: f64) -> f64 {
        v
    }
    fn sqrt(self) -> f64 {
        f64::sqrt(self)
    }
    fn val(self) -> f64 {
        self
    }
}

/// A value and its derivative along one seeded variable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dual {
    pub v: f64,
    pub d: f64,
}

impl Add for Dual {
    type Output = Dual;
    fn add(self, o: Dual) -> Dual {
        Dual { v: self.v + o.v, d: self.d + o.d }
    }
}
impl Sub for Dual {
    type Output = Dual;
    fn sub(self, o: Dual) -> Dual {
        Dual { v: self.v - o.v, d: self.d - o.d }
    }
}
impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        Dual { v: self.v * o.v, d: self.d * o.v + self.v * o.d }
    }
}
impl Div for Dual {
    type Output = Dual;
    fn div(self, o: Dual) -> Dual {
        Dual { v: self.v / o.v, d: (self.d * o.v - self.v * o.d) / (o.v * o.v) }
    }
}
impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        Dual { v: -self.v, d: -self.d }
    }
}
impl Real for Dual {
    fn k(v: f64) -> Dual {
        Dual { v, d: 0.0 }
    }
    fn sqrt(self) -> Dual {
        let s = self.v.sqrt();
        Dual { v: s, d: if s > 0.0 { self.d / (2.0 * s) } else { 0.0 } }
    }
    fn val(self) -> f64 {
        self.v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn derivatives_are_exact() {
        // f(x) = sqrt(x² + 3) / x at x = 2: f' = (x²/sqrt(x²+3) - sqrt(x²+3)) / x².
        let x = Dual { v: 2.0, d: 1.0 };
        let f = (x * x + Dual::k(3.0)).sqrt() / x;
        let s = 7f64.sqrt();
        assert!((f.v - s / 2.0).abs() < 1e-15);
        assert!((f.d - (4.0 / s - s) / 4.0).abs() < 1e-15);
    }
}
