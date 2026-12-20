//! The applet's settings, kept by cosmic-config under `dev.samuelba.CosmicWeatherApplet`.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use cosmic_weather_core::{Location, ProviderChoice, Refresh, Units};
use serde::{Deserialize, Serialize};

pub const VERSION: u64 = 1;

/// What the panel can show next to each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PanelItem {
    Icon,
    Temperature,
    Condition,
    HighLow,
    RainProbability,
    Precipitation,
    Wind,
    Gusts,
    /// The sunrise or the sunset, whichever comes next.
    NextSunEvent,
    FeelsLike,
}

impl PanelItem {
    pub const ALL: [Self; 10] = [
        Self::Icon,
        Self::Temperature,
        Self::FeelsLike,
        Self::Condition,
        Self::HighLow,
        Self::RainProbability,
        Self::Precipitation,
        Self::Wind,
        Self::Gusts,
        Self::NextSunEvent,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Icon => "Icon",
            Self::Temperature => "Temperature",
            Self::Condition => "Condition",
            Self::HighLow => "High and low",
            Self::RainProbability => "Chance of rain",
            Self::Precipitation => "Precipitation",
            Self::Wind => "Wind",
            Self::Gusts => "Gusts",
            Self::NextSunEvent => "Sunrise or sunset",
            Self::FeelsLike => "Feels like",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
#[serde(default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Config {
    pub locations: Vec<Location>,
    /// The id of the location the panel shows; the first one when none has it.
    pub active: String,
    pub provider: ProviderChoice,
    pub units: Units,
    pub time_24h: bool,
    /// What the panel shows, in this order.
    pub panel_items: Vec<PanelItem>,
    /// How many days the popup lists, today included, as far as the source forecasts.
    pub forecast_days: u8,
    /// Whether the chart has a row for the wind.
    pub chart_wind: bool,
    /// Whether the chart has a row for the sunshine.
    pub chart_sunshine: bool,
    /// Whether the popup's sky moves.
    pub animations: bool,
    pub refresh_minutes: u32,
    /// Look for a new release every six hours.
    pub check_updates: bool,
    /// When the last look for a release was, in seconds since 1970.
    pub last_update_check: u64,
    /// The newest release a notification was shown for, so it is shown once.
    pub notified_version: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            locations: Vec::new(),
            active: String::new(),
            provider: ProviderChoice::Auto,
            units: Units::default(),
            time_24h: true,
            panel_items: vec![PanelItem::Icon, PanelItem::Temperature],
            forecast_days: 7,
            chart_wind: true,
            chart_sunshine: true,
            animations: true,
            refresh_minutes: Refresh::DEFAULT_MINUTES,
            check_updates: true,
            last_update_check: 0,
            notified_version: String::new(),
        }
    }
}

impl Config {
    pub fn location(&self) -> Option<&Location> {
        self.locations
            .iter()
            .find(|location| location.id() == self.active)
            .or_else(|| self.locations.first())
    }

    pub fn refresh(&self) -> Refresh {
        Refresh::every_minutes(self.refresh_minutes)
    }

    pub fn shows(&self, item: PanelItem) -> bool {
        self.panel_items.contains(&item)
    }

    /// The panel's items with one added at the end or taken out.
    pub fn with_item(&self, item: PanelItem, shown: bool) -> Vec<PanelItem> {
        let mut items: Vec<_> = self
            .panel_items
            .iter()
            .copied()
            .filter(|other| *other != item)
            .collect();
        if shown {
            items.push(item);
        }
        items
    }

    /// The panel's items with one moved a place towards the start or the end.
    pub fn with_item_moved(&self, item: PanelItem, earlier: bool) -> Vec<PanelItem> {
        moved(&self.panel_items, &item, earlier)
    }
}

/// A list with one entry moved a place towards the start or the end, when there is room.
pub fn moved<T: Clone + PartialEq>(list: &[T], entry: &T, earlier: bool) -> Vec<T> {
    let mut list = list.to_vec();
    let Some(index) = list.iter().position(|other| other == entry) else {
        return list;
    };
    let target = if earlier {
        index.checked_sub(1)
    } else {
        (index + 1 < list.len()).then_some(index + 1)
    };
    if let Some(target) = target {
        list.swap(index, target);
    }
    list
}

/// The config and its handle, or the defaults when cosmic-config cannot be reached.
pub fn load(id: &str) -> (Option<cosmic_config::Config>, Config) {
    match cosmic_config::Config::new(id, VERSION) {
        Ok(handler) => {
            let config = Config::get_entry(&handler).unwrap_or_else(|(errors, config)| {
                for error in errors {
                    tracing::debug!(%error, "config entry");
                }
                config
            });
            (Some(handler), config)
        }
        Err(error) => {
            tracing::warn!(%error, "cannot open the applet's config");
            (None, Config::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> Location {
        Location {
            name: name.to_owned(),
            latitude: if name == "Davos" { 46.8 } else { 47.4 },
            ..Location::default()
        }
    }

    #[test]
    fn defaults_show_the_icon_and_the_temperature() {
        let config = Config::default();
        assert_eq!(
            config.panel_items,
            [PanelItem::Icon, PanelItem::Temperature]
        );
        assert!(config.animations && config.check_updates && config.time_24h);
        assert!(config.chart_wind && config.chart_sunshine);
        assert!(config.location().is_none());
        assert_eq!(config.refresh(), Refresh::default());
    }

    #[test]
    fn the_active_location_falls_back_to_the_first() {
        let config = Config {
            locations: vec![place("Zürich"), place("Davos")],
            active: place("Davos").id(),
            ..Config::default()
        };
        assert_eq!(config.location().map(|l| l.name.as_str()), Some("Davos"));
        let stale = Config {
            active: "gone".to_owned(),
            ..config
        };
        assert_eq!(stale.location().map(|l| l.name.as_str()), Some("Zürich"));
    }

    #[test]
    fn panel_items_are_added_removed_and_moved() {
        let config = Config::default();
        assert!(config.shows(PanelItem::Icon) && !config.shows(PanelItem::Wind));
        let more = Config {
            panel_items: config.with_item(PanelItem::Wind, true),
            ..config.clone()
        };
        assert_eq!(
            more.panel_items,
            [PanelItem::Icon, PanelItem::Temperature, PanelItem::Wind]
        );
        assert_eq!(
            more.with_item(PanelItem::Wind, true),
            more.panel_items,
            "adding twice keeps one"
        );
        assert_eq!(
            more.with_item(PanelItem::Icon, false),
            [PanelItem::Temperature, PanelItem::Wind]
        );
        assert_eq!(
            more.with_item_moved(PanelItem::Wind, true),
            [PanelItem::Icon, PanelItem::Wind, PanelItem::Temperature]
        );
        assert_eq!(
            more.with_item_moved(PanelItem::Wind, false),
            more.panel_items,
            "the last cannot move later"
        );
        assert_eq!(
            more.with_item_moved(PanelItem::Icon, true),
            more.panel_items,
            "the first cannot move earlier"
        );
        assert_eq!(
            more.with_item_moved(PanelItem::Gusts, true),
            more.panel_items
        );
    }

    #[test]
    fn every_panel_item_is_listed_once_with_a_name() {
        let mut seen = std::collections::HashSet::new();
        for item in PanelItem::ALL {
            assert!(seen.insert(item) && !item.label().is_empty());
        }
    }
}
