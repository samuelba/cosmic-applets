//! Paints the popup's sky for every kind of weather and saves the pictures to look at, and
//! says how long painting takes:
//!
//! ```sh
//! cargo run --release -p cosmic-weather-applet --example skies -- /tmp/weather-skies
//! ```

use std::path::Path;
use std::time::Instant;

use cosmic_weather_applet::scene::{Scene, Spec, flash, meteor};
use cosmic_weather_core::Condition;

const SIZE: (f32, f32) = (424.0, 140.0);
const SCALE: f32 = 2.0;
/// The day the clouds are shaped from.
const SEED: u32 = 20_802;

fn spec(condition: Condition, sun: f32, wind: f32) -> Spec {
    Spec {
        condition: Some(condition),
        night: sun < 0.0,
        sun,
        cloud_cover: condition.cloud_cover(),
        wind,
        precipitation: condition.precipitation(),
        moon: 0.62,
        southern: false,
        seed: SEED,
    }
}

fn save(path: &Path, scene: &Scene, time: f32) -> std::io::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, scene.width(), scene.height());
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&scene.frame(time))?;
    writer.finish()?;
    Ok(())
}

/// A moment at which a shooting star is at its brightest.
fn shooting(seed: u32) -> f32 {
    (0..30_000u16)
        .map(|step| f32::from(step) * 0.01)
        .find(|time| meteor(seed, SIZE, *time).is_some_and(|meteor| meteor.brightness > 0.95))
        .unwrap_or(0.0)
}

/// A moment at which a flash is at its brightest.
fn bright(seed: u32) -> f32 {
    (0..6000u16)
        .map(|step| f32::from(step) * 0.01)
        .find(|time| flash(seed, *time).is_some_and(|(_, strength)| strength > 0.9))
        .unwrap_or(0.0)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let folder = std::env::args().nth(1).ok_or("give a folder to save to")?;
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    for condition in Condition::ALL {
        for (name, sun) in [("day", 0.8), ("dusk", 0.05), ("night", -0.8)] {
            let started = Instant::now();
            let scene = Scene::new(spec(condition, sun, 14.0), SIZE, SCALE);
            let built = started.elapsed();
            let started = Instant::now();
            for frame in 0..30u8 {
                let _ = scene.frame(f32::from(frame) / 30.0);
            }
            println!(
                "{condition:?} {name}: built in {built:.1?}, a frame in {:.2?}",
                started.elapsed() / 30
            );
            save(
                &folder.join(format!("{condition:?}-{name}.png")),
                &scene,
                6.0,
            )?;
            save(
                &folder.join(format!("{condition:?}-{name}-later.png")),
                &scene,
                6.5,
            )?;
            if condition == Condition::Clear && name == "night" {
                save(
                    &folder.join(format!("{condition:?}-{name}-meteor.png")),
                    &scene,
                    shooting(SEED),
                )?;
            }
            if condition.thunder() {
                let time = bright(SEED);
                save(
                    &folder.join(format!("{condition:?}-{name}-flash.png")),
                    &scene,
                    time,
                )?;
            }
        }
    }
    println!("saved to {}", folder.display());
    Ok(())
}
