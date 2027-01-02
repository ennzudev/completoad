//! Dates and times as the clocks of a place say them. No test uses the time zone of the system.

use completoad_core::{
    library::Timestamp,
    moment::{Ago, Moment, TimeZone, When},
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
    // The release of a game, at 02:40 in UTC.
    let release = 1_500_000_000;
    assert_eq!(moment(release, &TimeZone::UTC), (2017, 7, 14, 2, 40));
    assert_eq!(
        moment(release, &zone("America/Mexico_City")),
        (2017, 7, 13, 21, 40)
    );
}

#[test]
fn a_number_that_is_not_a_date_has_no_moment() {
    for at in [i64::MIN, i64::MAX] {
        assert_eq!(Moment::new(Timestamp(at), &TimeZone::UTC), None);
    }
}

#[test]
fn how_long_ago_is_in_the_largest_unit() {
    let minutes = |minutes: i64| minutes * 60;
    let hours = |hours: i64| minutes(hours * 60);
    for (seconds, expected) in [
        (-hours(5), Ago::Now),
        (0, Ago::Now),
        (59, Ago::Now),
        (60, Ago::Minutes(1)),
        (minutes(59) + 59, Ago::Minutes(59)),
        (minutes(60), Ago::Hours(1)),
        (hours(47) + minutes(59), Ago::Hours(47)),
        (hours(48), Ago::Days(2)),
        (hours(71), Ago::Days(2)),
        (hours(72), Ago::Days(3)),
    ] {
        let now = Timestamp(1_700_000_000);
        let at = Timestamp(now.0 - seconds);
        assert_eq!(Ago::new(at, now), expected, "{seconds}");
    }
    let (start, end) = (Timestamp(i64::MIN), Timestamp(i64::MAX));
    assert_eq!(Ago::new(start, end), Ago::Days(u32::MAX));
    assert_eq!(Ago::new(end, start), Ago::Now);
}

#[test]
fn a_day_has_its_name_where_the_person_is() {
    let mexico = zone("America/Mexico_City");
    // January 1, 2024, at 00:30 in Mexico, which is at 06:30 in UTC.
    let now = 1_704_090_600;
    let when = |seconds: i64, zone: &TimeZone| {
        let when = When::new(Timestamp(now - seconds), Timestamp(now), zone).expect("it is a date");
        match when {
            When::Now(_) => "now".to_owned(),
            When::Today(at) => format!("today {}:{:02}", at.hour, at.minute),
            When::Yesterday(at) => format!("yesterday {}:{:02}", at.hour, at.minute),
            When::Before(at) => format!("{}/{} {}:{:02}", at.month, at.day, at.hour, at.minute),
        }
    };
    let (minute, hour, day) = (60, 3600, 86400);
    for (seconds, in_mexico, in_utc) in [
        (-day, "now", "now"),
        (59, "now", "now"),
        (minute, "today 0:29", "today 6:29"),
        (30 * minute, "today 0:00", "today 6:00"),
        // The day, the month and the year change at the same time.
        (31 * minute, "yesterday 23:59", "today 5:59"),
        (7 * hour, "yesterday 17:30", "yesterday 23:30"),
        (day, "yesterday 0:30", "yesterday 6:30"),
        (day + 31 * minute, "12/30 23:59", "yesterday 5:59"),
        (400 * day, "11/27 0:30", "11/27 6:30"),
    ] {
        assert_eq!(when(seconds, &mexico), in_mexico, "{seconds}");
        assert_eq!(when(seconds, &TimeZone::UTC), in_utc, "{seconds}");
    }
    let far = When::new(Timestamp(i64::MIN), Timestamp(now), &TimeZone::UTC);
    assert_eq!(far, None);
}

/// Yesterday is the day before, and not 24 hours ago.
#[test]
fn yesterday_can_be_shorter_than_a_day() {
    let new_york = zone("America/New_York");
    // March 11, 2024, at 00:10. The day before had 23 hours.
    let now = 1_710_130_200;
    let at = Timestamp(now - 23 * 3600);
    let when = When::new(at, Timestamp(now), &new_york);
    assert!(matches!(when, Some(When::Yesterday(_))), "{when:?}");
}
