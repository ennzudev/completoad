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
