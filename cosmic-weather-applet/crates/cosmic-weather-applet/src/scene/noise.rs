//! Numbers that look random and are the same every time.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "noise works on small numbers"
)]

fn scramble(mut bits: u32) -> u32 {
    bits ^= bits >> 16;
    bits = bits.wrapping_mul(0x7FEB_352D);
    bits ^= bits >> 15;
    bits = bits.wrapping_mul(0x846C_A68B);
    bits ^ (bits >> 16)
}

/// From 0 to 1, depending on nothing but what it is given.
pub fn hash(seed: u32, a: i32, b: i32) -> f32 {
    let inner = scramble(b.cast_unsigned()).rotate_left(13);
    let mixed = scramble(seed ^ scramble(a.cast_unsigned() ^ inner));
    (mixed >> 8) as f32 / 16_777_216.0
}

pub fn lerp(from: f32, to: f32, amount: f32) -> f32 {
    from + (to - from) * amount
}

/// 0 at `from`, 1 at `to`, and a gentle step in between; `from` may be the larger.
pub fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let amount = ((value - from) / (to - from)).clamp(0.0, 1.0);
    amount * amount * (3.0 - 2.0 * amount)
}

/// The directions a slope of the noise can have.
const SLOPES: [(f32, f32); 12] = [
    (1.0, 0.0),
    (0.866, 0.5),
    (0.5, 0.866),
    (0.0, 1.0),
    (-0.5, 0.866),
    (-0.866, 0.5),
    (-1.0, 0.0),
    (-0.866, -0.5),
    (-0.5, -0.866),
    (0.0, -1.0),
    (0.5, -0.866),
    (0.866, -0.5),
];

/// Smooth noise from 0 to 1 that repeats every `period` along x.
pub fn noise(seed: u32, x: f32, y: f32, period: i32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let (column, row) = (left as i32, top as i32);
    let (across, along) = (x - left, y - top);
    let corner = |right: i32, down: i32| {
        let turn = hash(seed, (column + right).rem_euclid(period.max(1)), row + down);
        let slope = SLOPES[((turn * 12.0) as usize).min(11)];
        slope.0 * (across - right as f32) + slope.1 * (along - down as f32)
    };
    let ease = |part: f32| part * part * part * (part * (part * 6.0 - 15.0) + 10.0);
    let between = lerp(
        lerp(corner(0, 0), corner(1, 0), ease(across)),
        lerp(corner(0, 1), corner(1, 1), ease(across)),
        ease(along),
    );
    (0.5 + between * 0.72).clamp(0.0, 1.0)
}

/// Sums noise in layers, each twice as fine and half as strong as the one before.
fn layered(
    seed: u32,
    (x, y): (f32, f32),
    period: i32,
    octaves: u32,
    shape: impl Fn(f32) -> f32,
) -> f32 {
    let (mut sum, mut total, mut weight) = (0.0, 0.0, 1.0);
    let (mut x, mut y, mut period) = (x, y, period);
    for octave in 0..octaves {
        sum += weight * shape(noise(seed.wrapping_add(octave * 101), x, y, period));
        total += weight;
        weight *= 0.5;
        x *= 2.0;
        y *= 2.0;
        period *= 2;
    }
    if total > 0.0 { sum / total } else { 0.0 }
}

/// Noise with detail at every size, from 0 to 1.
pub fn fbm(seed: u32, x: f32, y: f32, period: i32, octaves: u32) -> f32 {
    layered(seed, (x, y), period, octaves, |value| value)
}

/// Noise with round bumps and sharp creases between them, as a heap of clouds has; from 0
/// to 1.
pub fn billows(seed: u32, x: f32, y: f32, period: i32, octaves: u32) -> f32 {
    layered(seed, (x, y), period, octaves, |value| {
        (2.0 * value - 1.0).abs()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_spread_between_zero_and_one_and_repeatable() {
        let values: Vec<f32> = (0..2000).map(|index| hash(7, index, index / 3)).collect();
        assert!(values.iter().all(|value| (0.0..1.0).contains(value)));
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        assert!((mean - 0.5).abs() < 0.03, "{mean}");
        assert!((hash(7, 3, 4) - hash(7, 3, 4)).abs() < f32::EPSILON);
        assert!((hash(7, 3, 4) - hash(8, 3, 4)).abs() > f32::EPSILON);
        assert!((hash(7, 3, 4) - hash(7, 4, 3)).abs() > f32::EPSILON);
    }

    #[test]
    fn steps_are_gentle_in_both_directions() {
        assert!(smoothstep(0.0, 1.0, -1.0).abs() < f32::EPSILON);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
        assert!((smoothstep(0.0, 1.0, 2.0) - 1.0).abs() < f32::EPSILON);
        assert!((smoothstep(1.0, 0.0, 0.25) - smoothstep(0.0, 1.0, 0.75)).abs() < 1e-6);
    }

    #[test]
    fn noise_is_smooth_and_repeats_along_x() {
        for step in 0..200 {
            let (x, y) = (step as f32 * 0.137, step as f32 * 0.071);
            let here = fbm(3, x, y, 8, 4);
            assert!((0.0..=1.0).contains(&here));
            assert!((here - fbm(3, x + 8.0, y, 8, 4)).abs() < 1e-3);
            assert!((here - fbm(3, x + 0.01, y, 8, 4)).abs() < 0.08);
            let puffs = billows(3, x, y, 8, 4);
            assert!((0.0..=1.0).contains(&puffs));
            assert!((puffs - billows(3, x + 8.0, y, 8, 4)).abs() < 1e-3);
        }
    }

    #[test]
    fn noise_uses_its_whole_range() {
        let values: Vec<f32> = (0..4000)
            .map(|step| noise(5, step as f32 * 0.173, step as f32 * 0.091, 1 << 20))
            .collect();
        let low = values.iter().copied().fold(1.0, f32::min);
        let high = values.iter().copied().fold(0.0, f32::max);
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        assert!(
            low < 0.2 && high > 0.8 && (mean - 0.5).abs() < 0.05,
            "{low} {high} {mean}"
        );
    }
}
