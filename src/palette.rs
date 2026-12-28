//! The palette, from ferrodesic.
//!
//! Hues are the Okabe–Ito color-blind-safe set, lifted in lightness so they
//! read on pure black. Text and app chrome colors come from HEPmation.
//!
//! Colors are plain sRGB bytes; [`crate::draw::color`] makes them egui colors.

/// An sRGB color, one byte per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Builds a color from a `0xRRGGBB` literal, so values read like the style guide.
    pub const fn hex(v: u32) -> Self {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Linear blend: `amount` of `self`, the rest `other`.
    pub fn mix(self, other: Rgb, amount: f32) -> Self {
        let a = amount.clamp(0.0, 1.0);
        let f = |x: u8, y: u8| (x as f32 * a + y as f32 * (1.0 - a)).round() as u8;
        Rgb(f(self.0, other.0), f(self.1, other.1), f(self.2, other.2))
    }
}

// Background
pub const WHITE: Rgb = Rgb::hex(0xFFFFFF);

// Okabe–Ito hues, lifted for a black background (published value in comments)
pub const SKY: Rgb = Rgb::hex(0x7CC8F2); // sky blue #56B4E9
pub const BLUISH_GREEN: Rgb = Rgb::hex(0x2FC79A); // bluish green #009E73
pub const YELLOW: Rgb = Rgb::hex(0xF5EC6E); // yellow #F0E442
pub const BLUE: Rgb = Rgb::hex(0x3A93D6); // blue #0072B2
pub const VERMILLION: Rgb = Rgb::hex(0xE8743B); // vermillion #D55E00
pub const REDDISH_PURPLE: Rgb = Rgb::hex(0xE09AC4); // reddish purple #CC79A7

// Coordinate scaffolding
/// Box edges.
pub const GRID_GRAY: Rgb = Rgb::hex(0xAAAFBE);

// Text (HEPmation)
pub const TEXT: Rgb = Rgb::hex(0xE9EAF2);
pub const INK: Rgb = Rgb::hex(0x0A0A12);
