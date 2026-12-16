mod callbacks;
mod devices;
mod processes;
mod service;

use windows::Win32::Media::Audio::ERole;
use windows_core::{GUID, PCWSTR};

use crate::paths::HudMessage;

pub use processes::{file_description, process_display_name};
pub use service::AudioService;

#[derive(Debug, Clone)]
pub enum AudioEvent {
    Hud(HudMessage),
    MicMuteChanged(bool),
    MicAppsChanged(Vec<String>),
    RenderVolumeChanged {
        volume: f32,
        muted: bool,
    },
    RenderDevicesChanged {
        active_name: String,
        active_headphones: bool,
        devices: Vec<mochi_system::actions::AudioEndpointInfo>,
    },
}

const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows_core::IUnknown {
    fn get_mix_format(&self) -> windows_core::HRESULT;
    fn get_device_format(&self) -> windows_core::HRESULT;
    fn reset_device_format(&self) -> windows_core::HRESULT;
    fn set_device_format(&self) -> windows_core::HRESULT;
    fn get_processing_period(&self) -> windows_core::HRESULT;
    fn set_processing_period(&self) -> windows_core::HRESULT;
    fn get_share_mode(&self) -> windows_core::HRESULT;
    fn set_share_mode(&self) -> windows_core::HRESULT;
    fn get_property_value(&self) -> windows_core::HRESULT;
    fn set_property_value(&self) -> windows_core::HRESULT;
    fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> windows_core::HRESULT;
    fn set_endpoint_visibility(&self) -> windows_core::HRESULT;
}
