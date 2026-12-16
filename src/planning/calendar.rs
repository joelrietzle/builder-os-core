//! Stockholm civil dates and synthetic closures. No live carrier calendars.
use super::{Error, Value, bad, intake, json};
use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use regex::Regex;
use std::sync::LazyLock;
static DATES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:måndag|tisdag|onsdag|torsdag|fredag|lördag|söndag|monday|tuesday|wednesday|thursday|friday|saturday|sunday|idag|imorgon|i morgon|tomorrow|today|deadline|nästa vecka|next week|\d{4}-\d{2}-\d{2}|\d{1,2}/\d{1,2}|\d{1,2}\s+(?:jan|feb|mar|apr|maj|may|jun|jul|aug|sep|okt|oct|nov|dec)\w*)\b").unwrap()
});
// Current EU transition rule. Revalidate before any operational scheduling.
pub fn stockholm(now: DateTime<Utc>) -> NaiveDate {
    stockholm_time(now).date()
}
pub fn stockholm_time(now: DateTime<Utc>) -> chrono::NaiveDateTime {
    let switch = |month| {
        let end = NaiveDate::from_ymd_opt(now.year(), month, 31).unwrap();
        (end - Days::new(end.weekday().num_days_from_sunday() as u64))
            .and_hms_opt(1, 0, 0)
            .unwrap()
            .and_utc()
    };
    let summer = now >= switch(3) && now < switch(10);
    (now + chrono::Duration::hours(if summer { 2 } else { 1 })).naive_utc()
}
pub fn closed(day: NaiveDate) -> bool {
    matches!(day.weekday(), chrono::Weekday::Sat | chrono::Weekday::Sun)
        || matches!(
            (day.month(), day.day()),
            (1, 1 | 6) | (5, 1) | (6, 6) | (12, 24..=26 | 31)
        )
}
pub fn hint(text: &str) -> Option<&str> {
    DATES.find(text).map(|m| m.as_str())
}
pub fn request(b: &intake::Brief, today: NaiveDate, route: &Value) -> Result<Value, Error> {
    if b.deadline.is_empty() && b.purpose.is_empty() && hint(&b.text).is_none() {
        return Ok(Value::Null);
    }
    let err = || {
        bad(
            "Bekräfta ett giltigt önskedatum och välj leverans eller färdig montering. Ingen tid bokad.",
        )
    };
    if !matches!(b.purpose.as_str(), "delivery" | "installation") {
        return Err(err());
    }
    let date = NaiveDate::parse_from_str(&b.deadline, "%Y-%m-%d").map_err(|_| err())?;
    if b.deadline.len() != 10 || date.to_string() != b.deadline || date < today {
        return Err(err());
    }
    let impossible = route["eta"]
        .as_str()
        .is_none_or(|eta| eta > b.deadline.as_str());
    Ok(
        json!({"date":b.deadline,"purpose":b.purpose,"zone":"Europe/Stockholm","availability":if impossible{"unavailable"}else{"unverified"},"held":false,"confirmed":false}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_midnight() {
        for (instant, expected) in [
            ("2026-03-28T22:30:00Z", "2026-03-28"),
            ("2026-03-29T22:30:00Z", "2026-03-30"),
            ("2026-10-25T22:30:00Z", "2026-10-25"),
            ("2026-12-31T23:01:00Z", "2027-01-01"),
        ] {
            assert_eq!(stockholm(instant.parse().unwrap()).to_string(), expected)
        }
    }
    #[test]
    fn deadline_is_not_capacity() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 13).unwrap();
        let mut b = intake::Brief {
            text: "Golv behöver vara färdigt på fredag".into(),
            ..Default::default()
        };
        let r = json!({"eta":"2026-12-14"});
        assert!(request(&b, today, &r).is_err());
        b.purpose = "installation".into();
        for date in [
            "2026-12-12",
            "2026-13-01",
            "2026-12-32",
            "2026-12-15T10:00:00Z",
            "",
        ] {
            b.deadline = date.into();
            assert!(request(&b, today, &r).is_err())
        }
        b.deadline = "2026-12-18".into();
        let a = request(&b, today, &r).unwrap();
        assert_eq!(a["availability"], "unverified");
        assert_eq!(a["confirmed"], false);
        assert_eq!(a["held"], false);
        assert_eq!(
            request(&b, today, &json!({"eta":null})).unwrap()["availability"],
            "unavailable"
        );
        b.deadline = today.to_string();
        assert_eq!(
            request(&b, today, &r).unwrap()["availability"],
            "unavailable"
        );
        b.purpose = "confirmed".into();
        assert!(request(&b, today, &r).is_err());
    }
}
