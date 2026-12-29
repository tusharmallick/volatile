//! Dynamic installed-application discovery for Start search:
//! - Scans per-user and all-users Start Menu `.lnk` shortcuts
//! - Queries `shell:AppsFolder` for UWP / Microsoft Store apps (documented Shell API)
//! - Detects the user's default HTTPS browser from `HKCU\...\UrlAssociations\https\UserChoice`
//!
//! Zero paid APIs, zero polling: scanned once on startup and refreshed on demand.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use automata_core::is_junk_start_shortcut;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};
use windows::core::{HSTRING, w};

const MAX_SCAN_DEPTH: usize = 4;
const MAX_APPS: usize = 512;

/// Installed application entry discovered from Start Menu `.lnk` files or `shell:AppsFolder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub name: String,
    pub target: String,
    pub keywords: String,
    pub is_uwp: bool,
}

/// Returns the Start Menu `Programs` directories to scan and trust for `.lnk` launches.
pub fn start_menu_programs_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let p = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        if p.is_dir() {
            dirs.push(p);
        }
    }
    if let Ok(progdata) = std::env::var("PROGRAMDATA") {
        let p = PathBuf::from(progdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        if p.is_dir() {
            dirs.push(p);
        }
    }
    dirs
}

/// Scans Start Menu `.lnk` shortcuts and `shell:AppsFolder` (for Store/UWP apps),
/// filters junk entries (`Uninstall`, `Readme`, `Website`, etc.), deduplicates by
/// name, and returns results sorted A-Z.
pub fn enumerate_installed_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let mut seen_names = BTreeSet::new();

    for root in start_menu_programs_dirs() {
        scan_lnk_dir(&root, &root, 0, &mut apps, &mut seen_names);
        if apps.len() >= MAX_APPS {
            break;
        }
    }

    if apps.len() < MAX_APPS {
        for uwp in enumerate_apps_folder() {
            if apps.len() >= MAX_APPS {
                break;
            }
            let key = uwp.name.to_ascii_lowercase();
            if !key.is_empty() && !is_junk_start_shortcut(&uwp.name) && seen_names.insert(key) {
                apps.push(uwp);
            }
        }
    }

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    apps
}

fn scan_lnk_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<InstalledApp>,
    seen: &mut BTreeSet<String>,
) {
    if depth > MAX_SCAN_DEPTH || out.len() >= MAX_APPS {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= MAX_APPS {
            return;
        }
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            scan_lnk_dir(root, &path, depth + 1, out, seen);
            continue;
        }
        if !ft.is_file() {
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() || is_junk_start_shortcut(name) {
            continue;
        }
        let key = name.to_ascii_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let keywords = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .map(|rel| rel.to_string_lossy().replace(['\\', '/'], " "))
            .unwrap_or_default();
        out.push(InstalledApp {
            name: name.to_string(),
            target: path.to_string_lossy().to_string(),
            keywords,
            is_uwp: false,
        });
    }
}

fn enumerate_apps_folder() -> Vec<InstalledApp> {
    let mut results = Vec::new();
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr.is_ok();

        let item: Result<IShellItem, _> =
            SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None);
        if let Ok(folder) = item
            && let Ok(enumerator) =
                folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
        {
            let mut fetched = 0u32;
            let mut buf: [Option<IShellItem>; 1] = [None];
            while results.len() < MAX_APPS
                && enumerator.Next(&mut buf, Some(&mut fetched)).is_ok()
                && fetched > 0
            {
                if let Some(child) = buf[0].take() {
                    let name = pwstr_to_string(child.GetDisplayName(SIGDN_NORMALDISPLAY).ok());
                    let parse =
                        pwstr_to_string(child.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok());
                    if let (Some(n), Some(p)) = (name, parse) {
                        let clean_name = n.trim();
                        let clean_parse = p.trim();
                        if !clean_name.is_empty() && !clean_parse.is_empty() {
                            results.push(InstalledApp {
                                name: clean_name.to_string(),
                                target: format!("shell:AppsFolder\\{clean_parse}"),
                                keywords: "App Store UWP".to_string(),
                                is_uwp: true,
                            });
                        }
                    }
                }
            }
        }

        if should_uninit {
            CoUninitialize();
        }
    }
    results
}

unsafe fn pwstr_to_string(ptr: Option<windows::core::PWSTR>) -> Option<String> {
    let p = ptr?;
    if p.is_null() {
        return None;
    }
    let s = unsafe { p.to_string().ok() };
    unsafe {
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
    }
    s
}

/// Checks whether a `.lnk` path resolves inside the user's or system's Start Menu `Programs` directory.
pub fn is_trusted_start_shortcut(path: &Path) -> bool {
    if !path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
    {
        return false;
    }
    let Ok(canon) = std::fs::canonicalize(path) else {
        return false;
    };
    start_menu_programs_dirs()
        .into_iter()
        .filter_map(|d| std::fs::canonicalize(d).ok())
        .any(|root| canon.starts_with(&root))
}

/// Detects the user's default HTTPS browser from Windows registry `UserChoice\ProgId`.
/// Returns `(display_name, exe_basename)` when recognized.
pub fn detect_default_browser() -> Option<(String, String)> {
    let subkey =
        w!("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice");
    let value = w!("ProgId");
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let prog_id = String::from_utf16_lossy(&buf[..len]).to_ascii_lowercase();
    if prog_id.contains("brave") {
        Some(("Brave".into(), "brave.exe".into()))
    } else if prog_id.contains("chrome") {
        Some(("Chrome".into(), "chrome.exe".into()))
    } else if prog_id.contains("firefox") {
        Some(("Firefox".into(), "firefox.exe".into()))
    } else if prog_id.contains("opera") {
        Some(("Opera".into(), "opera.exe".into()))
    } else if prog_id.contains("vivaldi") {
        Some(("Vivaldi".into(), "vivaldi.exe".into()))
    } else if prog_id.contains("zen") {
        Some(("Zen".into(), "zen.exe".into()))
    } else if prog_id.contains("arc") {
        Some(("Arc".into(), "arc.exe".into()))
    } else if prog_id.contains("msedge") {
        Some(("Edge".into(), "msedge.exe".into()))
    } else {
        None
    }
}

/// Validates a `shell:AppsFolder\<id>` target string before passing to `ShellExecuteW`.
pub fn is_safe_apps_folder_uri(uri: &str) -> bool {
    let Some(rest) = uri
        .strip_prefix("shell:AppsFolder\\")
        .or_else(|| uri.strip_prefix("shell:appsfolder\\"))
    else {
        return false;
    };
    !rest.is_empty()
        && !rest.contains('\0')
        && !rest.contains("..")
        && !rest.chars().any(char::is_control)
        && HSTRING::from(uri).len() < 512
}
