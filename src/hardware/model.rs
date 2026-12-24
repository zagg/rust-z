//! Modèle de données matériel partagé entre le détecteur, l'interface et le rapport texte.

use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct HardwareReport {
    pub cpu: CpuInfo,
    pub system: SystemInfo,
    pub board: BoardInfo,
    pub bios: BiosInfo,
    pub chipset: ChipsetInfo,
    pub memory: MemoryInfo,
    /// Tous les emplacements mémoire décrits par le firmware (occupés ou vides).
    pub slots: Vec<MemoryModule>,
    pub gpus: Vec<GpuInfo>,
    pub display: Option<DisplayInfo>,
    pub os: OsInfo,
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum CacheKind {
    Data,
    Instruction,
    Unified,
}

impl Default for CacheKind {
    fn default() -> Self {
        Self::Unified
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CacheInfo {
    pub level: u8,
    pub kind: CacheKind,
    /// Taille d'une instance (par cœur pour L1/L2, par domaine de partage pour L3).
    pub instance_kb: u32,
    /// Taille cumulée sur tous les cœurs (ou taille du dernier niveau).
    pub total_kb: u32,
    pub ways: u32,
    pub line_bytes: u32,
    pub sets: u32,
    pub shared_by: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CpuInfo {
    pub name: String,
    pub vendor: String,
    pub code_name: String,
    /// TDP indicatif lorsque le modèle est connu ; sinon `None`.
    pub tdp_w: Option<u32>,
    pub socket: Option<String>,
    /// Gravure indicative lorsque le nom de code est identifié.
    pub technology: Option<String>,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub ext_family: u32,
    pub ext_model: u32,
    pub cores: u32,
    pub threads: u32,
    pub base_mhz: f64,
    pub max_mhz: f64,
    pub bus_mhz: f64,
    pub multiplier: f64,
    pub instructions: Vec<String>,
    pub extensions: Vec<String>,
    pub l1_data: Option<CacheInfo>,
    pub l1_instruction: Option<CacheInfo>,
    pub l2: Option<CacheInfo>,
    pub l3: Option<CacheInfo>,
    pub max_leaf: u32,
    pub max_extended_leaf: u32,
    pub microarchitecture: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct SystemInfo {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub serial: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BoardInfo {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub serial: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BiosInfo {
    pub vendor: Option<String>,
    pub version: Option<String>,
    pub release_date: Option<String>,
    pub smbios_version: Option<(u8, u8)>,
    pub rom_size_bytes: Option<u32>,
    pub firmware_mode: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ChipsetInfo {
    /// Nom commercial (ex. « Intel Z270 »).
    pub chipset: Option<String>,
    pub chipset_pci: Option<String>,
    /// Pont LPC/eSPI ou sud-ouest détecté.
    pub southbridge: Option<String>,
    pub southbridge_pci: Option<String>,
    /// Description PCI du contrôleur LPC/eSPI identifié.
    pub lpc_device: Option<String>,
    pub ids_source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemoryInfo {
    /// Somme des modules décrits par le SMBIOS (ou mémoire totale si absent).
    pub installed_bytes: u64,
    /// Mémoire physique utilisable vue par Windows.
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub load_percent: u32,
    pub pagefile_total_bytes: u64,
    pub pagefile_available_bytes: u64,
    pub installed_modules: usize,
    pub memory_type: Option<String>,
    pub channels: Option<u8>,
    pub channel_mode: Option<String>,
    pub dram_mhz: Option<f64>,
    pub configured_mts: Option<u32>,
    pub voltage_mv: Option<u32>,
    pub ratio: Option<String>,
    pub theoretical_bandwidth_gbps: Option<f64>,
    pub channels_inferred: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemorySegment {
    pub name: String,
    pub size_bytes: u64,
    pub clock_mts: Option<u32>,
    pub kind: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemoryModule {
    pub populated: bool,
    pub locator: String,
    pub bank: String,
    pub manufacturer: Option<String>,
    pub part_number: Option<String>,
    pub serial: Option<String>,
    pub memory_type: Option<String>,
    pub form_factor: Option<String>,
    pub size_bytes: u64,
    /// Vitesse maximale déclarée par le module (MT/s).
    pub speed_mts: Option<u32>,
    /// Vitesse réellement configurée (MT/s).
    pub configured_mts: Option<u32>,
    pub voltage_mv: Option<u32>,
    pub rank: Option<u8>,
    pub total_width_bits: Option<u16>,
    pub data_width_bits: Option<u16>,
    pub ecc: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: String,
    pub provider: Option<String>,
    pub pci_id: Option<String>,
    pub pnp_id: Option<String>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub memory_bytes: Option<u64>,
    pub bios: Option<String>,
    pub opengl_driver: Option<String>,
    pub is_active: bool,
    pub is_discrete: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub bits_per_pixel: u32,
    pub active_adapters: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct OsInfo {
    pub name: String,
    pub version: String,
    pub build: String,
    pub architecture: String,
}

/// Instantané de la fréquence courante lu via `CallNtPowerInformation`.
#[derive(Clone, Debug, Default)]
pub struct LiveClock {
    pub current_mhz: f64,
    pub max_mhz: f64,
    pub min_mhz: f64,
    pub limit_mhz: f64,
    pub multiplier: f64,
}
