//! Now and then a shooting star crosses a clear night.

#![allow(
    clippy::cast_possible_truncation,
    reason = "a window of a few seconds counts far below the range of i32"
)]

use std::f32::consts::PI;

use super::noise::{hash, lerp};
use super::pixels::{Pixels, Point};

/// How long each chance of a shooting star lasts, and how likely one falls in it.
const WINDOW: f32 = 14.0;
const CHANCE: f32 = 0.55;
const COLOR: [u8; 3] = [0xF4, 0xF7, 0xFF];

/// Where a shooting star is at a moment, in pixels, and how bright it is from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meteor {
    pub head: Point,
    pub tail: Point,
    pub brightness: f32,
}

/// The shooting star crossing the sky at `time`, if one does; `None` between two.
pub fn meteor(seed: u32, size: (f32, f32), time: f32) -> Option<Meteor> {
    let window = (time / WINDOW).floor();
    let chance = window as i32;
    let of = |what: i32| hash(seed ^ 0x6D65, chance, what);
    if of(0) > CHANCE {
        return None;
    }
    let duration = lerp(0.55, 1.0, of(1));
    let since = time - window * WINDOW - of(2) * (WINDOW - duration);
    if !(0.0..duration).contains(&since) {
        return None;
    }
    let progress = since / duration;
    let start = (
        lerp(0.12, 0.72, of(3)) * size.0,
        lerp(0.04, 0.32, of(4)) * size.1,
    );
    let steep = lerp(0.3, 0.7, of(5));
    let leftward = if of(6) < 0.5 { -1.0 } else { 1.0 };
    let travel = lerp(0.16, 0.3, of(7)) * size.0;
    let direction = (leftward * steep.cos(), steep.sin());
    let gone = travel * (1.0 - (1.0 - progress).powi(2));
    let tail_length = (travel * 0.45).min(gone);
    let along = |distance: f32| {
        (
            start.0 + direction.0 * distance,
            start.1 + direction.1 * distance,
        )
    };
    Some(Meteor {
        head: along(gone),
        tail: along(gone - tail_length),
        brightness: (progress * PI).sin().powf(0.7),
    })
}

impl Meteor {
    pub(super) fn draw(&self, pixels: &mut Pixels, scale: f32) {
        let scaled = |point: Point| (point.0 * scale, point.1 * scale);
        let (tail, head) = (scaled(self.tail), scaled(self.head));
        pixels.trail(
            tail,
            head,
            scale,
            1.6 * scale,
            COLOR,
            0.85 * self.brightness,
        );
        pixels.dot(head, scale, 1.2 * scale, COLOR, self.brightness);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (400.0, 140.0);

    fn moments() -> impl Iterator<Item = f32> {
        (0..30_000u16).map(|step| f32::from(step) * 0.02)
    }

    #[test]
    fn shooting_stars_are_rare_and_brief() {
        let seen = moments()
            .filter(|time| meteor(7, SIZE, *time).is_some())
            .count();
        let share = f32::from(u16::try_from(seen).unwrap()) / 30_000.0;
        assert!(share > 0.005 && share < 0.06, "{share}");
    }

    #[test]
    fn a_shooting_star_falls_and_fades_in_and_out() {
        let time = moments()
            .find(|time| meteor(7, SIZE, *time).is_some())
            .unwrap();
        let first = meteor(7, SIZE, time).unwrap();
        let later = meteor(7, SIZE, time + 0.2).unwrap();
        assert!(later.head.1 > first.head.1, "it falls");
        assert!(first.brightness < 0.6 && later.brightness > first.brightness);
        for meteor in [first, later] {
            assert!((0.0..SIZE.0).contains(&meteor.head.0));
            assert!((0.0..SIZE.1).contains(&meteor.head.1));
        }
        assert_eq!(meteor(7, SIZE, time), Some(first));
    }
}
