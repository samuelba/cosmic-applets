//! A picture as bytes, and the few soft shapes the sky is painted with.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "pixel arithmetic stays far inside the ranges of its types"
)]

/// A colour with each part from 0 to 1.
pub type Rgb = [f32; 3];

pub fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let amount = amount.clamp(0.0, 1.0);
    [0, 1, 2].map(|part| from[part] + (to[part] - from[part]) * amount)
}

pub fn bytes(color: Rgb) -> [u8; 3] {
    color.map(|part| (part.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
}

/// A point, in pixels from the top left.
pub type Point = (f32, f32);

/// RGBA pixels, row by row.
#[derive(Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Pixels {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![255; width * height * 4],
        }
    }

    /// Lays a colour over one pixel; outside the picture nothing happens.
    pub fn blend(&mut self, x: i32, y: i32, color: [u8; 3], alpha: f32) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let weight = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
        let at = (y as usize * self.width + x as usize) * 4;
        for (part, value) in self.data[at..at + 3].iter_mut().zip(color) {
            *part = ((u32::from(*part) * (256 - weight) + u32::from(value) * weight) >> 8) as u8;
        }
    }

    /// A disc whose edge fades over `soft` pixels.
    pub fn dot(&mut self, centre: Point, radius: f32, soft: f32, color: [u8; 3], alpha: f32) {
        let reach = radius + soft;
        let (left, right) = (
            (centre.0 - reach).floor() as i32,
            (centre.0 + reach).ceil() as i32,
        );
        let (top, bottom) = (
            (centre.1 - reach).floor() as i32,
            (centre.1 + reach).ceil() as i32,
        );
        for y in top..=bottom {
            for x in left..=right {
                let distance = (x as f32 + 0.5 - centre.0).hypot(y as f32 + 0.5 - centre.1);
                let cover = ((radius - distance) / soft.max(0.01) + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(x, y, color, alpha * cover);
                }
            }
        }
    }

    /// A blur of light that is brightest in the middle and gone at twice its `radius`.
    pub fn glow(&mut self, centre: Point, radius: f32, color: [u8; 3], alpha: f32) {
        let reach = radius * 2.0;
        let (left, right) = (
            (centre.0 - reach).floor() as i32,
            (centre.0 + reach).ceil() as i32,
        );
        let (top, bottom) = (
            (centre.1 - reach).floor() as i32,
            (centre.1 + reach).ceil() as i32,
        );
        for y in top..=bottom {
            for x in left..=right {
                let distance = (x as f32 + 0.5 - centre.0).hypot(y as f32 + 0.5 - centre.1);
                let part = distance / radius.max(0.01);
                let cover = (-1.4 * part * part).exp() - 0.004;
                if cover > 0.0 {
                    self.blend(x, y, color, alpha * cover);
                }
            }
        }
    }

    /// A falling streak: brightest at its `head`, fading up along its `length`, leaning
    /// `lean` pixels sideways for each pixel it falls.
    pub fn streak(
        &mut self,
        head: Point,
        lean: f32,
        length: f32,
        width: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        let top = (head.1 - length).floor() as i32;
        let bottom = head.1.ceil() as i32;
        for y in top.max(0)..bottom.min(self.height as i32) {
            let above = head.1 - (y as f32 + 0.5);
            let along = 1.0 - (above / length.max(0.01)).clamp(0.0, 1.0);
            let middle = head.0 - above * lean;
            let reach = width / 2.0 + 1.0;
            for x in (middle - reach).floor() as i32..=(middle + reach).ceil() as i32 {
                let distance = (x as f32 + 0.5 - middle).abs();
                let cover = (width / 2.0 + 0.5 - distance).clamp(0.0, 1.0) * width.min(1.0);
                if cover > 0.0 {
                    self.blend(x, y, color, alpha * along * cover);
                }
            }
        }
    }

    /// A straight line with a bright core of `width` and a glow that reaches `glow` pixels.
    pub fn stroke(
        &mut self,
        from: Point,
        to: Point,
        width: f32,
        glow: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        self.line((from, to), (width, glow), color, |_| alpha);
    }

    /// A line like [`Pixels::stroke`] that fades out towards `from`: the tail of something
    /// that moves towards `to`.
    pub fn trail(
        &mut self,
        from: Point,
        to: Point,
        width: f32,
        glow: f32,
        color: [u8; 3],
        alpha: f32,
    ) {
        self.line((from, to), (width, glow), color, |part| alpha * part * part);
    }

    /// A line whose strength at each point depends on how far along from its start it is.
    fn line(
        &mut self,
        (from, to): (Point, Point),
        (width, glow): (f32, f32),
        color: [u8; 3],
        strength: impl Fn(f32) -> f32,
    ) {
        let reach = width / 2.0 + glow;
        let left = (from.0.min(to.0) - reach).floor() as i32;
        let right = (from.0.max(to.0) + reach).ceil() as i32;
        let top = (from.1.min(to.1) - reach).floor() as i32;
        let bottom = (from.1.max(to.1) + reach).ceil() as i32;
        let (along_x, along_y) = (to.0 - from.0, to.1 - from.1);
        let length = (along_x * along_x + along_y * along_y).max(1e-6);
        for y in top..=bottom {
            for x in left..=right {
                let (off_x, off_y) = (x as f32 + 0.5 - from.0, y as f32 + 0.5 - from.1);
                let part = ((off_x * along_x + off_y * along_y) / length).clamp(0.0, 1.0);
                let distance = (off_x - along_x * part).hypot(off_y - along_y * part);
                let core = (width / 2.0 + 0.5 - distance).clamp(0.0, 1.0);
                let halo = 0.3 * (1.0 - (distance / reach).min(1.0)).powi(2);
                let cover = core.max(halo);
                if cover > 0.0 {
                    self.blend(x, y, color, strength(part) * cover);
                }
            }
        }
    }

    /// Takes the whole picture towards a colour, as a flash of light does.
    pub fn lighten(&mut self, color: [u8; 3], amount: f32) {
        let weight = (amount.clamp(0.0, 1.0) * 256.0) as u32;
        if weight == 0 {
            return;
        }
        for pixel in self.data.as_chunks_mut::<4>().0 {
            for (part, value) in pixel[..3].iter_mut().zip(color) {
                *part =
                    ((u32::from(*part) * (256 - weight) + u32::from(value) * weight) >> 8) as u8;
            }
        }
    }

    #[cfg(test)]
    pub fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        [0, 1, 2, 3].map(|part| self.data[at + part])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: [u8; 3] = [255; 3];

    fn black(width: usize, height: usize) -> Pixels {
        let mut pixels = Pixels::new(width, height);
        pixels.lighten([0; 3], 1.0);
        pixels
    }

    #[test]
    fn blending_stays_inside_the_picture() {
        let mut pixels = black(4, 4);
        pixels.blend(-1, 0, WHITE, 1.0);
        pixels.blend(0, 9, WHITE, 1.0);
        pixels.blend(4, 0, WHITE, 1.0);
        assert!(
            pixels
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| *pixel == [0, 0, 0, 255])
        );
        pixels.blend(1, 2, WHITE, 0.5);
        assert_eq!(pixels.at(1, 2), [127, 127, 127, 255]);
        pixels.blend(1, 2, WHITE, 1.0);
        assert_eq!(pixels.at(1, 2), [255, 255, 255, 255]);
    }

    #[test]
    fn a_dot_is_full_in_the_middle_and_fades_at_its_edge() {
        let mut pixels = black(21, 21);
        pixels.dot((10.5, 10.5), 5.0, 2.0, WHITE, 1.0);
        assert_eq!(pixels.at(10, 10)[0], 255);
        let edge = pixels.at(15, 10)[0];
        assert!(edge > 40 && edge < 220, "{edge}");
        assert_eq!(pixels.at(19, 10)[0], 0);
        assert_eq!(pixels.at(15, 10), pixels.at(5, 10));
    }

    #[test]
    fn a_glow_fades_from_its_middle_and_ends() {
        let mut pixels = black(41, 41);
        pixels.glow((20.5, 20.5), 5.0, WHITE, 1.0);
        let (middle, near, far) = (
            pixels.at(20, 20)[0],
            pixels.at(24, 20)[0],
            pixels.at(28, 20)[0],
        );
        assert!(
            middle > 245 && middle > near && near > far && far > 0,
            "{middle} {near} {far}"
        );
        assert_eq!(pixels.at(32, 20)[0], 0);
        assert_eq!(pixels.at(24, 20), pixels.at(20, 16));
    }

    #[test]
    fn a_streak_fades_upwards_and_leans() {
        let mut pixels = black(30, 30);
        pixels.streak((20.5, 25.0), 0.5, 20.0, 2.0, WHITE, 1.0);
        let head = pixels.at(20, 24)[0];
        let middle = pixels.at(15, 14)[0];
        let tail = pixels.at(11, 6)[0];
        assert!(
            head > middle && middle > tail && tail > 0,
            "{head} {middle} {tail}"
        );
        assert_eq!(pixels.at(20, 14)[0], 0);
        assert_eq!(pixels.at(20, 27)[0], 0);
    }

    #[test]
    fn a_stroke_has_a_core_and_a_glow() {
        let mut pixels = black(30, 30);
        pixels.stroke((5.0, 15.0), (25.0, 15.0), 2.0, 5.0, WHITE, 1.0);
        assert_eq!(pixels.at(15, 15)[0], 255);
        let glow = pixels.at(15, 18)[0];
        assert!(glow > 0 && glow < 80, "{glow}");
        assert_eq!(pixels.at(15, 25)[0], 0);
    }

    #[test]
    fn colours_mix_and_become_bytes() {
        assert_eq!(bytes(mix([0.0; 3], [1.0; 3], 0.5)), [128; 3]);
        assert_eq!(bytes([2.0, -1.0, 1.0]), [255, 0, 255]);
    }
}
