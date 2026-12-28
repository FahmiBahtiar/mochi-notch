//! Pure daily water intake tracker logic.

#![forbid(unsafe_code)]

use mochi_store::port::WaterData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaterAddOutcome {
    pub today_ml: i32,
    pub goal_reached_now: bool,
}

pub fn today_ml(water: &WaterData, day_key: &str) -> i32 {
    water.days.get(day_key).copied().unwrap_or(0)
}

pub fn add_water(water: &mut WaterData, day_key: &str, ml: i32, now_iso: &str) -> WaterAddOutcome {
    let before = today_ml(water, day_key);
    let today = before.saturating_add(ml).max(0);
    if let Some(slot) = water.days.get_mut(day_key) {
        *slot = today;
    } else {
        water.days.insert(day_key.to_string(), today);
    }
    if ml > 0 {
        water.last_drink = Some(now_iso.to_string());
    }
    WaterAddOutcome {
        today_ml: today,
        goal_reached_now: before < water.goal_ml && today >= water.goal_ml,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_tracker_adds_undoes_and_celebrates_goal() {
        let mut water = WaterData {
            goal_ml: 500,
            cup_ml: 250,
            ..WaterData::default()
        };
        let r1 = add_water(&mut water, "2026-11-25", 250, "2026-11-25T10:00:00");
        assert_eq!(r1.today_ml, 250);
        assert!(!r1.goal_reached_now);

        let r2 = add_water(&mut water, "2026-11-25", 250, "2026-11-25T11:00:00");
        assert_eq!(r2.today_ml, 500);
        assert!(r2.goal_reached_now);

        let r3 = add_water(&mut water, "2026-11-25", -250, "2026-11-25T11:05:00");
        assert_eq!(r3.today_ml, 250);
        assert!(!r3.goal_reached_now);
    }

    #[test]
    fn add_water_clamps_negative_totals_at_zero() {
        // Arrange
        let mut water = WaterData {
            goal_ml: 500,
            cup_ml: 250,
            ..WaterData::default()
        };

        // Act: undoing more than was drunk must not go negative.
        let outcome = add_water(&mut water, "2026-11-25", -1000, "2026-11-25T12:00:00");

        // Assert
        assert_eq!(outcome.today_ml, 0);
        assert_eq!(today_ml(&water, "2026-11-25"), 0);
        assert!(!outcome.goal_reached_now);
    }

    #[test]
    fn add_water_only_updates_last_drink_for_positive_amounts_and_isolates_days() {
        // Arrange
        let mut water = WaterData {
            goal_ml: 500,
            cup_ml: 250,
            ..WaterData::default()
        };

        // Act & Assert: each day key is independent; last_drink only on +ml.
        add_water(&mut water, "2026-11-25", 250, "2026-11-25T10:00:00");
        let day2 = add_water(&mut water, "2026-11-26", -50, "2026-11-26T09:00:00");
        assert_eq!(day2.today_ml, 0);
        assert_eq!(today_ml(&water, "2026-11-25"), 250);
        assert_eq!(water.last_drink.as_deref(), Some("2026-11-25T10:00:00"));

        let zero_goal = WaterData {
            goal_ml: 0,
            cup_ml: 250,
            ..WaterData::default()
        };
        assert_eq!(today_ml(&zero_goal, "2026-11-25"), 0);
    }
}
