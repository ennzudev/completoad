//! Dates and times as the clocks and the calendars of a place say them.

pub use jiff::tz::TimeZone;

use crate::library::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub year: i16,
    /// From 1 to 12.
    pub month: u8,
    pub day: u8,
    /// From 0 to 23.
    pub hour: u8,
    pub minute: u8,
}

impl Moment {
    /// `None` if it is so far away that it is not a date.
    pub fn new(at: Timestamp, zone: &TimeZone) -> Option<Self> {
        let at = jiff::Timestamp::from_second(at.0).ok()?;
        let at = zone.to_datetime(at);
        Some(Self {
            year: at.year(),
            month: at.month() as u8,
            day: at.day() as u8,
            hour: at.hour() as u8,
            minute: at.minute() as u8,
        })
    }
}

/// How long ago something was. It only says the largest unit, such as `3 hours`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ago {
    /// Less than a minute, or a date in the future, which says nothing: the clock was wrong then.
    Now,
    Minutes(u32),
    /// Up to two days.
    Hours(u32),
    Days(u32),
}

impl Ago {
    pub fn new(at: Timestamp, now: Timestamp) -> Self {
        let minutes = now.0.saturating_sub(at.0) / 60;
        let count = |minutes: i64| u32::try_from(minutes).unwrap_or(u32::MAX);
        match minutes {
            ..=0 => Self::Now,
            1..60 => Self::Minutes(count(minutes)),
            60..2880 => Self::Hours(count(minutes / 60)),
            _ => Self::Days(count(minutes / 1440)),
        }
    }
}

/// When something was, as a person says it: the days have the name that they have today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Less than a minute ago, or a date in the future.
    Now(Moment),
    Today(Moment),
    Yesterday(Moment),
    Before(Moment),
}

impl When {
    /// `None` if it is so far away that it is not a date.
    pub fn new(at: Timestamp, now: Timestamp, zone: &TimeZone) -> Option<Self> {
        let moment = Moment::new(at, zone)?;
        if Ago::new(at, now) == Ago::Now {
            return Some(Self::Now(moment));
        }
        let day = |at: Timestamp| {
            let at = jiff::Timestamp::from_second(at.0).ok()?;
            Some(zone.to_datetime(at).date())
        };
        let (day, today) = (day(at)?, day(now)?);
        Some(if day == today {
            Self::Today(moment)
        } else if today.yesterday().is_ok_and(|yesterday| day == yesterday) {
            Self::Yesterday(moment)
        } else {
            Self::Before(moment)
        })
    }
}
