//! Windows' own switches that are values in the user's registry.

use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY, REG_DWORD, REG_VALUE_TYPE, RegSetKeyValueW};
use windows::core::PCWSTR;

pub fn write_number(key: PCWSTR, name: PCWSTR, v: u32) -> Result<(), String> {
    write(key, name, REG_DWORD, &v.to_le_bytes())
}

pub fn write_bytes(key: PCWSTR, name: PCWSTR, v: &[u8]) -> Result<(), String> {
    write(key, name, REG_BINARY, v)
}

fn write(key: PCWSTR, name: PCWSTR, kind: REG_VALUE_TYPE, v: &[u8]) -> Result<(), String> {
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, kind.0, Some(v.as_ptr().cast()), v.len() as u32) };
    r.ok().map_err(|e| e.message().to_string())
}

