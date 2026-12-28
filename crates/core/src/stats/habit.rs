//! When a book was written, and when it might be done.

use chrono::{Datelike, Days, NaiveDate, Weekday};

use crate::project::Progress;

#[derive(Clone, Debug, PartialEq)]
pub struct Habit {
    /// Days on which the text changed length.
    pub days: usize,
    pub since: NaiveDate,
    /// The day with the most words.
    pub best: Option<(NaiveDate, usize)>,
    /// The most writing days in a row, and the last of them.
    pub run: (usize, NaiveDate),
    /// The day of the week with the most words, once there is enough to tell.
    pub weekday: Option<Weekday>,
    /// Words on a writing day.
    pub average: usize,
    /// What a quiet, a usual and a good day are, in words.
    quarters: [i64; 3],
}

/// When the book reaches its target.
#[derive(Clone, Debug, PartialEq)]
pub enum Finish {
    Reached,
    /// The day, at this many words a day.
    On(NaiveDate, usize),
    /// Too little was written lately to say.
    Unknown,
}

impl Habit {
    /// `None` before the first writing day.
    pub fn new(progress: &Progress) -> Option<Self> {
        let written: Vec<(NaiveDate, i64)> =
            progress.days.iter().filter(|(_, n)| **n != 0).map(|(day, n)| (*day, *n)).collect();
        let since = written.first()?.0;
        let best = written.iter().rev().filter(|(_, n)| *n > 0).max_by_key(|(_, n)| *n);

        let mut run = (0, since);
        let mut now = 0;
        let mut before: Option<NaiveDate> = None;
        for (day, _) in &written {
            let follows = before.and_then(|b| b.succ_opt()) == Some(*day);
            now = if follows { now + 1 } else { 1 };
            if now >= run.0 {
                run = (now, *day);
            }
            before = Some(*day);
        }

        let mut week = [0; 7];
        for (day, words) in &written {
            week[day.weekday().num_days_from_monday() as usize] += (*words).max(0);
        }
        let favourite = (0..7).rev().max_by_key(|i| week[*i]).filter(|_| written.len() >= 7);
        let total: i64 = written.iter().map(|(_, n)| (*n).max(0)).sum();

        let mut sorted: Vec<i64> = written.iter().map(|(_, n)| *n).filter(|n| *n > 0).collect();
        sorted.sort_unstable();
        let quarter = |n: usize| sorted.get(sorted.len() * n / 4).copied().unwrap_or(1);
        Some(Self {
            days: written.len(),
            since,
            best: best.map(|(day, n)| (*day, *n as usize)),
            run,
            weekday: favourite.and_then(|i| Weekday::try_from(i as u8).ok()),
            average: total as usize / written.len(),
            quarters: [quarter(1), quarter(2), quarter(3)],
        })
    }

    /// How good a day was among all of them: 0 for none, up to 4.
    pub fn level(&self, words: i64) -> usize {
        match words {
            0 => 0,
            // Making a book shorter is work too.
            words => 1 + self.quarters.iter().filter(|q| words >= **q).count(),
        }
    }
}

/// Goes by the last thirty days, or by all of them if there are fewer.
pub fn finish(progress: &Progress, words: usize, target: usize, today: NaiveDate) -> Finish {
    const LATELY: u64 = 30;
    /// Later than this is not worth saying.
    const FAR: u64 = 3650;
    if words >= target {
        return Finish::Reached;
    }
    let from = today.checked_sub_days(Days::new(LATELY - 1)).unwrap_or(today);
    let lately = || progress.days.range(from..=today).filter(|(_, n)| **n != 0);
    let sum: i64 = lately().map(|(_, n)| n).sum();
    let Some(first) = progress.days.iter().find(|(_, n)| **n != 0).map(|(day, _)| *day) else {
        return Finish::Unknown;
    };
    if lately().count() < 3 || sum <= 0 {
        return Finish::Unknown;
    }
    let days = (today - first.max(from)).num_days().max(0) as u64 + 1;
    let left = (target - words) as u64;
    let more = (left * days).div_ceil(sum as u64);
    match today.checked_add_days(Days::new(more)) {
        Some(day) if more <= FAR => Finish::On(day, (sum as u64 / days) as usize),
        _ => Finish::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, month, day).unwrap()
    }

    fn progress(days: &[(NaiveDate, i64)]) -> Progress {
        let mut progress = Progress::default();
        progress.days.extend(days.iter().copied());
        progress
    }

    #[test]
    fn records_are_kept() {
        assert_eq!(Habit::new(&Progress::default()), None);
        assert_eq!(Habit::new(&progress(&[(day(3, 1), 0)])), None);
        // The 2nd of March 2026 was a Monday.
        let found = Habit::new(&progress(&[
            (day(3, 2), 400),
            (day(3, 3), -50),
            (day(3, 4), 200),
            (day(3, 9), 700),
            (day(3, 10), 100),
            (day(3, 20), 700),
            (day(3, 21), 0),
            (day(3, 25), 100),
        ]))
        .unwrap();
        assert_eq!((found.days, found.since), (7, day(3, 2)));
        assert_eq!(found.best, Some((day(3, 9), 700)), "the first of two");
        assert_eq!(found.run, (3, day(3, 4)));
        assert_eq!(found.weekday, Some(Weekday::Mon));
        assert_eq!(found.average, 314);
        let levels = [0, -50, 100, 200, 400, 700].map(|n| found.level(n));
        assert_eq!(levels, [0, 1, 2, 2, 3, 4]);
    }

    #[test]
    fn the_end_is_worked_out_from_the_last_month() {
        let today = day(6, 30);
        let steady: Vec<_> = (1..=30).map(|d| (day(6, d), 100)).collect();
        let steady = progress(&steady);
        assert_eq!(finish(&steady, 3000, 4000, today), Finish::On(day(7, 10), 100));
        assert_eq!(finish(&steady, 4000, 4000, today), Finish::Reached);
        assert_eq!(finish(&steady, 0, 2_000_000, today), Finish::Unknown);
        // Someone who began three days ago is not held to a month.
        let new = progress(&[(day(6, 28), 500), (day(6, 29), 500), (day(6, 30), 500)]);
        assert_eq!(finish(&new, 1500, 2500, today), Finish::On(day(7, 2), 500));
        let old = progress(&[(day(1, 1), 500), (day(1, 2), 500), (day(1, 3), 500)]);
        assert_eq!(finish(&old, 1500, 2500, today), Finish::Unknown);
        assert_eq!(finish(&Progress::default(), 0, 2500, today), Finish::Unknown);
    }
}
