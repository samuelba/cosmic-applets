//! The chosen day by the hour: the weather's icons, the wind, the sunshine, the temperature as a
//! line, and what falls as bars with the chance of it. The settings can leave out the wind and the
//! sunshine. Every day takes the same room, so that the popup keeps its height from one day to
//! the next.

use std::cell::Cell;

use cosmic::iced::alignment::{Horizontal, Vertical};
use cosmic::iced::core::svg;
use cosmic::iced::{Color, Length, Point, Rectangle, Size, mouse};
use cosmic::widget::canvas::{
    self, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke, Style, Text, gradient::Linear,
};
use cosmic::widget::{self, Canvas};
use cosmic_weather_core::{Day, HOUR, Hour, UnixTime};

use super::El;
use crate::app::Message;
use crate::config::Config;
use crate::icons;
use crate::model::Model;
use crate::palette;
use crate::panel::wind_glyph;

const PAD: f32 = 14.0;
const ICON: f32 = 24.0;
const ICON_Y: f32 = 16.0;
const ICONS_BOTTOM: f32 = 32.0;
const ARROW: f32 = 15.0;
/// Where the wind's arrows and speeds lie in their row, and how tall the row is.
const ARROW_Y: f32 = 8.0;
const SPEED_Y: f32 = 23.0;
const WIND_HEIGHT: f32 = 34.0;
/// How tall a whole hour of sun makes its bar, and how tall the row of bars is.
const SUN_HEIGHT: f32 = 18.0;
const SUN_ROW: f32 = SUN_HEIGHT + 4.0;
const LINE_HEIGHT: f32 = 52.0;
const BARS_HEIGHT: f32 = 26.0;
const LABEL_SIZE: f32 = 11.0;
/// The least amount in mm, and the least chance in percent, that are worth showing.
const LEAST_AMOUNT: f32 = 0.05;
const LEAST_CHANCE: u8 = 10;
/// Every how many hours an icon and the labels show.
const STEP: u8 = 3;
/// The fewest degrees the temperature axis spans, so a steady day is a flat line.
const LEAST_SPAN: f32 = 6.0;
/// The amount in mm the bars are scaled to at least, so drizzle stays small.
const LEAST_PEAK: f32 = 2.0;

/// The chart as last drawn, and the colour of its text, which the theme sets.
#[derive(Debug, Default)]
pub struct Drawing {
    cache: canvas::Cache,
    ink: Cell<Option<Color>>,
}

impl Drawing {
    pub fn clear(&self) {
        self.cache.clear();
    }

    /// The chart as last drawn, unless the theme changed its text's colour since.
    fn draw(
        &self,
        renderer: &cosmic::Renderer,
        size: Size,
        ink: Color,
        paint: impl FnOnce(&mut Frame),
    ) -> Geometry<cosmic::Renderer> {
        if self.ink.replace(Some(ink)) != Some(ink) {
            self.cache.clear();
        }
        self.cache.draw(renderer, size, paint)
    }
}

/// Where the chart's parts lie from top to bottom, which the rows it shows decide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// Where the shading of the night and the mark of the present begin.
    pub shade_top: f32,
    /// Where the sunshine's bars stand.
    pub sun_bottom: f32,
    pub line_top: f32,
    pub line_bottom: f32,
    /// Where what falls stands, and where the temperature's area fades out.
    pub baseline: f32,
    pub chances: f32,
    pub hours: f32,
    pub height: f32,
}

impl Layout {
    pub fn new(wind: bool, sunshine: bool) -> Self {
        let shade_top = ICONS_BOTTOM + if wind { WIND_HEIGHT } else { 0.0 };
        let sun_bottom = shade_top + if sunshine { SUN_ROW } else { 0.0 };
        let line_top = sun_bottom + 20.0;
        let line_bottom = line_top + LINE_HEIGHT;
        let baseline = line_bottom + 8.0 + BARS_HEIGHT;
        let chances = baseline + 12.0;
        let hours = chances + 18.0;
        Self {
            shade_top,
            sun_bottom,
            line_top,
            line_bottom,
            baseline,
            chances,
            hours,
            height: hours + 14.0,
        }
    }

    fn of(config: &Config) -> Self {
        Self::new(config.chart_wind, config.chart_sunshine)
    }
}

/// Where the hours lie from left to right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slots {
    pub width: f32,
    pub count: usize,
}

impl Slots {
    #[allow(clippy::cast_precision_loss)]
    pub fn slot(self) -> f32 {
        (self.width - 2.0 * PAD) / self.count.max(1) as f32
    }

    /// Where a point in time lies, counted in hours from the first hour's start.
    pub fn x(self, hours: f32) -> f32 {
        PAD + hours * self.slot()
    }

    /// The middle of an hour.
    #[allow(clippy::cast_precision_loss)]
    pub fn middle(self, index: usize) -> f32 {
        self.x(index as f32 + 0.5)
    }
}

/// The most that may fall in an hour: the top of the likely range when the source gives one.
fn most(hour: &Hour) -> f32 {
    hour.precipitation_range
        .map_or(hour.precipitation, |(_, most)| most.max(hour.precipitation))
}

/// How much of an hour the sun shines, from 0 to 1.
pub fn sun_share(minutes: f32) -> f32 {
    (minutes / 60.0).clamp(0.0, 1.0)
}

/// Maps values to heights: the highest value at the top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale {
    pub low: f32,
    pub high: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Scale {
    pub fn y(self, value: f32) -> f32 {
        let span = (self.high - self.low).max(f32::EPSILON);
        self.bottom - (value - self.low) / span * (self.bottom - self.top)
    }
}

/// The scale of a day's temperatures, widened around their middle when they hardly change.
pub fn temperature_scale(hours: &[Hour], top: f32, bottom: f32) -> Scale {
    let (low, high) = hours
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), hour| {
            (low.min(hour.temperature), high.max(hour.temperature))
        });
    let (low, high) = if low > high { (0.0, 0.0) } else { (low, high) };
    let missing = (LEAST_SPAN - (high - low)).max(0.0) / 2.0;
    Scale {
        low: low - missing,
        high: high + missing,
        top,
        bottom,
    }
}

/// How many hours after the first hour's start a time is; `None` outside the hours.
#[allow(clippy::cast_precision_loss)]
pub fn position(hours: &[Hour], time: UnixTime) -> Option<f32> {
    let first = hours.first()?.time;
    let end = hours.last()?.time + HOUR;
    (first..=end)
        .contains(&time)
        .then(|| (time - first) as f32 / HOUR as f32)
}

/// The control points that take a smooth curve through `points`: for each point after the
/// first, the two handles and the point itself. The curve never leaves the heights of the two
/// points it runs between, so it shows no highs and lows that are not in the data.
pub fn smooth(points: &[(f32, f32)]) -> Vec<[(f32, f32); 3]> {
    const TENSION: f32 = 1.0 / 6.0;
    let at = |index: isize| {
        let last = points.len().saturating_sub(1);
        points[usize::try_from(index).unwrap_or(0).min(last)]
    };
    (1..points.len())
        .map(|index| {
            let index = isize::try_from(index).unwrap_or(isize::MAX);
            let (before, from, to, after) =
                (at(index - 2), at(index - 1), at(index), at(index + 1));
            let (low, high) = (from.1.min(to.1), from.1.max(to.1));
            let first = (
                from.0 + (to.0 - before.0) * TENSION,
                (from.1 + (to.1 - before.1) * TENSION).clamp(low, high),
            );
            let second = (
                to.0 - (after.0 - from.0) * TENSION,
                (to.1 - (after.1 - from.1) * TENSION).clamp(low, high),
            );
            [first, second, to]
        })
        .collect()
}

/// The highest chance of rain or snow in each stretch of `STEP` hours, with the middle of the
/// stretch counted in hours.
#[allow(clippy::cast_precision_loss)]
pub fn chances(hours: &[Hour]) -> Vec<(f32, u8)> {
    hours
        .chunks(usize::from(STEP))
        .enumerate()
        .filter_map(|(index, stretch)| {
            let chance = stretch
                .iter()
                .filter_map(|hour| hour.precipitation_probability)
                .max()?;
            let middle = (index * usize::from(STEP)) as f32 + stretch.len() as f32 / 2.0;
            Some((middle, chance))
        })
        .collect()
}

pub fn view(model: &Model) -> Option<El<'_>> {
    let forecast = model.weather.as_ref()?;
    let index = model.day_index()?;
    let day = forecast.days.get(index)?;
    let hours = forecast.day_hours(index);
    if hours.len() < 2 {
        return None;
    }
    let layout = Layout::of(&model.config);
    let chart = Canvas::new(Chart {
        model,
        day,
        hours,
        layout,
    })
    .width(Length::Fill)
    .height(Length::Fixed(layout.height));
    Some(widget::container(chart).padding([4, 0, 0, 0]).into())
}

struct Chart<'a> {
    model: &'a Model,
    day: &'a Day,
    hours: &'a [Hour],
    layout: Layout,
}

impl canvas::Program<Message, cosmic::Theme, cosmic::Renderer> for Chart<'_> {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &cosmic::Renderer,
        theme: &cosmic::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<cosmic::Renderer>> {
        let ink: Color = theme.cosmic().on_bg_color().into();
        let drawing = self
            .model
            .chart
            .draw(renderer, bounds.size(), ink, |frame| {
                let slots = Slots {
                    width: frame.width(),
                    count: self.hours.len(),
                };
                self.night(frame, slots, ink);
                self.icons(frame, slots);
                if self.model.config.chart_wind {
                    self.wind(frame, slots, ink);
                }
                if self.model.config.chart_sunshine {
                    self.sunshine(frame, slots, ink);
                }
                self.temperature(frame, slots, ink);
                self.precipitation(frame, slots, ink);
                self.axis(frame, slots, ink);
                self.now(frame, slots, ink);
            });
        vec![drawing]
    }
}

/// A square around its middle.
fn square(x: f32, y: f32, side: f32) -> Rectangle {
    Rectangle::new(
        Point::new(x - side / 2.0, y - side / 2.0),
        Size::new(side, side),
    )
}

fn label(content: String, x: f32, y: f32, color: Color) -> Text {
    Text {
        content,
        position: Point::new(x, y),
        color,
        size: LABEL_SIZE.into(),
        font: cosmic::font::default(),
        align_x: Horizontal::Center.into(),
        align_y: Vertical::Center,
        ..Text::default()
    }
}

/// Continues a path with a smooth curve through the points after the first.
fn curve(builder: &mut canvas::path::Builder, points: &[(f32, f32)]) {
    for [a, b, to] in smooth(points) {
        builder.bezier_curve_to(
            Point::new(a.0, a.1),
            Point::new(b.0, b.1),
            Point::new(to.0, to.1),
        );
    }
}

/// Starts a path at the first point and takes a smooth curve through the others.
fn trace(builder: &mut canvas::path::Builder, points: &[(f32, f32)]) {
    if let Some(first) = points.first() {
        builder.move_to(Point::new(first.0, first.1));
    }
    curve(builder, points);
}

/// The colours of the scale's temperatures from its top to its bottom.
fn warmth(scale: Scale, opacity: f32) -> Linear {
    const STOPS: u8 = 6;
    let ends = (Point::new(0.0, scale.top), Point::new(0.0, scale.bottom));
    (0..STOPS).fold(Linear::new(ends.0, ends.1), |gradient, stop| {
        let offset = f32::from(stop) / f32::from(STOPS - 1);
        let celsius = scale.high - (scale.high - scale.low) * offset;
        gradient.add_stop(
            offset,
            palette::alpha(palette::temperature(celsius), opacity),
        )
    })
}

impl Chart<'_> {
    /// Whether an hour gets an icon and labels.
    fn marked(&self, hour: &Hour) -> bool {
        self.model.clock.hour(hour.time).is_multiple_of(STEP)
    }

    /// Shades the hours before sunrise and after sunset.
    fn night(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let (Some(sunrise), Some(sunset)) = (self.day.sunrise, self.day.sunset) else {
            return;
        };
        #[allow(clippy::cast_precision_loss)]
        let end = self.hours.len() as f32;
        let rise = position(self.hours, sunrise).unwrap_or(0.0);
        let set = position(self.hours, sunset).unwrap_or(end);
        let shade = palette::alpha(ink, 0.055);
        for (from, to) in [(0.0, rise), (set, end)] {
            if to > from {
                let shape = Path::rounded_rectangle(
                    Point::new(slots.x(from), self.layout.shade_top),
                    Size::new(
                        slots.x(to) - slots.x(from),
                        self.layout.baseline - self.layout.shade_top,
                    ),
                    4.0.into(),
                );
                frame.fill(&shape, shade);
            }
        }
    }

    /// The middle of each stretch of `STEP` hours from left to right, with the hour that stands
    /// for the stretch.
    fn stretches(&self, slots: Slots) -> impl Iterator<Item = (f32, &Hour)> {
        self.hours
            .iter()
            .enumerate()
            .filter(|(_, hour)| self.marked(hour))
            .map(move |(index, hour)| {
                #[allow(clippy::cast_precision_loss)]
                let middle = slots.x(index as f32 + f32::from(STEP) / 2.0);
                (middle, self.hours.get(index + 1).unwrap_or(hour))
            })
    }

    fn icons(&self, frame: &mut Frame, slots: Slots) {
        for (middle, shown) in self.stretches(slots) {
            let night = self
                .model
                .weather
                .as_ref()
                .is_some_and(|forecast| forecast.is_night(shown.time + HOUR / 2));
            let handle = icons::condition_svg(shown.condition, night);
            frame.draw_svg(square(middle, ICON_Y, ICON), svg::Svg::new(handle));
        }
    }

    /// Where the wind blows to, as arrows, with its speed below.
    fn wind(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let units = self.model.config.units;
        for (middle, shown) in self.stretches(slots) {
            let Some(speed) = shown.wind_speed else {
                continue;
            };
            let arrow = icons::glyph_svg(wind_glyph(shown.wind_direction));
            frame.draw_svg(
                square(middle, ICONS_BOTTOM + ARROW_Y, ARROW),
                svg::Svg::new(arrow),
            );
            frame.fill_text(label(
                units.speed_number(speed),
                middle,
                ICONS_BOTTOM + SPEED_Y,
                ink,
            ));
        }
    }

    /// How many minutes of each hour the sun shines, as bars up to a whole hour.
    fn sunshine(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        if self
            .hours
            .iter()
            .all(|hour| hour.sunshine_minutes.is_none())
        {
            return;
        }
        let bottom = self.layout.sun_bottom;
        frame.stroke(
            &Path::line(
                Point::new(slots.x(0.0), bottom + 0.5),
                Point::new(slots.width - PAD, bottom + 0.5),
            ),
            Stroke::default()
                .with_color(palette::alpha(ink, 0.1))
                .with_width(1.0),
        );
        let width = (slots.slot() * 0.5).max(2.0);
        for (index, hour) in self.hours.iter().enumerate() {
            let Some(share) = hour.sunshine_minutes.map(sun_share) else {
                continue;
            };
            if share < 0.02 {
                continue;
            }
            let height = (SUN_HEIGHT * share).max(1.5);
            let shape = Path::rounded_rectangle(
                Point::new(slots.middle(index) - width / 2.0, bottom - height),
                Size::new(width, height),
                (width / 2.0).min(2.0).into(),
            );
            frame.fill(&shape, palette::alpha(palette::SUN, 0.4 + 0.5 * share));
        }
    }

    fn temperature(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let scale = temperature_scale(self.hours, self.layout.line_top, self.layout.line_bottom);
        let points: Vec<(f32, f32)> = self
            .hours
            .iter()
            .enumerate()
            .map(|(index, hour)| (slots.middle(index), scale.y(hour.temperature)))
            .collect();
        let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else {
            return;
        };
        if self
            .hours
            .iter()
            .any(|hour| hour.temperature_range.is_some())
        {
            frame.fill(&self.likely_band(slots, scale), warmth(scale, 0.16));
        }

        let baseline = self.layout.baseline;
        let area = Path::new(|builder| {
            trace(builder, &points);
            builder.line_to(Point::new(last.0, baseline));
            builder.line_to(Point::new(first.0, baseline));
            builder.close();
        });
        let fade = Linear::new(Point::new(0.0, scale.top), Point::new(0.0, baseline))
            .add_stop(0.0, palette::alpha(palette::temperature(scale.high), 0.26))
            .add_stop(1.0, palette::alpha(palette::temperature(scale.low), 0.0));
        frame.fill(&area, fade);

        frame.stroke(
            &Path::new(|builder| trace(builder, &points)),
            Stroke {
                style: Style::Gradient(warmth(scale, 1.0).into()),
                width: 2.6,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            },
        );

        let units = self.model.config.units;
        for (hour, (x, y)) in self.hours.iter().zip(points) {
            if self.marked(hour) {
                let dot = Path::circle(Point::new(x, y), 2.6);
                frame.fill(&dot, palette::temperature(hour.temperature));
                frame.fill_text(label(units.temperature(hour.temperature), x, y - 11.0, ink));
            }
        }
    }

    /// The band the temperature most likely stays in.
    fn likely_band(&self, slots: Slots, scale: Scale) -> Path {
        let edge = |pick: fn((f32, f32)) -> f32| -> Vec<(f32, f32)> {
            self.hours
                .iter()
                .enumerate()
                .map(|(index, hour)| {
                    let range = hour
                        .temperature_range
                        .unwrap_or((hour.temperature, hour.temperature));
                    let y = scale.y(pick(range));
                    (
                        slots.middle(index),
                        y.clamp(scale.top - 8.0, scale.bottom + 8.0),
                    )
                })
                .collect()
        };
        let upper = edge(|range| range.1);
        let mut lower = edge(|range| range.0);
        lower.reverse();
        Path::new(|builder| {
            trace(builder, &upper);
            if let Some(turn) = lower.first() {
                builder.line_to(Point::new(turn.0, turn.1));
            }
            curve(builder, &lower);
            builder.close();
        })
    }

    fn precipitation(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let units = self.model.config.units;
        let baseline = self.layout.baseline;
        frame.stroke(
            &Path::line(
                Point::new(slots.x(0.0), baseline + 0.5),
                Point::new(slots.width - PAD, baseline + 0.5),
            ),
            Stroke::default()
                .with_color(palette::alpha(ink, 0.14))
                .with_width(1.0),
        );
        if self.hours.iter().any(|hour| most(hour) >= LEAST_AMOUNT) {
            let peak = self.hours.iter().map(most).fold(LEAST_PEAK, f32::max);
            let scale = Scale {
                low: 0.0,
                high: peak,
                top: baseline - BARS_HEIGHT,
                bottom: baseline,
            };
            let width = (slots.slot() * 0.62).max(2.0);
            let bar = |frame: &mut Frame, index: usize, amount: f32, color: Color| {
                let top = scale.y(amount).min(baseline - 1.5);
                let shape = Path::rounded_rectangle(
                    Point::new(slots.middle(index) - width / 2.0, top),
                    Size::new(width, baseline - top),
                    (width / 2.0).min(2.5).into(),
                );
                frame.fill(&shape, color);
            };
            for (index, hour) in self.hours.iter().enumerate() {
                if most(hour) > hour.precipitation && most(hour) >= LEAST_AMOUNT {
                    bar(
                        frame,
                        index,
                        most(hour),
                        palette::alpha(palette::RAIN, 0.28),
                    );
                }
                if hour.precipitation >= LEAST_AMOUNT {
                    bar(frame, index, hour.precipitation, palette::RAIN);
                }
            }
            let wettest = self
                .hours
                .iter()
                .enumerate()
                .filter(|(_, hour)| hour.precipitation >= LEAST_AMOUNT)
                .max_by(|(_, a), (_, b)| a.precipitation.total_cmp(&b.precipitation));
            if let Some((index, hour)) = wettest {
                let x = slots
                    .middle(index)
                    .clamp(PAD + 20.0, slots.width - PAD - 20.0);
                let y = scale.y(most(hour)).min(baseline - 1.5) - 8.0;
                let amount = units.precipitation(hour.precipitation);
                frame.fill_text(label(amount, x, y, palette::alpha(ink, 0.8)));
            }
        }
        for (middle, chance) in chances(self.hours) {
            if chance >= LEAST_CHANCE {
                let strength = 0.55 + 0.45 * f32::from(chance.min(100)) / 100.0;
                let color = palette::alpha(palette::mix(ink, palette::RAIN, 0.75), strength);
                frame.fill_text(label(
                    format!("{chance}%"),
                    slots.x(middle),
                    self.layout.chances,
                    color,
                ));
            }
        }
    }

    fn axis(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let clock = &self.model.clock;
        let baseline = self.layout.baseline;
        for (index, hour) in self.hours.iter().enumerate() {
            if self.marked(hour) {
                #[allow(clippy::cast_precision_loss)]
                let x = slots.x(index as f32);
                let name = clock.hour_label(hour.time, self.model.config.time_24h);
                frame.fill_text(label(
                    name,
                    x.max(PAD + 8.0),
                    self.layout.hours,
                    palette::alpha(ink, 0.6),
                ));
                frame.stroke(
                    &Path::line(Point::new(x, baseline + 1.0), Point::new(x, baseline + 5.0)),
                    Stroke::default()
                        .with_color(palette::alpha(ink, 0.25))
                        .with_width(1.0),
                );
            }
        }
    }

    /// Marks the present on today's chart.
    fn now(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let Some(at) = position(self.hours, self.model.now) else {
            return;
        };
        let x = slots.x(at);
        frame.stroke(
            &Path::line(
                Point::new(x, self.layout.shade_top),
                Point::new(x, self.layout.baseline),
            ),
            Stroke {
                style: Style::Solid(palette::alpha(ink, 0.5)),
                width: 1.0,
                line_dash: LineDash {
                    segments: &[3.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default()
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hours(temperatures: &[f32]) -> Vec<Hour> {
        temperatures
            .iter()
            .enumerate()
            .map(|(index, temperature)| Hour {
                time: 1000 + UnixTime::try_from(index).unwrap() * HOUR,
                temperature: *temperature,
                precipitation_probability: Some(u8::try_from(index * 10).unwrap()),
                ..Hour::default()
            })
            .collect()
    }

    #[test]
    fn the_hours_spread_evenly_between_the_margins() {
        let slots = Slots {
            width: 2.0 * PAD + 240.0,
            count: 24,
        };
        assert!((slots.slot() - 10.0).abs() < 1e-4);
        assert!((slots.x(0.0) - PAD).abs() < 1e-4);
        assert!((slots.middle(0) - (PAD + 5.0)).abs() < 1e-4);
        assert!((slots.x(24.0) - (PAD + 240.0)).abs() < 1e-4);
        let none = Slots {
            width: 100.0,
            count: 0,
        };
        assert!(none.slot().is_finite());
    }

    #[test]
    fn a_row_left_out_gives_its_room_back() {
        let all = Layout::new(true, true);
        let calm = Layout::new(false, true);
        let dull = Layout::new(true, false);
        let bare = Layout::new(false, false);
        assert!((all.height - calm.height - WIND_HEIGHT).abs() < 1e-3);
        assert!((all.height - dull.height - SUN_ROW).abs() < 1e-3);
        assert!((all.height - bare.height - WIND_HEIGHT - SUN_ROW).abs() < 1e-3);
        for layout in [all, calm, dull, bare] {
            assert!(layout.shade_top >= ICONS_BOTTOM);
            assert!(layout.sun_bottom >= layout.shade_top);
            assert!((layout.line_bottom - layout.line_top - LINE_HEIGHT).abs() < 1e-3);
            assert!(layout.baseline < layout.chances && layout.hours < layout.height);
        }
    }

    #[test]
    fn warm_is_up_and_a_steady_day_stays_in_the_middle() {
        let scale = temperature_scale(&hours(&[2.0, 8.0, 12.0]), 10.0, 110.0);
        assert!((scale.y(12.0) - 10.0).abs() < 1e-3);
        assert!((scale.y(2.0) - 110.0).abs() < 1e-3);
        assert!(scale.y(8.0) < scale.y(2.0));

        let flat = temperature_scale(&hours(&[5.0, 5.0]), 10.0, 110.0);
        assert!((flat.y(5.0) - 60.0).abs() < 1e-3);
        assert!((flat.high - flat.low - LEAST_SPAN).abs() < 1e-3);
        let empty = temperature_scale(&[], 10.0, 110.0);
        assert!(empty.y(0.0).is_finite());
    }

    #[test]
    fn a_time_lies_between_the_hours_it_falls_in() {
        let hours = hours(&[1.0, 2.0, 3.0]);
        assert_eq!(position(&hours, 1000), Some(0.0));
        assert_eq!(position(&hours, 1000 + HOUR + HOUR / 2), Some(1.5));
        assert_eq!(position(&hours, 1000 + 3 * HOUR), Some(3.0));
        assert_eq!(position(&hours, 999), None);
        assert_eq!(position(&hours, 1001 + 3 * HOUR), None);
        assert_eq!(position(&[], 1000), None);
    }

    #[test]
    fn the_curve_passes_every_point_without_overshooting() {
        let points = [
            (0.0, 10.0),
            (10.0, 10.0),
            (20.0, 0.0),
            (30.0, 0.0),
            (40.0, 8.0),
        ];
        let curve = smooth(&points);
        assert_eq!(curve.len(), points.len() - 1);
        for (segment, pair) in curve.iter().zip(points.windows(2)) {
            let (low, high) = (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1));
            assert_eq!(segment[2], pair[1]);
            for handle in &segment[..2] {
                assert!(
                    (low..=high).contains(&handle.1),
                    "{handle:?} leaves {low}..{high}"
                );
                assert!((pair[0].0..=pair[1].0).contains(&handle.0));
            }
        }
        assert!(smooth(&[]).is_empty());
        assert!(smooth(&[(1.0, 1.0)]).is_empty());
    }

    #[test]
    fn an_hour_of_sun_fills_its_bar_and_no_more() {
        assert!(sun_share(0.0).abs() < f32::EPSILON);
        assert!((sun_share(30.0) - 0.5).abs() < f32::EPSILON);
        assert!((sun_share(75.0) - 1.0).abs() < f32::EPSILON);
        assert!(sun_share(-3.0).abs() < f32::EPSILON);
    }

    #[test]
    fn chances_are_the_highest_of_each_stretch() {
        let hours = hours(&[0.0; 7]);
        assert_eq!(chances(&hours), [(1.5, 20), (4.5, 50), (6.5, 60)]);
        let unknown = vec![Hour::default(); 3];
        assert!(chances(&unknown).is_empty());
    }
}
