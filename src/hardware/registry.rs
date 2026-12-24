//! Petits utilitaires d'accès au registre Windows (lecture seule).

#![cfg(windows)]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_BINARY, REG_DWORD, REG_EXPAND_SZ,
    REG_QWORD, REG_SZ, RegCloseKey, RegEnumKeyW, RegOpenKeyExW, RegQueryValueExW,
};

pub const REG_NONE_TYPE: u32 = 0;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Clé de registre ouverte ; refermée automatiquement.
pub struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

impl RegKey {
    /// Ouvre une sous-clé de `HKEY_LOCAL_MACHINE` (vue 64 bits).
    pub fn open(path: &str) -> Option<Self> {
        let mut handle: HKEY = std::ptr::null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                wide(path).as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut handle,
            )
        };
        if status == ERROR_SUCCESS && !handle.is_null() {
            Some(Self(handle))
        } else {
            None
        }
    }

    /// Ouvre une sous-clé directement fille de cette clé.
    pub fn open_child(&self, name: &str) -> Option<Self> {
        let mut handle: HKEY = std::ptr::null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                self.0,
                wide(name).as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut handle,
            )
        };
        if status == ERROR_SUCCESS && !handle.is_null() {
            Some(Self(handle))
        } else {
            None
        }
    }

    /// Lit une valeur brute (type + octets).
    pub fn raw(&self, value: Option<&str>) -> Option<(u32, Vec<u8>)> {
        let name = value.map(wide);
        let name_ptr = name.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
        let mut kind: u32 = 0;
        let mut len: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name_ptr,
                std::ptr::null(),
                &mut kind,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0u8; len as usize + 2];
        let mut cap = data.len() as u32;
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                name_ptr,
                std::ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut cap,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        data.truncate(cap as usize);
        Some((kind, data))
    }

    /// Chaîne `REG_SZ` / `REG_EXPAND_SZ`, ou chaîne UTF-16 stockée en binaire.
    pub fn string(&self, value: &str) -> Option<String> {
        let (kind, data) = self.raw(Some(value))?;
        decode_reg_string(kind, &data)
    }

    /// Valeur DWORD.
    pub fn u32(&self, value: &str) -> Option<u32> {
        let (kind, data) = self.raw(Some(value))?;
        match kind {
            REG_DWORD if data.len() >= 4 => Some(u32::from_le_bytes(data[..4].try_into().ok()?)),
            REG_QWORD if data.len() >= 8 => {
                Some(u64::from_le_bytes(data[..8].try_into().ok()?) as u32)
            }
            _ => None,
        }
    }

    /// Valeur QWORD (ou DWORD élargi).
    pub fn u64(&self, value: &str) -> Option<u64> {
        let (kind, data) = self.raw(Some(value))?;
        match kind {
            REG_QWORD if data.len() >= 8 => Some(u64::from_le_bytes(data[..8].try_into().ok()?)),
            REG_DWORD if data.len() >= 4 => {
                Some(u32::from_le_bytes(data[..4].try_into().ok()?) as u64)
            }
            REG_BINARY if data.len() == 8 => Some(u64::from_le_bytes(data.try_into().ok()?)),
            REG_BINARY if data.len() == 4 => {
                Some(u32::from_le_bytes(data.try_into().ok()?) as u64)
            }
            _ => None,
        }
    }

    /// Liste les noms des sous-clés.
    pub fn subkeys(&self) -> Vec<String> {
        let mut result = Vec::new();
        let mut buf = vec![0u16; 512];
        for index in 0..4096u32 {
            let status = unsafe { RegEnumKeyW(self.0, index, buf.as_mut_ptr(), buf.len() as u32) };
            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status == ERROR_SUCCESS || status == ERROR_MORE_DATA {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                result.push(String::from_utf16_lossy(&buf[..end]));
            } else {
                break;
            }
        }
        result
    }
}

fn decode_reg_string(kind: u32, data: &[u8]) -> Option<String> {
    // REG_MULTI_SZ : première chaîne de la liste (ex. OpenGLDriverName).
    const REG_MULTI_SZ: u32 = 7;
    if kind == REG_MULTI_SZ {
        let units: Vec<u16> = data
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..end]);
        return (!text.is_empty()).then_some(text);
    }
    match kind {
        REG_SZ | REG_EXPAND_SZ | REG_BINARY => {
            if data.len() < 2 {
                return None;
            }
            let mut units: Vec<u16> = data
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            while units.last() == Some(&0) {
                units.pop();
            }
            if units.is_empty() {
                None
            } else {
                Some(String::from_utf16_lossy(&units))
            }
        }
        _ => None,
    }
}

/// Lit une chaîne sous `HKLM\<path>`.
pub fn read_string(path: &str, value: &str) -> Option<String> {
    RegKey::open(path)?.string(value)
}

/// Lit un DWORD sous `HKLM\<path>`.
pub fn read_u32(path: &str, value: &str) -> Option<u32> {
    RegKey::open(path)?.u32(value)
}

/// Lit un QWORD sous `HKLM\<path>`.
pub fn read_u64(path: &str, value: &str) -> Option<u64> {
    RegKey::open(path)?.u64(value)
}

/// Indique si une chaîne ressemble à une valeur laissée vide par le constructeur.
pub fn is_placeholder(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "to be filled by o.e.m."
            | "to be filled by oem"
            | "default string"
            | "system manufacturer"
            | "system product name"
            | "system version"
            | "not specified"
            | "not available"
            | "not applicable"
            | "none"
            | "n/a"
            | "unknown"
            | "o.e.m."
            | "oem"
            | "filled by oem"
            | "x.x"
            | "123456789"
            | "0123456789"
            | "00000000"
            | "0000000000000000"
            | "none specified"
            | "no module"
            | "not present"
            | "empty"
    ) || trimmed.bytes().all(|b| b == b'0' || b == b' ')
        || trimmed.chars().all(|c| c == '-' || c == '_' || c == '*')
}
