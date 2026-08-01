use crate::config::Layout;
use std::path::PathBuf;

/// The config directory, `~/.config/os-dashboard` on Linux.
pub fn config_dir() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config")
        });
    base.join("os-dashboard")
}

#[tauri::command]
pub fn get_layout() -> Result<Layout, String> {
    Layout::load_from(&config_dir()).map_err(|e| e.to_string())
}
