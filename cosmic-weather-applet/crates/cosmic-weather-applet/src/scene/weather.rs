//! What falls from the clouds, and lightning.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic stays far inside the ranges of its types"
)]

use std::f32::consts::TAU;

use cosmic_weather_core::{Intensity, PrecipitationKind};

use super::noise::{hash, lerp};
use super::pixels::{Pixels, Point, bytes, mix};
use super::spec::Spec;

/// Drops and flakes start and end this far outside the sky.
const MARGIN: f32 = 12.0;
/// How long a drop is in the air while the eye sees one streak, in seconds.
const EXPOSURE: f32 = 0.045;

/// Rain, snow, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    drops: i32,
    flakes: i32,
    /// How far a drop goes sideways for each step down.
    lean: f32,
    /// How far the wind carries a flake in a second.
    drift: f32,
    /// Sleet falls slower than rain.
    pace: f32,
    seed: u32,
    rain: [u8; 3],
    snow: [u8; 3],
}

/// What falls in this weather onto a sky of this size.
pub fn fall(spec: &Spec, size: (f32, f32)) -> Option<Fall> {
    let (kind, intensity) = spec.precipitation?;
    let thousands = size.0 * size.1 / 1000.0;
    let heaviness = match intensity {
        Intensity::Light => 1.0,
        Intensity::Moderate => 2.3,
        Intensity::Heavy => 4.4,
    };
    let (drops, flakes, pace) = match kind {
        PrecipitationKind::Rain => (heaviness, 0.0, 1.0),
        PrecipitationKind::Sleet => (heaviness * 0.5, heaviness * 0.7, 0.7),
        PrecipitationKind::Snow => (0.0, heaviness * 1.6, 1.0),
    };
    let dim = if spec.night { 0.72 } else { 1.0 };
    Some(Fall {
        drops: (drops * thousands).round() as i32,
        flakes: (flakes * thousands).round() as i32,
        lean: (spec.wind / 110.0).clamp(0.04, 0.5),
        drift: spec.wind * 0.35,
        pace,
        seed: spec.seed ^ 0xFA11,
        rain: bytes(mix([0.0; 3], [0.84, 0.90, 1.0], dim)),
        snow: bytes(mix([0.0; 3], [1.0, 1.0, 1.0], dim + 0.12)),
    })
}

/// Where something is on its way down, and how many times it has come round.
fn falling(start: f32, speed: f32, span: f32, time: f32) -> (f32, i32) {
    let travelled = f64::from(start * span) + f64::from(speed) * f64::from(time);
    let round = (travelled / f64::from(span)).floor();
    ((travelled - round * f64::from(span)) as f32, round as i32)
}

impl Fall {
    pub fn draw(&self, pixels: &mut Pixels, size: (f32, f32), scale: f32, time: f32) {
        for drop in 0..self.drops {
            self.drop(pixels, drop, size, scale, time);
        }
        for flake in 0..self.flakes {
            self.flake(pixels, flake, size, scale, time);
        }
    }

    fn drop(&self, pixels: &mut Pixels, drop: i32, size: (f32, f32), scale: f32, time: f32) {
        let of = |what: i32| hash(self.seed, drop, what);
        let near = of(0) * of(0);
        let speed = lerp(250.0, 600.0, near) * self.pace;
        let length = speed * EXPOSURE;
        let span = size.1 + length + 2.0 * MARGIN;
        let (fallen, round) = falling(of(1), speed, span, time);
        let y = fallen - MARGIN;
        let reach = size.0 + size.1 * self.lean;
        let x = of(2 + round.rem_euclid(1 << 20)) * reach - size.1 * self.lean + y * self.lean;
        pixels.streak(
            (x * scale, y * scale),
            self.lean,
            length * scale,
            lerp(0.5, 1.3, near) * scale,
            self.rain,
            lerp(0.12, 0.46, near),
        );
    }

    fn flake(&self, pixels: &mut Pixels, flake: i32, size: (f32, f32), scale: f32, time: f32) {
        let of = |what: i32| hash(self.seed ^ 0x51, flake, what);
        let near = of(0) * of(0);
        let speed = lerp(14.0, 56.0, near) * self.pace;
        let span = size.1 + 2.0 * MARGIN;
        let (fallen, round) = falling(of(1), speed, span, time);
        let sway = lerp(2.0, 9.0, near) * (time * lerp(0.5, 1.3, of(3)) + of(4) * TAU).sin();
        let carried = self.drift * (0.4 + 0.6 * near) * fallen / speed;
        let across = size.0 + 2.0 * MARGIN;
        let start = of(5 + round.rem_euclid(1 << 20)) * across;
        let x = (start + carried + sway).rem_euclid(across) - MARGIN;
        pixels.glow(
            (x * scale, (fallen - MARGIN) * scale),
            lerp(0.75, 2.5, near) * scale,
            self.snow,
            lerp(0.5, 0.92, near),
        );
    }
}

/// A flash comes in windows of this many seconds, in most of them.
const WINDOW: f32 = 4.5;
/// A flash flickers: when each flicker starts and how bright it is.
const FLICKERS: [(f32, f32); 3] = [(0.0, 1.0), (0.11, 0.65), (0.19, 0.35)];

/// Which flash lights the sky at `time`, and how brightly from 0 to 1; `None` between two.
pub fn flash(seed: u32, time: f32) -> Option<(i32, f32)> {
    let window = (time / WINDOW).floor();
    let strike = window as i32;
    if hash(seed, strike, 0) > 0.7 {
        return None;
    }
    let since = time - window * WINDOW - 0.3 - hash(seed, strike, 1) * 3.0;
    let strength = FLICKERS
        .iter()
        .filter(|(start, _)| since >= *start)
        .map(|(start, peak)| peak * (-(since - start) / 0.07).exp())
        .fold(0.0, f32::max);
    (strength > 0.02).then_some((strike, strength))
}

/// A jagged line between two points: each half is broken again, less far each time.
fn jagged(seed: u32, from: Point, to: Point, wander: f32, breaks: u32) -> Vec<Point> {
    let mut line = vec![from, to];
    let mut wander = wander;
    for level in 0..breaks {
        let mut broken = Vec::with_capacity(line.len() * 2);
        for (index, pair) in line.windows(2).enumerate() {
            let aside = (hash(seed, index as i32, level as i32) - 0.5) * wander;
            broken.push(pair[0]);
            broken.push((
                f32::midpoint(pair[0].0, pair[1].0) + aside,
                f32::midpoint(pair[0].1, pair[1].1),
            ));
        }
        broken.push(to);
        line = broken;
        wander *= 0.55;
    }
    line
}

/// The bolt of a flash and a branch of it, each with how wide it is.
fn bolt(seed: u32, strike: i32, size: (f32, f32)) -> [(Vec<Point>, f32); 2] {
    let seed = seed ^ strike.cast_unsigned().wrapping_mul(0x9E37_79B9);
    let of = |what: i32| hash(seed, what, 77);
    let top = (lerp(0.42, 0.9, of(0)) * size.0, 0.14 * size.1);
    let ground = (top.0 + (of(1) - 0.5) * 0.3 * size.0, size.1 + 4.0);
    let main = jagged(seed, top, ground, 0.34 * size.1, 5);
    let fork = main[main.len() * 2 / 5];
    let side = if of(2) < 0.5 { -1.0 } else { 1.0 };
    let end = (fork.0 + side * 0.16 * size.0, fork.1 + 0.36 * size.1);
    let branch = jagged(seed ^ 0xB7, fork, end, 0.24 * size.1, 4);
    [(main, 1.3), (branch, 0.8)]
}

/// Lights the sky with the flash of the moment, if there is one.
pub fn storm(pixels: &mut Pixels, seed: u32, size: (f32, f32), scale: f32, time: f32) {
    let Some((strike, strength)) = flash(seed, time) else {
        return;
    };
    pixels.lighten([222, 230, 255], 0.36 * strength);
    if strength < 0.12 {
        return;
    }
    for (line, width) in bolt(seed, strike, size) {
        for pair in line.windows(2) {
            pixels.stroke(
                (pair[0].0 * scale, pair[0].1 * scale),
                (pair[1].0 * scale, pair[1].1 * scale),
                width * scale,
                4.5 * scale,
                [244, 247, 255],
                (strength * 1.6).min(1.0),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::spec::tests::spec;

    const SIZE: (f32, f32) = (200.0, 100.0);

    fn weather(kind: PrecipitationKind, intensity: Intensity) -> Spec {
        Spec {
            precipitation: Some((kind, intensity)),
            ..spec(0.8, 1.0)
        }
    }

    fn dark() -> Pixels {
        let mut pixels = Pixels::new(200, 100);
        pixels.lighten([0; 3], 1.0);
        pixels
    }

    fn light(pixels: &Pixels) -> u64 {
        pixels
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| u64::from(pixel[0]))
            .sum()
    }

    #[test]
    fn dry_weather_lets_nothing_fall() {
        assert!(fall(&spec(0.8, 0.5), SIZE).is_none());
    }

    #[test]
    fn heavier_weather_lets_more_fall_and_sleet_is_both() {
        let light = fall(&weather(PrecipitationKind::Rain, Intensity::Light), SIZE).unwrap();
        let heavy = fall(&weather(PrecipitationKind::Rain, Intensity::Heavy), SIZE).unwrap();
        assert!(heavy.drops > 3 * light.drops && light.drops > 10 && light.flakes == 0);
        let snow = fall(&weather(PrecipitationKind::Snow, Intensity::Moderate), SIZE).unwrap();
        assert!(snow.flakes > 30 && snow.drops == 0);
        let sleet = fall(
            &weather(PrecipitationKind::Sleet, Intensity::Moderate),
            SIZE,
        )
        .unwrap();
        assert!(sleet.flakes > 0 && sleet.drops > 0 && sleet.pace < 1.0);
    }

    #[test]
    fn the_wind_makes_rain_lean() {
        let calm = fall(&weather(PrecipitationKind::Rain, Intensity::Light), SIZE).unwrap();
        let windy = Spec {
            wind: 44.0,
            ..weather(PrecipitationKind::Rain, Intensity::Light)
        };
        let leaning = fall(&windy, SIZE).unwrap();
        assert!(leaning.lean > calm.lean);
        let storm = Spec {
            wind: 300.0,
            ..windy
        };
        assert!(fall(&storm, SIZE).unwrap().lean <= 0.5);
    }

    #[test]
    fn what_falls_comes_down_and_comes_round() {
        let (down, round) = falling(0.25, 100.0, 200.0, 0.0);
        assert!((down - 50.0).abs() < 1e-3 && round == 0);
        let (down, round) = falling(0.25, 100.0, 200.0, 1.0);
        assert!((down - 150.0).abs() < 1e-3 && round == 0);
        let (down, round) = falling(0.25, 100.0, 200.0, 2.0);
        assert!((down - 50.0).abs() < 1e-3 && round == 1);
    }

    #[test]
    fn rain_and_snow_are_painted_and_move() {
        for kind in [PrecipitationKind::Rain, PrecipitationKind::Snow] {
            let fall = fall(&weather(kind, Intensity::Moderate), SIZE).unwrap();
            let paint = |time: f32| {
                let mut pixels = dark();
                fall.draw(&mut pixels, SIZE, 1.0, time);
                pixels
            };
            assert!(light(&paint(0.0)) > 2000, "{kind:?}");
            assert!(paint(0.0) != paint(0.1));
            assert!(paint(0.4) == paint(0.4));
        }
    }

    #[test]
    fn flashes_are_short_and_rare() {
        let lit = (0..6000)
            .filter(|step| flash(9, *step as f32 * 0.01).is_some())
            .count();
        assert!(
            lit > 30 && lit < 900,
            "{lit} of 6000 hundredths of a second"
        );
        let brightest = (0..6000)
            .filter_map(|step| flash(9, step as f32 * 0.01))
            .map(|(_, strength)| strength)
            .fold(0.0, f32::max);
        assert!(brightest > 0.8 && brightest <= 1.0);
    }

    #[test]
    fn a_bolt_runs_from_the_clouds_to_the_ground() {
        let [(main, _), (branch, _)] = bolt(9, 3, SIZE);
        assert_eq!(main.len(), 33);
        assert!(main[0].1 < 20.0 && main[32].1 > 100.0);
        assert!(main.windows(2).all(|pair| pair[1].1 > pair[0].1));
        assert!(main.contains(&branch[0]));
        assert_eq!(bolt(9, 3, SIZE), bolt(9, 3, SIZE));
        assert_ne!(bolt(9, 3, SIZE)[0], bolt(9, 4, SIZE)[0]);
    }

    #[test]
    fn a_flash_lights_the_whole_sky() {
        let time = (0..6000)
            .map(|step| step as f32 * 0.01)
            .find(|time| flash(9, *time).is_some_and(|(_, strength)| strength > 0.8))
            .unwrap();
        let mut lit = dark();
        storm(&mut lit, 9, SIZE, 1.0, time);
        assert!(lit.at(3, 3)[2] > 50);
        assert!(
            lit.data
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[0] > 230),
            "the bolt"
        );
        let mut unlit = dark();
        storm(&mut unlit, 9, SIZE, 1.0, time + 1.5);
        assert!(unlit == dark());
    }
}
