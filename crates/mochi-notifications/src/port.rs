//! Pure notification center state, deduplication, and unread tracking.

#![forbid(unsafe_code)]

use std::collections::{HashSet, VecDeque};

use chrono::NaiveDateTime;

const MAX_ITEMS: usize = 50;
const MAX_SEEN_WIN_IDS: usize = 512;

#[derive(Debug, Clone)]
pub struct NotificationItem {
    pub id: u64,
    pub win_id: Option<u32>,
    pub source: String,
    pub glyph: String,
    pub title: String,
    pub body: String,
    pub at: NaiveDateTime,
    pub unread: bool,
    pub warning: bool,
}

#[derive(Debug, Clone)]
pub struct NewNotification {
    pub win_id: Option<u32>,
    pub source: String,
    pub glyph: String,
    pub title: String,
    pub body: String,
    pub at: NaiveDateTime,
    pub warning: bool,
    pub unread: bool,
}

#[derive(Debug, Default)]
pub struct NotificationCenter {
    pub items: VecDeque<NotificationItem>,
    pub seen_win_ids: HashSet<u32>,
    seen_order: VecDeque<u32>,
    next_id: u64,
}

impl NotificationCenter {
    pub fn new() -> Self {
        Self {
            items: VecDeque::with_capacity(MAX_ITEMS),
            seen_win_ids: HashSet::new(),
            seen_order: VecDeque::new(),
            next_id: 1,
        }
    }

    pub fn push(&mut self, item: NewNotification) -> bool {
        if let Some(wid) = item.win_id {
            if !self.seen_win_ids.insert(wid) {
                return false;
            }
            self.seen_order.push_back(wid);
            while self.seen_order.len() > MAX_SEEN_WIN_IDS {
                if let Some(old) = self.seen_order.pop_front() {
                    self.seen_win_ids.remove(&old);
                }
            }
        }
        self.next_id += 1;
        if self.items.len() >= MAX_ITEMS {
            self.items.pop_back();
        }
        self.items.push_front(NotificationItem {
            id: self.next_id,
            win_id: item.win_id,
            source: item.source,
            glyph: item.glyph,
            title: item.title,
            body: item.body,
            at: item.at,
            unread: item.unread,
            warning: item.warning,
        });
        true
    }

    pub fn remove_at(&mut self, idx: usize) -> Option<NotificationItem> {
        let item = self.items.remove(idx)?;
        if let Some(wid) = item.win_id {
            self.seen_win_ids.remove(&wid);
            if let Some(pos) = self.seen_order.iter().position(|&x| x == wid) {
                self.seen_order.remove(pos);
            }
        }
        Some(item)
    }

    pub fn remove_by_win_id(&mut self, win_id: u32) -> bool {
        self.seen_win_ids.remove(&win_id);
        if let Some(pos) = self.seen_order.iter().position(|&x| x == win_id) {
            self.seen_order.remove(pos);
        }
        let before = self.items.len();
        self.items.retain(|n| n.win_id != Some(win_id));
        self.items.len() != before
    }

    pub fn is_seen(&self, win_id: u32) -> bool {
        self.seen_win_ids.contains(&win_id)
    }

    pub fn unread_count(&self) -> usize {
        self.items.iter().filter(|n| n.unread).count()
    }

    pub fn mark_all_read(&mut self) {
        for n in &mut self.items {
            n.unread = false;
        }
    }

    pub fn clear(&mut self) -> bool {
        let had_win = self.items.iter().any(|n| n.win_id.is_some());
        self.items.clear();
        self.seen_win_ids.clear();
        self.seen_order.clear();
        had_win
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn deduplicates_windows_ids_and_tracks_unread() {
        let mut nc = NotificationCenter::new();
        let dt = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert!(nc.push(NewNotification {
            win_id: Some(7),
            source: "App".into(),
            glyph: "B".into(),
            title: "Hi".into(),
            body: "Body".into(),
            at: dt,
            warning: false,
            unread: true,
        }));
        assert!(!nc.push(NewNotification {
            win_id: Some(7),
            source: "App".into(),
            glyph: "B".into(),
            title: "Hi".into(),
            body: "Body".into(),
            at: dt,
            warning: false,
            unread: true,
        }));
        assert_eq!(nc.unread_count(), 1);
        nc.mark_all_read();
        assert_eq!(nc.unread_count(), 0);
        assert!(nc.remove_by_win_id(7));
        assert!(nc.items.is_empty());
    }

    fn sample_new(win_id: Option<u32>, title: &str, at: NaiveDateTime) -> NewNotification {
        NewNotification {
            win_id,
            source: "App".into(),
            glyph: "B".into(),
            title: title.into(),
            body: "Body".into(),
            at,
            warning: false,
            unread: true,
        }
    }

    #[test]
    fn push_without_win_id_never_deduplicates_and_caps_at_fifty_items() {
        // Arrange
        let mut nc = NotificationCenter::new();
        let dt = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();

        // Act: 60 pushes without a Windows id are all kept up to the cap.
        for i in 0..60 {
            assert!(nc.push(sample_new(None, &format!("n{i}"), dt)));
        }

        // Assert: newest first, oldest dropped beyond 50.
        assert_eq!(nc.items.len(), 50);
        assert_eq!(nc.items[0].title, "n59");
        assert_eq!(nc.items[49].title, "n10");
    }

    #[test]
    fn remove_at_releases_win_id_and_out_of_range_returns_none() {
        // Arrange
        let mut nc = NotificationCenter::new();
        let dt = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert!(nc.push(sample_new(Some(42), "Hi", dt)));
        assert!(nc.is_seen(42));

        // Act & Assert
        assert!(nc.remove_at(1).is_none());
        let removed = nc.remove_at(0).expect("first item exists");
        assert_eq!(removed.title, "Hi");
        assert!(!nc.is_seen(42));
        // The same Windows id can be delivered again after removal.
        assert!(nc.push(sample_new(Some(42), "Again", dt)));
    }

    #[test]
    fn clear_reports_only_when_windows_items_existed_and_resets_seen_ids() {
        // Arrange
        let mut nc = NotificationCenter::new();
        let dt = NaiveDate::from_ymd_opt(2026, 11, 24)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        assert!(nc.push(sample_new(None, "local", dt)));
        assert!(!nc.clear());

        assert!(nc.push(sample_new(Some(9), "win", dt)));
        assert!(nc.is_seen(9));

        // Act & Assert
        assert!(nc.clear());
        assert!(nc.items.is_empty());
        assert!(!nc.is_seen(9));
        assert!(!nc.clear());
    }
}
