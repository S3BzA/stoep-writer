//! Good morning, by name.

use std::time::Duration;

use chrono::Timelike;

/// A greeting for this time of day where the writer is, and how long until
/// it is worth looking at the clock again.
pub fn now(name: &str) -> (String, Duration) {
    let time = chrono::Local::now();
    let next_hour = 3600 - u64::from(time.minute() * 60 + time.second());
    (greeting(time.hour(), name), Duration::from_secs(next_hour + 1))
}

fn greeting(hour: u32, name: &str) -> String {
    let part = match hour {
        5..12 => "morning",
        12..18 => "afternoon",
        // Someone writing at two in the morning has not started a new day.
        _ => "evening",
    };
    match familiar(name) {
        "" => format!("Good {part}"),
        name => format!("Good {part}, {name}"),
    }
}

/// The first name, or all of it when it starts with initials or a title.
fn familiar(name: &str) -> &str {
    const TITLES: [&str; 8] = ["adv", "dr", "miss", "mr", "mrs", "ms", "prof", "rev"];
    let name = name.trim();
    let first = name.split_whitespace().next().unwrap_or("");
    let letters = first.chars().count();
    let initials = letters == 1
        || first.contains('.')
        || (letters <= 3 && first.chars().all(char::is_uppercase));
    if initials || TITLES.contains(&first.to_lowercase().as_str()) { name } else { first }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_greeting_follows_the_clock() {
        for (hour, part) in [
            (0, "evening"),
            (4, "evening"),
            (5, "morning"),
            (11, "morning"),
            (12, "afternoon"),
            (17, "afternoon"),
            (18, "evening"),
            (23, "evening"),
        ] {
            assert_eq!(greeting(hour, "Thandi Mokoena"), format!("Good {part}, Thandi"));
        }
        assert_eq!(greeting(9, "  "), "Good morning");
    }

    #[test]
    fn names_are_shortened_only_when_that_sounds_right() {
        for (name, short) in [
            ("Thandi", "Thandi"),
            (" Jo  van Wyk ", "Jo"),
            ("Anne-Marie Botha", "Anne-Marie"),
            ("J. M. Naidoo", "J. M. Naidoo"),
            ("J.M. Naidoo", "J.M. Naidoo"),
            ("JM Naidoo", "JM Naidoo"),
            ("Dr Naidoo", "Dr Naidoo"),
            ("Prof. Naidoo", "Prof. Naidoo"),
        ] {
            assert_eq!(familiar(name), short);
        }
    }
}
