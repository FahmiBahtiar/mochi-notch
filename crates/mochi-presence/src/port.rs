//! Pure idle presence tracking and away summary models.

#![forbid(unsafe_code)]

use std::time::Duration;

use chrono::NaiveDateTime;

#[derive(Debug, Clone)]
pub struct AwayItem {
    pub glyph: String,
    pub text: String,
    pub at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct AwayReport {
    pub duration: Duration,
    pub items: Vec<AwayItem>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn away_report_preserves_duration_and_items() {
        let at = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(10, 15, 0)
            .unwrap();
        let report = AwayReport {
            duration: Duration::from_secs(900),
            items: vec![AwayItem {
                glyph: "bell".to_string(),
                text: "Standup".to_string(),
                at,
            }],
        };
        assert_eq!(report.duration, Duration::from_secs(900));
        assert_eq!(report.items.len(), 1);
        assert_eq!(report.items[0].text, "Standup");
        assert_eq!(report.items[0].at, at);
    }
}
