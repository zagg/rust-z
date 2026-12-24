//! Identification du chipset via les identifiants PCI de l'énumération Windows.

#![cfg(windows)]

use super::chipset_ids::CHIPSETS;
use super::model::ChipsetInfo;
use super::registry::RegKey;
use super::smbios::SmbiosData;

const PCI_ENUM_PATH: &str = r"SYSTEM\CurrentControlSet\Enum\PCI";

/// Détecte le chipset et le pont sud à partir des appareils PCI présents.
pub fn detect(smbios: &SmbiosData) -> ChipsetInfo {
    let devices = enumerate_pci_devices();
    if let Some(found) = find_chipset(&devices) {
        let pci_text = format!("{:04X}:{:04X}", found.vendor, found.device);
        return ChipsetInfo {
            chipset: Some(found.name.clone()),
            chipset_pci: Some(pci_text.clone()),
            southbridge: Some(found.name.clone()),
            southbridge_pci: Some(pci_text),
            lpc_device: Some(found.description.clone()),
            ids_source: Some("Pont LPC/eSPI ou contrôleur de chipset (PCI)".to_string()),
        };
    }

    // Repli : certains chipsets AMD récents n'exposent pas de nom commercial dans pci.ids.
    if let Some((vendor_label, name)) = chipset_from_board_hint(smbios) {
        return ChipsetInfo {
            chipset: Some(name),
            chipset_pci: None,
            southbridge: None,
            southbridge_pci: None,
            lpc_device: None,
            ids_source: Some(format!(
                "Indice dans le nom de la carte mère ({vendor_label}) ; aucun identifiant PCI de chipset reconnu"
            )),
        };
    }

    ChipsetInfo::default()
}

#[derive(Clone, Debug)]
struct PciDevice {
    vendor: u16,
    device: u16,
}

#[derive(Clone, Debug)]
struct ChipsetMatch {
    vendor: u16,
    device: u16,
    name: String,
    description: String,
}

fn enumerate_pci_devices() -> Vec<PciDevice> {
    let Some(key) = RegKey::open(PCI_ENUM_PATH) else {
        return Vec::new();
    };
    let mut devices = Vec::new();
    for subkey in key.subkeys() {
        if let Some((vendor, device)) = parse_pci_instance(&subkey) {
            if !devices
                .iter()
                .any(|d: &PciDevice| d.vendor == vendor && d.device == device)
            {
                devices.push(PciDevice { vendor, device });
            }
        }
    }
    devices
}

fn parse_pci_instance(instance: &str) -> Option<(u16, u16)> {
    let upper = instance.to_ascii_uppercase();
    let ven_start = upper.find("VEN_")? + 4;
    let dev_start = upper.find("DEV_")? + 4;
    let vendor = u16::from_str_radix(upper.get(ven_start..ven_start + 4)?, 16).ok()?;
    let device = u16::from_str_radix(upper.get(dev_start..dev_start + 4)?, 16).ok()?;
    Some((vendor, device))
}

/// Cherche le meilleur identifiant de chipset parmi les appareils PCI.
fn find_chipset(devices: &[PciDevice]) -> Option<ChipsetMatch> {
    let mut best: Option<(u8, ChipsetMatch)> = None;
    for dev in devices {
        let Some((vendor, device, name, description)) = CHIPSETS
            .iter()
            .find(|(v, d, _, _)| *v == dev.vendor && *d == dev.device)
            .copied()
        else {
            continue;
        };
        // Priorité aux ponts LPC/eSPI/ISA, puis aux autres contrôleurs de chipset.
        let upper = description.to_ascii_uppercase();
        let priority = if upper.contains("LPC") || upper.contains("ESPI") || upper.contains("ISA") {
            2
        } else if upper.contains("CHIPSET") {
            1
        } else {
            0
        };
        if priority == 0 {
            continue;
        }
        if best.as_ref().is_none_or(|(p, _)| priority > *p) {
            best = Some((
                priority,
                ChipsetMatch {
                    vendor,
                    device,
                    name: name.to_string(),
                    description: description.to_string(),
                },
            ));
        }
    }
    best.map(|(_, m)| m)
}

/// Devine le chipset à partir du nom commercial de la carte mère (repli AMD).
fn chipset_from_board_hint(smbios: &SmbiosData) -> Option<(&'static str, String)> {
    let board = smbios.board_product.as_deref()?.to_ascii_uppercase();
    let vendor_hint = smbios
        .board_manufacturer
        .as_deref()
        .unwrap_or("")
        .to_ascii_uppercase();

    const AMD: &[&str] = &[
        "X870E", "X870", "B850", "B840", "X670E", "X670", "B650E", "B650", "A620", "X570", "B550",
        "A520", "X470", "B450", "A320", "X370", "B350", "X399", "TRX40", "TRX50", "WRX80", "WRX90",
    ];
    const INTEL: &[&str] = &[
        "Z890", "B860", "H810", "Z790", "H770", "B760", "Z690", "H670", "B660", "H610", "Z590",
        "B560", "H570", "H510", "Z490", "B460", "H470", "H410", "Z390", "Z370", "H370", "B360",
        "H310", "Z270", "H270", "B250", "Z170", "H170", "B150", "H110", "X299", "X99", "X79",
    ];

    for token in AMD {
        if contains_token(&board, token) {
            return Some(("AMD", format!("AMD {token}")));
        }
    }
    for token in INTEL {
        if contains_token(&board, token) {
            return Some(("Intel", format!("Intel {token}")));
        }
    }
    let _ = vendor_hint;
    None
}

fn contains_token(haystack: &str, token: &str) -> bool {
    let bytes = haystack.as_bytes();
    let token_bytes = token.as_bytes();
    if token_bytes.is_empty() || token_bytes.len() > bytes.len() {
        return false;
    }
    let mut start = 0;
    while let Some(found) = haystack[start..].find(token) {
        let index = start + found;
        let before_ok = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
        let after = index + token_bytes.len();
        // Un suffixe alphabétique est courant (B650M, Z270P, X570I…) ; un chiffre
        // signale en revanche un autre modèle (Z2701, B6500…).
        let after_ok = after >= bytes.len() || !bytes[after].is_ascii_digit();
        if before_ok && after_ok {
            return true;
        }
        start = index + token_bytes.len();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pci_instance_ids() {
        assert_eq!(
            parse_pci_instance("VEN_8086&DEV_A2C5&SUBSYS_872F1043&REV_05"),
            Some((0x8086, 0xA2C5))
        );
        assert_eq!(parse_pci_instance("VEN_10DE&DEV_1FF0&SUBSYS_16121028&REV_A1"), Some((0x10DE, 0x1FF0)));
        assert_eq!(parse_pci_instance("ACPI\\PNP0A08"), None);
    }

    #[test]
    fn identifies_z270() {
        let devices = vec![
            PciDevice { vendor: 0x8086, device: 0xA282 },
            PciDevice { vendor: 0x8086, device: 0xA2C5 },
        ];
        let found = find_chipset(&devices).expect("Z270");
        assert_eq!(found.name, "Intel Z270");
        assert_eq!(found.vendor, 0x8086);
        assert_eq!(found.device, 0xA2C5);
    }

    #[test]
    fn board_hint_matches_whole_tokens() {
        assert!(contains_token("PRIME Z270-A", "Z270"));
        assert!(contains_token("PRIME Z270P", "Z270"));
        assert!(contains_token("B650M GAMING X AX", "B650"));
        assert!(!contains_token("B6500 SOMETHING", "B650"));
        assert!(!contains_token("X5700-PRO", "X570"));
    }
}
