//! Lecture des tables SMBIOS brutes fournies par le firmware (`GetSystemFirmwareTable`).
//!
//! C'est la source de vérité pour le BIOS, la carte mère, le socket et les modules
//! mémoire (équivalent des données SPD, sans accès SMBus).

#![cfg(windows)]

use super::model::MemoryModule;
use super::registry::is_placeholder;
use std::collections::HashMap;

const RSMB_SIGNATURE: u32 = u32::from_be_bytes(*b"RSMB");

/// Données utiles extraites de la table SMBIOS.
#[derive(Clone, Debug, Default)]
pub struct SmbiosData {
    pub version: Option<(u8, u8)>,
    pub bios_vendor: Option<String>,
    pub bios_version: Option<String>,
    pub bios_release_date: Option<String>,
    pub rom_size_bytes: Option<u32>,
    pub system_manufacturer: Option<String>,
    pub system_product: Option<String>,
    pub system_version: Option<String>,
    pub system_serial: Option<String>,
    pub board_manufacturer: Option<String>,
    pub board_product: Option<String>,
    pub board_version: Option<String>,
    pub board_serial: Option<String>,
    pub socket: Option<String>,
    pub modules: Vec<MemoryModule>,
    pub array_max_capacity_bytes: Option<u64>,
}

/// Lit la table SMBIOS du système. Renvoie `None` si le firmware ne la expose pas.
pub fn read() -> Option<SmbiosData> {
    let size = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable(
            RSMB_SIGNATURE,
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let written = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemFirmwareTable(
            RSMB_SIGNATURE,
            0,
            buffer.as_mut_ptr(),
            size,
        )
    };
    if written == 0 || written > size {
        return None;
    }
    buffer.truncate(written as usize);
    parse_raw(&buffer).ok()
}

#[derive(Debug)]
pub struct SmbiosError(pub &'static str);

/// Analyse un bloc `RawSMBIOSData` complet.
pub fn parse_raw(buffer: &[u8]) -> Result<SmbiosData, SmbiosError> {
    if buffer.len() < 8 {
        return Err(SmbiosError("en-tête brut SMBIOS trop court"));
    }
    let major = buffer[1];
    let minor = buffer[2];
    let table_len = u32::from_le_bytes([buffer[4], buffer[5], buffer[6], buffer[7]]) as usize;
    if table_len == 0 || 8 + table_len > buffer.len() {
        return Err(SmbiosError("table SMBIOS absente ou tronqu?e"));
    }
    let table = &buffer[8..8 + table_len];

    let mut data = SmbiosData {
        version: Some((major, minor)),
        ..Default::default()
    };

    let mut array_ecc: HashMap<u16, Option<bool>> = HashMap::new();
    let mut pending_module_arrays: Vec<(usize, u16)> = Vec::new();

    let mut offset = 0usize;
    while offset + 4 <= table.len() {
        let struct_type = table[offset];
        let length = table[offset + 1] as usize;
        if length < 4 || offset + length > table.len() {
            break;
        }
        let formatted = &table[offset..offset + length];
        let strings_start = offset + length;
        // Cherche le double octet nul qui termine le bloc de chaînes.
        let mut scan = strings_start;
        let mut strings_end = None;
        while scan + 1 < table.len() {
            if table[scan] == 0 && table[scan + 1] == 0 {
                strings_end = Some(scan + 2);
                break;
            }
            scan += 1;
        }
        let Some(next_offset) = strings_end else {
            break;
        };
        let strings = &table[strings_start..next_offset.saturating_sub(2)];
        let ctx = StructCtx { formatted, strings };
        let handle = ctx.u16_at(0x02).unwrap_or(0);

        match struct_type {
            0 => parse_bios(&ctx, &mut data),
            1 => parse_system(&ctx, &mut data),
            2 => parse_board(&ctx, &mut data),
            4 => {
                if data.socket.is_none() {
                    data.socket = ctx.clean_string(0x04);
                }
            }
            16 => parse_memory_array(&ctx, handle, &mut array_ecc, &mut data),
            17 => {
                if let Some(module) = parse_memory_device(&ctx, data.modules.len()) {
                    if let Some(array_handle) = ctx.u16_at(0x04) {
                        pending_module_arrays.push((data.modules.len(), array_handle));
                    }
                    data.modules.push(module);
                }
            }
            _ => {}
        }

        offset = next_offset;
    }

    for (index, array_handle) in pending_module_arrays {
        if let Some(module) = data.modules.get_mut(index) {
            module.ecc = array_ecc.get(&array_handle).copied().flatten();
        }
    }

    Ok(data)
}

struct StructCtx<'a> {
    formatted: &'a [u8],
    strings: &'a [u8],
}

impl<'a> StructCtx<'a> {
    fn u8_at(&self, offset: usize) -> Option<u8> {
        self.formatted.get(offset).copied()
    }

    fn u16_at(&self, offset: usize) -> Option<u16> {
        let bytes = self.formatted.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32_at(&self, offset: usize) -> Option<u32> {
        let bytes = self.formatted.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64_at(&self, offset: usize) -> Option<u64> {
        let bytes = self.formatted.get(offset..offset + 8)?;
        Some(u64::from_le_bytes(bytes.try_into().ok()?))
    }

    fn raw_string(&self, index: u8) -> Option<String> {
        if index == 0 {
            return None;
        }
        let mut current = 1u8;
        let mut start = 0usize;
        while start < self.strings.len() {
            let end = self
                .strings
                .get(start..)
                .and_then(|rest| rest.iter().position(|&b| b == 0))
                .map(|pos| start + pos)
                .unwrap_or(self.strings.len());
            if current == index {
                let text = String::from_utf8_lossy(&self.strings[start..end]);
                return Some(text.trim().trim_matches('\0').to_string());
            }
            current = current.saturating_add(1);
            start = end + 1;
        }
        None
    }

    /// Chaîne nettoyée : `None` si absente ou laissée vide par le constructeur.
    fn clean_string(&self, field_offset: usize) -> Option<String> {
        let index = self.u8_at(field_offset)?;
        clean_value(&self.raw_string(index)?)
    }
}

fn clean_value(raw: &str) -> Option<String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || is_placeholder(&collapsed) {
        None
    } else {
        Some(collapsed)
    }
}

fn parse_bios(ctx: &StructCtx<'_>, data: &mut SmbiosData) {
    data.bios_vendor = ctx.clean_string(0x04);
    data.bios_version = ctx.clean_string(0x05);
    data.bios_release_date = ctx.clean_string(0x08);
    if let Some(raw) = ctx.u8_at(0x09) {
        if raw != 0xFF && raw > 0 {
            // Avant SMBIOS 3.1 : taille = (valeur + 1) × 64 Ko.
            data.rom_size_bytes = Some((raw as u32 + 1) * 64 * 1024);
        }
    }
}

fn parse_system(ctx: &StructCtx<'_>, data: &mut SmbiosData) {
    data.system_manufacturer = ctx.clean_string(0x04);
    data.system_product = ctx.clean_string(0x05);
    data.system_version = ctx.clean_string(0x06);
    data.system_serial = ctx.clean_string(0x07);
}

fn parse_board(ctx: &StructCtx<'_>, data: &mut SmbiosData) {
    data.board_manufacturer = ctx.clean_string(0x04);
    data.board_product = ctx.clean_string(0x05);
    data.board_version = ctx.clean_string(0x06);
    data.board_serial = ctx.clean_string(0x07);
}

fn parse_memory_array(
    ctx: &StructCtx<'_>,
    handle: u16,
    array_ecc: &mut HashMap<u16, Option<bool>>,
    data: &mut SmbiosData,
) {
    if let Some(ec) = ctx.u8_at(0x06) {
        // 5 = Single-bit ECC, 6 = Multi-bit ECC ; 4 = parity (pas strictement ECC).
        let ecc = match ec {
            3 => Some(false),
            5 | 6 => Some(true),
            _ => None,
        };
        array_ecc.insert(handle, ecc);
    }
    if let Some(max_kb) = ctx.u32_at(0x07) {
        if max_kb != 0x8000_0000 && max_kb > 0 {
            data.array_max_capacity_bytes = Some(max_kb as u64 * 1024);
        } else if let Some(ext_bytes) = ctx.u64_at(0x0F) {
            if ext_bytes > 0 {
                data.array_max_capacity_bytes = Some(ext_bytes);
            }
        }
    }
}

fn parse_memory_device(ctx: &StructCtx<'_>, slot_index: usize) -> Option<MemoryModule> {
    if ctx.formatted.len() < 0x15 {
        return None;
    }
    let size_raw = ctx.u16_at(0x0C)?;
    let populated = size_raw != 0;
    let total_width = ctx.u16_at(0x08).unwrap_or(0);
    let data_width = ctx.u16_at(0x0A).unwrap_or(0);
    let form_raw = ctx.u8_at(0x0E).unwrap_or(0);
    let type_raw = ctx.u8_at(0x12).unwrap_or(0);

    // Taille : 0 = vide, 0xFFFF = inconnue, bit 15 = Ko, 0x7FFF = taille étendue en Mo.
    let size_bytes: u64 = if size_raw == 0 || size_raw == 0xFFFF {
        0
    } else if size_raw == 0x7FFF {
        if ctx.formatted.len() >= 0x20 {
            let ext = ctx.u32_at(0x1C).unwrap_or(0) & 0x7FFF_FFFF;
            ext as u64 * 1024 * 1024
        } else {
            0
        }
    } else if size_raw & 0x8000 != 0 {
        (size_raw & 0x7FFF) as u64 * 1024
    } else {
        size_raw as u64 * 1024 * 1024
    };

    let speed_valid = |v: u16| -> Option<u32> {
        if v == 0 || v == 0xFFFF {
            None
        } else {
            Some(v as u32)
        }
    };
    let speed_mts = ctx.u16_at(0x15).and_then(speed_valid);
    let configured_mts = if ctx.formatted.len() >= 0x22 {
        ctx.u16_at(0x20).and_then(speed_valid)
    } else {
        None
    };
    let voltage_mv = if ctx.formatted.len() >= 0x28 {
        ctx.u16_at(0x26).filter(|&v| v > 0 && v != 0xFFFF).map(u32::from)
    } else {
        None
    };

    let locator = ctx
        .raw_string(ctx.u8_at(0x10).unwrap_or(0))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Emplacement {}", slot_index + 1));
    let bank = ctx
        .raw_string(ctx.u8_at(0x11).unwrap_or(0))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let rank = ctx
        .u8_at(0x1B)
        .map(|attr| attr & 0x0F)
        .filter(|&r| r > 0);
    let manufacturer = ctx.clean_string(0x17);
    let serial = ctx.clean_string(0x18);
    let part_number = ctx.clean_string(0x1A);

    // Module absent : on ne garde que l'emplacement et ses caractéristiques de slot.
    if !populated {
        return Some(MemoryModule {
            populated: false,
            locator,
            bank,
            memory_type: memory_type_name(type_raw).map(str::to_string),
            form_factor: form_factor_name(form_raw).map(str::to_string),
            ..Default::default()
        });
    }

    let memory_type = memory_type_name(type_raw)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Type 0x{type_raw:02X}"));

    Some(MemoryModule {
        populated: true,
        locator,
        bank,
        manufacturer,
        part_number,
        serial,
        memory_type: Some(memory_type),
        form_factor: form_factor_name(form_raw).map(str::to_string),
        size_bytes,
        speed_mts,
        configured_mts,
        voltage_mv,
        rank,
        total_width_bits: (total_width != 0 && total_width != 0xFFFF).then_some(total_width),
        data_width_bits: (data_width != 0 && data_width != 0xFFFF).then_some(data_width),
        ecc: None,
    })
}

fn memory_type_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x01 => "Autre",
        0x02 => "Inconnu",
        0x03 => "DRAM",
        0x04 => "EDRAM",
        0x05 => "VRAM",
        0x06 => "SRAM",
        0x07 => "RAM",
        0x08 => "ROM",
        0x09 => "Flash",
        0x0A => "EEPROM",
        0x0B => "FEPROM",
        0x0C => "EPROM",
        0x0D => "CDRAM",
        0x0E => "3DRAM",
        0x0F => "SDRAM",
        0x10 => "SGRAM",
        0x11 => "RDRAM",
        0x12 => "DDR",
        0x13 => "DDR2",
        0x14 => "DDR2 FB-DIMM",
        0x18 => "DDR3",
        0x19 => "FBD2",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x1F => "NVDIMM-N",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x24 => "HBM3",
        0x15..=0x17 => return None,
        _ => return None,
    })
}

fn form_factor_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0x01 => "Autre",
        0x02 => "Inconnu",
        0x03 => "SIMM",
        0x04 => "SIP",
        0x05 => "Chip",
        0x06 => "DIP",
        0x07 => "Zig-zag SIP",
        0x08 => "RIMM propriétaire",
        0x09 => "DIMM",
        0x0A => "TSOP",
        0x0B => "Rang de puces",
        0x0C => "RIMM",
        0x0D => "SODIMM",
        0x0E => "SRIMM",
        0x0F => "FB-DIMM",
        0x10 => "Die",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smbios_string(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.push(0);
        bytes
    }

    fn structure(struct_type: u8, handle: u16, mut body: Vec<u8>, strings: &[&str]) -> Vec<u8> {
        let length = (4 + body.len()) as u8;
        let mut out = vec![struct_type, length];
        out.extend_from_slice(&handle.to_le_bytes());
        out.append(&mut body);
        for s in strings {
            out.extend_from_slice(&smbios_string(s));
        }
        // Un bloc de cha?nes vide reste termin? par deux octets nuls.
        out.push(0);
        if strings.is_empty() {
            out.push(0);
        }
        out
    }

    fn raw_blob(structures: &[Vec<u8>]) -> Vec<u8> {
        let mut table = Vec::new();
        for s in structures {
            table.extend_from_slice(s);
        }
        let mut raw = vec![0u8, 3, 0, 0];
        raw.extend_from_slice(&(table.len() as u32).to_le_bytes());
        raw.extend_from_slice(&table);
        raw
    }

    #[test]
    fn parses_bios_board_and_memory_module() {
        // Type 0 BIOS
        let mut bios_body = vec![0u8; 0x12];
        bios_body[0] = 1; // vendor index (offset 0x04)
        bios_body[1] = 2; // version
        bios_body[4] = 3; // date (offset 0x08)
        bios_body[5] = 0x0F; // 16 * 64 Ko = 1 Mo
        let bios = structure(0, 0, bios_body, &["American Megatrends", "1302", "03/15/2018"]);

        // Type 2 Baseboard
        let mut board_body = vec![0u8; 0x0F];
        board_body[0] = 1;
        board_body[1] = 2;
        board_body[2] = 3;
        let board = structure(2, 1, board_body, &["ASUSTeK COMPUTER INC.", "PRIME Z270-A", "Rev 1.xx"]);

        // Type 16 Physical Memory Array (2 modules max, 32 Go)
        let mut array_body = vec![0u8; 0x17];
        array_body[2] = 3; // pas d'ECC
        array_body[3..7].copy_from_slice(&(32u32 * 1024 * 1024).to_le_bytes()); // Ko
        let memory_array = structure(16, 0x0010, array_body, &[]);

        // Type 17 Memory Device : DDR4 8 Go 3200 MT/s, tension 1,2 V
        let mut dev_body = vec![0u8; 0x28];
        dev_body[0..2].copy_from_slice(&0x0010u16.to_le_bytes()); // array handle
        dev_body[4..6].copy_from_slice(&64u16.to_le_bytes()); // total width
        dev_body[6..8].copy_from_slice(&64u16.to_le_bytes()); // data width
        dev_body[8..10].copy_from_slice(&8192u16.to_le_bytes()); // 8 Go
        dev_body[10] = 0x09; // DIMM
        dev_body[12] = 1; // ChannelA-DIMM1 (locator)
        dev_body[13] = 2; // BANK 0
        dev_body[14] = 0x1A; // DDR4
        dev_body[0x11..0x13].copy_from_slice(&3200u16.to_le_bytes()); // speed
        dev_body[0x13] = 3; // manufacturer
        dev_body[0x14] = 4; // serial
        dev_body[0x16] = 5; // part number
        dev_body[0x17] = 0x02; // rank 2
        dev_body[0x1C..0x1E].copy_from_slice(&3200u16.to_le_bytes()); // configured speed
        dev_body[0x22..0x24].copy_from_slice(&1200u16.to_le_bytes()); // configured voltage
        let memory_device = structure(
            17,
            0x0011,
            dev_body,
            &[
                "ChannelA-DIMM1",
                "BANK 0",
                "Corsair",
                "00000000",
                "CMK16GX4M2B3200C16",
            ],
        );

        let raw = raw_blob(&[bios, board, memory_array, memory_device]);
        let data = parse_raw(&raw).expect("parse SMBIOS synthétique");

        assert_eq!(data.version, Some((3, 0)));
        assert_eq!(data.bios_vendor.as_deref(), Some("American Megatrends"));
        assert_eq!(data.bios_version.as_deref(), Some("1302"));
        assert_eq!(data.bios_release_date.as_deref(), Some("03/15/2018"));
        assert_eq!(data.rom_size_bytes, Some(1024 * 1024));
        assert_eq!(data.board_manufacturer.as_deref(), Some("ASUSTeK COMPUTER INC."));
        assert_eq!(data.board_product.as_deref(), Some("PRIME Z270-A"));
        assert_eq!(data.board_version.as_deref(), Some("Rev 1.xx"));

        assert_eq!(data.modules.len(), 1);
        let module = &data.modules[0];
        assert!(module.populated);
        assert_eq!(module.locator, "ChannelA-DIMM1");
        assert_eq!(module.bank, "BANK 0");
        assert_eq!(module.manufacturer.as_deref(), Some("Corsair"));
        assert_eq!(module.part_number.as_deref(), Some("CMK16GX4M2B3200C16"));
        assert_eq!(module.serial, None, "un numéro de série à zéro est ignoré");
        assert_eq!(module.memory_type.as_deref(), Some("DDR4"));
        assert_eq!(module.form_factor.as_deref(), Some("DIMM"));
        assert_eq!(module.size_bytes, 8 * 1024 * 1024 * 1024);
        assert_eq!(module.speed_mts, Some(3200));
        assert_eq!(module.configured_mts, Some(3200));
        assert_eq!(module.voltage_mv, Some(1200));
        assert_eq!(module.rank, Some(2));
        assert_eq!(module.ecc, Some(false));
    }

    #[test]
    fn keeps_empty_slots_and_ignores_placeholders() {
        let mut dev_body = vec![0u8; 0x17];
        dev_body[12] = 1; // locator
        dev_body[13] = 2; // bank
        dev_body[14] = 0x1A;
        let module = structure(17, 1, dev_body, &["DIMM_B2", "BANK 2"]);
        let data = parse_raw(&raw_blob(&[module])).expect("parse");
        assert_eq!(data.modules.len(), 1);
        assert!(!data.modules[0].populated);
        assert_eq!(data.modules[0].locator, "DIMM_B2");
        assert_eq!(data.modules[0].size_bytes, 0);

        // Les valeurs « Default string » ne doivent pas remonter.
        let mut board_body = vec![0u8; 0x0F];
        board_body[0] = 1;
        board_body[1] = 2;
        let board = structure(2, 2, board_body, &["Default string", "To be filled by O.E.M."]);
        let data = parse_raw(&raw_blob(&[board])).expect("parse");
        assert_eq!(data.board_manufacturer, None);
        assert_eq!(data.board_product, None);
    }

    #[test]
    fn parses_extended_size_and_ddr5() {
        let mut dev_body = vec![0u8; 0x28];
        dev_body[8..10].copy_from_slice(&0x7FFFu16.to_le_bytes());
        dev_body[14] = 0x22; // DDR5
        // Taille étendue : offset formaté 0x1C => index 0x18 dans le corps.
        dev_body[0x18..0x1C].copy_from_slice(&16384u32.to_le_bytes()); // 16 Go
        dev_body[0x11..0x13].copy_from_slice(&4800u16.to_le_bytes());
        let raw = raw_blob(&[structure(17, 1, dev_body, &["DIMM 0"])]);
        let data = parse_raw(&raw).expect("parse");
        let m = &data.modules[0];
        assert_eq!(m.memory_type.as_deref(), Some("DDR5"));
        assert_eq!(m.size_bytes, 16 * 1024 * 1024 * 1024);
        assert_eq!(m.speed_mts, Some(4800));
        assert_eq!(m.configured_mts, None);
    }

    #[test]
    fn rejects_truncated_blob() {
        assert!(parse_raw(&[0, 3, 0, 0, 10, 0, 0, 0]).is_err());
    }
}
