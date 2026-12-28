use mochi_winrt::mochi_system::telemetry::SystemSnapshot;

use crate::state::NotchApp;

impl NotchApp {
    pub fn apply_system_snapshot(&mut self, snap: SystemSnapshot) {
        self.system_history.push(&snap);
        self.system_snapshot = Some(snap);
        self.dirty = true;
    }
}
