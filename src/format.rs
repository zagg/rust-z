//! Fonctions de mise en forme (français, virgule décimale, unités binaires).

/// Formate un octet en Ko/Mo/Go avec un séparateur décimal français.
pub fn bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format_num(b / GIB, 2, "Go")
    } else if b >= MIB {
        format_num(b / MIB, 1, "Mo")
    } else if b >= KIB {
        format_num(b / KIB, 1, "Ko")
    } else {
        format!("{bytes} o")
    }
}

/// Comme [`bytes`], mais sans zéros décimaux inutiles (pour les tailles rondes).
pub fn bytes_short(bytes: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;
    const KIB: u64 = 1024;
    if bytes >= GIB && bytes % GIB == 0 {
        format!("{} Go", bytes / GIB)
    } else if bytes >= MIB && bytes % MIB == 0 {
        format!("{} Mo", bytes / MIB)
    } else if bytes >= KIB && bytes % KIB == 0 {
        format!("{} Ko", bytes / KIB)
    } else {
        crate::format::bytes(bytes)
    }
}

fn format_num(value: f64, decimals: usize, unit: &str) -> String {
    let text = format!("{value:.decimals$}");
    let text = if decimals > 0 {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    format!("{} {unit}", text.replace('.', ","))
}

/// Taille de cache en Ko -> « 32 Ko », « 6 Mo », « 1,5 Mo ».
pub fn cache_kb(kb: u32) -> String {
    if kb >= 1024 {
        let mut s = format!("{:.2}", kb as f64 / 1024.0);
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        format!("{} Mo", s.replace('.', ","))
    } else {
        format!("{kb} Ko")
    }
}

pub fn mhz(value: f64) -> String {
    if value >= 1000.0 {
        let ghz = value / 1000.0;
        let mut s = format!("{ghz:.3}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        format!("{} GHz", s.replace('.', ","))
    } else {
        let rounded = value.round();
        let text = if (value - rounded).abs() < 0.05 {
            format!("{rounded:.0}")
        } else {
            format!("{value:.1}")
        };
        format!("{} MHz", text.replace('.', ","))
    }
}

pub fn mhz_plain(value: f64) -> String {
    let text = if (value - value.round()).abs() < 0.05 {
        format!("{:.0}", value)
    } else {
        format!("{:.1}", value)
    };
    format!("{} MHz", text.replace('.', ","))
}

pub fn speed_mts(mts: u32) -> String {
    format!("{mts} MT/s")
}

pub fn dram_label(module_type: &str, mts: u32) -> String {
    if module_type.starts_with("DDR") && module_type != "DDR" && module_type != "DDR2" {
        let prefix = module_type.replace(' ', "-");
        format!("{prefix}-{mts}")
    } else {
        format!("{mts} MT/s")
    }
}

/// Convertit une date « MM-JJ-AAAA » du registre en « JJ/MM/AAAA » (jour et mois sur deux chiffres).
pub fn driver_date(raw: &str) -> String {
    let parts: Vec<&str> = raw.trim().split('-').collect();
    if parts.len() == 3 && parts[0].len() <= 2 && parts[1].len() <= 2 && parts[2].len() == 4 {
        if let (Ok(month), Ok(day)) = (parts[0].parse::<u32>(), parts[1].parse::<u32>()) {
            return format!("{day:02}/{month:02}/{}", parts[2]);
        }
    }
    raw.trim().to_string()
}

/// Convertit une date américaine « MM/JJ/AAAA » ou « MM-JJ-AAAA » en « JJ/MM/AAAA ».
pub fn us_date(raw: &str) -> String {
    let normalized = raw.trim().replace('/', "-");
    driver_date(&normalized)
}

/// Formate un nombre avec séparateur de milliers (espace fine).
pub fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('\u{202f}');
        }
        out.push(ch);
    }
    out
}

pub fn score(value: f64) -> String {
    let rounded = value.round() as u64;
    thousands(rounded)
}

pub fn voltage(mv: u32) -> String {
    let mut s = format!("{:.3}", mv as f64 / 1000.0);
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') || s.ends_with(',') {
        s.pop();
    }
    format!("{} V", s.replace('.', ","))
}

pub fn hex16(value: u16) -> String {
    format!("{value:04X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_uses_binary_units() {
        assert_eq!(bytes(343_597_465_600), "320 Go");
        assert_eq!(bytes(8 * 1024 * 1024 * 1024), "8 Go");
        assert_eq!(bytes(32 * 1024 * 1024 * 1024), "32 Go");
        assert_eq!(bytes(1536 * 1024 * 1024), "1,5 Go");
    }

    #[test]
    fn clock_formats() {
        assert_eq!(mhz(3800.0), "3,8 GHz");
        assert_eq!(mhz(4200.0), "4,2 GHz");
        assert_eq!(mhz(99.8), "99,8 MHz");
        assert_eq!(mhz_plain(3792.0), "3792 MHz");
        assert_eq!(mhz_plain(99.78), "99,8 MHz");
    }

    #[test]
    fn date_and_voltage() {
        assert_eq!(driver_date("10-27-2026"), "27/10/2026");
        assert_eq!(driver_date("11-5-2025"), "05/11/2025");
        assert_eq!(driver_date("1-5-2025"), "05/01/2025");
        assert_eq!(us_date("03/15/2018"), "15/03/2018");
        assert_eq!(driver_date("2026-10-27"), "2026-10-27");
        assert_eq!(voltage(1200), "1,2 V");
        assert_eq!(voltage(1350), "1,35 V");
    }

    #[test]
    fn scores_have_thin_spaces() {
        assert_eq!(score(12345.4), "12\u{202f}345");
        assert_eq!(score(999.0), "999");
    }
}
