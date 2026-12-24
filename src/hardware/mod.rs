//! Détection matérielle native : CPUID, SMBIOS, registre Windows, Win32.
//!
//! Aucun composant externe (WMI, PowerShell, pilote noyau) n'est nécessaire.

pub mod chipset;
pub mod chipset_ids;
pub mod cpuid;
pub mod gpu;
pub mod memory;
pub mod model;
pub mod registry;
pub mod smbios;
pub mod system;

use crate::format;
use model::{
    BiosInfo, BoardInfo, CpuInfo, HardwareReport, LiveClock, MemoryModule, SystemInfo,
};

/// Collecte l'ensemble des informations matérielles.
pub fn collect() -> HardwareReport {
    let mut warnings = Vec::new();

    // --- Processeur ---------------------------------------------------------
    let mut cpu = cpuid::detect();
    let (cores, threads) = system::detect_topology();
    cpu.cores = cores;
    cpu.threads = threads;

    // --- Firmware / SMBIOS --------------------------------------------------
    let smbios = smbios::read();
    if smbios.is_none() {
        warnings.push(
            "Table SMBIOS inaccessible : le BIOS, la carte mère et les modules mémoire ne peuvent pas être lus."
                .to_string(),
        );
    }
    let fallback = smbios::SmbiosData::default();
    let smb = smbios.as_ref().unwrap_or(&fallback);

    if let Some(socket) = smb.socket.clone() {
        cpu.socket = Some(socket);
    }

    let bios = BiosInfo {
        vendor: smb.bios_vendor.clone(),
        version: smb.bios_version.clone(),
        release_date: smb.bios_release_date.as_deref().map(format::us_date),
        smbios_version: smb.version,
        rom_size_bytes: smb.rom_size_bytes,
        firmware_mode: system::detect_firmware_mode(),
    };

    let system = SystemInfo {
        manufacturer: smb.system_manufacturer.clone(),
        product: smb.system_product.clone(),
        version: smb.system_version.clone(),
        serial: smb.system_serial.clone(),
    };

    let board = BoardInfo {
        manufacturer: smb.board_manufacturer.clone(),
        product: smb.board_product.clone(),
        version: smb.board_version.clone(),
        serial: smb.board_serial.clone(),
    };

    // --- Chipset ------------------------------------------------------------
    let chipset = chipset::detect(smb);

    // --- Mémoire ------------------------------------------------------------
    let slots: Vec<MemoryModule> = smb.modules.clone();
    let memory = memory::detect(&slots, cpu.bus_mhz);
    if memory.installed_modules == 0 {
        warnings.push(
            "Aucun module mémoire décrit par le SMBIOS : la mémoire est uniquement quantifiée via l'API système."
                .to_string(),
        );
    }

    // --- Graphiques ---------------------------------------------------------
    let (gpus, display) = gpu::detect();
    if gpus.is_empty() {
        warnings.push("Aucune carte graphique détectée dans le registre Windows.".to_string());
    }

    let os = system::detect_os();

    HardwareReport {
        cpu,
        system,
        board,
        bios,
        chipset,
        memory,
        slots,
        gpus,
        display,
        os,
        warnings,
    }
}

/// Fréquence courante (moyenne des cœurs, multiplicateur) pour l'onglet UC.
pub fn live_clock(cpu: &CpuInfo) -> Option<LiveClock> {
    memory::current_clock(cpu.threads, cpu.bus_mhz)
}

/// Résumé prêt à afficher pour l'en-tête de l'application.
pub fn short_summary(report: &HardwareReport) -> String {
    let mut parts = Vec::new();
    if report.cpu.cores > 0 {
        parts.push(format!(
            "{} cœurs / {} threads",
            report.cpu.cores, report.cpu.threads
        ));
    }
    if let Some(chipset) = &report.chipset.chipset {
        parts.push(chipset.clone());
    }
    if report.memory.total_bytes > 0 {
        parts.push(format!("{} RAM", format::bytes_short(report.memory.total_bytes)));
    }
    if let Some(gpu) = report.gpus.iter().find(|g| g.is_active).or_else(|| report.gpus.first()) {
        parts.push(gpu.name.clone());
    }
    parts.join(" • ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_complete_report() {
        let report = collect();
        assert!(!report.cpu.name.is_empty());
        assert!(report.cpu.cores >= 1 && report.cpu.threads >= report.cpu.cores);
        assert!(report.memory.total_bytes > 0);
        assert!(!report.os.name.is_empty());
        assert!(report.cpu.base_mhz > 100.0);
        assert!(report.cpu.l2.is_some() || report.cpu.l3.is_some());
    }
}
