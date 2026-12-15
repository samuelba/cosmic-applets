//! Colours that mean something: how warm it is, and what falls.

use cosmic::iced::Color;

pub const RAIN: Color = Color::from_rgb8(0x3B, 0x9B, 0xF2);
pub const SNOW: Color = Color::from_rgb8(0x9C, 0xCF, 0xFA);
pub const SUN: Color = Color::from_rgb8(0xFF, 0xB2, 0x1E);

/// Temperatures in °C and the colour each has; those in between blend.
const WARMTH: [(f32, [u8; 3]); 8] = [
    (-15.0, [0x7A, 0x74, 0xF0]),
    (-5.0, [0x4A, 0x9B, 0xF0]),
    (4.0, [0x3F, 0xC0, 0xDA]),
    (11.0, [0x62, 0xCB, 0x7C]),
    (17.0, [0xD3, 0xCF, 0x45]),
    (23.0, [0xF5, 0xA6, 0x38]),
    (30.0, [0xEF, 0x66, 0x39]),
    (38.0, [0xD3, 0x34, 0x3F]),
];

fn rgb([red, green, blue]: [u8; 3]) -> Color {
    Color::from_rgb8(red, green, blue)
}

/// A colour between two others: `a` at 0, `b` at 1.
pub fn mix(a: Color, b: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    let blend = |from: f32, to: f32| from + (to - from) * amount;
    Color {
        r: blend(a.r, b.r),
        g: blend(a.g, b.g),
        b: blend(a.b, b.b),
        a: blend(a.a, b.a),
    }
}

pub fn alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

/// From violet in hard frost over green on a mild day to red in a heat wave.
pub fn temperature(celsius: f32) -> Color {
    let (coldest, hottest) = (WARMTH[0], WARMTH[WARMTH.len() - 1]);
    if celsius <= coldest.0 {
        return rgb(coldest.1);
    }
    for pair in WARMTH.windows(2) {
        let ((low, cool), (high, warm)) = (pair[0], pair[1]);
        if celsius <= high {
            return mix(rgb(cool), rgb(warm), (celsius - low) / (high - low));
        }
    }
    rgb(hottest.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmth_runs_from_blue_to_red() {
        let frost = temperature(-30.0);
        let mild = temperature(11.0);
        let heat = temperature(45.0);
        assert!(frost.b > frost.r);
        assert!(mild.g > mild.r && mild.g > mild.b);
        assert!(heat.r > heat.b);
        assert_eq!(temperature(-15.0), frost);
        assert_eq!(temperature(38.0), heat);
        let between = temperature(7.5);
        assert!(between.g > temperature(4.0).g - 0.01 && between.g < mild.g + 0.01);
    }

    #[test]
    fn mixing_stays_between_its_ends() {
        let (black, white) = (Color::BLACK, Color::WHITE);
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 2.0), white);
        assert!((mix(black, white, 0.25).r - 0.25).abs() < 1e-6);
        assert!((alpha(white, 0.5).a - 0.5).abs() < 1e-6);
    }
}
