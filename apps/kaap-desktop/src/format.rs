//! Turns stored values into the short texts the inbox shows.

use chrono::{DateTime, Datelike, FixedOffset, Timelike};
use kaap_domain::{MailAddress, Timestamp};

const WEEKDAYS: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
const MONTHS: [&str; 12] = [
    "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.",
    "déc.",
];

fn local(timestamp: Timestamp, now: DateTime<FixedOffset>) -> Option<DateTime<FixedOffset>> {
    DateTime::from_timestamp_millis(timestamp.as_millis())
        .map(|utc| utc.with_timezone(now.offset()))
}

fn weekday(date: DateTime<FixedOffset>) -> &'static str {
    WEEKDAYS[date.weekday().num_days_from_monday() as usize % 7]
}

fn month(date: DateTime<FixedOffset>) -> &'static str {
    MONTHS[date.month0() as usize % 12]
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Short reception time for a list row: the hour today, then the day.
#[must_use]
pub fn list_time(received: Timestamp, now: DateTime<FixedOffset>) -> String {
    let Some(date) = local(received, now) else {
        return String::new();
    };
    let days = now
        .date_naive()
        .signed_duration_since(date.date_naive())
        .num_days();
    match days {
        0 => format!("{:02}:{:02}", date.hour(), date.minute()),
        1 => "Hier".to_string(),
        2..=6 => capitalized(weekday(date)),
        _ if date.year() == now.year() => format!("{} {}", date.day(), month(date)),
        _ => format!("{} {} {}", date.day(), month(date), date.year()),
    }
}

/// Two date lines for an open message: a relative one, then the full date.
#[must_use]
pub fn header_dates(received: Timestamp, now: DateTime<FixedOffset>) -> (String, String) {
    let Some(date) = local(received, now) else {
        return (String::new(), String::new());
    };
    let time = format!("{:02}:{:02}", date.hour(), date.minute());
    let days = now
        .date_naive()
        .signed_duration_since(date.date_naive())
        .num_days();
    let primary = match days {
        0 => format!("Aujourd'hui, {time}"),
        1 => format!("Hier, {time}"),
        _ => time,
    };
    let full = format!(
        "{} {} {} {}",
        weekday(date),
        date.day(),
        month(date),
        date.year()
    );
    (primary, full)
}

/// Hour and minute of a synchronization.
#[must_use]
pub fn clock_time(at: Timestamp, now: DateTime<FixedOffset>) -> String {
    local(at, now).map_or_else(String::new, |date| {
        format!("{:02}:{:02}", date.hour(), date.minute())
    })
}

/// Name shown for an address: its display name, or the address itself.
#[must_use]
pub fn display_name(address: &MailAddress) -> String {
    address
        .display_name()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| address.as_str())
        .to_string()
}

/// One or two uppercase letters standing for a name.
///
/// When the name is a mail address, only the part before `@` counts: the
/// domain says nothing about the person.
#[must_use]
pub fn initials(name: &str) -> String {
    let name = name.split_once('@').map_or(name, |(local, _)| local);
    let letters: String = name
        .split(|ch: char| !ch.is_alphanumeric())
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if letters.is_empty() {
        "?".to_string()
    } else {
        letters
    }
}

/// Size with a French decimal comma and a binary unit.
#[must_use]
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["o", "Ko", "Mo", "Go"];
    let mut unit = 0;
    let mut scale: u64 = 1;
    while unit < UNITS.len() - 1 && bytes >= scale.saturating_mul(1024) {
        scale = scale.saturating_mul(1024);
        unit += 1;
    }
    if unit == 0 {
        return format!("{bytes} o");
    }
    let tenths = bytes.saturating_mul(10).saturating_add(scale / 2) / scale;
    format!("{},{} {}", tenths / 10, tenths % 10, UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn at(
        offset: FixedOffset,
        day: u32,
        hour: u32,
    ) -> Result<DateTime<FixedOffset>, Box<dyn std::error::Error>> {
        offset
            .with_ymd_and_hms(2026, 12, day, hour, 42, 0)
            .single()
            .ok_or_else(|| "invalid date".into())
    }

    fn stamp(date: DateTime<FixedOffset>) -> Result<Timestamp, Box<dyn std::error::Error>> {
        Ok(Timestamp::from_unix_millis(date.timestamp_millis())?)
    }

    #[test]
    fn list_time_goes_from_hour_to_date() -> TestResult {
        let paris = FixedOffset::east_opt(3600).ok_or("offset")?;
        let now = at(paris, 29, 18)?;
        assert_eq!(list_time(stamp(at(paris, 29, 10)?)?, now), "10:42");
        assert_eq!(list_time(stamp(at(paris, 28, 23)?)?, now), "Hier");
        assert_eq!(list_time(stamp(at(paris, 25, 9)?)?, now), "Ven.");
        assert_eq!(list_time(stamp(at(paris, 18, 9)?)?, now), "18 déc.");
        let last_year = paris
            .with_ymd_and_hms(2025, 3, 2, 8, 0, 0)
            .single()
            .ok_or("date")?;
        assert_eq!(list_time(stamp(last_year)?, now), "2 mars 2025");
        Ok(())
    }

    #[test]
    fn times_follow_the_local_offset() -> TestResult {
        let utc = FixedOffset::east_opt(0).ok_or("offset")?;
        let paris = FixedOffset::east_opt(3600).ok_or("offset")?;
        let received = stamp(at(utc, 29, 23)?)?;
        // 23:42 UTC on the 29th is 00:42 on the 30th in Paris.
        let now = at(paris, 30, 8)?;
        assert_eq!(list_time(received, now), "00:42");
        let (primary, full) = header_dates(received, now);
        assert_eq!(primary, "Aujourd'hui, 00:42");
        assert_eq!(full, "mer. 30 déc. 2026");
        assert_eq!(clock_time(received, now), "00:42");
        Ok(())
    }

    #[test]
    fn names_initials_and_sizes() -> TestResult {
        let named = MailAddress::parse("camille@example.org", Some("Camille Roux".to_string()))?;
        let bare = MailAddress::parse("ci@example.org", None)?;
        assert_eq!(display_name(&named), "Camille Roux");
        assert_eq!(display_name(&bare), "ci@example.org");
        assert_eq!(initials("Camille Roux"), "CR");
        assert_eq!(initials("ci@example.org"), "C");
        assert_eq!(initials("camille.roux@example.org"), "CR");
        assert_eq!(initials("@example.org"), "?");
        assert_eq!(initials("élodie"), "É");
        assert_eq!(initials(""), "?");
        assert_eq!(human_size(0), "0 o");
        assert_eq!(human_size(1023), "1023 o");
        assert_eq!(human_size(1536), "1,5 Ko");
        assert_eq!(human_size(4_404_019), "4,2 Mo");
        Ok(())
    }
}
