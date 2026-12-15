//! The forecast the weather applet shows, whoever it comes from: the model, the units it is
//! shown in, the clock of the place it is for, and what the providers have in common.

mod clock;
mod condition;
mod error;
pub mod http;
mod location;
mod model;
mod provider;
mod refresh;
mod units;

pub use clock::Clock;
pub use condition::{Condition, Intensity, PrecipitationKind};
pub use error::Error;
pub use location::Location;
pub use model::{
    Current, Day, Forecast, Hour, Moment, Source, SunEvent, SunEventKind, Warning, WarningKind,
};
pub use provider::{Provider, ProviderChoice, ProviderKind, with_fallback};
pub use refresh::Refresh;
pub use units::{PrecipitationUnit, SpeedUnit, TemperatureUnit, Units};

/// Seconds since 1970, as every time in the model is.
pub type UnixTime = i64;

pub const HOUR: UnixTime = 3600;
