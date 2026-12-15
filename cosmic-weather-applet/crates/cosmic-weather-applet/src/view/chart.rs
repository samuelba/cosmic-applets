//! The chosen day by the hour: the weather's icons, the temperature as a line, and what falls
//! as bars with the chance of it.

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
use crate::icons;
use crate::model::Model;
use crate::palette;

const PAD: f32 = 14.0;
const ICON: f32 = 24.0;
const ICON_Y: f32 = 16.0;
const LINE_TOP: f32 = 56.0;
const LINE_BOTTOM: f32 = 108.0;
const BARS_HEIGHT: f32 = 32.0;
/// How much room a row of labels takes.
const ROW: f32 = 18.0;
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

/// Where the chart's rows lie from top to bottom. A day on which nothing falls needs no bars,
/// and one without a chance of it no row of chances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rows {
    /// Where the bars stand, and where the temperature's area fades out.
    pub baseline: f32,
    pub bars: bool,
    pub chances: Option<f32>,
    pub hours: f32,
    pub height: f32,
}

impl Rows {
    pub fn of(hours: &[Hour]) -> Self {
        let bars = hours.iter().any(|hour| most(hour) >= LEAST_AMOUNT);
        let chance = chances(hours)
            .iter()
            .any(|(_, chance)| *chance >= LEAST_CHANCE);
        let baseline = if bars {
            LINE_BOTTOM + 16.0 + BARS_HEIGHT
        } else {
            LINE_BOTTOM + 14.0
        };
        let chances = chance.then_some(baseline + 12.0);
        let hours = chances.unwrap_or(baseline - 4.0) + ROW;
        Self {
            baseline,
            bars,
            chances,
            hours,
            height: hours + 14.0,
        }
    }
}

/// The most that may fall in an hour: the top of the likely range when the source gives one.
fn most(hour: &Hour) -> f32 {
    hour.precipitation_range
        .map_or(hour.precipitation, |(_, most)| most.max(hour.precipitation))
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
    let rows = Rows::of(hours);
    let chart = Canvas::new(Chart {
        model,
        day,
        hours,
        rows,
    })
    .width(Length::Fill)
    .height(Length::Fixed(rows.height));
    Some(widget::container(chart).padding([4, 0, 0, 0]).into())
}

struct Chart<'a> {
    model: &'a Model,
    day: &'a Day,
    hours: &'a [Hour],
    rows: Rows,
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
        let drawing = self.model.chart.draw(renderer, bounds.size(), |frame| {
            let slots = Slots {
                width: frame.width(),
                count: self.hours.len(),
            };
            self.night(frame, slots, ink);
            self.icons(frame, slots);
            self.temperature(frame, slots, ink);
            self.precipitation(frame, slots, ink);
            self.axis(frame, slots, ink);
            self.now(frame, slots, ink);
        });
        vec![drawing]
    }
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
                    Point::new(slots.x(from), LINE_TOP - 22.0),
                    Size::new(
                        slots.x(to) - slots.x(from),
                        self.rows.baseline - LINE_TOP + 22.0,
                    ),
                    4.0.into(),
                );
                frame.fill(&shape, shade);
            }
        }
    }

    fn icons(&self, frame: &mut Frame, slots: Slots) {
        for (index, hour) in self.hours.iter().enumerate() {
            if !self.marked(hour) {
                continue;
            }
            let Some(shown) = self.hours.get(index + 1).or(Some(hour)) else {
                continue;
            };
            let night = self
                .model
                .weather
                .as_ref()
                .is_some_and(|forecast| forecast.is_night(shown.time + HOUR / 2));
            let handle = icons::condition_svg(shown.condition, night);
            #[allow(clippy::cast_precision_loss)]
            let middle = slots.x(index as f32 + f32::from(STEP) / 2.0);
            let bounds = Rectangle::new(
                Point::new(middle - ICON / 2.0, ICON_Y - ICON / 2.0),
                Size::new(ICON, ICON),
            );
            frame.draw_svg(bounds, svg::Svg::new(handle));
        }
    }

    fn temperature(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let scale = temperature_scale(self.hours, LINE_TOP, LINE_BOTTOM);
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

        let baseline = self.rows.baseline;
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
        let baseline = self.rows.baseline;
        frame.stroke(
            &Path::line(
                Point::new(slots.x(0.0), baseline + 0.5),
                Point::new(slots.width - PAD, baseline + 0.5),
            ),
            Stroke::default()
                .with_color(palette::alpha(ink, 0.14))
                .with_width(1.0),
        );
        if self.rows.bars {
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
        let Some(row) = self.rows.chances else {
            return;
        };
        for (middle, chance) in chances(self.hours) {
            if chance >= LEAST_CHANCE {
                let strength = 0.55 + 0.45 * f32::from(chance.min(100)) / 100.0;
                let color = palette::alpha(palette::mix(ink, palette::RAIN, 0.75), strength);
                frame.fill_text(label(format!("{chance}%"), slots.x(middle), row, color));
            }
        }
    }

    fn axis(&self, frame: &mut Frame, slots: Slots, ink: Color) {
        let clock = &self.model.clock;
        for (index, hour) in self.hours.iter().enumerate() {
            if self.marked(hour) {
                #[allow(clippy::cast_precision_loss)]
                let x = slots.x(index as f32);
                let name = clock.hour_label(hour.time, self.model.config.time_24h);
                frame.fill_text(label(
                    name,
                    x.max(PAD + 8.0),
                    self.rows.hours,
                    palette::alpha(ink, 0.6),
                ));
                frame.stroke(
                    &Path::line(
                        Point::new(x, self.rows.baseline + 1.0),
                        Point::new(x, self.rows.baseline + 5.0),
                    ),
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
                Point::new(x, LINE_TOP - 22.0),
                Point::new(x, self.rows.baseline),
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
    fn a_dry_day_needs_less_room() {
        let dry = Rows::of(&[Hour::default(); 24]);
        assert!(!dry.bars && dry.chances.is_none());
        let mut hours = vec![Hour::default(); 24];
        hours[3].precipitation_probability = Some(40);
        let maybe = Rows::of(&hours);
        assert!(!maybe.bars && maybe.chances.is_some());
        hours[3].precipitation_range = Some((0.0, 1.2));
        let wet = Rows::of(&hours);
        assert!(wet.bars);
        assert!(dry.height < maybe.height && maybe.height < wet.height);
        for rows in [dry, maybe, wet] {
            assert!(rows.baseline > LINE_BOTTOM && rows.hours > rows.baseline - 4.0);
            assert!(rows.height > rows.hours);
        }
    }

    #[test]
    fn chances_are_the_highest_of_each_stretch() {
        let hours = hours(&[0.0; 7]);
        assert_eq!(chances(&hours), [(1.5, 20), (4.5, 50), (6.5, 60)]);
        let unknown = vec![Hour::default(); 3];
        assert!(chances(&unknown).is_empty());
    }
}
