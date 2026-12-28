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

    #[test]
    fn empty_away_report_has_zero_duration_and_no_items() {
        // Arrange & Act
        let report = AwayReport {
            duration: Duration::ZERO,
            items: Vec::new(),
        };

        // Assert
        assert_eq!(report.duration, Duration::ZERO);
        assert!(report.items.is_empty());
    }

    #[test]
    fn away_items_preserve_insertion_order() {
        // Arrange
        let base = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let report = AwayReport {
            duration: Duration::from_secs(3600),
            items: vec![
                AwayItem {
                    glyph: "bell".to_string(),
                    text: "First".to_string(),
                    at: base,
                },
                AwayItem {
                    glyph: "calendar".to_string(),
                    text: "Second".to_string(),
                    at: base + chrono::Duration::minutes(30),
                },
            ],
        };

        // Assert
        assert_eq!(report.items[0].text, "First");
        assert_eq!(report.items[1].text, "Second");
        assert!(report.items[1].at > report.items[0].at);
    }
}
