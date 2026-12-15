//! The sky behind the weather in the popup, painted pixel by pixel so that it can be soft.
//!
//! A [`Scene`] is built once for a [`Spec`]; each of its frames depends on nothing but the
//! time, so the same moment always looks the same.

mod clouds;
mod meteor;
mod noise;
mod pixels;
mod render;
mod sky;
mod spec;
mod weather;

pub use meteor::meteor;
pub use render::Scene;
pub use spec::{Spec, moon_phase, sun_height};
pub use weather::flash;

use cosmic::widget::image::Handle;

/// A scene and the frame of it that the popup shows.
#[derive(Debug, Clone)]
pub struct Sky {
    scene: Scene,
    pub frame: Handle,
}

impl Sky {
    /// Paints the sky of this weather as it looks `time` seconds into its movement.
    pub fn new(spec: Spec, size: (f32, f32), scale: f32, time: f32) -> Self {
        let scene = Scene::new(spec, size, scale);
        Self {
            frame: frame(&scene, time),
            scene,
        }
    }

    pub fn shows(&self, spec: &Spec, scale: f32) -> bool {
        self.scene.shows(spec, scale)
    }

    pub fn move_to(&mut self, time: f32) {
        self.frame = frame(&self.scene, time);
    }
}

fn frame(scene: &Scene, time: f32) -> Handle {
    Handle::from_rgba(scene.width(), scene.height(), scene.frame(time))
}
