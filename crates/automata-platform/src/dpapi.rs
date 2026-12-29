//! Windows DPAPI encryption at rest (`CryptProtectData` / `CryptUnprotectData`)
//! and encrypted clipboard persistence with secret skipping.

use std::path::Path;

use automata_core::looks_like_secret;
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;

const CLIPBOARD_ENTROPY: &[u8] = b"VOLATILE-CLIPBOARD-V1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DpapiError {
    ProtectFailed(String),
    UnprotectFailed(String),
    Io(String),
    Serialization(String),
    PlaintextRefused,
}

/// Encrypts `plain` with Windows DPAPI scoped to the current user profile.
pub fn protect_bytes(plain: &[u8], entropy: &[u8]) -> Result<Vec<u8>, DpapiError> {
    let data_in = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr() as *mut u8,
    };
    let mut data_out = CRYPT_INTEGER_BLOB::default();
    let res = unsafe {
        CryptProtectData(
            &data_in,
            PCWSTR::null(),
            if entropy.is_empty() {
                None
            } else {
                Some(&entropy_blob)
            },
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if let Err(e) = res {
        return Err(DpapiError::ProtectFailed(e.to_string()));
    }
    let slice = unsafe { std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(data_out.pbData.cast())));
    }
    Ok(out)
}

/// Decrypts bytes previously encrypted via [`protect_bytes`].
pub fn unprotect_bytes(cipher: &[u8], entropy: &[u8]) -> Result<Vec<u8>, DpapiError> {
    let data_in = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let entropy_blob = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr() as *mut u8,
    };
    let mut data_out = CRYPT_INTEGER_BLOB::default();
    let res = unsafe {
        CryptUnprotectData(
            &data_in,
            None,
            if entropy.is_empty() {
                None
            } else {
                Some(&entropy_blob)
            },
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    if let Err(e) = res {
        return Err(DpapiError::UnprotectFailed(e.to_string()));
    }
    let slice = unsafe { std::slice::from_raw_parts(data_out.pbData, data_out.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        let _ = LocalFree(Some(HLOCAL(data_out.pbData.cast())));
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: u64,
    pub kind: String,
    pub text: String,
    pub pinned: bool,
    pub timestamp_unix: u64,
}

/// Manages clipboard history with secret skipping and optional DPAPI encryption
/// before any disk write. Never writes plaintext when `encrypt_at_rest` is true.
#[derive(Debug, Clone)]
pub struct ClipboardStore {
    pub entries: Vec<ClipboardEntry>,
    pub encrypt_at_rest: bool,
    pub skip_secrets: bool,
    pub max_items: usize,
    next_id: u64,
}

impl ClipboardStore {
    pub fn new(encrypt_at_rest: bool, skip_secrets: bool, max_items: usize) -> Self {
        Self {
            entries: Vec::new(),
            encrypt_at_rest,
            skip_secrets,
            max_items: max_items.clamp(5, 500),
            next_id: 1,
        }
    }

    /// Adds a text item unless it matches secret/API-key heuristics.
    /// Returns `true` if accepted.
    pub fn push_text(&mut self, text: &str, kind: &str, timestamp_unix: u64) -> bool {
        if text.is_empty() {
            return false;
        }
        if self.skip_secrets && looks_like_secret(text) {
            return false;
        }
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.text == text && !e.pinned)
        {
            self.entries.remove(pos);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.insert(
            0,
            ClipboardEntry {
                id,
                kind: kind.to_string(),
                text: text.to_string(),
                pinned: false,
                timestamp_unix,
            },
        );
        self.trim();
        true
    }

    fn trim(&mut self) {
        while self.entries.len() > self.max_items {
            if let Some(pos) = self.entries.iter().rposition(|e| !e.pinned) {
                self.entries.remove(pos);
            } else {
                break;
            }
        }
    }

    /// Persists history to disk. When `encrypt_at_rest` is true, encrypts via
    /// DPAPI first and returns an error rather than falling back to plaintext.
    pub fn save(&self, path: &Path) -> Result<(), DpapiError> {
        let json = serde_json::to_vec(&self.entries)
            .map_err(|e| DpapiError::Serialization(e.to_string()))?;
        let payload = if self.encrypt_at_rest {
            let mut framed = Vec::with_capacity(json.len() + 64);
            framed.extend_from_slice(b"VCLIP1");
            framed.extend_from_slice(&protect_bytes(&json, CLIPBOARD_ENTROPY)?);
            framed
        } else {
            json
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DpapiError::Io(e.to_string()))?;
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, payload).map_err(|e| DpapiError::Io(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| DpapiError::Io(e.to_string()))?;
        Ok(())
    }

    /// Loads clipboard history from disk, decrypting only when needed.
    pub fn load(&mut self, path: &Path) -> Result<(), DpapiError> {
        let bytes = std::fs::read(path).map_err(|e| DpapiError::Io(e.to_string()))?;
        let json = if let Some(cipher) = bytes.strip_prefix(b"VCLIP1") {
            unprotect_bytes(cipher, CLIPBOARD_ENTROPY)?
        } else if self.encrypt_at_rest {
            return Err(DpapiError::PlaintextRefused);
        } else {
            bytes
        };
        self.entries =
            serde_json::from_slice(&json).map_err(|e| DpapiError::Serialization(e.to_string()))?;
        self.next_id = self.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        Ok(())
    }
}
