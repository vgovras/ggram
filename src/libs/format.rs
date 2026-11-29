use gettextrs::{gettext, ngettext};
use relm4::gtk::glib;

/// "1 member", "1,234 members".
pub fn members(count: i32) -> String {
    counted(
        ngettext("{count} member", "{count} members", plural_count(count)),
        count,
    )
}

/// "1 subscriber", "1,234 subscribers".
pub fn subscribers(count: i32) -> String {
    counted(
        ngettext(
            "{count} subscriber",
            "{count} subscribers",
            plural_count(count),
        ),
        count,
    )
}

fn plural_count(count: i32) -> u32 {
    u32::try_from(count).unwrap_or_default()
}

/// Fills `{count}` with the digits grouped by thousands.
fn counted(template: String, count: i32) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    template.replace("{count}", &grouped)
}

/// Day separator text: "Today", "Yesterday", "12 Nov", "12 Nov 2024".
pub fn format_day(unix_time: i32) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    let yesterday = now.add_days(-1).map(|d| d.ymd()).ok();

    if date.ymd() == now.ymd() {
        return gettext("Today");
    }
    if Some(date.ymd()) == yesterday {
        return gettext("Yesterday");
    }

    let day = short_day_month(&date);
    if date.year() == now.year() {
        day
    } else {
        format!("{day} {}", date.year())
    }
}

/// "14:05" today, "Fri" within the last six days, "12 Nov" before that.
pub fn format_date(unix_time: i32) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    if date.ymd() == now.ymd() {
        return format_local(unix_time, "%H:%M");
    }

    let days_ago = (now.to_unix() - date.to_unix()) / SECONDS_PER_DAY;
    if (1..WEEK_DAYS).contains(&days_ago) {
        return weekday_abbreviation(date.day_of_week());
    }
    short_day_month(&date)
}

/// "14:05", whatever the day: message bubbles show the day in separators.
pub fn format_time(unix_time: i32) -> String {
    format_local(unix_time, "%H:%M")
}

/// "at 14:05" for today, "12 Nov" for older dates.
pub fn format_last_seen(unix_time: i32) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    if date.ymd() == now.ymd() {
        return format_local(unix_time, &gettext("at %H:%M"));
    }
    short_day_month(&date)
}

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
const WEEK_DAYS: i64 = 7;

/// "12 Nov": the day and the abbreviated month from the catalog, not the C locale.
fn short_day_month(date: &glib::DateTime) -> String {
    format!(
        "{} {}",
        date.day_of_month(),
        month_abbreviation(date.month())
    )
}

/// Translated like the rest of the interface, so Ukrainian shows "лис", not "Nov".
fn month_abbreviation(month: i32) -> String {
    match month {
        1 => gettext("Jan"),
        2 => gettext("Feb"),
        3 => gettext("Mar"),
        4 => gettext("Apr"),
        5 => gettext("May"),
        6 => gettext("Jun"),
        7 => gettext("Jul"),
        8 => gettext("Aug"),
        9 => gettext("Sep"),
        10 => gettext("Oct"),
        11 => gettext("Nov"),
        12 => gettext("Dec"),
        _ => String::new(),
    }
}

/// `day_of_week` counts from Monday as 1.
fn weekday_abbreviation(day_of_week: i32) -> String {
    match day_of_week {
        1 => gettext("Mon"),
        2 => gettext("Tue"),
        3 => gettext("Wed"),
        4 => gettext("Thu"),
        5 => gettext("Fri"),
        6 => gettext("Sat"),
        7 => gettext("Sun"),
        _ => String::new(),
    }
}

fn format_local(unix_time: i32, format: &str) -> String {
    glib::DateTime::from_unix_local(unix_time.into())
        .ok()
        .and_then(|date| date.format(format).ok())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// "0:05", "1:05", "1:02:03".
pub fn format_duration(seconds: i32) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);

    if hours > 0 {
        return format!("{hours}:{minutes:02}:{seconds:02}");
    }
    format!("{minutes}:{seconds:02}")
}

/// "512 B", "1.5 KB", "3.2 MB".
pub fn format_file_size(bytes: i64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];

    let mut value = bytes.max(0) as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        return format!("{} {}", value as i64, UNITS[0]);
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands_and_pluralizes() {
        assert_eq!(members(1), "1 member");
        assert_eq!(members(999), "999 members");
        assert_eq!(subscribers(1234567), "1,234,567 subscribers");
    }

    #[test]
    fn short_dates_come_from_the_catalog() {
        assert_eq!(month_abbreviation(11), "Nov");
        assert_eq!(weekday_abbreviation(5), "Fri");
    }

    #[test]
    fn durations_and_sizes_read_like_telegram() {
        assert_eq!(format_duration(5), "0:05");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3723), "1:02:03");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024 + 200 * 1024), "3.2 MB");
    }
}
