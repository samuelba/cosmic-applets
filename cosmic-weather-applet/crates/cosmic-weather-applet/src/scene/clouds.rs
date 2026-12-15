//! Clouds and fog: sheets of noise, lit from above, that drift across the sky.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic stays far inside the ranges of its types"
)]

use std::ops::Range;

use cosmic_weather_core::Intensity;

use super::noise::{billows, fbm, lerp, noise, smoothstep};
use super::pixels::{Pixels, Rgb, mix};
use super::spec::{Spec, TWILIGHT};

/// A sheet is this many times as wide as the sky, so that it takes a while to come round.
const TURNS: f32 = 2.0;
/// Towards where the light comes from: up and a little to the right.
const TOWARDS_LIGHT: (f32, f32) = (0.5, -0.86);

/// How one sheet of clouds looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// How large the largest billows are.
    pub feature: f32,
    /// How many times as wide as high the billows are.
    pub stretch: f32,
    /// From where to where the sheet reaches, in parts of the sky's height.
    pub band: (f32, f32),
    /// How much of its band the sheet fills, from 0 to 1.
    pub cover: f32,
    pub opacity: f32,
    /// How wide the clouds' edges are; wider is softer.
    pub soft: f32,
    /// How far it drifts in a second.
    pub speed: f32,
    pub lit: Rgb,
    pub shade: Rgb,
    /// How strongly the light models the billows.
    pub relief: f32,
    /// How much of the shape is round heaps, from 0 for a veil to 1.
    pub puffs: f32,
}

/// How dark the weather makes the clouds, from 0 to 1.
fn gloom(spec: &Spec) -> f32 {
    let rain = match spec.precipitation {
        Some((_, Intensity::Heavy)) => 0.9,
        Some((_, Intensity::Moderate)) => 0.75,
        Some((_, Intensity::Light)) => 0.6,
        None => 0.5 * smoothstep(0.7, 1.0, spec.cloud_cover),
    };
    if spec.thunder() { 1.0 } else { rain }
}

/// The colours of a cloud's lit and shaded sides at this time of day.
fn colors(spec: &Spec) -> (Rgb, Rgb) {
    let gloom = gloom(spec);
    let day = (
        mix([1.0, 1.0, 1.0], [0.52, 0.55, 0.62], gloom),
        mix([0.66, 0.73, 0.85], [0.16, 0.18, 0.25], gloom),
    );
    let night = (
        mix([0.30, 0.35, 0.48], [0.15, 0.17, 0.24], gloom),
        mix([0.09, 0.11, 0.19], [0.04, 0.05, 0.09], gloom),
    );
    let daylight = smoothstep(-TWILIGHT, TWILIGHT, spec.sun);
    let glow = (1.0 - spec.sun.abs() / TWILIGHT).clamp(0.0, 1.0) * (1.0 - gloom);
    (
        mix(mix(night.0, day.0, daylight), [1.0, 0.72, 0.52], 0.6 * glow),
        mix(
            mix(night.1, day.1, daylight),
            [0.44, 0.34, 0.47],
            0.5 * glow,
        ),
    )
}

fn cirrus(spec: &Spec, lit: Rgb) -> Vec<Look> {
    let wisps = |feature: f32, band: (f32, f32), cover: f32, speed: f32| Look {
        feature,
        stretch: 5.0,
        band,
        cover,
        opacity: 0.5,
        soft: 0.3,
        speed,
        lit,
        shade: lit,
        relief: 0.0,
        puffs: 0.0,
    };
    let speed = 2.0 + spec.wind * 0.1;
    vec![
        wisps(140.0, (-0.3, 0.7), 0.4, speed * 0.6),
        wisps(210.0, (-0.2, 1.0), 0.3, speed),
    ]
}

fn fog(spec: &Spec) -> Vec<Look> {
    let daylight = smoothstep(-TWILIGHT, TWILIGHT, spec.sun);
    let pale = mix([0.20, 0.23, 0.30], [0.76, 0.79, 0.83], daylight);
    let bank = |band: (f32, f32), opacity: f32, speed: f32| Look {
        feature: 424.0,
        stretch: 3.5,
        band,
        cover: 0.8,
        opacity,
        soft: 0.34,
        speed,
        lit: pale,
        shade: pale,
        relief: 0.0,
        puffs: 0.0,
    };
    vec![bank((-0.4, 1.4), 0.6, 2.5), bank((0.2, 1.5), 0.55, 5.5)]
}

/// The sheets this weather has, from the farthest to the nearest.
pub fn looks(spec: &Spec) -> Vec<Look> {
    use cosmic_weather_core::Condition;

    let (lit, shade) = colors(spec);
    if spec.fog() {
        return fog(spec);
    }
    if spec.condition == Some(Condition::HighClouds) {
        return cirrus(spec, lit);
    }
    let cover = spec.cloud_cover;
    if cover < 0.04 {
        return Vec::new();
    }
    let deck = smoothstep(0.75, 0.95, cover);
    let speed = 3.0 + spec.wind * 0.22;
    let sheet = |feature: f32, band: (f32, f32), part: f32, opacity: f32, pace: f32| Look {
        feature: feature * lerp(1.0, 1.5, deck),
        stretch: lerp(2.0, 2.6, deck),
        band: (lerp(band.0, -0.6, deck), lerp(band.1, 1.6, deck)),
        cover: (cover * part).min(1.0),
        opacity,
        soft: lerp(0.09, 0.2, deck),
        speed: speed * pace,
        lit: mix(lit, shade, 0.25 * (1.0 - pace)),
        shade: mix(shade, lit, 0.4 * deck),
        relief: lerp(4.0, 2.2, deck),
        puffs: lerp(0.42, 0.25, deck),
    };
    let mut sheets = vec![
        sheet(76.0, (0.0, 0.66), 0.8, 0.9, 0.35),
        sheet(106.0, (0.08, 0.9), 1.0, 0.97, 0.6),
    ];
    if cover >= 0.4 {
        sheets.push(sheet(170.0, (0.4, 1.4), 0.85, 1.0, 1.0));
    }
    sheets
}

/// One sheet, painted once and then only moved.
#[derive(Clone, PartialEq)]
pub struct Layer {
    /// How many pixels wide the sheet is before it repeats.
    width: usize,
    /// The rows of the sky the sheet has anything in.
    rows: Range<usize>,
    /// Those rows, as RGBA with the colours already weighted by the alpha; see [`padded`].
    texture: Vec<u8>,
    /// How many pixels it drifts in a second.
    speed: f32,
}

/// The noise a sheet is cut from, on a grid of the sky's own units.
struct Field {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Field {
    fn new(seed: u32, look: &Look, size: (f32, f32)) -> (Self, f32) {
        let width = (size.0 * TURNS).round() as usize;
        let height = size.1.round() as usize;
        let cells = ((width as f32 / look.feature).round() as i32).max(1);
        let cell = width as f32 / cells as f32;
        let mut values = Vec::with_capacity(width * height);
        let mut plain = Vec::with_capacity(width * height / 3 + 1);
        let lifts: Vec<f32> = (0..width)
            .map(|column| {
                let along = (column as f32 + 0.5) / cell;
                (noise(seed ^ 0x1F, along * 0.5, 0.5, (cells / 2).max(1)) - 0.5) * 0.3
            })
            .collect();
        for row in 0..height {
            let high = ((row as f32 + 0.5) / size.1 - look.band.0) / (look.band.1 - look.band.0);
            let v = (row as f32 + 0.5) * look.stretch / cell;
            for (column, lift) in lifts.iter().enumerate() {
                let u = (column as f32 + 0.5) / cell;
                let warp_u = fbm(seed ^ 0x51, u, v, cells, 2) - 0.5;
                let warp_v = fbm(seed ^ 0xA7, u, v, cells, 2) - 0.5;
                let (u, v) = (u + 0.35 * warp_u, v + 0.35 * warp_v);
                let shape = fbm(seed, u, v, cells, if look.puffs > 0.0 { 3 } else { 5 });
                let value = if look.puffs > 0.0 {
                    let heaps = billows(seed ^ 0xC3, u * 2.0, v * 2.0, cells * 2, 4);
                    shape + look.puffs * (heaps - 0.33)
                } else {
                    shape
                };
                if (row * width + column).is_multiple_of(3) {
                    plain.push(value);
                }
                let part = high + lift;
                let inside = smoothstep(0.0, 0.25, part) * smoothstep(1.0, 0.65, part);
                values.push(value - (1.0 - inside) * 0.45);
            }
        }
        plain.sort_by(f32::total_cmp);
        let rank = ((1.0 - look.cover).clamp(0.0, 1.0) * (plain.len() - 1) as f32) as usize;
        let edge = plain[rank] - look.soft * smoothstep(0.8, 1.0, look.cover);
        (
            Self {
                width,
                height,
                values,
            },
            edge,
        )
    }

    fn at(&self, column: i32, row: i32) -> f32 {
        let column = column.rem_euclid(self.width as i32) as usize;
        let row = row.clamp(0, self.height as i32 - 1) as usize;
        self.values[row * self.width + column]
    }

    /// The value between the grid's points.
    fn between(&self, x: f32, y: f32) -> f32 {
        let (left, top) = (x.floor(), y.floor());
        let (column, row) = (left as i32, top as i32);
        lerp(
            lerp(self.at(column, row), self.at(column + 1, row), x - left),
            lerp(
                self.at(column, row + 1),
                self.at(column + 1, row + 1),
                x - left,
            ),
            y - top,
        )
    }
}

impl Layer {
    pub fn new(seed: u32, look: &Look, size: (f32, f32), scale: f32) -> Self {
        let (field, edge) = Field::new(seed, look, size);
        let width = (field.width as f32 * scale).round() as usize;
        let height = (size.1 * scale).round() as usize;
        let reach = look.feature * 0.1;
        let mut texture = vec![0; width * height * 4];
        let mut rows = height..0;
        for (index, pixel) in texture.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let row = index / width;
            let x = (index % width) as f32 / scale;
            let y = row as f32 / scale;
            let value = field.between(x, y);
            let alpha =
                look.opacity * smoothstep(edge - look.soft / 2.0, edge + look.soft / 2.0, value);
            if alpha <= 0.002 {
                continue;
            }
            let towards = field.between(x + TOWARDS_LIGHT.0 * reach, y + TOWARDS_LIGHT.1 * reach);
            let light = (0.5 + (value - towards) * look.relief).clamp(0.0, 1.0);
            let part = ((y / size.1 - look.band.0) / (look.band.1 - look.band.0)).clamp(0.0, 1.0);
            let thick = smoothstep(edge, edge + 0.22, value);
            let color = mix(
                mix(look.shade, look.lit, light),
                look.shade,
                0.4 * thick * part * look.relief.min(1.0),
            );
            for (to, from) in pixel[..3].iter_mut().zip(color) {
                *to = (from.clamp(0.0, 1.0) * alpha * 255.0 + 0.5) as u8;
            }
            pixel[3] = (alpha * 255.0 + 0.5) as u8;
            rows = rows.start.min(row)..rows.end.max(row + 1);
        }
        let rows = if rows.start < rows.end { rows } else { 0..0 };
        Self {
            width,
            texture: padded(&texture, width, &rows),
            rows,
            speed: look.speed * scale,
        }
    }

    /// Lays the sheet over the sky where it has drifted to by `time`.
    pub fn draw(&self, pixels: &mut Pixels, time: f32) {
        if self.width < pixels.width {
            return;
        }
        let drifted = (f64::from(time) * f64::from(self.speed)).rem_euclid(self.width as f64);
        let whole = drifted.floor();
        let earlier = ((drifted - whole) * 256.0) as u32;
        let start = (self.width - whole as usize) % self.width;
        let first = pixels.width.min(self.width - start);
        let stride = (self.width + 2) * 4;
        for (line, row) in self.rows.clone().enumerate() {
            if row >= pixels.height {
                break;
            }
            let from = &self.texture[line * stride..(line + 1) * stride];
            let to = &mut pixels.data[row * pixels.width * 4..(row + 1) * pixels.width * 4];
            let (head, tail) = to.split_at_mut(first * 4);
            over(head, &from[start * 4..(start + first + 1) * 4], earlier);
            over(tail, &from[..tail.len() + 4], earlier);
        }
    }

    /// How much of the sky the sheet hides, from 0 to 1.
    #[cfg(test)]
    pub fn hides(&self) -> f32 {
        let alpha: f32 = self
            .texture
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| f32::from(pixel[3]) / 255.0)
            .sum();
        alpha / ((self.width + 2) * self.rows.len()).max(1) as f32
    }
}

/// The rows of a sheet, each with its last pixel before it and its first one after it, so
/// that a stretch that goes round the end has its neighbours beside it.
fn padded(texture: &[u8], width: usize, rows: &Range<usize>) -> Vec<u8> {
    let mut all = Vec::with_capacity((width + 2) * rows.len() * 4);
    for row in rows.clone() {
        let line = &texture[row * width * 4..(row + 1) * width * 4];
        all.extend_from_slice(&line[line.len() - 4..]);
        all.extend_from_slice(line);
        all.extend_from_slice(&line[..4]);
    }
    all
}

/// Lays weighted colours over plain ones. `from` has one pixel more than `to`, and each
/// pixel laid is between two of them: `earlier` parts in 256 of the first.
fn over(to: &mut [u8], from: &[u8], earlier: u32) {
    let pairs = from.as_chunks::<4>().0.windows(2);
    for (below, pair) in to.as_chunks_mut::<4>().0.iter_mut().zip(pairs) {
        let above = [0, 1, 2, 3].map(|part| {
            (u32::from(pair[0][part]) * earlier + u32::from(pair[1][part]) * (256 - earlier)) >> 8
        });
        let keep = 255 - above[3];
        for part in 0..3 {
            below[part] = (above[part] + (u32::from(below[part]) * keep + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use cosmic_weather_core::{Condition, PrecipitationKind};

    use super::*;
    use crate::scene::spec::tests::spec;

    const SIZE: (f32, f32) = (120.0, 60.0);

    fn look(cover: f32) -> Look {
        Look {
            feature: 40.0,
            stretch: 2.0,
            band: (-0.5, 1.5),
            cover,
            opacity: 1.0,
            soft: 0.1,
            speed: 10.0,
            lit: [1.0; 3],
            shade: [0.5; 3],
            relief: 5.0,
            puffs: 0.4,
        }
    }

    #[test]
    fn a_clear_sky_has_no_sheets_and_a_cloudier_one_has_more() {
        assert!(looks(&spec(0.8, 0.0)).is_empty());
        assert_eq!(looks(&spec(0.8, 0.2)).len(), 2);
        assert_eq!(looks(&spec(0.8, 0.8)).len(), 3);
        let fog = Spec {
            condition: Some(Condition::Fog),
            ..spec(0.8, 1.0)
        };
        assert!(looks(&fog).iter().all(|look| look.relief == 0.0));
        let high = Spec {
            condition: Some(Condition::HighClouds),
            ..spec(0.8, 0.3)
        };
        assert!(
            looks(&high)
                .iter()
                .all(|look| look.puffs == 0.0 && look.stretch > 4.0)
        );
    }

    #[test]
    fn rain_clouds_are_darker_and_night_clouds_darker_still() {
        let luma = |color: Rgb| color.iter().sum::<f32>();
        let fair = colors(&spec(0.8, 0.5));
        let rain = colors(&Spec {
            precipitation: Some((PrecipitationKind::Rain, Intensity::Heavy)),
            ..spec(0.8, 1.0)
        });
        let night = colors(&spec(-0.8, 0.5));
        assert!(luma(fair.0) > luma(rain.0) && luma(rain.0) > luma(night.0));
        assert!(luma(fair.0) > luma(fair.1));
        let dusk = colors(&spec(0.0, 0.5));
        assert!(dusk.0[0] > dusk.0[2], "the low sun warms the clouds");
    }

    #[test]
    fn a_sheet_hides_as_much_of_the_sky_as_it_is_asked_to() {
        let half = Layer::new(1, &look(0.5), SIZE, 1.0).hides();
        assert!((half - 0.5).abs() < 0.12, "{half}");
        let all = Layer::new(1, &look(1.0), SIZE, 1.0).hides();
        assert!(all > 0.97, "{all}");
        let little = Layer::new(1, &look(0.1), SIZE, 1.0).hides();
        assert!(little < 0.2, "{little}");
    }

    #[test]
    fn a_sheet_keeps_only_the_rows_of_its_band() {
        let low = Look {
            band: (0.5, 1.0),
            ..look(0.6)
        };
        let layer = Layer::new(1, &low, SIZE, 2.0);
        assert!(
            layer.rows.start >= 60 && layer.rows.end <= 120,
            "{:?}",
            layer.rows
        );
        assert_eq!(layer.width, 480);
        assert_eq!(
            layer.texture.len(),
            (layer.width + 2) * layer.rows.len() * 4
        );
    }

    #[test]
    fn a_sheet_drifts_and_comes_round_again() {
        let layer = Layer::new(1, &look(0.5), SIZE, 1.0);
        let draw = |time: f32| {
            let mut pixels = Pixels::new(120, 60);
            layer.draw(&mut pixels, time);
            pixels
        };
        assert!(draw(0.0) != draw(1.0));
        assert!(draw(0.0) == draw(24.0), "240 pixels at 10 a second");
        let moved = draw(3.0);
        let start = draw(0.0);
        assert_eq!(moved.at(50, 20), start.at(20, 20));
    }

    #[test]
    fn a_sheet_drifts_by_less_than_a_pixel_too() {
        let layer = Layer::new(1, &look(0.5), SIZE, 1.0);
        let draw = |time: f32| {
            let mut pixels = Pixels::new(120, 60);
            layer.draw(&mut pixels, time);
            pixels
        };
        let (before, between, after) = (draw(1.0), draw(1.05), draw(1.1));
        assert!(before != between && between != after);
        let differing = (0..120)
            .filter(|x| before.at(*x, 30) != after.at(*x, 30))
            .all(|x| {
                let (low, high) = (before.at(x, 30)[0], after.at(x, 30)[0]);
                let middle = between.at(x, 30)[0];
                middle >= low.min(high) && middle <= low.max(high)
            });
        assert!(differing, "half a pixel on, each pixel is between the two");
    }

    #[test]
    fn rows_are_kept_with_their_neighbours_round_the_end() {
        let texture: Vec<u8> = (0..24).collect();
        assert_eq!(
            padded(&texture, 3, &(1..2)),
            [
                20, 21, 22, 23, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 12, 13, 14, 15
            ]
        );
    }

    #[test]
    fn laying_over_keeps_what_is_not_hidden() {
        let mut below = [100, 100, 100, 255, 100, 100, 100, 255];
        over(&mut below, &[9, 9, 9, 9, 0, 0, 0, 0, 255, 255, 255, 255], 0);
        assert_eq!(below, [100, 100, 100, 255, 255, 255, 255, 255]);
        let mut half = [100, 100, 100, 255];
        over(&mut half, &[0, 0, 0, 0, 128, 128, 128, 128], 0);
        assert_eq!(half, [178, 178, 178, 255]);
        let mut between = [0, 0, 0, 255];
        over(&mut between, &[200, 200, 200, 200, 100, 100, 100, 100], 128);
        assert_eq!(between, [150, 150, 150, 255]);
    }
}
