use std::ops::RangeInclusive;

use yt_dlp_core::types::Settings;
use yt_dlp_core::{MAX_CONCURRENT_RANGE, MAX_PLAYLIST_ITEMS_RANGE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberField {
    MaxConcurrent,
    MaxPlaylistItems,
}

impl NumberField {
    #[must_use]
    pub fn range(self) -> RangeInclusive<u32> {
        match self {
            Self::MaxConcurrent => MAX_CONCURRENT_RANGE,
            Self::MaxPlaylistItems => MAX_PLAYLIST_ITEMS_RANGE,
        }
    }

    #[must_use]
    pub fn get(self, s: &Settings) -> u32 {
        match self {
            Self::MaxConcurrent => s.max_concurrent,
            Self::MaxPlaylistItems => s.max_playlist_items,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Commit {
    Revert(String),
    Unchanged,
    Save(u32),
}

#[must_use]
pub fn commit_number(field: NumberField, raw: &str, current: &Settings) -> Commit {
    let stored = field.get(current);
    let trimmed = raw.trim();
    let parsed = trimmed
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| trimmed.parse::<u32>().ok())
        .flatten()
        .filter(|n| field.range().contains(n));
    match parsed {
        None => Commit::Revert(stored.to_string()),
        Some(n) if n == stored => Commit::Unchanged,
        Some(n) => Commit::Save(n),
    }
}

#[must_use]
pub fn step_number(field: NumberField, raw: &str, current: &Settings, delta: i64) -> u32 {
    let range = field.range();
    let base = raw
        .trim()
        .parse::<u32>()
        .unwrap_or_else(|_| field.get(current));
    let next = (i64::from(base) + delta).clamp(i64::from(*range.start()), i64::from(*range.end()));
    u32::try_from(next).expect("clamped into a u32 range")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            output_dir: "/Users/me/Downloads".into(),
            max_concurrent: 3,
            max_playlist_items: 100,
        }
    }

    #[test]
    fn numbers_must_be_plain_digits_within_range() {
        let s = settings();
        let c = |raw| commit_number(NumberField::MaxConcurrent, raw, &s);
        assert_eq!(c(" 5 "), Commit::Save(5));
        assert_eq!(c("3"), Commit::Unchanged);
        for bad in ["0", "11", "-1", "2.5", "abc", "", "1e1"] {
            assert_eq!(c(bad), Commit::Revert("3".into()), "{bad}");
        }
        assert_eq!(
            commit_number(NumberField::MaxPlaylistItems, "1000", &s),
            Commit::Save(1000)
        );
    }

    #[test]
    fn stepping_clamps_and_falls_back_to_the_stored_value() {
        let s = settings();
        assert_eq!(step_number(NumberField::MaxConcurrent, "10", &s, 1), 10);
        assert_eq!(step_number(NumberField::MaxConcurrent, "1", &s, -1), 1);
        assert_eq!(step_number(NumberField::MaxConcurrent, "x", &s, 1), 4);
        assert_eq!(step_number(NumberField::MaxPlaylistItems, "99", &s, 1), 100);
    }
}
