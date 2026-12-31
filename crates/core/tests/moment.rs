//! Dates and times as the clocks of a place say them. No test uses the time zone of the system.

use completoad_core::{
    library::Timestamp,
    moment::{Moment, TimeZone},
};

fn zone(name: &str) -> TimeZone {
    TimeZone::get(name).expect("the time zone exists")
}

/// The year, month, day, hour and minute.
fn moment(at: i64, zone: &TimeZone) -> (i16, u8, u8, u8, u8) {
    let moment = Moment::new(Timestamp(at), zone).expect("it is a date");
    let Moment {
        year,
        month,
        day,
        hour,
        minute,
    } = moment;
    (year, month, day, hour, minute)
}

#[test]
fn a_date_has_the_time_that_the_clocks_had_then() {
    let mexico = zone("America/Mexico_City");
    // Both are at 18:30 in UTC. Mexico stopped changing its clocks in 2022.
    assert_eq!(moment(1_626_373_800, &mexico), (2021, 7, 15, 13, 30));
    assert_eq!(moment(1_689_445_800, &mexico), (2023, 7, 15, 12, 30));
}

#[test]
fn the_day_depends_on_the_place() {
    // The release of a game, at 04:20 in UTC.
    let release = 1_303_186_800;
    assert_eq!(moment(release, &TimeZone::UTC), (2011, 4, 19, 4, 20));
    assert_eq!(
        moment(release, &zone("America/Mexico_City")),
        (2011, 4, 18, 23, 20)
    );
}

#[test]
fn a_number_that_is_not_a_date_has_no_moment() {
    for at in [i64::MIN, i64::MAX] {
        assert_eq!(Moment::new(Timestamp(at), &TimeZone::UTC), None);
    }
}
