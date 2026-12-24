//! Topologie CPU (cœurs physiques / threads), version de Windows et mode de démarrage.

#![cfg(windows)]

use super::model::OsInfo;
use super::registry::{read_string, read_u32};
use windows_sys::Win32::System::SystemInformation::{
    FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType, GetLogicalProcessorInformationEx,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows_sys::Win32::System::Threading::GetActiveProcessorCount;

/// Renvoie `(cœurs physiques, threads logiques)`.
pub fn detect_topology() -> (u32, u32) {
    let threads = {
        let count = unsafe { GetActiveProcessorCount(0xFFFF) };
        if count > 0 {
            count
        } else {
            std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(1)
        }
    };

    let mut cores = 0u32;
    unsafe {
        let mut len: u32 = 0;
        GetLogicalProcessorInformationEx(RelationProcessorCore, std::ptr::null_mut(), &mut len);
        if len == 0 {
            return (threads, threads);
        }
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        if GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            buffer.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
            &mut len,
        ) != 0
        {
            let bytes = std::slice::from_raw_parts(
                buffer.as_ptr() as *const u8,
                len as usize,
            );
            let mut offset = 0usize;
            while offset + 8 <= bytes.len() {
                let size = u32::from_le_bytes([
                    bytes[offset + 4],
                    bytes[offset + 5],
                    bytes[offset + 6],
                    bytes[offset + 7],
                ]) as usize;
                if size == 0 {
                    break;
                }
                cores += 1;
                offset = offset.saturating_add(size);
            }
        }
    }
    if cores == 0 {
        cores = threads;
    }
    (cores.min(threads), threads)
}

/// Version de Windows à partir du registre (nom, version, build, architecture).
pub fn detect_os() -> OsInfo {
    let path = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let product = read_string(path, "ProductName").unwrap_or_else(|| "Windows".to_string());
    let build = read_string(path, "CurrentBuild").unwrap_or_default();
    let ubr = read_u32(path, "UBR");
    let display_version = read_string(path, "DisplayVersion")
        .or_else(|| read_string(path, "ReleaseId"))
        .unwrap_or_default();
    let build_number = build.parse::<u32>().unwrap_or(0);

    // Windows 11 est encore déclaré « Windows 10 » dans ProductName sur certaines builds.
    let name = if build_number >= 22000 && product.starts_with("Windows 10") {
        product.replacen("Windows 10", "Windows 11", 1)
    } else {
        product
    };

    let mut version = display_version;
    if !build.is_empty() {
        match ubr {
            Some(ubr) => version.push_str(&format!(" · build {build}.{ubr}")),
            None => version.push_str(&format!(" · build {build}")),
        }
    }

    let arch = match std::env::consts::ARCH {
        "x86_64" => "64 bits (x86_64)",
        "x86" => "32 bits (x86)",
        "aarch64" => "64 bits (ARM64)",
        other => other,
    }
    .to_string();

    OsInfo {
        name,
        version,
        build,
        architecture: arch,
    }
}

/// Mode de démarrage : API noyau `GetFirmwareType`, avec repli sur `PEFirmwareType`.
pub fn detect_firmware_mode() -> Option<String> {
    let mut kind: i32 = 0;
    // SAFETY: le pointeur vise une variable locale de type FIRMWARE_TYPE (i32).
    let ok = unsafe { GetFirmwareType(&mut kind) };
    if ok != 0 {
        if kind == FirmwareTypeBios {
            return Some("BIOS (MBR)".to_string());
        }
        if kind == FirmwareTypeUefi {
            return Some("UEFI".to_string());
        }
    }
    match read_u32(r"SYSTEM\CurrentControlSet\Control", "PEFirmwareType") {
        Some(1) => Some("BIOS (MBR)".to_string()),
        Some(2) => Some("UEFI".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topology_is_consistent() {
        let (cores, threads) = detect_topology();
        assert!(cores >= 1);
        assert!(threads >= cores, "il y a au moins autant de threads que de cœurs");
    }

    #[test]
    fn os_is_detected() {
        let os = detect_os();
        assert!(os.name.to_lowercase().contains("windows"));
        assert!(!os.architecture.is_empty());
    }
}
