//! Détection du processeur x86-64 via l'instruction CPUID (sans pilote noyau).

#![cfg(target_arch = "x86_64")]

use super::model::{CacheInfo, CacheKind, CpuInfo};
use core::arch::x86_64::{__cpuid, __cpuid_count};

const GENUINE_INTEL: &str = "GenuineIntel";
const AUTHENTIC_AMD: &str = "AuthenticAMD";

fn cpuid(leaf: u32) -> [u32; 4] {
    let r = __cpuid(leaf);
    [r.eax, r.ebx, r.ecx, r.edx]
}

fn cpuid_count(leaf: u32, subleaf: u32) -> [u32; 4] {
    let r = __cpuid_count(leaf, subleaf);
    [r.eax, r.ebx, r.ecx, r.edx]
}

fn bit(reg: u32, index: u32) -> bool {
    (reg >> index) & 1 != 0
}

/// Lit les informations CPUID et renvoie un `CpuInfo` (socket, TDP et gravure
/// sont complétés ensuite par l'orchestrateur).
pub fn detect() -> CpuInfo {
    let mut info = CpuInfo::default();

    let leaf0 = cpuid(0);
    info.max_leaf = leaf0[0];
    info.vendor = vendor_string(leaf0);
    let max_extended = cpuid(0x8000_0000)[0];
    info.max_extended_leaf = max_extended;

    let vendor_is_intel = info.vendor == GENUINE_INTEL;
    let vendor_is_amd = info.vendor == AUTHENTIC_AMD;

    // Feuille 1 : famille/modèle/stepping et fonctionnalités de base.
    let l1 = cpuid(1);
    let eax = l1[0];
    let base_family = (eax >> 8) & 0xF;
    let ext_family = (eax >> 20) & 0xFF;
    let base_model = (eax >> 4) & 0xF;
    let ext_model = (eax >> 16) & 0xF;
    info.ext_family = ext_family;
    info.ext_model = ext_model;
    info.stepping = eax & 0xF;
    info.family = if base_family == 0xF {
        base_family + ext_family
    } else {
        base_family
    };
    info.model = if base_family == 0x6 || base_family == 0xF {
        (ext_model << 4) | base_model
    } else {
        base_model
    };
    let ecx1 = l1[2];
    let edx1 = l1[3];

    // Feuilles étendues : nom commercial et fonctionnalités étendues.
    info.name = brand_string(max_extended)
        .or_else(|| super::registry::read_string(CPU_REG_PATH, "ProcessorNameString"))
        .map(|s| collapse_spaces(&s))
        .unwrap_or_else(|| format!("Processeur {} famille {:X}", info.vendor, info.family));

    let (ecx_ext, edx_ext) = if max_extended >= 0x8000_0001 {
        let ext = cpuid(0x8000_0001);
        (ext[2], ext[3])
    } else {
        (0, 0)
    };

    // Feuille 7 : fonctionnalités structurées.
    let mut leaf7 = [0u32; 4];
    let mut leaf7_1 = [0u32; 4];
    let mut leaf7_subleaf_max = 0u32;
    if info.max_leaf >= 7 {
        leaf7 = cpuid_count(7, 0);
        leaf7_subleaf_max = leaf7[0];
        if leaf7_subleaf_max >= 1 {
            leaf7_1 = cpuid_count(7, 1);
        }
    }
    let ebx7 = leaf7[1];
    let ecx7 = leaf7[2];
    let eax7_1 = leaf7_1[0];
    let edx7_1 = leaf7_1[3];

    info.instructions = collect_instructions(ecx1, edx1, ecx_ext, edx_ext, ebx7, ecx7, eax7_1);
    info.extensions = collect_extensions(
        ecx1,
        edx1,
        ecx_ext,
        edx_ext,
        leaf7,
        leaf7_subleaf_max,
        eax7_1,
        edx7_1,
        vendor_is_intel,
        vendor_is_amd,
    );

    // Fréquences de base / max / bus via la feuille 0x16 (Skylake et suivants).
    let mut base = 0u32;
    let mut max = 0u32;
    let mut bus = 0u32;
    if info.max_leaf >= 0x16 {
        let f16 = cpuid(0x16);
        base = f16[0] & 0xFFFF;
        max = f16[1] & 0xFFFF;
        bus = f16[2] & 0xFFFF;
    }
    let brand_clock = parse_brand_clock(&info.name);
    let registry_mhz = super::registry::read_u32(CPU_REG_PATH, "~MHz").unwrap_or(0);

    let mut base_mhz = base as f64;
    if base_mhz <= 0.0 {
        base_mhz = brand_clock.unwrap_or(registry_mhz as f64);
    }
    if base_mhz <= 0.0 {
        base_mhz = 100.0;
    }
    let mut bus_mhz = bus as f64;
    if bus_mhz <= 0.0 {
        // Bus nominal : la fréquence de base est un multiple entier du bus (100 MHz en général).
        let mult = (base_mhz / 100.0).round().max(1.0);
        bus_mhz = base_mhz / mult;
    }
    let mut max_mhz = max as f64;
    if max_mhz <= 0.0 {
        max_mhz = brand_clock.unwrap_or(base_mhz);
    }
    if max_mhz < base_mhz {
        max_mhz = base_mhz;
    }
    let mut multiplier = base_mhz / bus_mhz;
    if (multiplier - multiplier.round()).abs() < 0.05 {
        multiplier = multiplier.round();
    }
    info.base_mhz = round_clock(base_mhz);
    info.max_mhz = round_clock(max_mhz);
    info.bus_mhz = round_clock(bus_mhz);
    info.multiplier = multiplier;

    info.code_name = code_name(vendor_is_intel, vendor_is_amd, info.family, info.model, &info.name).to_string();
    info.technology = technology_for(&info.code_name).map(str::to_string);
    info.tdp_w = estimate_tdp(&info.name);
    info.microarchitecture = microarchitecture_for(&info.code_name).map(str::to_string);

    // Topologie réelle (cœurs physiques / threads logiques) et caches déterministes.
    let (cores, threads) = super::system::detect_topology();
    info.cores = cores;
    info.threads = threads;
    let caches = detect_caches(vendor_is_amd, max_extended, cores, threads);
    for cache in caches {
        match (cache.level, cache.kind) {
            (1, CacheKind::Data) => info.l1_data = Some(cache),
            (1, CacheKind::Instruction) => info.l1_instruction = Some(cache),
            (2, _) => info.l2 = Some(cache),
            (3, _) => info.l3 = Some(cache),
            _ => {}
        }
    }

    info
}

const CPU_REG_PATH: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";

fn vendor_string(leaf0: [u32; 4]) -> String {
    let mut bytes = Vec::with_capacity(12);
    for reg in [leaf0[1], leaf0[3], leaf0[2]] {
        bytes.extend_from_slice(&reg.to_le_bytes());
    }
    String::from_utf8_lossy(&bytes).trim().to_string()
}

fn brand_string(max_extended: u32) -> Option<String> {
    if max_extended < 0x8000_0004 {
        return None;
    }
    let mut bytes = Vec::with_capacity(48);
    for leaf in 0x8000_0002..=0x8000_0004 {
        for reg in cpuid(leaf) {
            bytes.extend_from_slice(&reg.to_le_bytes());
        }
    }
    let text: String = bytes
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .map(|b| b as char)
        .collect();
    let cleaned = collapse_spaces(&text);
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collect_instructions(
    ecx1: u32,
    edx1: u32,
    ecx_ext: u32,
    edx_ext: u32,
    ebx7: u32,
    ecx7: u32,
    eax7_1: u32,
) -> Vec<String> {
    let mut list = Vec::new();
    let mut push = |flag: bool, name: &str| {
        if flag {
            list.push(name.to_string());
        }
    };
    push(bit(edx1, 23), "MMX");
    push(bit(edx1, 25), "SSE");
    push(bit(edx1, 26), "SSE2");
    push(bit(ecx1, 0), "SSE3");
    push(bit(ecx1, 9), "SSSE3");
    push(bit(ecx1, 19), "SSE4.1");
    push(bit(ecx1, 20), "SSE4.2");
    push(bit(ecx_ext, 6), "SSE4a");
    push(bit(ecx1, 28), "AVX");
    push(bit(ebx7, 5), "AVX2");
    push(bit(edx_ext, 31), "3DNow!");
    push(bit(ecx_ext, 11), "XOP");
    push(bit(ebx7, 16), "AVX-512F");
    push(bit(ebx7, 17), "AVX-512DQ");
    push(bit(ebx7, 21), "AVX-512IFMA");
    push(bit(ebx7, 26), "AVX-512PF");
    push(bit(ebx7, 27), "AVX-512ER");
    push(bit(ebx7, 28), "AVX-512CD");
    push(bit(ebx7, 30), "AVX-512BW");
    push(bit(ebx7, 31), "AVX-512VL");
    push(bit(ecx7, 1), "AVX-512VBMI");
    push(bit(ecx7, 6), "AVX-512VBMI2");
    push(bit(ecx7, 11), "AVX-512VNNI");
    push(bit(ecx7, 12), "AVX-512BITALG");
    push(bit(ecx7, 14), "AVX-512VPOPCNTDQ");
    push(bit(eax7_1, 4), "AVX-VNNI");
    push(bit(eax7_1, 5), "AVX-512BF16");
    list
}

#[allow(clippy::too_many_arguments)]
fn collect_extensions(
    ecx1: u32,
    edx1: u32,
    ecx_ext: u32,
    edx_ext: u32,
    leaf7: [u32; 4],
    leaf7_subleaf_max: u32,
    eax7_1: u32,
    edx7_1: u32,
    vendor_is_intel: bool,
    vendor_is_amd: bool,
) -> Vec<String> {
    let ebx7 = leaf7[1];
    let ecx7 = leaf7[2];
    let has_7_1 = leaf7_subleaf_max >= 1;
    let mut list = Vec::new();
    let mut push = |flag: bool, name: &str| {
        if flag {
            list.push(name.to_string());
        }
    };

    if vendor_is_intel && bit(ecx1, 5) {
        push(true, "VT-x");
    }
    if vendor_is_amd && bit(ecx_ext, 2) {
        push(true, "AMD-V");
    }
    let _ = edx1;
    push(bit(ecx1, 12), "FMA3");
    push(bit(ecx_ext, 16), "FMA4");
    push(bit(ecx1, 25), "AES-NI");
    push(bit(ecx1, 1), "PCLMULQDQ");
    push(bit(ecx1, 22), "MOVBE");
    push(bit(ecx1, 23), "POPCNT");
    push(bit(ecx1, 29), "F16C");
    push(bit(ecx1, 30), "RDRAND");
    push(bit(edx_ext, 20), "XD/NX");
    push(bit(edx_ext, 29), if vendor_is_intel { "EM64T" } else { "AMD64" });
    push(bit(ecx_ext, 5), "LZCNT");
    push(bit(ebx7, 2), "SGX");
    push(bit(ebx7, 3), "BMI1");
    push(bit(ebx7, 4), "HLE");
    push(bit(ebx7, 7), "SMEP");
    push(bit(ebx7, 8), "BMI2");
    push(bit(ebx7, 9), "ERMS");
    push(bit(ebx7, 11), "RTM");
    push(bit(ebx7, 14), "MPX");
    push(bit(ebx7, 18), "RDSEED");
    push(bit(ebx7, 19), "ADX");
    push(bit(ebx7, 20), "SMAP");
    push(bit(ebx7, 23), "CLFLUSHOPT");
    push(bit(ebx7, 24), "CLWB");
    push(bit(ebx7, 29), "SHA");
    push(bit(ecx7, 2), "UMIP");
    push(bit(ecx7, 3), "PKU");
    push(bit(ecx7, 5), "WAITPKG");
    push(bit(ecx7, 7), "CET-SS");
    push(bit(ecx7, 8), "GFNI");
    push(bit(ecx7, 9), "VAES");
    push(bit(ecx7, 10), "VPCLMULQDQ");
    push(bit(ecx7, 16), "LA57");
    push(bit(ecx7, 22), "RDPID");
    push(has_7_1 && bit(eax7_1, 4), "AVX-VNNI");
    push(has_7_1 && bit(eax7_1, 5), "AVX512-BF16");
    let _ = edx7_1;
    push(bit(ecx1, 31), "Hyperviseur");
    list
}

fn detect_caches(vendor_is_amd: bool, max_extended: u32, cores: u32, threads: u32) -> Vec<CacheInfo> {
    let cores = cores.max(1);
    let threads = threads.max(1);
    let mut caches = Vec::new();
    let (leaf, available) = if vendor_is_amd {
        (0x8000_001D, max_extended >= 0x8000_001D)
    } else {
        (4, true)
    };

    if available {
        for subleaf in 0..24u32 {
            let regs = cpuid_count(leaf, subleaf);
            let cache_type = regs[0] & 0x1F;
            if cache_type == 0 {
                break;
            }
            let level = ((regs[0] >> 5) & 0x7) as u8;
            let kind = match cache_type {
                1 => CacheKind::Data,
                2 => CacheKind::Instruction,
                _ => CacheKind::Unified,
            };
            let shared_by = (((regs[0] >> 14) & 0xFFF) + 1).max(1);
            let line_bytes = (regs[1] & 0xFFF) + 1;
            let partitions = ((regs[1] >> 12) & 0x3FF) + 1;
            let ways = ((regs[1] >> 22) & 0x3FF) + 1;
            let sets = regs[2] + 1;
            let instance_bytes = ways as u64 * partitions as u64 * line_bytes as u64 * sets as u64;
            let instance_kb = (instance_bytes / 1024).max(1) as u32;
            // L1 et L2 sont propres à chaque cœur physique (un par cœur, même si le
            // CPUID annonce un partage logique théorique). Le L3 est partagé par
            // domaine (socket entier chez Intel, CCX/CCD chez AMD).
            let instances = match level {
                1 | 2 => cores,
                _ => threads.div_ceil(shared_by).max(1),
            };
            caches.push(CacheInfo {
                level,
                kind,
                instance_kb,
                total_kb: instance_kb.saturating_mul(instances),
                ways,
                line_bytes,
                sets,
                shared_by,
            });
        }
    }

    if caches.is_empty() && vendor_is_amd && max_extended >= 0x8000_0006 {
        // Repli : tailles de cache décrites par la feuille 0x80000006.
        let regs = cpuid(0x8000_0006);
        let l2_kb = (regs[2] >> 16) & 0xFFFF;
        if l2_kb > 0 {
            caches.push(CacheInfo {
                level: 2,
                kind: CacheKind::Unified,
                instance_kb: l2_kb,
                total_kb: l2_kb.saturating_mul(cores),
                ways: ((regs[2] >> 12) & 0xF).max(1),
                line_bytes: (regs[2] & 0xFF).max(1) as u32,
                sets: 0,
                shared_by: 1,
            });
        }
        let l3_units = (regs[3] >> 18) & 0x3FFF;
        if l3_units > 0 {
            let l3_kb = l3_units * 512;
            caches.push(CacheInfo {
                level: 3,
                kind: CacheKind::Unified,
                instance_kb: l3_kb,
                total_kb: l3_kb,
                ways: 0,
                line_bytes: 0,
                sets: 0,
                shared_by: threads.max(1),
            });
        }
    }

    // Les tailles totales sont recalculées avec le nombre de threads réel.
    let _ = threads;
    caches
}

fn parse_brand_clock(brand: &str) -> Option<f64> {
    let at = brand.find('@')?;
    let rest = brand[at + 1..].trim();
    let token = rest.split_whitespace().next()?;
    let lower = token.to_ascii_lowercase();
    if let Some(num) = lower.strip_suffix("ghz") {
        num.parse::<f64>().ok().map(|v| v * 1000.0)
    } else if let Some(num) = lower.strip_suffix("mhz") {
        num.parse::<f64>().ok()
    } else {
        None
    }
}

fn round_clock(value: f64) -> f64 {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        rounded.round()
    } else {
        rounded
    }
}

fn code_name(
    vendor_is_intel: bool,
    vendor_is_amd: bool,
    family: u32,
    model: u32,
    brand: &str,
) -> &'static str {
    if vendor_is_intel {
        let by_cpuid = match model {
            0x1A | 0x1E | 0x1F | 0x1C => Some("Nehalem / Lynnfield"),
            0x25 | 0x2C => Some("Clarkdale"),
            0x2A | 0x2D => Some("Sandy Bridge"),
            0x3A | 0x3E => Some("Ivy Bridge"),
            0x3C | 0x3F | 0x45 | 0x46 => Some("Haswell"),
            0x3D | 0x47 | 0x4F | 0x56 => Some("Broadwell"),
            0x4E | 0x5E => Some("Skylake"),
            0x66 => Some("Cannon Lake"),
            0x6A | 0x6C | 0x7D | 0x7E => Some("Ice Lake"),
            0x8C | 0x8D => Some("Tiger Lake"),
            0x8E => Some("Kaby Lake"),
            // Kaby Lake-S et Coffee Lake-S partagent le modèle 0x9E :
            // c'est la génération du nom commercial (7xxx / 8xxx-9xxx) qui tranche.
            0x9E => {
                if matches!(intel_core_generation(&brand.to_ascii_uppercase()), Some(8 | 9)) {
                    Some("Coffee Lake")
                } else {
                    Some("Kaby Lake")
                }
            }
            0xA5 | 0xA6 => Some("Comet Lake"),
            0xA7 => Some("Rocket Lake"),
            0x97 | 0x9A => Some("Alder Lake"),
            0xB7 | 0xBA | 0xBF => Some("Raptor Lake"),
            0xAA => Some("Meteor Lake"),
            _ => None,
        };
        if let Some(name) = by_cpuid {
            return name;
        }
        return intel_brand_fallback(brand);
    }
    if vendor_is_amd {
        if family >= 0x1A {
            return "Zen 5";
        }
        return amd_brand_fallback(brand, family);
    }
    "Non identifié"
}

// Les modèles récents sont identifiés par le nom commercial quand le CPUID
// ne permet pas de trancher (plusieurs microarchitectures partagent un modèle).
fn intel_brand_fallback(brand: &str) -> &'static str {
    let upper = brand.to_ascii_uppercase();
    if upper.contains("CORE(TM) ULTRA") || upper.contains("CORE ULTRA") {
        // Ultra x 1xx = Meteor Lake, Ultra x 2xxV = Lunar Lake, autres 2xx = Arrow Lake.
        let tokens: Vec<&str> = upper.split_whitespace().collect();
        for token in tokens {
            let cleaned = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
            if cleaned.len() >= 3 && cleaned.as_bytes()[0].is_ascii_digit() {
                if cleaned.starts_with('1') {
                    return "Meteor Lake";
                }
                if cleaned.starts_with('2') {
                    if cleaned.ends_with('V') || cleaned.contains("200V") {
                        return "Lunar Lake";
                    }
                    return "Arrow Lake";
                }
            }
        }
        return "Meteor Lake / Arrow Lake";
    }
    if upper.contains("CORE(TM)") || upper.contains("CORE ") {
        if let Some(generation) = intel_core_generation(&upper) {
            return match generation {
                2 | 3 => "Sandy Bridge / Ivy Bridge",
                4 => "Haswell",
                5 => "Broadwell",
                6 => "Skylake",
                7 => "Kaby Lake",
                8 | 9 => "Coffee Lake",
                10 => "Comet Lake",
                11 => "Rocket Lake / Tiger Lake",
                12 => "Alder Lake",
                13 | 14 => "Raptor Lake",
                _ => "Non identifié",
            };
        }
    }
    if upper.contains("XEON") {
        for (needle, name) in [
            ("E3-1200 V6", "Kaby Lake"),
            ("E3-1200 V5", "Skylake"),
            ("E3-1200 V4", "Broadwell"),
            ("E3-1200 V3", "Haswell"),
            ("E3-1200 V2", "Ivy Bridge"),
            ("E3-1200 ", "Sandy Bridge"),
            ("E5-2600 V4", "Broadwell"),
            ("E5-2600 V3", "Haswell"),
        ] {
            if upper.contains(needle) {
                return name;
            }
        }
    }
    if upper.contains("PENTIUM") || upper.contains("CELERON") {
        return "Non identifié";
    }
    "Non identifié"
}

/// Extrait la génération d'un nom « Intel(R) Core(TM) i5-7600K ».
fn intel_core_generation(upper: &str) -> Option<u32> {
    let digits_start = upper
        .char_indices()
        .filter(|(i, c)| c.is_ascii_digit() && (*i == 0 || !upper.as_bytes()[i - 1].is_ascii_digit()))
        .map(|(i, _)| i);
    for start in digits_start {
        let run: String = upper[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if run.len() == 4 || run.len() == 5 {
            // Un identifiant de modèle plausible (ex. 7600, 10700, 12600).
            let value: u32 = run.parse().ok()?;
            let generation = value / 1000;
            if (2..=14).contains(&generation) {
                return Some(generation);
            }
            if (100..=149).contains(&generation) {
                return Some(generation / 10);
            }
        }
    }
    None
}

fn amd_brand_fallback(brand: &str, family: u32) -> &'static str {
    let upper = brand.to_ascii_uppercase();
    if upper.contains("RYZEN") {
        for token in upper.split_whitespace().map(|t| t.trim_matches(|c: char| !c.is_ascii_alphanumeric())) {
            if token.len() >= 4 && token.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                let run: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();
                if run.len() != 4 {
                    continue;
                }
                let model: u32 = run.parse().unwrap_or(0);
                let series = model / 1000;
                let is_u = token.ends_with('U');
                return match series {
                    1 => "Zen",
                    2 => "Zen+",
                    3 => "Zen 2",
                    4 => "Zen 2",
                    5 => {
                        if is_u && matches!(model / 100, 530 | 550 | 570) {
                            "Zen 2"
                        } else {
                            "Zen 3"
                        }
                    }
                    6 => "Zen 3+",
                    7 => "Zen 4",
                    8 => "Zen 4",
                    9 => "Zen 5",
                    _ => "Non identifié",
                };
            }
        }
    }
    match family {
        0x17 => "Zen / Zen+",
        0x19 => "Zen 2 à Zen 4",
        0x1A => "Zen 5",
        _ => "Non identifié",
    }
}

fn technology_for(code_name: &str) -> Option<&'static str> {
    match code_name {
        "Sandy Bridge" | "Sandy Bridge / Ivy Bridge" => Some("32 nm / 22 nm (indicatif)"),
        "Ivy Bridge" => Some("22 nm"),
        "Haswell" => Some("22 nm"),
        "Broadwell" => Some("14 nm"),
        "Skylake" => Some("14 nm"),
        "Kaby Lake" => Some("14 nm"),
        "Coffee Lake" | "Comet Lake" | "Rocket Lake" | "Rocket Lake / Tiger Lake" => Some("14 nm"),
        "Cannon Lake" => Some("10 nm"),
        "Ice Lake" => Some("10 nm"),
        "Tiger Lake" => Some("10 nm SuperFin"),
        "Alder Lake" | "Raptor Lake" => Some("Intel 7 (10 nm Enhanced SuperFin)"),
        "Meteor Lake" => Some("Intel 4"),
        "Arrow Lake" => Some("TSMC N3B"),
        "Lunar Lake" => Some("TSMC N3B"),
        "Meteor Lake / Arrow Lake" => Some("Intel 4 / TSMC N3B"),
        "Nehalem / Lynnfield" => Some("45 nm / 45 nm"),
        "Clarkdale" => Some("32 nm"),
        "Zen" => Some("14 nm"),
        "Zen+" => Some("12 nm"),
        "Zen 2" => Some("7 nm"),
        "Zen 3" => Some("7 nm"),
        "Zen 3+" => Some("6 nm"),
        "Zen 4" => Some("5 nm"),
        "Zen 5" => Some("4 nm / 3 nm"),
        _ => None,
    }
}

fn microarchitecture_for(code_name: &str) -> Option<&'static str> {
    match code_name {
        "Kaby Lake" => Some("Kaby Lake (7e génération Intel Core)"),
        "Skylake" => Some("Skylake (6e génération Intel Core)"),
        "Coffee Lake" => Some("Coffee Lake (8e/9e génération Intel Core)"),
        "Comet Lake" => Some("Comet Lake (10e génération Intel Core)"),
        "Rocket Lake" => Some("Rocket Lake (11e génération Intel Core)"),
        "Alder Lake" => Some("Alder Lake (12e génération Intel Core)"),
        "Raptor Lake" => Some("Raptor Lake (13e/14e génération Intel Core)"),
        "Meteor Lake" => Some("Meteor Lake (Core Ultra Series 1)"),
        "Arrow Lake" => Some("Arrow Lake (Core Ultra Series 2)"),
        "Lunar Lake" => Some("Lunar Lake (Core Ultra 200V)"),
        _ => None,
    }
}

/// Estimation de TDP à partir du nom commercial ; toujours indicatif.
fn extract_model_token(upper_brand: &str) -> Option<&str> {
    for raw in upper_brand.split_whitespace() {
        let token = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-');
        if token.is_empty() {
            continue;
        }
        // ? I5-7600K ? -> ? 7600K ?, ? 5800X3D ? reste tel quel.
        let candidate = match token.rfind('-') {
            Some(pos)
                if token[pos + 1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit()) =>
            {
                &token[pos + 1..]
            }
            _ => token,
        };
        let digit_count = candidate
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if candidate.starts_with(|c: char| c.is_ascii_digit()) && digit_count >= 4 {
            return Some(candidate);
        }
    }
    None
}

fn leading_digits(token: &str) -> Option<u32> {
    let digits: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// Estimation de TDP ? partir du nom commercial ; toujours indicative.
fn estimate_tdp(brand: &str) -> Option<u32> {
    let upper = brand.to_ascii_uppercase();
    if upper.contains("RYZEN") {
        let token = extract_model_token(&upper)?;
        let model = leading_digits(token)?;
        return match model {
            9800 => Some(120),
            9950 | 7950 | 9900 | 7900 => Some(170),
            9700 | 9600 | 5600 | 5700 | 3600 | 3700 | 3800 => Some(65),
            7800 => Some(120),
            7600 | 7700 => Some(105),
            5800 | 5900 | 5950 | 3900 | 3950 => Some(105),
            _ => None,
        };
    }
    if !upper.contains("CORE") || upper.contains("XEON") {
        return None;
    }
    let model_token = extract_model_token(&upper)?;
    // Plateformes mobiles / basse consommation : le TDP n'est pas g?n?rique.
    if model_token.ends_with(['U', 'Y', 'T', 'P', 'H', 'S']) {
        return None;
    }
    if !model_token.ends_with('K') && model_token.ends_with('F') {
        return None;
    }
    let model = leading_digits(model_token)?;
    let digits = model_token.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits != 4 && digits != 5 {
        return None;
    }
    let generation = model / 1000;
    if !(6..=14).contains(&generation) {
        return None;
    }
    if model_token.ends_with('K') || model_token.ends_with("KS") {
        return match generation {
            6 | 7 => Some(91),
            8 | 9 => Some(95),
            10 | 11 | 12 | 13 | 14 => Some(125),
            _ => None,
        };
    }
    Some(65)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_current_cpu() {
        let cpu = detect();
        assert!(!cpu.name.is_empty(), "le nom commercial doit être lisible");
        assert!(cpu.family >= 6);
        assert!(cpu.cores >= 1 && cpu.threads >= cpu.cores);
        assert!(cpu.l1_data.is_some() || cpu.l2.is_some(), "au moins un cache doit être détecté");
        assert!(cpu.instructions.iter().any(|i| i == "SSE2"));
    }

    #[test]
    fn parses_brand_clock() {
        assert_eq!(parse_brand_clock("Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz"), Some(3800.0));
        assert_eq!(parse_brand_clock("AMD Ryzen 5 5600X 6-Core Processor"), None);
    }

    #[test]
    fn estimates_known_tdp() {
        assert_eq!(estimate_tdp("Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz"), Some(91));
        assert_eq!(estimate_tdp("Intel(R) Core(TM) i7-10700K CPU @ 3.80GHz"), Some(125));
        assert_eq!(estimate_tdp("Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz"), Some(65));
        assert_eq!(estimate_tdp("Intel(R) Core(TM) i7-1165G7 @ 2.80GHz"), None);
        assert_eq!(estimate_tdp("AMD Ryzen 7 5800X3D 8-Core Processor"), Some(105));
    }

    #[test]
    fn identifies_kaby_lake() {
        assert_eq!(
            code_name(true, false, 6, 0x9E, "Intel(R) Core(TM) i5-7600K CPU @ 3.80GHz"),
            "Kaby Lake"
        );
        assert_eq!(
            code_name(true, false, 6, 0x9E, "Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz"),
            "Coffee Lake"
        );
        assert_eq!(
            code_name(true, false, 6, 0xAA, "Intel(R) Core(TM) Ultra 7 155H"),
            "Meteor Lake"
        );
    }
}
