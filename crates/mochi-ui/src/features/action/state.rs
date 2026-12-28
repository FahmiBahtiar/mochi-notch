use std::time::{Duration, Instant};

use mochi_winrt::mochi_system::actions::{
    PowerConfirmAction, QuickActionsSnapshot, clamp_brightness, clamp_volume,
};
use mochi_winrt::system_actions::SystemActionEvent;

use crate::state::NotchApp;

impl NotchApp {
    pub fn handle_system_action_event(&mut self, ev: SystemActionEvent) {
        match ev {
            SystemActionEvent::Snapshot(snap) => {
                let prev_vol = self.quick_actions.master_volume;
                let prev_muted = self.quick_actions.master_muted;
                let prev_mic = self.quick_actions.mic_muted;
                let prev_outputs = self.quick_actions.audio_outputs.clone();
                let prev_out_name = self.quick_actions.active_output_name.clone();
                let prev_out_hp = self.quick_actions.active_output_headphones;
                let prev_bright = self.quick_actions.brightness;

                self.quick_actions = QuickActionsSnapshot {
                    master_volume: prev_vol,
                    master_muted: prev_muted,
                    mic_muted: prev_mic,
                    audio_outputs: prev_outputs,
                    active_output_name: prev_out_name,
                    active_output_headphones: prev_out_hp,
                    brightness: if self.action_slider_drag
                        == Some(crate::state::ActionSlider::Brightness)
                    {
                        prev_bright
                    } else {
                        snap.brightness
                    },
                    ..snap
                };
                self.dirty = true;
            }
            SystemActionEvent::Error(msg) => {
                self.action_error = Some((msg, Instant::now() + Duration::from_secs(3)));
                self.dirty = true;
            }
        }
    }

    pub fn set_action_volume_fraction(&mut self, frac: f64) {
        let level = clamp_volume(frac as f32);
        self.quick_actions.master_volume = level;
        if level > 0.001 {
            self.quick_actions.master_muted = false;
        }
        if let Some(ref svc) = self.audio_service {
            svc.set_master_volume(level);
        }
        self.dirty = true;
    }

    pub fn set_action_brightness_fraction(&mut self, frac: f64) {
        let level = clamp_brightness((frac.clamp(0.0, 1.0) * 100.0).round() as u8);
        self.quick_actions.brightness = Some(level);
        if let Some(ref svc) = self.action_service {
            svc.set_brightness(level);
        }
        self.dirty = true;
    }

    pub fn trigger_power_confirm(&mut self, action: PowerConfirmAction) -> bool {
        let now = Instant::now();
        if let Some((pending, until)) = self.action_confirm
            && pending == action
            && now < until
        {
            self.action_confirm = None;
            self.dirty = true;
            return true;
        }
        self.action_confirm = Some((action, now + Duration::from_secs(3)));
        self.dirty = true;
        false
    }
}
