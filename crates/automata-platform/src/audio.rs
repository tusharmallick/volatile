//! Native Core Audio enumeration, master volume/mute control, and per-app
//! session mixer using documented `MMDeviceEnumerator` and `IAudioEndpointVolume`.
//!
//! Honest limitation: Windows provides no documented public Win32 API to change
//! the system default audio endpoint programmatically (`IPolicyConfig` is
//! undocumented). Device switching opens `ms-settings:sound` cleanly.

use automata_core::AudioDevice;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::Interface;

/// Snapshot of an active audio application session in the volume mixer.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioSessionInfo {
    pub pid: u32,
    pub display_name: String,
    pub volume: f32,
    pub muted: bool,
}

/// Lists active audio render endpoints via `MMDeviceEnumerator`.
pub fn enumerate_output_devices() -> Result<Vec<AudioDevice>, String> {
    ensure_com();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?;
        let collection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
        let count = collection.GetCount().unwrap_or(0);
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            let Ok(dev) = collection.Item(i) else {
                continue;
            };
            let id_pwstr = dev.GetId().ok();
            let id = id_pwstr
                .as_ref()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0.cast()));
                    s
                })
                .unwrap_or_else(|| format!("endpoint-{i}"));
            out.push(AudioDevice {
                id,
                name: format!("Output Device {}", i + 1),
                available: true,
            });
        }
        Ok(out)
    }
}

/// Returns `(volume_0_to_1, muted)` for the default console audio render endpoint.
pub fn get_master_volume() -> Result<(f32, bool), String> {
    ensure_com();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let ep: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
        let vol = ep
            .GetMasterVolumeLevelScalar()
            .map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
        let muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Ok((vol.clamp(0.0, 1.0), muted))
    }
}

/// Sets the default console output volume scalar (`0.0..=1.0`).
pub fn set_master_volume(volume: f32) -> Result<(), String> {
    ensure_com();
    let v = volume.clamp(0.0, 1.0);
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let ep: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
        ep.SetMasterVolumeLevelScalar(v, std::ptr::null())
            .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))
    }
}

pub fn set_master_mute(muted: bool) -> Result<(), String> {
    ensure_com();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let ep: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate(IAudioEndpointVolume) failed: {e}"))?;
        ep.SetMute(muted, std::ptr::null())
            .map_err(|e| format!("SetMute failed: {e}"))
    }
}

/// Enumerates active per-application audio sessions for the Quick Settings mixer.
/// Only invoke when the mixer panel is visible (zero idle polling).
pub fn enumerate_audio_sessions() -> Result<Vec<AudioSessionInfo>, String> {
    ensure_com();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator unavailable: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let mgr: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate(IAudioSessionManager2) failed: {e}"))?;
        let sess_enum = mgr
            .GetSessionEnumerator()
            .map_err(|e| format!("GetSessionEnumerator failed: {e}"))?;
        let count = sess_enum.GetCount().unwrap_or(0);
        let mut sessions = Vec::with_capacity(count as usize);
        for i in 0..count {
            let Ok(ctrl) = sess_enum.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(simple) = ctrl.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            let name_pwstr = ctrl2.GetDisplayName().ok();
            let display_name = name_pwstr
                .as_ref()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0.cast()));
                    s
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if pid == 0 {
                        "System Sounds".to_string()
                    } else {
                        format!("PID {pid}")
                    }
                });
            let volume = simple.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0);
            let muted = simple.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            sessions.push(AudioSessionInfo {
                pid,
                display_name,
                volume,
                muted,
            });
        }
        Ok(sessions)
    }
}

fn ensure_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}
