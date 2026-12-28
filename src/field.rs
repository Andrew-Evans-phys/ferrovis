//! The function being drawn, and how its values become colours.
//!
//! The functions are text, parsed by `expr.rs`. The renderer itself only needs
//! *some* `Fn([f64; 3]) -> f64`, a value at a point (x, y, z).

use crate::palette::{self, Rgb};

/// The examples in the picker: a name, and text for `Expr::parse`.
pub const EXAMPLES: [(&str, &str); 6] = [
    (
        "Two charges",
        "1/sqrt((x+2.5)^2 + y^2 + z^2 + 0.3) - 1/sqrt((x-2.5)^2 + y^2 + z^2 + 0.3)",
    ),
    ("Standing wave", "sin(x) cos(y) cos(0.8z) cos(t)"),
    ("Ripple", "sin(r - 2t) / (1 + 0.3r)"),
    ("Saddle", "x^2 - y^2 + z"),
    ("Gyroid", "sin(x)cos(y) + sin(y)cos(z) + sin(z)cos(x)"),
    ("Spiral", "sin(2atan2(y, x) + r - 2t) gauss(z/4)"),
];

/// Maps values to a level in −1..1: zero stays zero, and `max` is ±1.
///
/// The range is measured once per function over the whole space the box can
/// reach, not on the visible faces, so a colour keeps its meaning while the
/// box is dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub max: f64,
}

impl Scale {
    /// Samples `f` on a coarse grid over |x|, |y|, |z| ≤ `reach`, at each of
    /// `times`. The largest 1% of values is ignored, so one spike does not
    /// flatten the rest.
    pub fn measure(f: &dyn Fn([f64; 3], f64) -> f64, reach: f64, times: &[f64]) -> Scale {
        const N: usize = 24;
        let c = |i: usize| reach * (2.0 * (i as f64 + 0.5) / N as f64 - 1.0);
        let mut v: Vec<f64> = times
            .iter()
            .flat_map(|&t| {
                (0..N * N * N).map(move |i| f([c(i % N), c(i / N % N), c(i / N / N)], t).abs())
            })
            .filter(|v| v.is_finite())
            .collect();
        v.sort_by(f64::total_cmp);
        let max = v.get(v.len() * 99 / 100).copied().unwrap_or(1.0);
        Scale {
            max: if max > 0.0 { max } else { 1.0 },
        }
    }

    pub fn level(&self, v: f64) -> f64 {
        (v / self.max).clamp(-1.0, 1.0)
    }
}

/// Dark near zero, through `mid`, to a pale tint at full strength.
fn ramp(t: f64, mid: Rgb, pale: Rgb) -> Rgb {
    const DARK: Rgb = Rgb::hex(0x1B1F38);
    let t = t.clamp(0.0, 1.0) as f32;
    if t < 0.6 {
        mid.mix(DARK, t / 0.6)
    } else {
        pale.mix(mid, (t - 0.6) / 0.4)
    }
}

/// The curvature block's colours: purple to pink above zero, green to mint
/// below.
pub fn wash_color(level: f64) -> Rgb {
    if level >= 0.0 {
        ramp(level, palette::REDDISH_PURPLE, Rgb::hex(0xF6CDE6))
    } else {
        ramp(-level, palette::BLUISH_GREEN, Rgb::hex(0xD2F4E8))
    }
}

/// The river block's colours: blue (low), green, yellow, vermillion (high).
pub fn river_color(level: f64) -> Rgb {
    const STOPS: [Rgb; 4] = [
        palette::BLUE,
        palette::BLUISH_GREEN,
        palette::YELLOW,
        palette::VERMILLION,
    ];
    let x = (level.clamp(-1.0, 1.0) + 1.0) / 2.0 * 3.0;
    let i = (x as usize).min(2);
    STOPS[i + 1].mix(STOPS[i], (x - i as f64) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_range_ignores_spikes_and_undefined_values() {
        let m = |f: &dyn Fn([f64; 3], f64) -> f64| Scale::measure(f, 11.0, &[0.0, 1.0]).max;
        assert_eq!(m(&|_, _| -5.0), 5.0);
        assert_eq!(m(&|_, _| 0.0), 1.0);
        assert_eq!(m(&|_, _| f64::NAN), 1.0);
        assert_eq!(m(&|p, _| if p[0] > 0.0 { 2.0 } else { f64::INFINITY }), 2.0);
        // Zero at t = 0, but not later.
        assert_eq!(m(&|_, t| 3.0 * t), 3.0);
    }
}
