//! What is behind the clouds: the sky itself, the sun, the moon and the stars.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic stays far inside the ranges of its types"
)]

use std::f32::consts::TAU;

use super::noise::{fbm, hash, lerp, smoothstep};
use super::pixels::{Pixels, Rgb, bytes, mix};
use super::spec::{Spec, TWILIGHT};

const SUN_RADIUS: f32 = 12.0;
const MOON_RADIUS: f32 = 10.5;
const MOON_SURFACE: Rgb = [0.95, 0.95, 0.90];
const MOON_GLOW: Rgb = [0.62, 0.72, 1.0];
/// How many stars a clear night has.
const STARS: f32 = 120.0;

/// Where the sun or the moon stands, in parts of the width and the height.
pub fn light(spec: &Spec) -> (f32, f32) {
    if spec.night {
        return (0.80, 0.32);
    }
    (0.80, lerp(0.80, 0.30, (spec.sun / 0.6).clamp(0.0, 1.0)))
}

/// How much of the sun or the moon shows through the clouds.
fn clearness(spec: &Spec) -> f32 {
    smoothstep(0.95, 0.6, spec.cloud_cover)
}

fn color(color: cosmic::iced::Color) -> Rgb {
    [color.r, color.g, color.b]
}

fn add(to: Rgb, light: Rgb, amount: f32) -> Rgb {
    [0, 1, 2].map(|part| (to[part] + light[part] * amount).min(1.0))
}

/// The sun's disc and its glow, warmer the lower it stands.
fn sun(spec: &Spec, sky: Rgb, distance: f32) -> Rgb {
    let low = smoothstep(0.4, 0.0, spec.sun);
    let glow_color = mix([1.0, 0.93, 0.74], [1.0, 0.52, 0.22], low);
    let disc_color = mix([1.0, 0.99, 0.93], [1.0, 0.80, 0.52], low);
    let shows = clearness(spec);
    let glow = 0.50 * (-distance / 20.0).exp() + 0.20 * (-distance / 75.0).exp();
    let lit = add(sky, glow_color, glow * shows);
    let disc = smoothstep(SUN_RADIUS + 1.0, SUN_RADIUS - 1.0, distance);
    let core = mix(
        disc_color,
        [1.0, 1.0, 0.97],
        0.7 * (1.0 - distance / SUN_RADIUS).max(0.0),
    );
    mix(lit, core, disc * shows)
}

/// How much of the moon is lit at a point of its disc, which reaches from -1 to 1.
fn moonlit(phase: f32, southern: bool, across: f32, down: f32) -> f32 {
    let across = if southern { -across } else { across };
    let edge = (TAU * phase).cos() * (1.0 - down * down).max(0.0).sqrt();
    let inside = if phase < 0.5 {
        across - edge
    } else {
        -edge - across
    };
    smoothstep(-0.06, 0.06, inside)
}

/// The moon's disc in its phase, and its glow.
fn moon(spec: &Spec, seed: u32, sky: Rgb, offset: (f32, f32)) -> Rgb {
    let distance = offset.0.hypot(offset.1);
    let shows = clearness(spec);
    let full = (1.0 - (TAU * spec.moon).cos()) / 2.0;
    let glow = full * (0.26 * (-distance / 14.0).exp() + 0.09 * (-distance / 50.0).exp());
    let lit_sky = add(sky, MOON_GLOW, glow * shows);
    let disc = smoothstep(MOON_RADIUS + 0.8, MOON_RADIUS - 0.8, distance);
    if disc <= 0.0 {
        return lit_sky;
    }
    let (across, down) = (offset.0 / MOON_RADIUS, offset.1 / MOON_RADIUS);
    let seas = fbm(seed ^ 0x6D6F, across * 1.6 + 9.0, down * 1.6 + 9.0, 64, 3);
    let surface = MOON_SURFACE.map(|part| part * (1.0 - 0.28 * smoothstep(0.45, 0.7, seas)));
    let dark = mix(sky, MOON_SURFACE, 0.07);
    let face = mix(
        dark,
        surface,
        moonlit(spec.moon, spec.southern, across, down),
    );
    mix(lit_sky, face, disc * shows)
}

/// The sky from top to horizon with the sun or the moon in it.
pub fn paint(spec: &Spec, size: (f32, f32), scale: f32) -> Pixels {
    let [top, horizon] = spec.sky().map(color);
    let top = if spec.fog() {
        mix(top, horizon, 0.55)
    } else {
        top
    };
    let width = (size.0 * scale).round() as usize;
    let height = (size.1 * scale).round() as usize;
    let at = light(spec);
    let centre = (at.0 * size.0, at.1 * size.1);
    let daylight = !spec.night && spec.sun > -TWILIGHT;
    let mut pixels = Pixels::new(width, height);
    for (index, pixel) in pixels.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (column, row) = (index % width, index / width);
        let (x, y) = ((column as f32 + 0.5) / scale, (row as f32 + 0.5) / scale);
        let sky = mix(top, horizon, (y / size.1).powf(0.85));
        let offset = (x - centre.0, y - centre.1);
        let lit = if daylight {
            sun(spec, sky, offset.0.hypot(offset.1))
        } else {
            moon(spec, spec.seed, sky, offset)
        };
        let grain = (hash(spec.seed, column as i32, row as i32) - 0.5) / 255.0;
        pixel[..3].copy_from_slice(&bytes(lit.map(|part| part + grain)));
    }
    pixels
}

/// A star, in parts of the width and the height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Star {
    x: f32,
    y: f32,
    radius: f32,
    brightness: f32,
    /// How fast it twinkles, and where in its twinkling it starts.
    rate: f32,
    start: f32,
    color: [u8; 3],
}

/// The stars of the night; fewer the more clouds there are, and none by day.
pub fn stars(spec: &Spec) -> Vec<Star> {
    let dark = smoothstep(0.0, -TWILIGHT, spec.sun);
    let count = (STARS * dark * (1.0 - spec.cloud_cover).powf(1.5)).round() as i32;
    let seed = spec.seed ^ 0x5741;
    (0..count)
        .map(|index| {
            let of = |what: i32| hash(seed, index, what);
            let y = of(1) * 0.92;
            let bright = of(2).powi(4);
            Star {
                x: of(0),
                y,
                radius: 0.45 + 0.75 * bright,
                brightness: (0.30 + 0.70 * bright) * smoothstep(1.0, 0.55, y),
                rate: lerp(1.2, 3.6, of(3)),
                start: of(4) * TAU,
                color: bytes(mix([1.0, 0.86, 0.72], [0.80, 0.88, 1.0], of(5))),
            }
        })
        .collect()
}

impl Star {
    pub fn draw(&self, pixels: &mut Pixels, size: (f32, f32), scale: f32, time: f32) {
        let depth = lerp(0.22, 0.5, self.y);
        let wave = 0.6 * (time * self.rate + self.start).sin()
            + 0.4 * (time * self.rate * 2.7 + self.start * 1.9).sin();
        let twinkle = 1.0 - depth * (0.5 + 0.5 * wave);
        let centre = (self.x * size.0 * scale, self.y * size.1 * scale);
        pixels.dot(
            centre,
            self.radius * scale,
            0.9 * scale,
            self.color,
            self.brightness * twinkle,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::spec::tests::spec;

    const SIZE: (f32, f32) = (200.0, 100.0);

    fn luma(pixel: [u8; 4]) -> u32 {
        pixel[..3].iter().map(|part| u32::from(*part)).sum()
    }

    #[test]
    fn the_sun_is_the_brightest_thing_in_a_clear_sky_and_hides_behind_an_overcast_one() {
        let clear = paint(&spec(0.9, 0.0), SIZE, 1.0);
        let (x, y) = light(&spec(0.9, 0.0));
        let sun = clear.at((x * SIZE.0) as usize, (y * SIZE.1) as usize);
        assert!(luma(sun) > 740, "{sun:?}");
        assert!(luma(clear.at(20, 30)) < luma(sun) - 150);

        let overcast = paint(&spec(0.9, 1.0), SIZE, 1.0);
        let hidden = overcast.at((x * SIZE.0) as usize, (y * SIZE.1) as usize);
        assert!(luma(hidden).abs_diff(luma(overcast.at(20, 30))) < 30);
    }

    #[test]
    fn the_sun_stands_lower_towards_the_evening() {
        assert!(light(&spec(0.1, 0.0)).1 > light(&spec(0.9, 0.0)).1);
    }

    #[test]
    fn the_moon_waxes_from_the_right_and_wanes_to_the_left() {
        assert!(moonlit(0.25, false, 0.5, 0.0) > 0.99);
        assert!(moonlit(0.25, false, -0.5, 0.0) < 0.01);
        assert!(moonlit(0.75, false, -0.5, 0.0) > 0.99);
        assert!(moonlit(0.75, false, 0.5, 0.0) < 0.01);
        assert!(moonlit(0.25, true, -0.5, 0.0) > 0.99);
        assert!(moonlit(0.5, false, -0.9, 0.0) > 0.99);
        assert!(moonlit(0.02, false, 0.5, 0.0) < 0.01);
    }

    #[test]
    fn a_full_moon_shows_and_a_new_moon_hardly_does() {
        let night = |moon: f32| Spec {
            moon,
            ..spec(-0.8, 0.0)
        };
        let (x, y) = light(&night(0.5));
        let at = ((x * SIZE.0) as usize, (y * SIZE.1) as usize);
        let full = paint(&night(0.5), SIZE, 1.0).at(at.0, at.1);
        let new = paint(&night(0.0), SIZE, 1.0).at(at.0, at.1);
        assert!(luma(full) > 500 && luma(new) < 150, "{full:?} {new:?}");
    }

    #[test]
    fn stars_come_out_at_night_under_a_clear_sky() {
        assert!(stars(&spec(0.8, 0.0)).is_empty());
        let clear = stars(&spec(-0.8, 0.0));
        let cloudy = stars(&spec(-0.8, 0.6));
        assert!(clear.len() > 100 && cloudy.len() < clear.len() / 2);
        assert!(stars(&spec(-0.8, 1.0)).is_empty());
        assert_eq!(clear, stars(&spec(-0.8, 0.0)));

        let mut early = paint(&spec(-0.8, 0.0), SIZE, 1.0);
        let mut late = early.clone();
        let plain = early.clone();
        for star in &clear {
            star.draw(&mut early, SIZE, 1.0, 0.0);
            star.draw(&mut late, SIZE, 1.0, 0.7);
        }
        assert!(early != plain && early != late);
    }
}
