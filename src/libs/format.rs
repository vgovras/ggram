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

/// Day separator text: "Today", "Yesterday", "12 November", "12 November 2024".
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

    let format = if date.year() == now.year() {
        "%e %B"
    } else {
        "%e %B %Y"
    };
    date.format(format)
        .map(|s| s.trim().to_owned())
        .unwrap_or_default()
}

/// "14:05" for today, "12 Nov" for older dates.
pub fn format_date(unix_time: i32) -> String {
    format_unix(unix_time, "%H:%M", "%e %b")
}

/// "14:05", whatever the day: message bubbles show the day in separators.
pub fn format_time(unix_time: i32) -> String {
    format_unix(unix_time, "%H:%M", "%H:%M")
}

/// "at 14:05" for today, "12 Nov" for older dates.
pub fn format_last_seen(unix_time: i32) -> String {
    format_unix(unix_time, &gettext("at %H:%M"), "%e %b")
}

pub fn format_unix(unix_time: i32, today_format: &str, older_format: &str) -> String {
    let Ok(date) = glib::DateTime::from_unix_local(unix_time.into()) else {
        return String::new();
    };
    let Ok(now) = glib::DateTime::now_local() else {
        return String::new();
    };
    let format = if date.ymd() == now.ymd() {
        today_format
    } else {
        older_format
    };

    date.format(format)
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
    fn durations_and_sizes_read_like_telegram() {
        assert_eq!(format_duration(5), "0:05");
        assert_eq!(format_duration(65), "1:05");
        assert_eq!(format_duration(3723), "1:02:03");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1536), "1.5 KB");
        assert_eq!(format_file_size(3 * 1024 * 1024 + 200 * 1024), "3.2 MB");
    }
}
