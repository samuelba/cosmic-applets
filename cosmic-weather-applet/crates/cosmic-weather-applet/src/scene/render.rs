//! The whole sky of one moment's weather, and its frames.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic stays far inside the ranges of its types"
)]

use std::fmt;

use super::clouds::{Layer, looks};
use super::meteor::meteor;
use super::pixels::Pixels;
use super::sky::{self, Star};
use super::spec::Spec;
use super::weather::{self, Fall};

/// How round the sky's corners are.
const CORNER: f32 = 12.0;
/// The fewest stars a night shows shooting stars with.
const SHOOTING_STARS: usize = 40;

/// A sky that is painted once and then only moved: its frames differ in nothing but the time.
#[derive(Clone, PartialEq)]
pub struct Scene {
    spec: Spec,
    size: (f32, f32),
    scale: f32,
    sky: Pixels,
    stars: Vec<Star>,
    layers: Vec<Layer>,
    fall: Option<Fall>,
    /// The pixels the round corners cut, and how much of each is left.
    corners: Vec<(usize, u8)>,
}

impl fmt::Debug for Scene {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scene")
            .field("spec", &self.spec)
            .field("size", &self.size)
            .field("scale", &self.scale)
            .finish_non_exhaustive()
    }
}

/// How much of each pixel in the sky's corners is inside its rounded outline.
fn corners(width: usize, height: usize, radius: f32) -> Vec<(usize, u8)> {
    let reach = (radius.ceil() as usize).min(width / 2).min(height / 2);
    let mut cut = Vec::new();
    for row in 0..reach {
        for column in 0..reach {
            let distance = (radius - column as f32 - 0.5).hypot(radius - row as f32 - 0.5);
            let left = ((radius - distance + 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            if left == 255 {
                continue;
            }
            for (x, y) in [
                (column, row),
                (width - 1 - column, row),
                (column, height - 1 - row),
                (width - 1 - column, height - 1 - row),
            ] {
                cut.push(((y * width + x) * 4 + 3, left));
            }
        }
    }
    cut
}

impl Scene {
    /// Paints the sky of this weather, `size` wide and high, with `scale` pixels to a unit.
    pub fn new(spec: Spec, size: (f32, f32), scale: f32) -> Self {
        let sky = sky::paint(&spec, size, scale);
        let looks = looks(&spec);
        let layers = std::thread::scope(|scope| {
            let painting: Vec<_> = looks
                .iter()
                .zip(0u32..)
                .map(|(look, index)| {
                    let seed = spec.seed.wrapping_add(index * 7919);
                    scope.spawn(move || Layer::new(seed, look, size, scale))
                })
                .collect();
            painting
                .into_iter()
                .filter_map(|layer| layer.join().ok())
                .collect()
        });
        Self {
            stars: sky::stars(&spec),
            layers,
            fall: weather::fall(&spec, size),
            corners: corners(sky.width, sky.height, CORNER * scale),
            sky,
            spec,
            size,
            scale,
        }
    }

    /// Whether this is the sky of that weather at that scale.
    pub fn shows(&self, spec: &Spec, scale: f32) -> bool {
        self.spec == *spec && (self.scale - scale).abs() < f32::EPSILON
    }

    pub fn width(&self) -> u32 {
        self.sky.width as u32
    }

    pub fn height(&self) -> u32 {
        self.sky.height as u32
    }

    /// Whether shooting stars can be seen: on a night clear enough for many stars.
    fn shooting(&self) -> bool {
        self.stars.len() >= SHOOTING_STARS
    }

    /// The sky `time` seconds into its movement, as RGBA pixels.
    pub fn frame(&self, time: f32) -> Vec<u8> {
        let mut pixels = self.sky.clone();
        for star in &self.stars {
            star.draw(&mut pixels, self.size, self.scale, time);
        }
        if let Some(meteor) = meteor(self.spec.seed, self.size, time).filter(|_| self.shooting()) {
            meteor.draw(&mut pixels, self.scale);
        }
        for layer in &self.layers {
            layer.draw(&mut pixels, time);
        }
        if self.spec.thunder() {
            weather::storm(&mut pixels, self.spec.seed, self.size, self.scale, time);
        }
        if let Some(fall) = &self.fall {
            fall.draw(&mut pixels, self.size, self.scale, time);
        }
        for (alpha, left) in &self.corners {
            pixels.data[*alpha] = *left;
        }
        pixels.data
    }
}

#[cfg(test)]
mod tests {
    use cosmic_weather_core::{Intensity, PrecipitationKind};

    use super::*;
    use crate::scene::spec::tests::spec;

    const SIZE: (f32, f32) = (160.0, 80.0);

    #[test]
    fn a_frame_has_the_sky_s_size_and_round_corners() {
        let scene = Scene::new(spec(0.8, 0.5), SIZE, 2.0);
        assert_eq!((scene.width(), scene.height()), (320, 160));
        let frame = scene.frame(0.0);
        assert_eq!(frame.len(), 320 * 160 * 4);
        let alpha = |x: usize, y: usize| frame[(y * 320 + x) * 4 + 3];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(319, 159), 0);
        assert_eq!(alpha(160, 80), 255);
        assert_eq!(alpha(30, 0), 255);
        assert_eq!(alpha(7, 7), 255);
        assert!(alpha(4, 10) > 0 && alpha(3, 3) == 0);
    }

    #[test]
    fn the_same_moment_looks_the_same_and_another_does_not() {
        let scene = Scene::new(spec(0.8, 0.5), SIZE, 1.0);
        assert!(scene.frame(2.0) == scene.frame(2.0));
        assert!(scene.frame(2.0) != scene.frame(4.0));
        assert!(scene == Scene::new(spec(0.8, 0.5), SIZE, 1.0));
    }

    #[test]
    fn a_clear_day_stands_still_and_a_clear_night_twinkles() {
        let day = Scene::new(spec(0.8, 0.0), SIZE, 1.0);
        assert!(day.frame(0.0) == day.frame(5.0));
        let night = Scene::new(spec(-0.8, 0.0), SIZE, 1.0);
        assert!(night.frame(0.0) != night.frame(0.5));
    }

    #[test]
    fn a_scene_knows_the_weather_it_shows() {
        let scene = Scene::new(spec(0.8, 0.5), SIZE, 1.0);
        assert!(scene.shows(&spec(0.8, 0.5), 1.0));
        assert!(!scene.shows(&spec(0.8, 0.5), 2.0));
        assert!(!scene.shows(&spec(0.8, 0.6), 1.0));
        assert!(format!("{scene:?}").len() < 600);
    }

    #[test]
    fn a_thunderstorm_rains_and_flashes() {
        let storm = Spec {
            condition: Some(cosmic_weather_core::Condition::Thunderstorm),
            precipitation: Some((PrecipitationKind::Rain, Intensity::Heavy)),
            ..spec(0.5, 1.0)
        };
        let scene = Scene::new(storm, SIZE, 1.0);
        let light =
            |time: f32| -> u64 { scene.frame(time).iter().map(|part| u64::from(*part)).sum() };
        let time = (0..3000)
            .map(|step| step as f32 * 0.01)
            .find(|time| {
                weather::flash(storm.seed, *time).is_some_and(|(_, strength)| strength > 0.8)
            })
            .unwrap();
        assert!(light(time) > light(time + 1.5) + 100_000);
    }
}
