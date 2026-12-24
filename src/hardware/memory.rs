//! Mémoire physique : état global (Win32) et synthèse des modules détectés par SMBIOS.

#![cfg(windows)]

use super::model::{LiveClock, MemoryInfo, MemoryModule};
use std::collections::{BTreeSet, HashMap};
use windows_sys::Win32::System::Power::{
    CallNtPowerInformation, PROCESSOR_POWER_INFORMATION, ProcessorInformation,
};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Construit la synthèse mémoire à partir des emplacements SMBIOS et du bus CPU.
pub fn detect(slots: &[MemoryModule], bus_mhz: f64) -> MemoryInfo {
    let mut info = MemoryInfo::default();

    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok != 0 {
        info.total_bytes = status.ullTotalPhys;
        info.available_bytes = status.ullAvailPhys;
        info.load_percent = status.dwMemoryLoad;
        info.pagefile_total_bytes = status.ullTotalPageFile;
        info.pagefile_available_bytes = status.ullAvailPageFile;
    }

    let modules: Vec<&MemoryModule> = slots.iter().filter(|m| m.populated).collect();
    info.installed_modules = modules.len();
    info.installed_bytes = modules.iter().map(|m| m.size_bytes).sum();
    if modules.is_empty() {
        info.installed_bytes = info.total_bytes;
        return info;
    }

    // Type de mémoire majoritaire (tous les modules sont en principe homogènes).
    let mut type_counts: HashMap<&str, usize> = HashMap::new();
    for module in &modules {
        if let Some(kind) = module.memory_type.as_deref() {
            *type_counts.entry(kind).or_default() += 1;
        }
    }
    info.memory_type = type_counts
        .into_iter()
        .max_by_key(|(name, count)| (*count, std::cmp::Reverse(name.len())))
        .map(|(name, _)| name.to_string());

    // La fréquence retenue par le contrôleur mémoire est la plus faible des modules.
    let configured = modules
        .iter()
        .filter_map(|m| m.configured_mts.or(m.speed_mts))
        .min();
    info.configured_mts = configured;
    info.dram_mhz = configured.map(|mts| mts as f64 / 2.0);

    // Tension configurée majoritaire.
    let mut voltage_counts: HashMap<u32, usize> = HashMap::new();
    for module in &modules {
        if let Some(mv) = module.voltage_mv {
            *voltage_counts.entry(mv).or_default() += 1;
        }
    }
    info.voltage_mv = voltage_counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(mv, _)| mv);

    let (channels, inferred) = infer_channels(&modules);
    info.channels = channels;
    info.channels_inferred = inferred;
    info.channel_mode = channels.map(|n| {
        let label = match n {
            1 => "Canal simple",
            2 => "Canal double",
            3 => "Triple canal",
            4 => "Quadri canal",
            _ => "Canaux multiples",
        };
        format!("{label} ({n} × 64 bits)")
    });

    if let (Some(dram), true) = (info.dram_mhz, bus_mhz > 0.0) {
        let ratio = dram / bus_mhz;
        info.ratio = Some(if (ratio - ratio.round()).abs() < 0.08 {
            format!("1:{:.0}", ratio.round())
        } else {
            format!("1:{:.1}", ratio).replace('.', ",")
        });
    }

    if let (Some(n), Some(mts)) = (channels, configured) {
        // Débit théorique : n canaux × 64 bits (8 octets) × transferts/s.
        info.theoretical_bandwidth_gbps = Some(n as f64 * 8.0 * mts as f64 / 1000.0);
    }

    info
}

/// Déduit le nombre de canaux à partir des connecteurs, avec repli par nombre de modules.
fn infer_channels(modules: &[&MemoryModule]) -> (Option<u8>, bool) {
    if modules.is_empty() {
        return (None, true);
    }
    let mut keys: BTreeSet<char> = BTreeSet::new();
    let mut had_channel_hint = false;

    for module in modules {
        let locator = module.locator.to_ascii_lowercase();
        if let Some(pos) = locator.find("channel") {
            let rest = locator[pos + "channel".len()..]
                .trim_start_matches(|c: char| c == ' ' || c == '_' || c == '-' || c == '#');
            if let Some(ch) = rest.chars().next() {
                if ch.is_ascii_alphabetic() || ch.is_ascii_digit() {
                    keys.insert(ch);
                    had_channel_hint = true;
                }
            }
        }
        for (marker, key) in [("dimma", 'a'), ("dimm_a", 'a'), ("dimm-a", 'a'), ("dimm a", 'a')] {
            if locator.contains(marker) {
                keys.insert(key);
                had_channel_hint = true;
            }
        }
        for (marker, key) in [("dimmb", 'b'), ("dimm_b", 'b'), ("dimm-b", 'b'), ("dimm b", 'b')] {
            if locator.contains(marker) {
                keys.insert(key);
                had_channel_hint = true;
            }
        }
        for (marker, key) in [("dimmc", 'c'), ("dimm_c", 'c'), ("dimm-c", 'c'), ("dimm c", 'c')] {
            if locator.contains(marker) {
                keys.insert(key);
                had_channel_hint = true;
            }
        }
        for (marker, key) in [("dimmd", 'd'), ("dimm_d", 'd'), ("dimm-d", 'd'), ("dimm d", 'd')] {
            if locator.contains(marker) {
                keys.insert(key);
                had_channel_hint = true;
            }
        }
    }

    if had_channel_hint && !keys.is_empty() {
        return (Some(keys.len().clamp(1, 8) as u8), true);
    }

    // Repli : un module = simple canal ; au-delà, la plupart des plateformes grand public
    // sont à deux canaux. On le signale comme déduit.
    let inferred = match modules.len() {
        1 => 1,
        _ => 2,
    };
    (Some(inferred), true)
}

/// Fréquence courante des cœurs (moyenne, min, max) via `CallNtPowerInformation`.
pub fn current_clock(threads: u32, bus_mhz: f64) -> Option<LiveClock> {
    let count = threads.clamp(1, 1024) as usize;
    let mut buffer = vec![
        PROCESSOR_POWER_INFORMATION {
            Number: 0,
            MaxMhz: 0,
            CurrentMhz: 0,
            MhzLimit: 0,
            MaxIdleState: 0,
            CurrentIdleState: 0,
        };
        count
    ];
    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            std::ptr::null(),
            0,
            buffer.as_mut_ptr() as *mut core::ffi::c_void,
            (count * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32,
        )
    };
    if status < 0 {
        return None;
    }
    let active: Vec<&PROCESSOR_POWER_INFORMATION> = buffer.iter().filter(|p| p.CurrentMhz > 0).collect();
    if active.is_empty() {
        return None;
    }
    let sum: u64 = active.iter().map(|p| p.CurrentMhz as u64).sum();
    let current_avg = sum as f64 / active.len() as f64;
    let current_max = active.iter().map(|p| p.CurrentMhz).max().unwrap_or(0) as f64;
    let min_mhz = active.iter().map(|p| p.CurrentMhz).min().unwrap_or(0) as f64;
    let _max_mhz = buffer.iter().map(|p| p.MaxMhz).max().unwrap_or(0) as f64;
    let limit_mhz = buffer.iter().map(|p| p.MhzLimit).max().unwrap_or(0) as f64;
    let raw_multiplier = if bus_mhz > 0.0 {
        current_avg / bus_mhz
    } else {
        0.0
    };
    // La fréquence courant est un multiple du bus : on recolle les petits écarts
    // de mesure au demi-point de multiplicateur le plus proche (37,92 -> x38).
    let snapped = (raw_multiplier * 2.0).round() / 2.0;
    let multiplier = if (raw_multiplier - snapped).abs() <= 0.15 {
        snapped
    } else {
        (raw_multiplier * 10.0).round() / 10.0
    };
    Some(LiveClock {
        current_mhz: current_avg,
        max_mhz: if current_max > 0.0 { current_max } else { current_avg },
        min_mhz,
        limit_mhz,
        multiplier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(locator: &str) -> MemoryModule {
        MemoryModule {
            populated: true,
            locator: locator.to_string(),
            memory_type: Some("DDR4".into()),
            configured_mts: Some(3200),
            speed_mts: Some(3200),
            voltage_mv: Some(1200),
            ..Default::default()
        }
    }

    #[test]
    fn detects_dual_channel_from_channel_locators() {
        let modules = vec![
            module("ChannelA-DIMM1"),
            module("ChannelA-DIMM2"),
            module("ChannelB-DIMM1"),
            module("ChannelB-DIMM2"),
        ];
        let info = detect(&modules, 100.0);
        assert_eq!(info.channels, Some(2));
        assert_eq!(info.dram_mhz, Some(1600.0));
        assert_eq!(info.ratio.as_deref(), Some("1:16"));
        assert_eq!(info.installed_modules, 4);
        assert_eq!(info.theoretical_bandwidth_gbps, Some(51.2));
        assert_eq!(info.voltage_mv, Some(1200));
        assert_eq!(info.channel_mode.as_deref(), Some("Canal double (2 × 64 bits)"));
    }

    #[test]
    fn detects_single_channel_when_both_modules_share_channel_a() {
        let modules = vec![module("ChannelA-DIMM1"), module("ChannelA-DIMM2")];
        let (channels, _) = infer_channels(&modules.iter().collect::<Vec<_>>());
        assert_eq!(channels, Some(1));
    }

    #[test]
    fn picks_slowest_module_speed() {
        let mut fast = module("DIMM_A1");
        fast.configured_mts = Some(3600);
        let slow = module("DIMM_B1");
        let info = detect(&[fast, slow], 100.0);
        assert_eq!(info.configured_mts, Some(3200));
        assert_eq!(info.dram_mhz, Some(1600.0));
    }

    #[test]
    fn reads_live_clock() {
        let clock = current_clock(std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4), 100.0);
        if let Some(clock) = clock {
            assert!(clock.current_mhz > 100.0, "fréquence courante plausible : {clock:?}");
        }
    }
}
