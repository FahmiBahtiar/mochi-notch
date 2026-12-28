use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToggleState {
    On,
    Off,
    Busy,
    #[default]
    Unavailable,
}

impl ToggleState {
    pub fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    pub fn is_available(self) -> bool {
        !matches!(self, Self::Unavailable)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrightnessSource {
    #[default]
    None,
    Wmi,
    DdcCi,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PowerPlan {
    PowerSaver,
    #[default]
    Balanced,
    HighPerformance,
    Custom(String),
}

impl PowerPlan {
    pub fn next_standard(&self) -> Self {
        match self {
            Self::PowerSaver => Self::Balanced,
            Self::Balanced => Self::HighPerformance,
            Self::HighPerformance | Self::Custom(_) => Self::PowerSaver,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioEndpointInfo {
    pub id: String,
    pub name: String,
    pub is_headphones: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuickActionsSnapshot {
    pub master_volume: f32,
    pub master_muted: bool,
    pub mic_muted: bool,
    pub audio_outputs: Vec<AudioEndpointInfo>,
    pub active_output_name: String,
    pub active_output_headphones: bool,
    pub brightness: Option<u8>,
    pub brightness_source: BrightnessSource,
    pub wifi: ToggleState,
    pub wifi_ssid: Option<String>,
    pub wifi_signal_pct: Option<u8>,
    pub bluetooth: ToggleState,
    pub keep_awake: bool,
    pub dark_mode: bool,
    pub power_plan: PowerPlan,
    pub power_plan_supported: bool,
}

impl Default for QuickActionsSnapshot {
    fn default() -> Self {
        Self {
            master_volume: 0.5,
            master_muted: false,
            mic_muted: false,
            audio_outputs: Vec::new(),
            active_output_name: String::new(),
            active_output_headphones: false,
            brightness: None,
            brightness_source: BrightnessSource::None,
            wifi: ToggleState::Unavailable,
            wifi_ssid: None,
            wifi_signal_pct: None,
            bluetooth: ToggleState::Unavailable,
            keep_awake: false,
            dark_mode: true,
            power_plan: PowerPlan::Balanced,
            power_plan_supported: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionCommand {
    SetMasterVolume(f32),
    ToggleMasterMute,
    CycleAudioOutput,
    SelectAudioOutput(String),
    ToggleMicMute,
    SetBrightness(u8),
    ToggleWifi,
    ToggleBluetooth,
    ToggleKeepAwake,
    ToggleDarkMode,
    CyclePowerPlan,
    LockScreen,
    DisplayOff,
    Sleep,
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerConfirmAction {
    DisplayOff,
    Sleep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemActionError {
    Unavailable(&'static str),
    PermissionDenied(&'static str),
    Platform(String),
}

impl fmt::Display for SystemActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(what) => write!(f, "{what} is unavailable"),
            Self::PermissionDenied(what) => write!(f, "permission denied for {what}"),
            Self::Platform(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for SystemActionError {}

pub fn clamp_volume(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn clamp_brightness(v: u8) -> u8 {
    v.min(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_plan_cycles_cleanly() {
        assert_eq!(PowerPlan::PowerSaver.next_standard(), PowerPlan::Balanced);
        assert_eq!(
            PowerPlan::Balanced.next_standard(),
            PowerPlan::HighPerformance
        );
        assert_eq!(
            PowerPlan::HighPerformance.next_standard(),
            PowerPlan::PowerSaver
        );
        assert_eq!(
            PowerPlan::Custom("Ultimate".to_string()).next_standard(),
            PowerPlan::PowerSaver
        );
    }

    #[test]
    fn clamps_volume_and_brightness() {
        assert_eq!(clamp_volume(-0.5), 0.0);
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(clamp_volume(f32::NAN), 0.0);
        assert_eq!(clamp_brightness(150), 100);
    }
}
