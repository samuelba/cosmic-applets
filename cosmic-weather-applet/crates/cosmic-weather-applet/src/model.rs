//! What the applet knows and shows, apart from the window it shows it in.

use std::collections::HashSet;

use cosmic_applet_update::{InstallKind, Release};
use cosmic_weather_core::{Clock, Condition, Day, Error, Forecast, Location, Moment, UnixTime};
use semver::Version;

use crate::config::Config;
use crate::scene::{Sky, Spec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Main,
    Settings,
}

/// The settings that fold open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Provider,
    Temperature,
    Speed,
    Precipitation,
    Refresh,
    Days,
    PanelItems,
}

/// The search for a place to add.
#[derive(Debug, Default)]
pub struct Search {
    pub query: String,
    /// Counts the queries, so that an answer to an older one is dropped.
    pub generation: u64,
    pub results: Vec<Location>,
    pub busy: bool,
    /// The query has been answered, so no results means nothing was found.
    pub answered: bool,
    pub error: Option<String>,
}

impl Search {
    /// An empty search that no answer to this one can be taken for.
    #[must_use]
    pub fn cleared(&self) -> Self {
        Self {
            generation: self.generation + 1,
            ..Self::default()
        }
    }
}

#[derive(Debug)]
pub struct Update {
    pub kind: InstallKind,
    pub available: Option<Release>,
    pub installing: bool,
    pub error: Option<String>,
}

impl Default for Update {
    fn default() -> Self {
        Self {
            kind: InstallKind::Other,
            available: None,
            installing: false,
            error: None,
        }
    }
}

/// Weather to show instead of the real one, to see what each kind looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Demo {
    pub condition: Condition,
    pub night: bool,
}

impl Demo {
    /// Reads e.g. `thunderstorm` or `partly-cloudy,night`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(',').map(str::trim);
        let name = parts.next()?.to_lowercase().replace(['-', '_', ' '], "");
        let condition = Condition::ALL
            .into_iter()
            .find(|condition| format!("{condition:?}").to_lowercase() == name)?;
        let night = parts.next().is_some_and(|part| part == "night");
        Some(Self { condition, night })
    }
}

#[derive(Debug)]
pub struct Model {
    pub page: Page,
    pub config: Config,
    pub now: UnixTime,
    /// The forecast of the active location.
    pub weather: Option<Forecast>,
    /// The clock of the active location.
    pub clock: Clock,
    pub loading: bool,
    /// Why the last fetch failed.
    pub error: Option<Error>,
    /// The day the chart shows; today when none is chosen.
    pub selected_day: Option<usize>,
    pub open: HashSet<Section>,
    pub search: Search,
    pub update: Update,
    pub demo: Option<Demo>,
    /// How long the popup's sky has been moving, in seconds.
    pub scene_time: f32,
    /// The sky behind the weather, while the popup shows it.
    pub sky: Option<Sky>,
    /// The drawing of the chart, kept until what it shows changes.
    pub chart: crate::view::chart::Drawing,
    /// The version that is running.
    pub version: &'static str,
}

impl Model {
    pub fn new(config: Config, now: UnixTime) -> Self {
        let mut model = Self {
            page: Page::Main,
            config,
            now,
            weather: None,
            clock: Clock::utc(),
            loading: false,
            error: None,
            selected_day: None,
            open: HashSet::new(),
            search: Search::default(),
            update: Update::default(),
            demo: None,
            scene_time: 0.0,
            sky: None,
            chart: crate::view::chart::Drawing::default(),
            version: env!("CARGO_PKG_VERSION"),
        };
        model.set_weather(None);
        model
    }

    pub fn location(&self) -> Option<&Location> {
        self.config.location()
    }

    /// Shows another forecast, or none, and sets the clock to the place's time.
    pub fn set_weather(&mut self, weather: Option<Forecast>) {
        let timezone = weather
            .as_ref()
            .map(|forecast| forecast.timezone.as_str())
            .or_else(|| self.location().map(|location| location.timezone.as_str()))
            .unwrap_or_default();
        self.clock = Clock::new(timezone);
        self.weather = weather;
        self.selected_day = None;
        self.chart.clear();
    }

    /// Keeps the sky in step with the weather: painted anew when the weather is another,
    /// moved on when `moved`, and dropped while nobody sees it.
    pub fn show_sky(&mut self, visible: bool, size: (f32, f32), scale: f32, moved: bool) {
        let Some(spec) = Spec::of(self).filter(|_| visible) else {
            self.sky = None;
            return;
        };
        match &mut self.sky {
            Some(sky) if sky.shows(&spec, scale) => {
                if moved {
                    sky.move_to(self.scene_time);
                }
            }
            _ => self.sky = Some(Sky::new(spec, size, scale, self.scene_time)),
        }
    }

    /// What holds now; `None` without a forecast or when it no longer reaches the present.
    pub fn moment(&self) -> Option<Moment> {
        let moment = self.weather.as_ref()?.moment(self.now)?;
        Some(match self.demo {
            Some(demo) => Moment {
                condition: Some(demo.condition),
                night: demo.night,
                ..moment
            },
            None => moment,
        })
    }

    /// Which of the forecast's days is today.
    pub fn today(&self) -> Option<usize> {
        self.weather.as_ref()?.day_index_at(self.now)
    }

    /// The day the chart shows.
    pub fn day_index(&self) -> Option<usize> {
        let days = self.weather.as_ref()?.days.len();
        let today = self.today();
        let end = today.map_or(days, |today| {
            days.min(today + usize::from(self.config.forecast_days))
        });
        self.selected_day
            .filter(|index| *index < end && today.is_none_or(|today| *index >= today))
            .or(today)
    }

    pub fn day(&self) -> Option<&Day> {
        self.weather.as_ref()?.days.get(self.day_index()?)
    }

    /// The days from today on, each with its place among the forecast's days.
    pub fn days(&self) -> impl Iterator<Item = (usize, &Day)> {
        let first = self.today().unwrap_or(usize::MAX);
        self.weather
            .iter()
            .flat_map(|forecast| forecast.days.iter().enumerate())
            .filter(move |(index, _)| *index >= first)
            .take(usize::from(self.config.forecast_days))
    }

    /// The installed version is newer than the running one: a restart finishes the update.
    pub fn restart_pending(&self) -> Option<&Version> {
        match &self.update.kind {
            InstallKind::Script {
                installed: Some(installed),
            } => {
                let running = Version::parse(self.version).ok()?;
                (installed > &running).then_some(installed)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use cosmic_weather_core::{Current, HOUR, Hour, Source};

    use super::*;

    pub const NOON: UnixTime = 1_797_332_400;
    const DAY: UnixTime = 24 * HOUR;

    /// Three days of weather in UTC from midnight before `NOON`, which is 11:00.
    pub fn forecast() -> Forecast {
        let midnight = NOON - 11 * HOUR;
        let mut forecast = Forecast::empty(Source::MeteoSwiss, NOON - 600, "UTC");
        forecast.hours = (0..72_u8)
            .map(|index| Hour {
                time: midnight + UnixTime::from(index) * HOUR,
                temperature: 5.0 + f32::from(index % 24) / 2.0,
                precipitation: if index == 12 { 1.4 } else { 0.0 },
                precipitation_probability: Some(if (12..15).contains(&index) { 60 } else { 10 }),
                condition: Some(Condition::PartlyCloudy),
                wind_speed: Some(12.0),
                wind_direction: Some(225.0),
                gusts: Some(31.0),
                apparent: Some(3.0),
                ..Hour::default()
            })
            .collect();
        forecast.days = (0..3_u8)
            .map(|index| {
                let start = midnight + UnixTime::from(index) * DAY;
                Day {
                    start,
                    condition: Some(Condition::RainShowers),
                    low: 2.0 - f32::from(index),
                    high: 11.0 + f32::from(index),
                    precipitation: 1.4,
                    precipitation_probability: Some(60),
                    sunrise: Some(start + 8 * HOUR),
                    sunset: Some(start + 16 * HOUR + 35 * 60),
                    ..Day::default()
                }
            })
            .collect();
        forecast.current = Some(Current {
            time: NOON - 600,
            temperature: 10.6,
            condition: Some(Condition::MostlyClear),
            night: false,
            apparent: None,
            humidity: Some(71.0),
            wind_speed: None,
            wind_direction: None,
            gusts: None,
            precipitation: None,
            cloud_cover: None,
        });
        forecast
    }

    pub fn model() -> Model {
        let config = Config {
            locations: vec![Location {
                name: "Zürich".into(),
                region: "8052".into(),
                country: "Switzerland".into(),
                country_code: "CH".into(),
                timezone: "UTC".into(),
                meteoswiss_point: Some(805_200),
                ..Location::default()
            }],
            ..Config::default()
        };
        let mut model = Model::new(config, NOON);
        model.set_weather(Some(forecast()));
        model
    }

    #[test]
    fn the_moment_is_now_unless_a_demo_says_otherwise() {
        let mut model = model();
        let moment = model.moment().unwrap();
        assert_eq!(moment.condition, Some(Condition::MostlyClear));
        assert!(!moment.night);
        model.demo = Demo::parse("heavy-snow, night");
        let shown = model.moment().unwrap();
        assert_eq!(shown.condition, Some(Condition::HeavySnow));
        assert!(shown.night);
        assert!((shown.temperature - moment.temperature).abs() < f32::EPSILON);

        model.now = NOON + 30 * DAY;
        assert!(model.moment().is_none(), "the forecast is long over");
        assert!(Model::new(Config::default(), NOON).moment().is_none());
    }

    #[test]
    fn demos_are_read_by_name() {
        assert_eq!(
            Demo::parse("Thunderstorm"),
            Some(Demo {
                condition: Condition::Thunderstorm,
                night: false
            })
        );
        assert_eq!(
            Demo::parse("partly_cloudy,night").map(|demo| (demo.condition, demo.night)),
            Some((Condition::PartlyCloudy, true))
        );
        assert_eq!(Demo::parse("sharknado"), None);
        for condition in Condition::ALL {
            let name = format!("{condition:?}");
            assert_eq!(
                Demo::parse(&name).map(|demo| demo.condition),
                Some(condition)
            );
        }
    }

    #[test]
    fn only_the_chosen_number_of_days_is_listed_and_charted() {
        let mut model = model();
        model.config.forecast_days = 2;
        let listed: Vec<usize> = model.days().map(|(index, _)| index).collect();
        assert_eq!(listed, [0, 1]);
        model.selected_day = Some(2);
        assert_eq!(model.day_index(), Some(0), "a day beyond the list");
        model.selected_day = Some(1);
        assert_eq!(model.day_index(), Some(1));
        model.config.forecast_days = 16;
        assert_eq!(model.days().count(), forecast().days.len());
    }

    #[test]
    fn the_chart_shows_today_until_another_day_is_chosen() {
        let mut model = model();
        assert_eq!(model.today(), Some(0));
        assert_eq!(model.day_index(), Some(0));
        model.selected_day = Some(2);
        assert_eq!(model.day_index(), Some(2));
        assert!((model.day().unwrap().high - 13.0).abs() < f32::EPSILON);
        model.selected_day = Some(9);
        assert_eq!(model.day_index(), Some(0), "a day that is gone");

        model.now = NOON + DAY;
        model.selected_day = Some(0);
        assert_eq!(model.day_index(), Some(1), "yesterday is not shown");
        let listed: Vec<usize> = model.days().map(|(index, _)| index).collect();
        assert_eq!(listed, [1, 2]);

        model.set_weather(Some(forecast()));
        assert_eq!(model.selected_day, None);
        model.set_weather(None);
        assert_eq!(model.days().count(), 0);
        assert!(model.day().is_none());
    }

    #[test]
    fn a_newer_installed_version_asks_for_a_restart() {
        let mut model = model();
        assert!(model.restart_pending().is_none());
        model.version = "0.1.0";
        model.update.kind = InstallKind::Script {
            installed: Some(Version::new(0, 2, 0)),
        };
        assert_eq!(model.restart_pending(), Some(&Version::new(0, 2, 0)));
        model.version = "0.2.0";
        assert!(model.restart_pending().is_none());
        model.update.kind = InstallKind::Script { installed: None };
        assert!(model.restart_pending().is_none());
    }

    #[test]
    fn a_cleared_search_takes_no_answer_to_the_one_before() {
        let search = Search {
            query: "zur".to_owned(),
            generation: 4,
            busy: true,
            ..Search::default()
        };
        let cleared = search.cleared();
        assert_eq!(cleared.generation, 5);
        assert!(cleared.query.is_empty() && !cleared.busy && !cleared.answered);
    }

    #[test]
    fn the_sky_is_painted_while_it_is_seen_and_follows_the_weather() {
        const SIZE: (f32, f32) = (80.0, 40.0);
        let mut model = model();
        model.show_sky(false, SIZE, 1.0, false);
        assert!(model.sky.is_none());

        model.show_sky(true, SIZE, 1.0, false);
        let first = model.sky.as_ref().unwrap().frame.clone();
        model.show_sky(true, SIZE, 1.0, false);
        assert_eq!(model.sky.as_ref().unwrap().frame, first, "nothing moved");

        model.scene_time = 2.0;
        model.show_sky(true, SIZE, 1.0, true);
        assert_ne!(
            model.sky.as_ref().unwrap().frame,
            first,
            "the clouds drifted"
        );

        let drifted = model.sky.as_ref().unwrap().frame.clone();
        model.demo = Demo::parse("snow,night");
        model.show_sky(true, SIZE, 1.0, false);
        assert_ne!(model.sky.as_ref().unwrap().frame, drifted, "other weather");
        model.show_sky(true, SIZE, 2.0, false);
        assert!(
            model
                .sky
                .as_ref()
                .unwrap()
                .shows(&Spec::of(&model).unwrap(), 2.0)
        );

        model.set_weather(None);
        model.show_sky(true, SIZE, 1.0, false);
        assert!(model.sky.is_none());
    }
}
