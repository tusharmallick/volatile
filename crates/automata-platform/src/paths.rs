//! Standard Windows filesystem paths for VOLATILE settings, logs, recovery
//! state, and encrypted clipboard persistence.

use std::path::PathBuf;

/// Returns all canonical VOLATILE directories and file paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub local_dir: PathBuf,
    pub log_dir: PathBuf,
    pub roaming_dir: PathBuf,
    pub config_file: PathBuf,
    pub recovery_file: PathBuf,
    pub clipboard_file: PathBuf,
    pub notes_file: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        let local_base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let roaming_base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| local_base.clone());
        let local_dir = local_base.join("VOLATILE");
        let log_dir = local_dir.join("logs");
        let roaming_dir = roaming_base.join("VOLATILE");
        Self {
            config_file: roaming_dir.join("config.toml"),
            recovery_file: local_dir.join("recovery.json"),
            clipboard_file: local_dir.join("clipboard.enc"),
            notes_file: local_dir.join("stash.json"),
            local_dir,
            log_dir,
            roaming_dir,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.local_dir)?;
        std::fs::create_dir_all(&self.log_dir)?;
        std::fs::create_dir_all(&self.roaming_dir)?;
        Ok(())
    }
}
