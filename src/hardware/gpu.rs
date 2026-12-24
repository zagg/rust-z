//! Cartes graphiques : clés de classe « Display » du registre + mode d'affichage courant.
//!
//! Le registre fournit le nom, le pilote, la date, la mémoire dédiée et le BIOS
//! graphique sans dépendre de WMI ni de DXGI.

#![cfg(windows)]

use crate::format::driver_date as format_driver_date;
use super::model::{DisplayInfo, GpuInfo};
use super::registry::RegKey;
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICE_MIRRORING_DRIVER, DISPLAY_DEVICEW,
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsW,
};

const DISPLAY_CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";

/// Énumère les cartes graphiques déclarées dans Windows et le mode d'affichage.
pub fn detect() -> (Vec<GpuInfo>, Option<DisplayInfo>) {
    let active = active_display_adapters();
    let mut gpus = Vec::new();

    if let Some(class) = RegKey::open(DISPLAY_CLASS) {
        for subkey in class.subkeys() {
            if subkey.len() != 4 || !subkey.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let Some(key) = class.open_child(&subkey) else {
                continue;
            };
            let Some(name) = key.string("DriverDesc").map(|s| s.trim().to_string()) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let provider = key.string("ProviderName").map(|s| s.trim().to_string());
            let driver_version = key.string("DriverVersion").map(|s| s.trim().to_string());
            let driver_date = key
                .string("DriverDate")
                .map(|s| format_driver_date(&s))
                .filter(|s| !s.is_empty());
            let matching_id = key.string("MatchingDeviceId").unwrap_or_default();
            let upper_id = matching_id.to_ascii_uppercase();
            let (vendor_id, device_id) = parse_ven_dev(&upper_id);
            let pci_id = match (vendor_id, device_id) {
                (Some(v), Some(d)) => Some(format!("{v:04X}:{d:04X}")),
                _ => None,
            };
            let pci_token = match (vendor_id, device_id) {
                (Some(v), Some(d)) => Some(format!("VEN_{v:04X}&DEV_{d:04X}")),
                _ => None,
            };
            let vendor = vendor_id
                .map(vendor_name)
                .map(str::to_string)
                .or_else(|| provider.clone())
                .unwrap_or_else(|| "Inconnu".to_string());
            let memory_bytes = key.u64("HardwareInformation.qwMemorySize").filter(|&m| m > 0);
            let bios = key
                .string("HardwareInformation.BiosString")
                .map(|s| s.trim().trim_matches('\0').to_string())
                .filter(|s| !s.is_empty());
            let opengl_driver = key
                .string("OpenGLDriverName")
                .and_then(|path| path.rsplit(['\\', '/']).next().map(str::to_string))
                .filter(|s| !s.is_empty());

            let lower_name = name.to_ascii_lowercase();
            let is_active = active.iter().any(|(adapter, device_path)| {
                let path_upper = device_path.to_ascii_uppercase();
                adapter.eq_ignore_ascii_case(name.trim())
                    || pci_token.as_ref().is_some_and(|token| path_upper.contains(token))
                    || (!matching_id.is_empty() && device_path.eq_ignore_ascii_case(&matching_id))
            });
            let is_discrete = memory_bytes.is_some_and(|m| m >= 256 * 1024 * 1024)
                || (vendor_id == Some(0x10DE))
                || (vendor_id == Some(0x1002)
                    && !lower_name.contains("graphics")
                    && !lower_name.contains("vega"));

            gpus.push(GpuInfo {
                name,
                vendor,
                provider,
                pci_id,
                pnp_id: (!matching_id.is_empty()).then_some(matching_id),
                driver_version,
                driver_date,
                memory_bytes,
                bios,
                opengl_driver,
                is_active,
                is_discrete,
            });
        }
    }

    // Les cartes actives d'abord, puis les cartes discrètes avec le plus de mémoire.
    gpus.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then(b.is_discrete.cmp(&a.is_discrete))
            .then(b.memory_bytes.cmp(&a.memory_bytes))
            .then(a.name.cmp(&b.name))
    });

    let display = detect_display(active.iter().map(|(name, _)| name.clone()).collect());
    (gpus, display)
}

fn active_display_adapters() -> Vec<(String, String)> {
    let mut result = Vec::new();
    for index in 0..32u32 {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let ok = unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut device, 0) };
        if ok == 0 {
            break;
        }
        let flags = device.StateFlags;
        if flags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0
            || flags & DISPLAY_DEVICE_MIRRORING_DRIVER != 0
        {
            continue;
        }
        let name = utf16_array_to_string(&device.DeviceString);
        let path = utf16_array_to_string(&device.DeviceID);
        if !name.is_empty() {
            result.push((name, path));
        }
    }
    result
}

fn detect_display(active_adapters: Vec<String>) -> Option<DisplayInfo> {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let ok = unsafe { EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
    if ok == 0 {
        return None;
    }
    Some(DisplayInfo {
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        refresh_hz: mode.dmDisplayFrequency,
        bits_per_pixel: mode.dmBitsPerPel,
        active_adapters,
    })
}

fn utf16_array_to_string(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end]).trim().to_string()
}

fn parse_ven_dev(upper: &str) -> (Option<u16>, Option<u16>) {
    let ven = find_hex_after(upper, "VEN_");
    let dev = find_hex_after(upper, "DEV_");
    (ven, dev)
}

fn find_hex_after(text: &str, marker: &str) -> Option<u16> {
    let start = text.find(marker)? + marker.len();
    let digits = text.get(start..start + 4)?;
    u16::from_str_radix(digits, 16).ok()
}

fn vendor_name(vendor: u16) -> &'static str {
    match vendor {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x5143 => "Qualcomm",
        0x13B5 => "ARM",
        0x1010 => "Imagination Technologies",
        _ => "Inconnu",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pnp_ids() {
        assert_eq!(parse_ven_dev("PCI\\VEN_10DE&DEV_1FF0&SUBSYS_16121028"), (Some(0x10DE), Some(0x1FF0)));
        assert_eq!(parse_ven_dev("PCI\\VEN_8086&DEV_5912"), (Some(0x8086), Some(0x5912)));
        assert_eq!(parse_ven_dev("SOMETHING"), (None, None));
    }

    #[test]
    fn detects_installed_gpus() {
        let (gpus, display) = detect();
        assert!(!gpus.is_empty(), "au moins une carte graphique doit être listée");
        assert!(gpus.iter().all(|g| !g.name.is_empty()));
        if let Some(display) = display {
            assert!(display.width > 0 && display.height > 0);
        }
    }
}
