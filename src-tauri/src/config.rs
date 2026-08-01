use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    Metric,
    Imperial,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiscordConfig {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub location: Location,
    pub units: Units,
    #[serde(default)]
    pub discord: DiscordConfig,
    /// Per-provider poll interval overrides, in milliseconds, keyed by provider key.
    #[serde(default)]
    pub intervals: HashMap<String, u64>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            // London. Change in ~/.config/os-dashboard/config.json.
            location: Location { latitude: 51.5072, longitude: -0.1276 },
            units: Units::Metric,
            discord: DiscordConfig::default(),
            intervals: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSlot {
    pub widget: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout(pub Vec<WidgetSlot>);

impl Default for Layout {
    fn default() -> Self {
        let slot = |widget: &str, x, y, w, h| WidgetSlot {
            widget: widget.to_string(),
            x,
            y,
            w,
            h,
        };
        Layout(vec![
            slot("clock", 0, 0, 4, 2),
            slot("weather", 4, 0, 4, 2),
            slot("system", 8, 0, 4, 2),
            slot("gpu", 0, 2, 4, 2),
            slot("audio", 4, 2, 4, 2),
            slot("media", 8, 2, 4, 2),
            slot("discord", 0, 4, 12, 2),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Malformed { file: String, detail: String },
    Io { file: String, detail: String },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Malformed { file, detail } => {
                write!(f, "{file} is malformed: {detail}")
            }
            ConfigError::Io { file, detail } => {
                write!(f, "{file} could not be read or written: {detail}")
            }
        }
    }
}

/// Reads `dir/name`, or writes and returns `default` if it does not exist.
/// A malformed file is an error — it is never silently overwritten, because
/// that would destroy a user's hand-edited layout on a typo.
fn load_or_seed<T>(dir: &Path, name: &str, default: T) -> Result<T, ConfigError>
where
    T: Serialize + for<'de> Deserialize<'de>,
{
    let path = dir.join(name);
    let io_err = |e: std::io::Error| ConfigError::Io {
        file: name.to_string(),
        detail: e.to_string(),
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| ConfigError::Malformed {
            file: name.to_string(),
            detail: e.to_string(),
        }),
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                // File is missing; seed it with defaults
                std::fs::create_dir_all(dir).map_err(io_err)?;
                let text = serde_json::to_string_pretty(&default).map_err(|err| ConfigError::Io {
                    file: name.to_string(),
                    detail: err.to_string(),
                })?;
                std::fs::write(&path, text).map_err(io_err)?;
                Ok(default)
            } else {
                // Read error that is not "file not found"
                Err(io_err(e))
            }
        }
    }
}

impl Config {
    pub fn load_from(dir: &Path) -> Result<Config, ConfigError> {
        load_or_seed(dir, "config.json", Config::default())
    }
}

impl Layout {
    pub fn load_from(dir: &Path) -> Result<Layout, ConfigError> {
        load_or_seed(dir, "layout.json", Layout::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_config_returns_defaults_and_writes_the_file() {
        let dir = tempdir().unwrap();
        let cfg = Config::load_from(dir.path()).unwrap();
        assert_eq!(cfg.units, Units::Metric);
        assert!(dir.path().join("config.json").exists());
    }

    #[test]
    fn valid_config_is_parsed() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.json"),
            r#"{"location":{"latitude":51.5,"longitude":-0.13},"units":"imperial",
                "discord":{"client_id":"123","client_secret":"abc"},"intervals":{"gpu":2000}}"#,
        )
        .unwrap();
        let cfg = Config::load_from(dir.path()).unwrap();
        assert_eq!(cfg.units, Units::Imperial);
        assert_eq!(cfg.location.latitude, 51.5);
        assert_eq!(cfg.discord.client_id, "123");
        assert_eq!(cfg.intervals.get("gpu"), Some(&2000));
    }

    #[test]
    fn malformed_config_reports_which_file_and_why() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("config.json"), "{ not json").unwrap();
        let err = Config::load_from(dir.path()).unwrap_err();
        match err {
            ConfigError::Malformed { file, detail } => {
                assert_eq!(file, "config.json");
                assert!(!detail.is_empty());
            }
            other => panic!("expected Malformed, got {other:?}"),
        }
        assert_eq!(
            std::fs::read_to_string(dir.path().join("config.json")).unwrap(),
            "{ not json",
            "a malformed config must never be overwritten with defaults",
        );
    }

    #[test]
    fn a_read_error_that_is_not_a_missing_file_is_reported_rather_than_seeded() {
        let dir = tempdir().unwrap();
        std::fs::create_dir(dir.path().join("config.json")).unwrap();
        match Config::load_from(dir.path()).unwrap_err() {
            ConfigError::Io { file, detail } => {
                assert_eq!(file, "config.json");
                assert!(!detail.is_empty());
            }
            other => panic!("expected Io, got {other:?}"),
        }
    }

    #[test]
    fn missing_layout_returns_the_default_grid() {
        let dir = tempdir().unwrap();
        let layout = Layout::load_from(dir.path()).unwrap();
        assert!(!layout.0.is_empty());
        assert!(layout.0.iter().any(|s| s.widget == "clock"));
        assert!(dir.path().join("layout.json").exists());
    }

    #[test]
    fn unknown_widget_keys_are_preserved_for_the_frontend_to_reject() {
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("layout.json"),
            r#"[{"widget":"nonsense","x":0,"y":0,"w":2,"h":1}]"#,
        )
        .unwrap();
        let layout = Layout::load_from(dir.path()).unwrap();
        assert_eq!(layout.0[0].widget, "nonsense");
    }

    #[test]
    fn a_directory_that_cannot_be_created_is_reported() {
        let dir = tempdir().unwrap();
        // A regular file where a parent directory is needed: create_dir_all can
        // never succeed through it, whatever the process's privileges.
        std::fs::write(dir.path().join("blocker"), "x").unwrap();
        match Config::load_from(&dir.path().join("blocker").join("nested")).unwrap_err() {
            ConfigError::Io { file, detail } => {
                assert_eq!(file, "config.json");
                assert!(!detail.is_empty());
            }
            other => panic!("expected Io, got {other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_seed_write_failure_is_reported_rather_than_returning_a_phantom_default() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let mut perms = std::fs::metadata(dir.path()).unwrap().permissions();
        perms.set_mode(0o555);
        std::fs::set_permissions(dir.path(), perms).unwrap();

        let result = Config::load_from(dir.path());

        // Restore write permission first, or the tempdir cannot be removed.
        let mut perms = std::fs::metadata(dir.path()).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(dir.path(), perms).unwrap();

        match result {
            Err(ConfigError::Io { file, .. }) => assert_eq!(file, "config.json"),
            Ok(_) => panic!(
                "a read-only config directory must not yield Ok — \
                 is this test running as root?"
            ),
            Err(other) => panic!("expected Io, got {other:?}"),
        }
    }
}
