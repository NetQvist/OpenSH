//! Campaign time: whole minutes since 1938-01-01 00:00, the earliest default entry date of
//! the layer files (`notes/formats/mis/README.md`). The layers write dates as `YYYYMMDD` and times
//! as `HHMM`; both are taken as UTC like the mission loader does.

use std::fmt;

/// Minutes per day.
pub const MINUTES_PER_DAY: i64 = 1440;

/// A point in campaign time, in minutes since 1938-01-01 00:00 (negative before).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CampaignTime(pub i64);

/// Days from 1970-01-01 to a proleptic Gregorian date (the civil-from-days inverse).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Date from days since 1970-01-01.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        _ => 28,
    }
}

/// Days from 1970-01-01 to the campaign epoch 1938-01-01.
const EPOCH_DAYS: i64 = -11_688;

impl CampaignTime {
    /// A time from calendar fields; `None` for an invalid date or time.
    pub fn from_ymd_hm(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Option<Self> {
        if !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(i64::from(year), month)
            || hour > 23
            || minute > 59
        {
            return None;
        }
        let days = days_from_civil(i64::from(year), i64::from(month), i64::from(day)) - EPOCH_DAYS;
        Some(CampaignTime(
            days * MINUTES_PER_DAY + i64::from(hour) * 60 + i64::from(minute),
        ))
    }

    /// A time from the files' `YYYYMMDD` date and `HHMM` time integers; `None` if either
    /// is malformed (one mission file has a 7-digit date).
    pub fn from_codes(date: i64, time: i64) -> Option<Self> {
        if !(10_000_000..=99_999_999).contains(&date) || !(0..=2359).contains(&time) {
            return None;
        }
        let (year, month, day) = (date / 10_000, (date / 100) % 100, date % 100);
        Self::from_ymd_hm(
            i32::try_from(year).ok()?,
            u32::try_from(month).ok()?,
            u32::try_from(day).ok()?,
            u32::try_from(time / 100).ok()?,
            u32::try_from(time % 100).ok()?,
        )
    }

    /// Calendar fields: (year, month, day, hour, minute).
    pub fn ymd_hm(self) -> (i32, u32, u32, u32, u32) {
        let days = self.0.div_euclid(MINUTES_PER_DAY);
        let minutes = self.0.rem_euclid(MINUTES_PER_DAY);
        let (year, month, day) = civil_from_days(days + EPOCH_DAYS);
        (
            year as i32,
            month,
            day,
            (minutes / 60) as u32,
            (minutes % 60) as u32,
        )
    }

    /// The date as the files' `YYYYMMDD` integer (the date the roster compares with).
    pub fn date_code(self) -> u32 {
        let (y, m, d, _, _) = self.ymd_hm();
        (y.max(0) as u32) * 10_000 + m * 100 + d
    }

    /// Parses `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM` or `YYYY-MM-DD HH:MM`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (date, time) = match text.split_once(['T', ' ']) {
            Some((d, t)) => (d, Some(t)),
            None => (text, None),
        };
        let mut parts = date.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        let (hour, minute) = match time {
            Some(t) => {
                let (h, m) = t.split_once(':')?;
                (h.parse().ok()?, m.parse().ok()?)
            }
            None => (0, 0),
        };
        Self::from_ymd_hm(year, month, day, hour, minute)
    }

    /// This time plus `minutes`.
    pub fn plus_minutes(self, minutes: f64) -> Self {
        CampaignTime(self.0 + minutes.round() as i64)
    }

    /// Minutes from `earlier` to `self`.
    pub fn minutes_since(self, earlier: CampaignTime) -> i64 {
        self.0 - earlier.0
    }
}

impl fmt::Display for CampaignTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d, h, min) = self.ymd_hm();
        write!(f, "{y:04}-{m:02}-{d:02} {h:02}:{min:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_round_trip() {
        assert_eq!(
            CampaignTime::from_ymd_hm(1938, 1, 1, 0, 0),
            Some(CampaignTime(0))
        );
        let t = CampaignTime::from_codes(19410601, 1230).unwrap();
        assert_eq!(t.ymd_hm(), (1941, 6, 1, 12, 30));
        assert_eq!(t.date_code(), 19410601);
        assert_eq!(t.to_string(), "1941-06-01 12:30");
        // 1940 is a leap year: 1940-03-01 is 60 days after 1940-01-01.
        let a = CampaignTime::from_codes(19400101, 0).unwrap();
        let b = CampaignTime::from_codes(19400301, 0).unwrap();
        assert_eq!(b.minutes_since(a), 60 * MINUTES_PER_DAY);
    }

    #[test]
    fn rejects_bad_codes() {
        assert_eq!(CampaignTime::from_codes(1941061, 0), None);
        assert_eq!(CampaignTime::from_codes(19410231, 0), None);
        assert_eq!(CampaignTime::from_codes(19410601, 2400), None);
        assert_eq!(CampaignTime::from_codes(19410601, 1260), None);
    }

    #[test]
    fn parses_text() {
        assert_eq!(
            CampaignTime::parse("1941-06-01"),
            CampaignTime::from_codes(19410601, 0)
        );
        assert_eq!(
            CampaignTime::parse("1943-05-04T06:15"),
            CampaignTime::from_codes(19430504, 615)
        );
        assert_eq!(CampaignTime::parse("1943-13-04"), None);
    }
}
