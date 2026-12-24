//! Rapport texte (et JSON) pour la ligne de commande et les tests.

use crate::bench::{format_metric, BenchRun};
use crate::format;
use crate::hardware::model::{CacheInfo, HardwareReport, LiveClock, MemoryModule};
use crate::{APP_NAME, APP_VERSION};

fn or_unknown(value: &Option<String>) -> &str {
    value.as_deref().filter(|s| !s.is_empty()).unwrap_or("Non détecté")
}

fn opt(value: &Option<String>) -> &str {
    value.as_deref().filter(|s| !s.is_empty()).unwrap_or("Non renseigné")
}

fn cache_line(label: &str, cache: &Option<CacheInfo>) -> String {
    match cache {
        Some(c) => {
            let instances = if c.total_kb > c.instance_kb && c.total_kb % c.instance_kb == 0 {
                c.total_kb / c.instance_kb
            } else {
                1
            };
            let size = if c.total_kb > c.instance_kb {
                format!("{instances} × {}", format::cache_kb(c.instance_kb))
            } else {
                format::cache_kb(c.total_kb)
            };
            let mut extras = Vec::new();
            if c.ways > 0 {
                extras.push(format!("{} voies", c.ways));
            }
            if c.line_bytes > 0 {
                extras.push(format!("ligne {} o", c.line_bytes));
            }
            if extras.is_empty() {
                format!("{label} : {size}")
            } else {
                format!("{label} : {size} ({})", extras.join(", "))
            }
        }
        None => format!("{label} : Non détecté"),
    }
}

pub fn format_report(report: &HardwareReport) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };

    line(format!("{APP_NAME} {APP_VERSION} — Rapport matériel"));
    line(format!("Date locale : {}", crate::bench::local_datetime_label()));
    line(format!("Système : {} {} — {}", report.os.name, report.os.version, report.os.architecture));
    line(String::new());

    // --- Processeur ---
    line("=== Processeur =====================================================".to_string());
    line(format!("Nom                       : {}", report.cpu.name));
    line(format!("Nom de code               : {}", report.cpu.code_name));
    line(format!("Fabricant                 : {}", report.cpu.vendor));
    line(format!(
        "TDP (indicatif)           : {}",
        report.cpu.tdp_w.map(|w| format!("{w} W")).unwrap_or_else(|| "Non estimé".into())
    ));
    line(format!("Socket                    : {}", or_unknown(&report.cpu.socket)));
    line(format!("Technologie (indicative)  : {}", or_unknown(&report.cpu.technology)));
    line(format!("Spécification             : {}", report.cpu.name));
    line(format!(
        "Famille / Modèle / Step   : {} / {} (0x{:X}) / {}",
        report.cpu.family, report.cpu.model, report.cpu.model, report.cpu.stepping
    ));
    line(format!("Cœurs / Threads           : {} / {}", report.cpu.cores, report.cpu.threads));
    line(format!(
        "Fréquence de base         : {} (bus {}, multiplicateur x{:.0})",
        format::mhz(report.cpu.base_mhz),
        format::mhz_plain(report.cpu.bus_mhz),
        report.cpu.multiplier
    ));
    line(format!("Fréquence turbo max       : {}", format::mhz(report.cpu.max_mhz)));
    if let Some(clock) = crate::hardware::live_clock(&report.cpu) {
        line(format_clock_line(&clock, report.cpu.bus_mhz));
    }
    line(cache_line("Cache L1 données", &report.cpu.l1_data));
    line(cache_line("Cache L1 instructions", &report.cpu.l1_instruction));
    line(cache_line("Cache L2", &report.cpu.l2));
    line(cache_line("Cache L3", &report.cpu.l3));
    line(format!("Instructions              : {}", report.cpu.instructions.join(", ")));
    line(format!("Extensions                : {}", report.cpu.extensions.join(", ")));
    line(String::new());

    // --- Carte mère ---
    line("=== Carte mère & BIOS ===============================================".to_string());
    line(format!("Fabricant carte mère      : {}", opt(&report.board.manufacturer)));
    line(format!("Modèle carte mère         : {}", opt(&report.board.product)));
    line(format!("Révision                  : {}", opt(&report.board.version)));
    line(format!("Chipset                   : {}", or_unknown(&report.chipset.chipset)));
    if let (Some(chipset), Some(pci)) = (&report.chipset.chipset, &report.chipset.chipset_pci) {
        line(format!("  → {chipset} [{pci}]"));
    }
    line(format!(
        "Southbridge / PCH         : {}",
        or_unknown(&report.chipset.southbridge)
    ));
    if let Some(lpc) = &report.chipset.lpc_device {
        line(format!("  → {lpc}"));
    }
    if let Some(ids_source) = &report.chipset.ids_source {
        line(format!("  → Source : {ids_source}"));
    }
    line(format!("Marque BIOS               : {}", opt(&report.bios.vendor)));
    line(format!("Version BIOS              : {}", opt(&report.bios.version)));
    line(format!(
        "Date BIOS                 : {}",
        report.bios.release_date.as_deref().unwrap_or("Non renseignée")
    ));
    if let Some((major, minor)) = report.bios.smbios_version {
        line(format!("Version SMBIOS            : {major}.{minor}"));
    }
    line(format!("Mode de démarrage         : {}", or_unknown(&report.bios.firmware_mode)));
    let system_parts: Vec<&str> = [report.system.manufacturer.as_deref(), report.system.product.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    line(format!(
        "Système                   : {}",
        if system_parts.is_empty() { "Non renseigné".to_string() } else { system_parts.join(" ") }
    ));
    line(String::new());

    // --- Mémoire ---
    line("=== Mémoire =========================================================".to_string());
    line(format!("Type                      : {}", or_unknown(&report.memory.memory_type)));
    line(format!("Taille installée          : {}", format::bytes_short(report.memory.installed_bytes)));
    line(format!("Mémoire utilisable (OS)   : {}", format::bytes(report.memory.total_bytes)));
    line(format!("Disponible                : {}", format::bytes(report.memory.available_bytes)));
    line(format!("Utilisée                  : {} %", report.memory.load_percent));
    line(format!("Modules installés         : {}", report.memory.installed_modules));
    line(format!(
        "Canaux                    : {}",
        report.memory.channel_mode.as_deref().unwrap_or("Non détecté")
    ));
    line(format!(
        "Fréquence DRAM            : {}",
        report
            .memory
            .dram_mhz
            .map(|mhz| format!("{} MHz", format!("{mhz:.1}").replace('.', ",")))
            .unwrap_or_else(|| "Non détectée".into())
    ));
    line(format!(
        "Vitesse configurée        : {}",
        report
            .memory
            .configured_mts
            .map(format::speed_mts)
            .unwrap_or_else(|| "Non détectée".into())
    ));
    line(format!(
        "Tension DRAM              : {}",
        report.memory.voltage_mv.map(format::voltage).unwrap_or_else(|| "Non détectée".into())
    ));
    line(format!(
        "Ratio bus:DRAM            : {}",
        report.memory.ratio.as_deref().unwrap_or("Non détecté")
    ));
    line(format!(
        "Bande passante théorique  : {}",
        report
            .memory
            .theoretical_bandwidth_gbps
            .map(|gbps| format!("{} Go/s", format!("{gbps:.1}").replace('.', ",")))
            .unwrap_or_else(|| "Non calculable".into())
    ));
    line(String::new());

    // --- SPD ---
    line("=== Modules mémoire (SMBIOS / SPD) ==================================".to_string());
    if report.slots.is_empty() {
        line("Aucun emplacement décrit par le SMBIOS.".to_string());
    }
    for (index, slot) in report.slots.iter().enumerate() {
        line(format_slot(index, slot));
    }
    line(String::new());

    // --- Graphiques ---
    line("=== Graphiques ======================================================".to_string());
    if report.gpus.is_empty() {
        line("Aucune carte graphique détectée.".to_string());
    }
    for (index, gpu) in report.gpus.iter().enumerate() {
        line(format!(
            "[{}] {} — {}{}",
            index + 1,
            gpu.name,
            gpu.vendor,
            if gpu.is_active { " (active)" } else { " (inactive)" }
        ));
        line(format!("    ID PCI         : {}", gpu.pci_id.as_deref().unwrap_or("Non détecté")));
        line(format!(
            "    Mémoire dédiée : {}",
            gpu.memory_bytes.map(format::bytes).unwrap_or_else(|| "Non détectée (mémoire partagée)".into())
        ));
        line(format!(
            "    Pilote         : {} ({})",
            gpu.driver_version.as_deref().unwrap_or("Inconnu"),
            gpu.driver_date.as_deref().unwrap_or("date inconnue")
        ));
        line(format!("    Fournisseur    : {}", gpu.provider.as_deref().unwrap_or("Inconnu")));
        line(format!("    BIOS graphique : {}", gpu.bios.as_deref().unwrap_or("Non détecté")));
        if let Some(opengl) = &gpu.opengl_driver {
            line(format!("    Pilote OpenGL  : {opengl}"));
        }
    }
    if let Some(display) = &report.display {
        line(format!(
            "Affichage courant : {} × {} à {} Hz, {} bits par pixel",
            display.width, display.height, display.refresh_hz, display.bits_per_pixel
        ));
        if !display.active_adapters.is_empty() {
            line(format!("Adaptateurs actifs : {}", display.active_adapters.join(", ")));
        }
    }
    line(String::new());

    // --- Système & OS ---
    line("=== Système =========================================================".to_string());
    line(format!("OS                        : {} {}", report.os.name, report.os.version));
    line(format!("Architecture              : {}", report.os.architecture));
    line(format!("Nom de machine            : {}", std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Inconnu".into())));
    line(String::new());

    if !report.warnings.is_empty() {
        line("=== Avertissements ==================================================".to_string());
        for warning in &report.warnings {
            line(format!("- {warning}"));
        }
        line(String::new());
    }

    line("Note : les timings SPD détaillés (CAS#, tRCD, tRP, tRAS, table des profils) ne".to_string());
    line("sont pas accessibles sans pilote noyau de type SMBus ; les modules sont décrits via".to_string());
    line("le SMBIOS (type, taille, vitesse, tension, fabricant, référence).".to_string());
    out
}

fn format_clock_line(clock: &LiveClock, bus_mhz: f64) -> String {
    let mut text = format!(
        "Fréquence courante        : {} (x{}, bus {})",
        format::mhz_plain(clock.current_mhz),
        format!("{:.1}", clock.multiplier).replace('.', ","),
        format::mhz_plain(bus_mhz)
    );
    if clock.min_mhz > 0.0 && (clock.max_mhz - clock.min_mhz).abs() >= 100.0 {
        text.push_str(&format!(
            " — cœurs de {} à {}",
            format::mhz_plain(clock.min_mhz),
            format::mhz_plain(clock.max_mhz)
        ));
    }
    if clock.limit_mhz > 0.0 {
        text.push_str(&format!(", plafond {}", format::mhz_plain(clock.limit_mhz)));
    }
    text
}

pub fn format_slot(index: usize, slot: &MemoryModule) -> String {
    let mut out = String::new();
    out.push_str(&format!("Emplacement #{} : {}\n", index + 1, slot.locator));
    if !slot.populated {
        out.push_str("    État            : Vide\n");
        return out;
    }
    out.push_str(&format!("    État            : Occupé\n"));
    out.push_str(&format!(
        "    Type / facteur  : {} / {}\n",
        slot.memory_type.as_deref().unwrap_or("Non détecté"),
        slot.form_factor.as_deref().unwrap_or("Non détecté")
    ));
    out.push_str(&format!("    Taille          : {}\n", format::bytes(slot.size_bytes)));
    out.push_str(&format!(
        "    Vitesse max     : {}\n",
        slot.speed_mts.map(format::speed_mts).unwrap_or_else(|| "Non détectée".into())
    ));
    out.push_str(&format!(
        "    Vitesse courante: {}\n",
        slot.configured_mts.map(format::speed_mts).unwrap_or_else(|| "Non détectée".into())
    ));
    out.push_str(&format!(
        "    Tension         : {}\n",
        slot.voltage_mv.map(format::voltage).unwrap_or_else(|| "Non détectée".into())
    ));
    out.push_str(&format!("    Fabricant       : {}\n", opt(&slot.manufacturer)));
    out.push_str(&format!("    Référence       : {}\n", opt(&slot.part_number)));
    out.push_str(&format!("    Numéro de série : {}\n", opt(&slot.serial)));
    out.push_str(&format!("    Bank            : {}\n", if slot.bank.is_empty() { "Non renseigné" } else { &slot.bank }));
    if let Some(rank) = slot.rank {
        out.push_str(&format!("    Rang            : {rank}\n"));
    }
    if let (Some(total), Some(data)) = (slot.total_width_bits, slot.data_width_bits) {
        out.push_str(&format!(
            "    Largeur bus     : {data} bits données / {total} bits total{}\n",
            if slot.ecc == Some(true) { " (ECC)" } else { "" }
        ));
    }
    out
}

pub fn format_bench(run: &BenchRun) -> String {
    let mut out = String::new();
    out.push_str(&format!("{} — {}\n", run.benchmark_version, run.date_label));
    out.push_str(&format!("Processeur : {} ({} threads)\n\n", run.cpu_name, run.threads));
    out.push_str(&format!(
        "Score mono-thread : {} pts\nScore multi-thread : {} pts\nPassage à l'échelle : {} %\n\n",
        format::score(run.single),
        format::score(run.multi),
        format!("{:.1}", run.scaling_percent).replace('.', ",")
    ));
    out.push_str(&format!(
        "{:<38} {:>14} {:>14} {:>10} {:>10}\n",
        "Test", "Mono", "Multi", "Mono pts", "Multi pts"
    ));
    for test in &run.tests {
        out.push_str(&format!(
            "{:<38} {:>14} {:>14} {:>10} {:>10}\n",
            test.name,
            format_metric(test.single_metric, &test.unit),
            format_metric(test.multi_metric, &test.unit),
            format::score(test.single_score),
            format::score(test.multi_score),
        ));
    }
    out.push_str("\nÉchelle Rust-Z maison (1 000 pts = référence i5-7600K), non comparable aux scores CPU-Z.\n");
    out
}

pub fn to_json(report: &HardwareReport) -> String {
    serde_json::to_string_pretty(report).unwrap_or_else(|e| format!("{{\"erreur\": \"{e}\"}}"))
}
