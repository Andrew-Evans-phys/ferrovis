//! Spherical harmonics and the states of the hydrogen atom, for formulas.
//!
//! Both are the real ones: m > 0 goes with cos(mφ) and m < 0 with sin(|m|φ),
//! without the alternating sign that some books add.

use std::f64::consts::PI;

/// The largest l, and the largest n of hydrogen.
pub const MOST: i32 = 12;

type Point = [f64; 3];

fn factorial(n: i32) -> f64 {
    (1..=n).map(f64::from).product()
}

/// The factor that makes ∫Y² over the sphere 1.
pub fn harmonic_norm(l: i32, m: i32) -> f64 {
    let k = m.abs();
    let both = if m == 0 { 1.0 } else { 2.0 };
    (both * f64::from(2 * l + 1) / (4.0 * PI) * factorial(l - k) / factorial(l + k)).sqrt()
}

/// rˡ·Y(l, m) without its factor: a polynomial, so nothing goes wrong at the
/// origin or on the axis.
fn solid(l: i32, m: i32, [x, y, z]: Point) -> f64 {
    let k = m.abs();
    // (x + iy)^k, and (2k − 1)!!.
    let (mut re, mut im, mut p) = (1.0, 0.0, 1.0);
    for i in 0..k {
        (re, im) = (re * x - im * y, re * y + im * x);
        p *= f64::from(2 * i + 1);
    }
    let r2 = x * x + y * y + z * z;
    let mut before = 0.0;
    for j in k + 1..=l {
        let next =
            (f64::from(2 * j - 1) * z * p - f64::from(j + k - 1) * r2 * before) / f64::from(j - k);
        (before, p) = (p, next);
    }
    p * if m < 0 { im } else { re }
}

/// Y(l, m) without its factor, in the direction of `p`. At the origin, which
/// has no direction, it is the average over all of them.
pub fn harmonic(l: i32, m: i32, p: Point) -> f64 {
    let r = p.iter().map(|c| c * c).sum::<f64>().sqrt();
    if l == 0 {
        1.0
    } else if r == 0.0 {
        0.0
    } else {
        solid(l, m, p.map(|c| c / r))
    }
}

/// The factor that makes ∫ψ² over all of space 1, for a Bohr radius `a`.
pub fn hydrogen_norm(n: i32, l: i32, m: i32, a: f64) -> f64 {
    let k = 2.0 / (f64::from(n) * a);
    let radial = k.powi(3) * factorial(n - l - 1) / (2.0 * f64::from(n) * factorial(n + l));
    radial.sqrt() * harmonic_norm(l, m)
}

/// ψ(n, l, m) without its factor.
pub fn hydrogen(n: i32, l: i32, m: i32, a: f64, p: Point) -> f64 {
    let q = p.map(|c| 2.0 * c / (f64::from(n) * a));
    let rho = q.iter().map(|c| c * c).sum::<f64>().sqrt();
    // The Laguerre polynomial of degree n − l − 1 and order 2l + 1.
    let order = f64::from(2 * l + 1);
    let (mut before, mut now) = (0.0, 1.0);
    for i in 0..n - l - 1 {
        let i = f64::from(i);
        let next = ((2.0 * i + 1.0 + order - rho) * now - (i + order) * before) / (i + 1.0);
        (before, now) = (now, next);
    }
    (-rho / 2.0).exp() * now * solid(l, m, q)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The integral of `f` over a cube around the origin.
    fn integral(reach: f64, n: usize, f: impl Fn(Point) -> f64) -> f64 {
        let h = 2.0 * reach / n as f64;
        let c = |i: usize| (i as f64 + 0.5) * h - reach;
        let cells = (0..n * n * n).map(|i| [c(i % n), c(i / n % n), c(i / n / n)]);
        cells.map(f).sum::<f64>() * h.powi(3)
    }

    #[test]
    fn known_harmonics() {
        let p = [0.48, -0.6, 0.64];
        let y = |l, m| harmonic_norm(l, m) * harmonic(l, m, p);
        let [x, yy, z] = p;
        for (got, want) in [
            (y(0, 0), 0.5 * (1.0 / PI).sqrt()),
            (y(1, 0), (0.75 / PI).sqrt() * z),
            (y(1, 1), (0.75 / PI).sqrt() * x),
            (y(1, -1), (0.75 / PI).sqrt() * yy),
            (y(2, 0), 0.25 * (5.0 / PI).sqrt() * (3.0 * z * z - 1.0)),
            (y(2, -2), 0.5 * (15.0 / PI).sqrt() * x * yy),
            (y(3, 2), 0.25 * (105.0 / PI).sqrt() * (x * x - yy * yy) * z),
        ] {
            assert!((got - want).abs() < 1e-12, "{got} {want}");
        }
        assert_eq!(harmonic(3, 1, [0.0; 3]), 0.0);
    }

    #[test]
    fn harmonics_are_normal_and_apart() {
        // Equal areas: evenly in z and in the angle.
        let all: Vec<(i32, i32)> = (0..5).flat_map(|l| (-l..=l).map(move |m| (l, m))).collect();
        let mut points = Vec::new();
        for i in 0..300 {
            let z = (i as f64 + 0.5) / 150.0 - 1.0;
            for j in 0..24 {
                let (s, c) = (j as f64 * PI / 12.0).sin_cos();
                let r = (1.0 - z * z).sqrt();
                points.push([r * c, r * s, z]);
            }
        }
        for &(l, m) in &all {
            for &(k, n) in &all {
                let norm = harmonic_norm(l, m) * harmonic_norm(k, n);
                let sum: f64 = (points.iter())
                    .map(|&p| harmonic(l, m, p) * harmonic(k, n, p))
                    .sum();
                let got = norm * sum * 4.0 * PI / points.len() as f64;
                let want = f64::from((l, m) == (k, n));
                assert!((got - want).abs() < 1e-3, "{l} {m} {k} {n}: {got}");
            }
        }
    }

    #[test]
    fn hydrogen_states() {
        let psi = |n, l, m, a, p| hydrogen_norm(n, l, m, a) * hydrogen(n, l, m, a, p);
        let r: f64 = 1.3;
        let ground = psi(1, 0, 0, 1.0, [0.0, r, 0.0]);
        assert!((ground - (-r).exp() / PI.sqrt()).abs() < 1e-12);
        let second = psi(2, 0, 0, 1.0, [0.0, r, 0.0]);
        let want = (2.0 - r) * (-r / 2.0).exp() / (4.0 * (2.0 * PI).sqrt());
        assert!((second - want).abs() < 1e-12);
        // Found somewhere for certain, whatever the size of the atom.
        for (n, l, m, a, reach) in [
            (1, 0, 0, 1.0, 9.0),
            (2, 1, 1, 0.5, 11.0),
            (3, 2, -1, 0.5, 18.0),
            (4, 1, 0, 0.25, 15.0),
        ] {
            let total = integral(reach, 90, |p| psi(n, l, m, a, p).powi(2));
            assert!((total - 1.0).abs() < 0.01, "{n} {l} {m}: {total}");
        }
        // The largest there is stays finite.
        let far = [5.0, 7.0, -9.0];
        assert!(psi(MOST, MOST - 1, 3, 0.1, far).is_finite());
        assert!(psi(MOST, 0, 0, 0.1, far).is_finite());
    }
}
