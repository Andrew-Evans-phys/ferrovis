//! How the picture looks: the palettes, and everything the appearance panel
//! sets.

use crate::palette::Rgb;

/// Colors for levels from −1 to 1.
#[derive(Debug, PartialEq)]
pub struct Palette {
    pub name: &'static str,
    /// Colors at increasing levels, the first at −1 and the last at 1.
    stops: &'static [(f64, u32)],
}

/// Five colors, evenly spaced.
const fn even(c: [u32; 5]) -> [(f64, u32); 5] {
    [
        (-1.0, c[0]),
        (-0.5, c[1]),
        (0.0, c[2]),
        (0.5, c[3]),
        (1.0, c[4]),
    ]
}

/// To add a palette, add a line. The first two are ferrodesic's. Viridis to
/// Cividis are matplotlib's; those that start near black start a little later
/// here, or their low contours would vanish into the background.
pub const PALETTES: [Palette; 12] = [
    Palette {
        name: "River",
        stops: &[
            (-1.0, 0x3A93D6),
            (-1.0 / 3.0, 0x2FC79A),
            (1.0 / 3.0, 0xF5EC6E),
            (1.0, 0xE8743B),
        ],
    },
    Palette {
        name: "Curvature",
        stops: &[
            (-1.0, 0xD2F4E8),
            (-0.6, 0x2FC79A),
            (0.0, 0x1B1F38),
            (0.6, 0xE09AC4),
            (1.0, 0xF6CDE6),
        ],
    },
    Palette {
        name: "Viridis",
        stops: &even([0x482878, 0x31688E, 0x1FA187, 0x6ECE58, 0xFDE725]),
    },
    Palette {
        name: "Magma",
        stops: &even([0x51127C, 0x8C2981, 0xDE4968, 0xFE9F6D, 0xFCFDBF]),
    },
    Palette {
        name: "Inferno",
        stops: &even([0x57106E, 0x932667, 0xDD513A, 0xFCA50A, 0xFCFFA4]),
    },
    Palette {
        name: "Plasma",
        stops: &even([0x3A049A, 0x7E03A8, 0xCC4778, 0xF89540, 0xF0F921]),
    },
    Palette {
        name: "Cividis",
        stops: &even([0x1F3B6F, 0x575D6D, 0x7D7C78, 0xBCAF6F, 0xFEE838]),
    },
    Palette {
        name: "Ice and fire",
        stops: &even([0xB5ECFF, 0x2E86DE, 0x15131F, 0xE0452B, 0xFFD08A]),
    },
    Palette {
        name: "Cool to warm",
        stops: &even([0x4B62D8, 0x8DB0FE, 0xDDDDDD, 0xF49A7B, 0xD02F3C]),
    },
    Palette {
        name: "Neon",
        stops: &even([0x00F0FF, 0x3D5AFE, 0x9D00FF, 0xFF00C8, 0xFFE600]),
    },
    // The same at both ends, for angles such as atan2(y, x).
    Palette {
        name: "Cyclic",
        stops: &even([0xE2D9E2, 0x6276BA, 0x4A2A5E, 0xC0605A, 0xE2D9E2]),
    },
    Palette {
        name: "Gray",
        stops: &even([0x4A4A52, 0x74747C, 0xA0A0A6, 0xCECED2, 0xFFFFFF]),
    },
];

impl Palette {
    pub fn color(&self, level: f64) -> Rgb {
        let x = level.clamp(-1.0, 1.0);
        let last = self.stops.len() - 1;
        // The stop above x, but never the first.
        let i = (1..last).find(|&i| x <= self.stops[i].0).unwrap_or(last);
        let ((a, low), (b, high)) = (self.stops[i - 1], self.stops[i]);
        Rgb::hex(high).mix(Rgb::hex(low), ((x - a) / (b - a)) as f32)
    }
}

/// The color of the contours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    /// The palette's.
    Palette,
    /// The palette's, halfway to white.
    Pale,
    White,
    Black,
}

impl Ink {
    pub fn on(self, c: Rgb) -> Rgb {
        match self {
            Ink::Palette => c,
            Ink::Pale => Rgb::hex(0xFFFFFF).mix(c, 0.5),
            Ink::White => Rgb::hex(0xFFFFFF),
            Ink::Black => Rgb::hex(0x000000),
        }
    }
}

/// How f fills the shapes, if it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Off,
    /// Points, more of them where f is stronger.
    Points,
    /// Evenly spread, more opaque where f is stronger.
    Fog,
}

/// What counts as the strength of f.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measure {
    Size,
    /// For wave functions, whose square is the probability.
    Square,
}

/// Opacities run from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// Its place in [`PALETTES`].
    pub palette: usize,
    pub reversed: bool,
    pub surface: f32,
    /// How much of the surface's opacity goes away where the function is zero.
    pub fade: f32,
    pub contours: f32,
    /// Contours behind a surface.
    pub hidden: f32,
    /// Contours on the planes through the origin, inside the shapes.
    pub inner: f32,
    pub edges: f32,
    pub ink: Ink,
    /// Width of the contours, in points.
    pub width: f32,
    /// Contours on each side of zero.
    pub count: u32,
    /// Strength of the bloom; 1 is ferrodesic's.
    pub glow: f32,
    pub density: Density,
    pub measure: Measure,
    /// The strength of f is raised to this. More than 1 draws the density
    /// together where f is strongest, less than 1 spreads it.
    pub power: f32,
    /// How many points, on average over time.
    pub points: u32,
    /// Their size, 1 being the usual one.
    pub point_size: f32,
    pub point_opacity: f32,
}

impl Style {
    /// The power of the size of f that the density goes with.
    pub fn exponent(&self) -> f64 {
        let of_size = match self.measure {
            Measure::Size => 1.0,
            Measure::Square => 2.0,
        };
        of_size * f64::from(self.power)
    }

    /// How dense it is where f is `v`, up to a factor.
    pub fn strength(&self, v: f64) -> f64 {
        let w = v.abs().powf(self.exponent());
        if w.is_finite() { w } else { 0.0 }
    }

    /// Ferrodesic's River tab: faint wash, bright colored contours, also
    /// inside.
    pub const RIVER: Style = Style {
        palette: 0,
        reversed: false,
        surface: 0.1,
        fade: 0.0,
        contours: 0.95,
        hidden: 0.13,
        inner: 0.26,
        edges: 0.85,
        ink: Ink::Palette,
        width: 1.8,
        count: 3,
        glow: 1.0,
        density: Density::Off,
        measure: Measure::Size,
        power: 1.0,
        points: 40_000,
        point_size: 1.0,
        point_opacity: 0.8,
    };

    /// Its Curvature tab: strong wash, a few pale contours.
    pub const CURVATURE: Style = Style {
        palette: 1,
        surface: 0.4,
        contours: 0.85,
        hidden: 0.18,
        inner: 0.0,
        edges: 0.27,
        ink: Ink::Pale,
        width: 2.0,
        count: 2,
        ..Style::RIVER
    };

    /// Opaque, with thin black contours, like a printed map.
    pub const SOLID: Style = Style {
        palette: 2,
        surface: 1.0,
        contours: 0.7,
        hidden: 0.0,
        inner: 0.0,
        edges: 0.5,
        ink: Ink::Black,
        width: 1.4,
        count: 5,
        glow: 0.0,
        ..Style::RIVER
    };

    /// Nothing but lines, as bright behind as in front.
    pub const WIRE: Style = Style {
        palette: 9,
        surface: 0.0,
        contours: 0.8,
        hidden: 0.45,
        inner: 0.0,
        edges: 0.4,
        width: 1.5,
        count: 5,
        ..Style::RIVER
    };

    /// Surfaces where the function is large, almost nothing where it is zero.
    pub const CLOUD: Style = Style {
        palette: 7,
        surface: 0.75,
        fade: 1.0,
        contours: 0.35,
        hidden: 0.12,
        inner: 0.0,
        edges: 0.3,
        width: 1.2,
        count: 4,
        glow: 0.6,
        ..Style::RIVER
    };

    /// Only points, dense where the function is strong.
    pub const DENSITY: Style = Style {
        palette: 8,
        surface: 0.0,
        contours: 0.0,
        hidden: 0.0,
        inner: 0.0,
        edges: 0.25,
        glow: 0.5,
        density: Density::Points,
        ..Style::RIVER
    };

    pub const PRESETS: [(&str, Style); 6] = [
        ("River", Style::RIVER),
        ("Curvature", Style::CURVATURE),
        ("Solid", Style::SOLID),
        ("Wire", Style::WIRE),
        ("Cloud", Style::CLOUD),
        ("Density", Style::DENSITY),
    ];

    pub fn color(&self, level: f64) -> Rgb {
        let level = if self.reversed { -level } else { level };
        PALETTES[self.palette].color(level)
    }

    /// The surface's opacity at a level. Never quite 0, which would mean that
    /// there is no surface and what is behind it is in plain view.
    pub fn opacity(&self, level: f64) -> f32 {
        let fade = self.fade * (1.0 - level.abs() as f32);
        (self.surface * (1.0 - fade)).max(1.5 / 255.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_run_from_first_to_last_stop() {
        for p in &PALETTES {
            assert_eq!(p.stops[0].0, -1.0, "{}", p.name);
            assert_eq!(p.stops[p.stops.len() - 1].0, 1.0, "{}", p.name);
            assert!(p.stops.windows(2).all(|w| w[0].0 < w[1].0), "{}", p.name);
            for &(x, c) in p.stops {
                assert_eq!(p.color(x), Rgb::hex(c), "{} at {x}", p.name);
            }
            assert_eq!(p.color(-7.0), p.color(-1.0));
        }
        // Halfway between two stops.
        let gray = &PALETTES[11];
        assert_eq!(gray.color(0.75), Rgb(0xE7, 0xE7, 0xE9));
    }

    #[test]
    fn reversing_and_fading() {
        let mut s = Style::CLOUD;
        assert_eq!(s.opacity(-1.0), s.surface);
        assert!(s.opacity(0.0) > 0.0 && s.opacity(0.0) < 0.01);
        assert!(s.opacity(0.2) < s.opacity(0.6));
        let high = s.color(1.0);
        s.reversed = true;
        assert_eq!(s.color(-1.0), high);
    }
}
