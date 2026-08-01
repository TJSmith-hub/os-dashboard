# OS Dashboard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a fullscreen, modular-grid system dashboard showing and controlling clock, weather, CPU/RAM/GPU, media, audio output, and Discord voice state — Linux-first, with Windows backends stubbed behind the same traits.

**Architecture:** A Tauri 2 app. The Rust core holds all OS access behind a `Provider` trait, one implementation per domain, selected by `#[cfg(target_os)]`. A bus polls each provider on its own interval and emits `snapshot:<key>` events carrying a status envelope. The Svelte frontend is a dumb renderer: it reads `layout.json`, maps widget keys to components via a registry, and subscribes to events. Writes go back through Tauri commands.

**Tech Stack:** Rust + Tauri 2.11, Svelte 5 + TypeScript + Vite, `sysinfo` 0.39, `nvml-wrapper` 0.12, `zbus` 5.18, `tokio`, `reqwest`, `serde`. Tests: `cargo test` and `vitest`.

**Spec:** `docs/superpowers/specs/2026-08-01-os-dashboard-design.md`

## Global Constraints

- Build host is Bazzite (Fedora 44 atomic). **All builds run inside a distrobox container** named `os-dash`; the host cannot install `-devel` packages.
- The app must be launched with `WEBKIT_DISABLE_DMABUF_RENDERER=1` or WebKitGTK renders a black window on NVIDIA + Wayland.
- Crate versions, all confirmed current as of 2026-08-01: `tauri` 2.11.5, `sysinfo` 0.39.6, `nvml-wrapper` 0.12.1, `zbus` 5.18.0.
- **No provider error may panic the core.** Every `poll()` returns `Result`; a failure disables only its own widget.
- `ProviderError::Permanent` stops polling that provider for the session. `ProviderError::Transient` retries with backoff capped at 60 s.
- Every provider gets a `#[cfg(windows)]` implementation in the same task that adds its Linux one, even if that implementation only returns `ProviderError::Permanent`. The tree must stay conceptually Windows-complete.
- Runtime user ID on this machine is **1001**, not 1000. Never hardcode it — use `$XDG_RUNTIME_DIR`.
- `sysinfo` memory getters return **bytes**. `nvml-wrapper` `memory_info()` returns **bytes**; `power_usage()` returns **milliwatts**.
- Commit after every task. Conventional-commit prefixes (`feat:`, `test:`, `chore:`).

---

## File Structure

```
os-dashboard/
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ tauri.conf.json
│  └─ src/
│     ├─ main.rs                  entry point; builds providers, starts bus, registers commands
│     ├─ error.rs                 ProviderError
│     ├─ backoff.rs               retry schedule
│     ├─ config.rs                Config + Layout load/parse/defaults (pure, no Tauri types)
│     ├─ bus.rs                   poll scheduler, Emitter trait, SnapshotEnvelope
│     ├─ commands.rs              #[tauri::command] write-path handlers
│     └─ providers/
│        ├─ mod.rs                Provider trait
│        ├─ system.rs             sysinfo — cross-platform, no cfg
│        ├─ gpu.rs                nvml — cross-platform, no cfg
│        ├─ weather.rs            Open-Meteo — cross-platform, no cfg
│        ├─ audio/{mod.rs, linux.rs, windows.rs}
│        ├─ media/{mod.rs, linux.rs, windows.rs}
│        └─ discord/{mod.rs, codec.rs, conn.rs}
├─ src/                           SvelteKit in SPA mode (adapter-static, ssr = false)
│  ├─ app.html
│  ├─ routes/
│  │  ├─ +layout.ts               scaffold: disables SSR
│  │  └─ +page.svelte             grid renderer — the whole dashboard
│  └─ lib/
│     ├─ {registry.ts, grid.ts, snapshots.ts}
│     └─ widgets/*.svelte         one per widget key + Unavailable.svelte
└─ docs/superpowers/{specs,plans}/
```

Each provider file owns exactly one domain and knows nothing about Tauri, the bus, or other providers. Each widget component receives only its own snapshot as a prop.

---

### Task 1: Build environment and Tauri shell

**Files:**
- Create: `src-tauri/` (scaffolded), `src/` (scaffolded), `package.json`, `run-dev.sh`, `README.md`, `.gitignore`
- Modify: `src-tauri/tauri.conf.json`

**Interfaces:**
- Consumes: nothing
- Produces: a buildable Tauri 2 + Svelte 5 + TypeScript project; `cargo test` and `npm test` both runnable; `./run-dev.sh` opens a fullscreen window.

- [ ] **Step 1: Create the build container**

```bash
distrobox create --name os-dash --image registry.fedoraproject.org/fedora:44 --yes
distrobox enter os-dash -- sudo dnf install -y \
  webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel \
  gcc gcc-c++ make nodejs npm git
distrobox enter os-dash -- bash -c \
  'curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y'
```

Verify: `distrobox enter os-dash -- bash -lc 'cargo --version && node --version'` prints a cargo and a node version.

- [ ] **Step 2: Scaffold Tauri into a scratch directory**

The project root already contains `docs/` and `.git/`, and `create-tauri-app` refuses a non-empty target.

```bash
cd /tmp && rm -rf tauri-scaffold
npm create tauri-app@latest tauri-scaffold -- \
  --template svelte-ts --manager npm --identifier dev.tjs0.osdashboard --yes
```

- [ ] **Step 3: Move the scaffold into the repo**

```bash
cd /var/home/toby/os-dashboard
rsync -a --exclude node_modules /tmp/tauri-scaffold/ ./
rm -rf /tmp/tauri-scaffold
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard && npm install'
```

Verify: `ls src-tauri/Cargo.toml src/routes/+page.svelte` succeeds. (The current `svelte-ts`
template is SvelteKit-based, so there is no flat `src/App.svelte`.)

- [ ] **Step 4: Configure the window as a fullscreen dashboard**

In `src-tauri/tauri.conf.json`, replace the `app.windows` array with:

```json
"windows": [
  {
    "title": "OS Dashboard",
    "fullscreen": true,
    "decorations": false,
    "resizable": true,
    "width": 1920,
    "height": 1080
  }
]
```

- [ ] **Step 5: Add the dev launcher**

Create `run-dev.sh`:

```bash
#!/usr/bin/env bash
# Tauri dev server. WEBKIT_DISABLE_DMABUF_RENDERER is required on NVIDIA + Wayland,
# without it WebKitGTK paints a black window.
set -euo pipefail
export WEBKIT_DISABLE_DMABUF_RENDERER=1
exec npm run tauri dev
```

```bash
chmod +x run-dev.sh
```

- [ ] **Step 6: Add a smoke test proving the Rust test harness runs**

Create `src-tauri/src/error.rs`:

```rust
use std::fmt;

/// A provider failure. `Permanent` means stop polling this provider for the
/// rest of the session; `Transient` means retry with backoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    Permanent(String),
    Transient(String),
}

impl ProviderError {
    pub fn message(&self) -> &str {
        match self {
            ProviderError::Permanent(m) | ProviderError::Transient(m) => m,
        }
    }

    pub fn is_permanent(&self) -> bool {
        matches!(self, ProviderError::Permanent(_))
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message())
    }
}

impl std::error::Error for ProviderError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permanent_is_permanent_and_transient_is_not() {
        assert!(ProviderError::Permanent("no nvml".into()).is_permanent());
        assert!(!ProviderError::Transient("busy".into()).is_permanent());
    }

    #[test]
    fn message_is_readable_for_both_variants() {
        assert_eq!(ProviderError::Permanent("a".into()).message(), "a");
        assert_eq!(ProviderError::Transient("b".into()).message(), "b");
    }
}
```

Add to the top of `src-tauri/src/lib.rs` (the scaffold puts the app builder here; if your scaffold used `main.rs` only, add it there instead):

```rust
pub mod error;
```

- [ ] **Step 7: Run the Rust tests**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test'
```

Expected: PASS, 2 tests.

- [ ] **Step 8: Launch the app once to confirm the window opens**

```bash
./run-dev.sh
```

Expected: a fullscreen, undecorated window showing the default Tauri template. Close it.

- [ ] **Step 9: Write the README**

Create `README.md`:

```markdown
# OS Dashboard

Fullscreen system dashboard: clock, weather, CPU/RAM/GPU, media, audio, Discord voice.
Linux-first; Windows backends are stubbed behind the same provider traits.

## Building

Bazzite is an atomic image and cannot host the build dependencies, so builds run in a container:

    distrobox create --name os-dash --image registry.fedoraproject.org/fedora:44 --yes
    distrobox enter os-dash -- sudo dnf install -y webkit2gtk4.1-devel openssl-devel \
      curl wget file libappindicator-gtk3-devel librsvg2-devel gcc gcc-c++ make nodejs npm git
    distrobox enter os-dash -- bash -c 'curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y'
    distrobox enter os-dash -- bash -lc 'cd $PWD && npm install'

## Running

    ./run-dev.sh

`WEBKIT_DISABLE_DMABUF_RENDERER=1` is set by that script and is required — without it
WebKitGTK renders a black window on NVIDIA + Wayland.

## Tests

    distrobox enter os-dash -- bash -lc 'cd src-tauri && cargo test'
    npm test

## Configuration

`~/.config/os-dashboard/config.json` and `~/.config/os-dashboard/layout.json`.
Both are created with defaults on first run. See the design spec in
`docs/superpowers/specs/` for the schema.
```

- [ ] **Step 10: Commit**

```bash
git add -A
git commit -m "feat: scaffold Tauri shell, build container, and error type"
```

---

### Task 2: Config and layout loading

**Files:**
- Create: `src-tauri/src/config.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `ProviderError` (not directly; config has its own error type)
- Produces:
  - `Config { location: Location, units: Units, discord: DiscordConfig, intervals: HashMap<String, u64> }`
  - `Location { latitude: f64, longitude: f64 }`
  - `Units` enum: `Metric` | `Imperial`
  - `DiscordConfig { client_id: String, client_secret: String }`
  - `WidgetSlot { widget: String, x: u32, y: u32, w: u32, h: u32 }`
  - `Layout(Vec<WidgetSlot>)`
  - `Config::load_from(dir: &Path) -> Result<Config, ConfigError>`
  - `Layout::load_from(dir: &Path) -> Result<Layout, ConfigError>`
  - `ConfigError { Malformed { file: String, detail: String } }`

Both loaders write a defaults file when none exists, then return the defaults. They take a directory so tests can use a tempdir; `main.rs` supplies the real one.

- [ ] **Step 1: Add dependencies**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

Under a new `[dev-dependencies]` section:

```toml
tempfile = "3"
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/config.rs` containing only this test module for now:

```rust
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
        // The whole point of erroring instead of seeding: a typo in a
        // hand-edited file must not cost the user their config.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("config.json")).unwrap(),
            "{ not json",
            "a malformed config must never be overwritten with defaults",
        );
    }

    #[test]
    fn a_read_error_that_is_not_a_missing_file_is_reported_rather_than_seeded() {
        let dir = tempdir().unwrap();
        // A directory where a file is expected fails to read with something
        // other than NotFound, so it must not take the seed path.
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

        // Every branch asserts: running as root would make the read-only
        // directory writable, and that must fail loudly rather than pass.
        match result {
            Err(ConfigError::Io { file, .. }) => assert_eq!(file, "config.json"),
            Ok(_) => panic!(
                "a read-only config directory must not yield Ok — \
                 is this test running as root?"
            ),
            Err(other) => panic!("expected Io, got {other:?}"),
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
}
```

- [ ] **Step 3: Run the tests to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test config'
```

Expected: FAIL — `cannot find type Config in this scope` and similar.

- [ ] **Step 4: Write the implementation**

Prepend to `src-tauri/src/config.rs`, above the test module:

```rust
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
///
/// A malformed file is an error — it is never overwritten, because that would
/// destroy a user's hand-edited layout on a typo. Only a genuinely absent file
/// takes the seed path: any other read failure (permission denied, path is a
/// directory) is reported rather than papered over with defaults, and a failed
/// seed write is reported rather than returning a default the caller would
/// wrongly believe had been persisted.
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
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(dir).map_err(io_err)?;
            let text = serde_json::to_string_pretty(&default).map_err(|e| ConfigError::Io {
                file: name.to_string(),
                detail: e.to_string(),
            })?;
            std::fs::write(&path, text).map_err(io_err)?;
            Ok(default)
        }
        Err(e) => Err(io_err(e)),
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
```

- [ ] **Step 5: Register the module**

Add to `src-tauri/src/lib.rs`:

```rust
pub mod config;
```

- [ ] **Step 6: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test config'
```

Expected: PASS, 8 tests.

- [ ] **Step 7: Expose the layout to the frontend**

Create `src-tauri/src/commands.rs`:

```rust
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
```

Add to `src-tauri/src/lib.rs`:

```rust
pub mod commands;
```

and register the handler in the Tauri builder chain, before `.run(...)`:

```rust
.invoke_handler(tauri::generate_handler![commands::get_layout])
```

- [ ] **Step 8: Verify the whole crate still builds and tests pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test'
```

Expected: PASS, 10 tests (2 error + 8 config).

- [ ] **Step 9: Commit**

```bash
git add -A
git commit -m "feat: config and layout loading with defaults and get_layout command"
```

---

### Task 3: Grid renderer and clock widget

**Files:**
- Create: `src/lib/grid.ts`, `src/lib/registry.ts`, `src/lib/layout-source.ts`, `src/lib/grid.test.ts`, `src/lib/registry.test.ts`, `src/lib/layout-source.test.ts`, `src/lib/widgets/Clock.svelte`, `src/lib/widgets/Unavailable.svelte`
- Modify: `src/routes/+page.svelte`, `vite.config.js`
- Delete: `src/lib/smoke.test.ts` (Task 1's placeholder, superseded by these real tests)

**Widget pattern (established in Task 5, use it for every widget):** subscription and
cleanup live in `snapshotStore` from `$lib/snapshot-store.svelte`, not inline in each
component. A widget declares `const store = snapshotStore<XData>("key")` and branches on
`store.current` being null / `"unavailable"` / ok. Do not hand-roll `$state` +
`$effect` + `subscribeSnapshot` in a widget — that boilerplate was extracted precisely so
six widgets could not each drop the unsubscribe. If TypeScript will not narrow
`store.current` inside an event handler, hoist `const data = store.current.data` at the
top of the ok-branch rather than casting.

**SvelteKit note:** the scaffold produced by `create-tauri-app` is SvelteKit in SPA mode
(`adapter-static`, `export const ssr = false` in `src/routes/+layout.ts`). There is no
`src/App.svelte`; the root page is `src/routes/+page.svelte`. Use the `$lib` alias
(`$lib/grid`, `$lib/registry`, `$lib/snapshots`) rather than relative paths when importing
out of `src/lib/` — it resolves from anywhere and survives files moving between routes.

**Interfaces:**
- Consumes: `get_layout` command from Task 2, returning `WidgetSlot[]`
- Produces:
  - `type WidgetSlot = { widget: string; x: number; y: number; w: number; h: number }`
  - `slotStyle(slot: WidgetSlot): string` — returns a CSS `grid-area` declaration
  - `widgetRegistry: Record<string, Component>` and `resolveWidget(key: string)` returning the component or the `Unavailable` fallback

- [ ] **Step 1: Finish the test runner setup**

Task 1 already added `vitest` and the `"test": "vitest run"` script, and left a placeholder
at `src/lib/smoke.test.ts`. Two things remain: a DOM environment for the component import in
`registry.test.ts`, and removing the placeholder.

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard && npm install -D jsdom'
rm src/lib/smoke.test.ts
```

Add to `vite.config.js`, inside the object returned by `defineConfig`, as a sibling of
`plugins` and `server`:

```js
test: {
  environment: "jsdom",
},
```

- [ ] **Step 2: Write the failing tests**

Create `src/lib/grid.test.ts`:

```ts
import { describe, it, expect } from "vitest";
import { slotStyle } from "./grid";

describe("slotStyle", () => {
  it("converts a slot to a 1-indexed CSS grid-area", () => {
    expect(slotStyle({ widget: "clock", x: 0, y: 0, w: 4, h: 2 })).toBe(
      "grid-area: 1 / 1 / span 2 / span 4;",
    );
  });

  it("offsets non-zero positions correctly", () => {
    expect(slotStyle({ widget: "gpu", x: 8, y: 2, w: 4, h: 2 })).toBe(
      "grid-area: 3 / 9 / span 2 / span 4;",
    );
  });

  it("clamps zero-sized slots to one cell so they stay visible", () => {
    expect(slotStyle({ widget: "x", x: 0, y: 0, w: 0, h: 0 })).toBe(
      "grid-area: 1 / 1 / span 1 / span 1;",
    );
  });
});
```

Create `src/lib/registry.test.ts`:

```ts
import { describe, it, expect } from "vitest";
import { resolveWidget, widgetRegistry } from "./registry";
import Unavailable from "./widgets/Unavailable.svelte";

describe("resolveWidget", () => {
  it("returns the registered component for a known key", () => {
    expect(resolveWidget("clock")).toBe(widgetRegistry["clock"]);
  });

  it("falls back to Unavailable for an unknown key", () => {
    expect(resolveWidget("nonsense")).toBe(Unavailable);
  });
});
```

- [ ] **Step 3: Run the tests to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard && npm test'
```

Expected: FAIL — cannot resolve `./grid` and `./registry`.

- [ ] **Step 4: Write the implementation**

Create `src/lib/grid.ts`:

```ts
export type WidgetSlot = {
  widget: string;
  x: number;
  y: number;
  w: number;
  h: number;
};

/**
 * CSS grid is 1-indexed; layout.json is 0-indexed. A zero span would make the
 * widget invisible, so spans are clamped to at least one cell.
 */
export function slotStyle(slot: WidgetSlot): string {
  const row = slot.y + 1;
  const col = slot.x + 1;
  const h = Math.max(1, slot.h);
  const w = Math.max(1, slot.w);
  return `grid-area: ${row} / ${col} / span ${h} / span ${w};`;
}
```

Create `src/lib/widgets/Unavailable.svelte`:

```svelte
<script lang="ts">
  let { widget = "unknown", message = "" }: { widget?: string; message?: string } = $props();
</script>

<div class="unavailable">
  <span class="key">{widget}</span>
  <span class="msg">{message || "unavailable"}</span>
</div>

<style>
  .unavailable {
    display: flex;
    flex-direction: column;
    justify-content: center;
    height: 100%;
    opacity: 0.4;
  }
  .key { font-size: 0.8rem; text-transform: uppercase; }
  .msg { font-size: 0.9rem; }
</style>
```

Create `src/lib/widgets/Clock.svelte`:

```svelte
<script lang="ts">
  // The clock is rendered locally — it is not a provider and takes no snapshot.
  let now = $state(new Date());
  $effect(() => {
    const id = setInterval(() => (now = new Date()), 1000);
    return () => clearInterval(id);
  });
</script>

<div class="clock">
  <div class="time">{now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</div>
  <div class="date">{now.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}</div>
</div>

<style>
  .clock { display: flex; flex-direction: column; justify-content: center; height: 100%; }
  .time { font-size: 3.5rem; font-variant-numeric: tabular-nums; line-height: 1; }
  .date { opacity: 0.6; }
</style>
```

Create `src/lib/registry.ts`:

```ts
import type { Component } from "svelte";
import Clock from "./widgets/Clock.svelte";
import Unavailable from "./widgets/Unavailable.svelte";

/**
 * Widget key -> component. Adding a widget is one import and one entry here.
 * Later tasks append to this map; nothing else in the frontend needs to change.
 */
export const widgetRegistry: Record<string, Component<any>> = {
  clock: Clock,
};

export function resolveWidget(key: string): Component<any> {
  return widgetRegistry[key] ?? Unavailable;
}
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard && npm test'
```

Expected: PASS, 8 tests across 3 files.

- [ ] **Step 6: Render the grid**

The page component stays presentational: data access lives in `src/lib/layout-source.ts`,
which turns a rejected command into a value so the failure path is unit-testable without
mounting a component or adding a component-testing library.

Create `src/lib/layout-source.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";
import type { WidgetSlot } from "./grid";

export type LayoutResult =
  | { ok: true; slots: WidgetSlot[] }
  | { ok: false; error: string };

/**
 * Loads the grid layout from the Rust side, turning a rejected command into a
 * value rather than an exception. `invokeFn` is injected so tests can exercise
 * both outcomes without a Tauri host.
 */
export async function loadLayout(
  invokeFn: (cmd: string) => Promise<unknown> = (cmd) => invoke(cmd),
): Promise<LayoutResult> {
  try {
    return { ok: true, slots: (await invokeFn("get_layout")) as WidgetSlot[] };
  } catch (e) {
    return { ok: false, error: String(e) };
  }
}
```

Create `src/lib/layout-source.test.ts`:

```ts
import { describe, it, expect } from "vitest";
import { loadLayout } from "./layout-source";

describe("loadLayout", () => {
  it("returns the slots when the command resolves", async () => {
    const slots = [{ widget: "clock", x: 0, y: 0, w: 4, h: 2 }];
    const result = await loadLayout(async () => slots);
    expect(result).toEqual({ ok: true, slots });
  });

  it("reports a rejected command as an error instead of throwing", async () => {
    const result = await loadLayout(async () => {
      throw new Error("config.json is malformed: expected value at line 1");
    });
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toContain("malformed");
  });

  it("handles a non-Error rejection value", async () => {
    const result = await loadLayout(async () => {
      throw "plain string failure";
    });
    expect(result).toEqual({ ok: false, error: "plain string failure" });
  });
});
```

Then replace `src/routes/+page.svelte` entirely:

```svelte
<script lang="ts">
  import { slotStyle, type WidgetSlot } from "$lib/grid";
  import { resolveWidget } from "$lib/registry";
  import { loadLayout } from "$lib/layout-source";

  let slots = $state<WidgetSlot[]>([]);
  let loadError = $state<string | null>(null);

  $effect(() => {
    loadLayout().then((result) => {
      if (result.ok) slots = result.slots;
      else loadError = result.error;
    });
  });
</script>

<main class="grid">
  {#if loadError}
    <p class="error">{loadError}</p>
  {:else}
    <!-- Keyed with separators: "a" + 1 + 23 and "a" + 12 + 3 would collide. -->
    {#each slots as slot (`${slot.widget}-${slot.x}-${slot.y}`)}
      {@const Widget = resolveWidget(slot.widget)}
      <section class="cell" style={slotStyle(slot)}>
        <Widget widget={slot.widget} />
      </section>
    {/each}
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #101014;
    color: #e8e8ea;
    font-family: system-ui, sans-serif;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    grid-auto-rows: minmax(0, 1fr);
    gap: 0.75rem;
    padding: 0.75rem;
    height: 100vh;
    box-sizing: border-box;
  }
  .cell {
    background: #1a1a20;
    border-radius: 0.5rem;
    padding: 1rem;
    overflow: hidden;
  }
  .error { grid-column: 1 / -1; color: #ff8a8a; }
</style>
```

- [ ] **Step 7: Run the app and confirm the grid renders**

```bash
./run-dev.sh
```

Expected: a fullscreen dark grid. The clock cell shows a live ticking time; the other six cells show greyed "unavailable" placeholders, because only `clock` is registered so far. Close it.

- [ ] **Step 8: Commit**

```bash
git add -A
git commit -m "feat: config-driven grid renderer, widget registry, and clock widget"
```

---

### Task 4: Provider trait, backoff, and the event bus

**Files:**
- Create: `src-tauri/src/providers/mod.rs`, `src-tauri/src/backoff.rs`, `src-tauri/src/bus.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`

**Interfaces:**
- Consumes: `ProviderError` (Task 1)
- Produces:
  - `#[async_trait] trait Provider: Send { fn key(&self) -> &'static str; fn interval(&self) -> Duration; async fn poll(&mut self) -> Result<serde_json::Value, ProviderError>; }`
  - `Backoff::new()`, `Backoff::next_delay() -> Duration`, `Backoff::reset()`
  - `enum SnapshotEnvelope { Ok { data: Value }, Unavailable { message: String } }`, serialised with `{"status":"ok","data":…}` / `{"status":"unavailable","message":…}`
  - `trait Emitter: Send + Sync + 'static { fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope); }`
  - `spawn_provider_loop<E: Emitter>(provider: Box<dyn Provider>, emitter: Arc<E>) -> JoinHandle<()>`

The `Emitter` indirection exists so the bus can be tested without a running Tauri app.

- [ ] **Step 1: Add dependencies**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
async-trait = "0.1"
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync", "process"] }
```

Under `[dev-dependencies]`:

```toml
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync", "test-util"] }
```

- [ ] **Step 2: Write the failing backoff test**

Create `src-tauri/src/backoff.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn doubles_from_one_second_and_caps_at_sixty() {
        let mut b = Backoff::new();
        let secs: Vec<u64> = (0..9).map(|_| b.next_delay().as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[test]
    fn reset_returns_to_the_first_delay() {
        let mut b = Backoff::new();
        b.next_delay();
        b.next_delay();
        b.reset();
        assert_eq!(b.next_delay(), Duration::from_secs(1));
    }
}
```

- [ ] **Step 3: Run it to verify it fails**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test backoff'
```

Expected: FAIL — `cannot find type Backoff in this scope`.

- [ ] **Step 4: Implement backoff**

Prepend to `src-tauri/src/backoff.rs`:

```rust
use std::time::Duration;

const MAX_BACKOFF_SECS: u64 = 60;

/// Exponential retry delay for transiently-failing providers: 1, 2, 4 … 60 s.
#[derive(Debug, Clone)]
pub struct Backoff {
    next_secs: u64,
}

impl Backoff {
    pub fn new() -> Self {
        Backoff { next_secs: 1 }
    }

    pub fn next_delay(&mut self) -> Duration {
        let d = Duration::from_secs(self.next_secs);
        self.next_secs = (self.next_secs * 2).min(MAX_BACKOFF_SECS);
        d
    }

    pub fn reset(&mut self) {
        self.next_secs = 1;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}
```

- [ ] **Step 5: Run it to verify it passes**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test backoff'
```

Expected: PASS, 2 tests.

- [ ] **Step 6: Define the Provider trait**

Create `src-tauri/src/providers/mod.rs`:

```rust
use crate::error::ProviderError;
use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;

/// One data domain. Implementations own their OS handles and know nothing
/// about Tauri, the bus, or each other.
#[async_trait]
pub trait Provider: Send {
    /// Stable identifier, also the widget key and the event suffix.
    fn key(&self) -> &'static str;

    /// How often the bus should call `poll`.
    fn interval(&self) -> Duration;

    /// Produce the current snapshot, or explain why it cannot.
    async fn poll(&mut self) -> Result<Value, ProviderError>;
}
```

- [ ] **Step 7: Write the failing bus tests**

Create `src-tauri/src/bus.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ProviderError;
    use crate::providers::Provider;
    use async_trait::async_trait;
    use serde_json::{json, Value};
    use std::time::Duration;
    use tokio::sync::mpsc;

    struct RecordingEmitter {
        tx: mpsc::UnboundedSender<(String, SnapshotEnvelope)>,
    }

    impl Emitter for RecordingEmitter {
        fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope) {
            let _ = self.tx.send((key.to_string(), payload.clone()));
        }
    }

    /// Yields the scripted results in order, then repeats the last one.
    /// `poll` takes `&mut self`, so no interior mutability is needed.
    struct ScriptedProvider {
        results: Vec<Result<Value, ProviderError>>,
        index: usize,
    }

    impl ScriptedProvider {
        fn new(results: Vec<Result<Value, ProviderError>>) -> Self {
            ScriptedProvider { results, index: 0 }
        }
    }

    #[async_trait]
    impl Provider for ScriptedProvider {
        fn key(&self) -> &'static str {
            "test"
        }
        fn interval(&self) -> Duration {
            Duration::from_millis(10)
        }
        async fn poll(&mut self) -> Result<Value, ProviderError> {
            let r = self.results[self.index.min(self.results.len() - 1)].clone();
            self.index += 1;
            r
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_successful_poll_emits_an_ok_envelope() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![Ok(json!({"cpu": 12}))]));

        let handle = spawn_provider_loop(provider, emitter);
        let (key, envelope) = rx.recv().await.unwrap();
        handle.abort();

        assert_eq!(key, "test");
        assert_eq!(envelope, SnapshotEnvelope::Ok { data: json!({"cpu": 12}) });
    }

    #[tokio::test(start_paused = true)]
    async fn a_transient_failure_emits_unavailable_then_recovers() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![
            Err(ProviderError::Transient("busy".into())),
            Ok(json!({"cpu": 5})),
        ]));

        let handle = spawn_provider_loop(provider, emitter);
        let first = rx.recv().await.unwrap().1;
        let second = rx.recv().await.unwrap().1;
        handle.abort();

        assert_eq!(first, SnapshotEnvelope::Unavailable { message: "busy".into() });
        assert_eq!(second, SnapshotEnvelope::Ok { data: json!({"cpu": 5}) });
    }

    #[tokio::test(start_paused = true)]
    async fn a_permanent_failure_emits_once_and_stops_polling() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emitter = Arc::new(RecordingEmitter { tx });
        let provider = Box::new(ScriptedProvider::new(vec![Err(ProviderError::Permanent(
            "no nvml".into(),
        ))]));

        // Keep our own clone alive: the loop drops its Arc when it exits on the
        // permanent error, and if that were the last reference `tx` would drop
        // with it, closing the channel so the timeout below resolves instantly
        // with Ok(None) instead of elapsing — passing for the wrong reason.
        let handle = spawn_provider_loop(provider, Arc::clone(&emitter));
        let first = rx.recv().await.unwrap().1;
        assert_eq!(first, SnapshotEnvelope::Unavailable { message: "no nvml".into() });

        // The loop must have exited rather than emitting again.
        let second = tokio::time::timeout(Duration::from_millis(100), rx.recv()).await;
        assert!(second.is_err(), "permanent failure should stop the loop");
        handle.abort();
    }

    #[test]
    fn ok_envelope_serialises_with_a_status_tag() {
        let e = SnapshotEnvelope::Ok { data: json!({"a": 1}) };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            json!({"status": "ok", "data": {"a": 1}})
        );
    }

    #[test]
    fn unavailable_envelope_serialises_with_a_status_tag() {
        let e = SnapshotEnvelope::Unavailable { message: "gone".into() };
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            json!({"status": "unavailable", "message": "gone"})
        );
    }
}
```

- [ ] **Step 8: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test bus'
```

Expected: FAIL — `cannot find type SnapshotEnvelope`, `Emitter`, `spawn_provider_loop`.

- [ ] **Step 9: Implement the bus**

Prepend to `src-tauri/src/bus.rs`:

```rust
use crate::backoff::Backoff;
use crate::providers::Provider;
use serde::Serialize;
use serde_json::Value;
use std::sync::Arc;
use tokio::task::JoinHandle;

/// What the frontend receives on every `snapshot:<key>` event.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum SnapshotEnvelope {
    Ok { data: Value },
    Unavailable { message: String },
}

/// Indirection over Tauri's event emitter so the bus is testable headlessly.
pub trait Emitter: Send + Sync + 'static {
    fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope);
}

impl Emitter for tauri::AppHandle {
    fn emit_snapshot(&self, key: &str, payload: &SnapshotEnvelope) {
        use tauri::Emitter as _;
        if let Err(e) = self.emit(&format!("snapshot:{key}"), payload) {
            eprintln!("failed to emit snapshot for {key}: {e}");
        }
    }
}

/// Drives one provider forever: poll, emit, sleep. A transient error emits an
/// unavailable envelope and retries with backoff; a permanent error emits once
/// and ends the loop.
pub fn spawn_provider_loop<E: Emitter>(
    mut provider: Box<dyn Provider>,
    emitter: Arc<E>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let key = provider.key();
        let interval = provider.interval();
        let mut backoff = Backoff::new();

        loop {
            match provider.poll().await {
                Ok(data) => {
                    backoff.reset();
                    emitter.emit_snapshot(key, &SnapshotEnvelope::Ok { data });
                    tokio::time::sleep(interval).await;
                }
                Err(e) => {
                    emitter.emit_snapshot(
                        key,
                        &SnapshotEnvelope::Unavailable { message: e.message().to_string() },
                    );
                    if e.is_permanent() {
                        eprintln!("provider {key} disabled for this session: {e}");
                        return;
                    }
                    tokio::time::sleep(backoff.next_delay()).await;
                }
            }
        }
    })
}
```

- [ ] **Step 10: Register the modules**

Add to `src-tauri/src/lib.rs`:

```rust
pub mod backoff;
pub mod bus;
pub mod providers;
```

- [ ] **Step 11: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test'
```

Expected: PASS, 17 tests (2 error + 8 config + 2 backoff + 5 bus).

**Test-clock note for every later provider task:** `spawn_provider_loop` sleeps for the
provider interval and for the backoff delay, both real durations. Any async test that
drives the bus must use `#[tokio::test(start_paused = true)]` so tokio auto-advances the
clock when the runtime goes idle. Without it each transient-recovery test costs a real
second, and there are six more providers to come. `tokio`'s `test-util` dev-dependency
is already present for this.

- [ ] **Step 12: Write the failing mock-provider tests**

The spec requires a `--mock` mode so the frontend can be built and demoed with no
hardware, no Discord and no network. Create `src-tauri/src/providers/mock.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn a_mock_provider_reports_the_key_it_was_given() {
        let p = MockProvider::new("gpu", Duration::from_millis(100));
        assert_eq!(p.key(), "gpu");
    }

    #[tokio::test]
    async fn every_real_widget_key_has_synthetic_data() {
        for key in ["system", "gpu", "audio", "media", "weather", "discord"] {
            let mut p = MockProvider::new(key, Duration::from_millis(10));
            let v = p.poll().await.unwrap();
            assert!(v.is_object(), "{key} produced a non-object snapshot");
        }
    }

    #[tokio::test]
    async fn an_unknown_key_fails_permanently_rather_than_inventing_data() {
        let mut p = MockProvider::new("nonsense", Duration::from_millis(10));
        assert!(p.poll().await.unwrap_err().is_permanent());
    }

    #[tokio::test]
    async fn mock_values_change_between_polls_so_the_ui_visibly_updates() {
        let mut p = MockProvider::new("system", Duration::from_millis(10));
        let a = p.poll().await.unwrap();
        let b = p.poll().await.unwrap();
        assert_ne!(a["cpu_percent"], b["cpu_percent"]);
    }

    #[test]
    fn mock_mode_is_off_unless_the_flag_is_present() {
        assert!(!mock_mode_from(&["os-dashboard".into()]));
        assert!(mock_mode_from(&["os-dashboard".into(), "--mock".into()]));
    }
}
```

- [ ] **Step 13: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test mock'
```

Expected: FAIL — `cannot find type MockProvider in this scope`.

- [ ] **Step 14: Implement the mock provider**

Prepend to `src-tauri/src/providers/mock.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;

/// Synthetic snapshots for `--mock` mode. Every real widget key is covered so
/// the whole dashboard can be developed without hardware, Discord or network.
pub struct MockProvider {
    key: &'static str,
    interval: Duration,
    /// Incremented each poll so values visibly move in the UI.
    tick: u64,
}

impl MockProvider {
    pub fn new(key: &'static str, interval: Duration) -> Self {
        MockProvider { key, interval, tick: 0 }
    }
}

/// True when the process was started with `--mock`.
pub fn mock_mode_from(args: &[String]) -> bool {
    args.iter().any(|a| a == "--mock")
}

pub fn mock_mode() -> bool {
    mock_mode_from(&std::env::args().collect::<Vec<_>>())
}

pub const MOCK_KEYS: [&str; 6] = ["system", "gpu", "audio", "media", "weather", "discord"];

#[async_trait]
impl Provider for MockProvider {
    fn key(&self) -> &'static str {
        self.key
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        self.tick += 1;
        // Deterministic sawtooth, no RNG dependency.
        let wave = (self.tick % 100) as f64;

        let data = match self.key {
            "system" => json!({
                "cpu_percent": wave,
                "per_core": (0..16).map(|i| (wave + i as f64 * 4.0) % 100.0).collect::<Vec<f64>>(),
                "mem_used_bytes": 12_884_901_888u64,
                "mem_total_bytes": 34_359_738_368u64,
                "uptime_secs": 4_231 + self.tick,
            }),
            "gpu" => json!({
                "name": "NVIDIA GeForce RTX 4070 Ti SUPER (mock)",
                "gpu_percent": wave as u32,
                "mem_percent": (wave / 2.0) as u32,
                "vram_used_bytes": 6_442_450_944u64,
                "vram_total_bytes": 17_179_869_184u64,
                "temp_c": 52 + (self.tick % 10),
                "power_watts": 180.0 + wave,
            }),
            "audio" => json!({
                "volume": (wave / 100.0),
                "muted": false,
                "default_sink": "mock-speakers",
                "sinks": [
                    {"name": "mock-speakers", "description": "Speakers (mock)"},
                    {"name": "mock-headset", "description": "Headset (mock)"}
                ],
            }),
            "media" => json!({
                "player": "mock-player",
                "title": "Windowlicker",
                "artist": "Aphex Twin",
                "album": "Windowlicker",
                "art_url": "",
                "status": "Playing",
                "position_secs": wave,
                "length_secs": 100.0,
            }),
            "weather" => json!({
                "temp": 21.4,
                "feels_like": 20.9,
                "humidity": 63,
                "wind": 11.2,
                "code": 3,
                "label": "Overcast",
                "unit": "°C",
                "daily": [
                    {"date": "2026-08-01", "min": 14.2, "max": 23.1, "code": 3, "label": "Overcast"},
                    {"date": "2026-08-02", "min": 13.0, "max": 19.8, "code": 61, "label": "Slight rain"},
                    {"date": "2026-08-03", "min": 15.5, "max": 25.0, "code": 0, "label": "Clear sky"}
                ],
            }),
            "discord" => json!({
                "connected": true,
                "channel": "General (mock)",
                "self_mute": false,
                "self_deaf": false,
                "participants": [
                    {"id": "1", "name": "Toby", "avatar_url": "",
                     "speaking": self.tick % 4 < 2, "muted": false, "deafened": false},
                    {"id": "2", "name": "Someone Else", "avatar_url": "",
                     "speaking": self.tick % 4 >= 2, "muted": false, "deafened": false}
                ],
            }),
            other => {
                return Err(ProviderError::Permanent(format!("no mock data for key {other}")))
            }
        };

        Ok(data)
    }
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod mock;
```

- [ ] **Step 15: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test mock'
```

Expected: PASS, 5 tests.

- [ ] **Step 16: Add the frontend snapshot store**

Create `src/lib/snapshots.ts`:

```ts
import { listen } from "@tauri-apps/api/event";

export type Snapshot<T> =
  | { status: "ok"; data: T }
  | { status: "unavailable"; message: string };

/**
 * Subscribes to `snapshot:<key>` and invokes `onUpdate` with each envelope.
 * Returns an unlisten function for cleanup.
 */
export function subscribeSnapshot<T>(
  key: string,
  onUpdate: (s: Snapshot<T>) => void,
): Promise<() => void> {
  return listen<Snapshot<T>>(`snapshot:${key}`, (event) => onUpdate(event.payload));
}
```

- [ ] **Step 17: Commit**

```bash
git add -A
git commit -m "feat: Provider trait, backoff, snapshot event bus, and mock mode"
```

---

### Task 5: System provider and widget

**Files:**
- Create: `src-tauri/src/providers/system.rs`, `src/lib/widgets/System.svelte`
- Modify: `src-tauri/src/providers/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/registry.ts`

**Interfaces:**
- Consumes: `Provider`, `ProviderError`
- Produces: `SystemProvider::new(interval: Duration) -> SystemProvider`, emitting under key `"system"`. Snapshot shape:
  `{ "cpu_percent": f32, "per_core": [f32], "mem_used_bytes": u64, "mem_total_bytes": u64, "uptime_secs": u64 }`

`sysinfo` is cross-platform for everything here, so this provider has no `#[cfg]` blocks.

- [ ] **Step 1: Add the dependency**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
sysinfo = "0.39.6"
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/providers/system.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn poll_returns_all_expected_fields() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        let v = p.poll().await.unwrap();
        for field in [
            "cpu_percent",
            "per_core",
            "mem_used_bytes",
            "mem_total_bytes",
            "uptime_secs",
        ] {
            assert!(v.get(field).is_some(), "missing field {field}");
        }
    }

    #[tokio::test]
    async fn cpu_percent_is_within_zero_to_one_hundred() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        // The first sysinfo CPU reading is meaningless; poll twice.
        let _ = p.poll().await.unwrap();
        tokio::time::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL).await;
        let v = p.poll().await.unwrap();
        let cpu = v["cpu_percent"].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&cpu), "cpu_percent out of range: {cpu}");
    }

    #[tokio::test]
    async fn memory_is_reported_in_bytes_and_used_does_not_exceed_total() {
        let mut p = SystemProvider::new(Duration::from_secs(1));
        let v = p.poll().await.unwrap();
        let used = v["mem_used_bytes"].as_u64().unwrap();
        let total = v["mem_total_bytes"].as_u64().unwrap();
        // Bytes, not kilobytes: any real machine has more than 1 GiB.
        assert!(total > 1_000_000_000, "total looks like the wrong unit: {total}");
        assert!(used <= total);
    }

    #[test]
    fn key_and_interval_are_reported() {
        let p = SystemProvider::new(Duration::from_millis(500));
        assert_eq!(p.key(), "system");
        assert_eq!(p.interval(), Duration::from_millis(500));
    }
}
```

- [ ] **Step 3: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test system'
```

Expected: FAIL — `cannot find type SystemProvider in this scope`.

- [ ] **Step 4: Write the implementation**

Prepend to `src-tauri/src/providers/system.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde_json::{json, Value};
use std::time::Duration;
use sysinfo::System;

/// CPU, memory and uptime. `sysinfo` covers Linux and Windows identically,
/// so there is no platform split here.
pub struct SystemProvider {
    sys: System,
    interval: Duration,
}

impl SystemProvider {
    pub fn new(interval: Duration) -> Self {
        // The instance is kept across polls on purpose: CPU usage is computed
        // by comparing against the previous measurement.
        SystemProvider { sys: System::new_all(), interval }
    }
}

#[async_trait]
impl Provider for SystemProvider {
    fn key(&self) -> &'static str {
        "system"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let per_core: Vec<f32> = self.sys.cpus().iter().map(|c| c.cpu_usage()).collect();

        Ok(json!({
            "cpu_percent": self.sys.global_cpu_usage(),
            "per_core": per_core,
            "mem_used_bytes": self.sys.used_memory(),
            "mem_total_bytes": self.sys.total_memory(),
            "uptime_secs": System::uptime(),
        }))
    }
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod system;
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test system'
```

Expected: PASS, 4 tests.

- [ ] **Step 6: Start the bus in the app**

In `src-tauri/src/lib.rs`, inside the Tauri builder chain, add a `.setup()` closure before `.run(...)`:

```rust
.setup(|app| {
    use crate::bus::spawn_provider_loop;
    use crate::config::Config;
    use std::sync::Arc;
    use std::time::Duration;

    let cfg = Config::load_from(&crate::commands::config_dir()).unwrap_or_default();
    let handle = Arc::new(app.handle().clone());

    let interval_for = |key: &str, default_ms: u64| {
        Duration::from_millis(*cfg.intervals.get(key).unwrap_or(&default_ms))
    };

    // `--mock` replaces every provider with synthetic data, so the frontend can
    // be developed with no hardware, no Discord and no network.
    if crate::providers::mock::mock_mode() {
        for key in crate::providers::mock::MOCK_KEYS {
            spawn_provider_loop(
                Box::new(crate::providers::mock::MockProvider::new(
                    key,
                    Duration::from_millis(1000),
                )),
                handle.clone(),
            );
        }
        return Ok(());
    }

    spawn_provider_loop(
        Box::new(crate::providers::system::SystemProvider::new(interval_for("system", 1000))),
        handle.clone(),
    );

    Ok(())
})
```

`MOCK_KEYS` is `[&'static str; 6]`, which matches `MockProvider::new`'s `&'static str`
parameter. Every later task adds its real provider *below* the mock early-return, so
`--mock` keeps working as the app grows.

Note: `Config` does not derive `Default` via the derive macro — it has a hand-written `impl Default`, so `unwrap_or_default()` works. A malformed config falls back to defaults here rather than blocking startup; the error surfaces to the user through the layout load in `get_layout`.

- [ ] **Step 7: Add the widget**

Create `src/lib/widgets/System.svelte`:

```svelte
<script lang="ts">
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type SystemData = {
    cpu_percent: number;
    per_core: number[];
    mem_used_bytes: number;
    mem_total_bytes: number;
    uptime_secs: number;
  };

  const store = snapshotStore<SystemData>("system");

  const gib = (b: number) => (b / 1024 ** 3).toFixed(1);
</script>

{#if !store.current}
  <Unavailable widget="system" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="system" message={store.current.message} />
{:else}
  <div class="system">
    <div class="row"><span>CPU</span><b>{store.current.data.cpu_percent.toFixed(0)}%</b></div>
    <div class="row">
      <span>RAM</span>
      <b>{gib(store.current.data.mem_used_bytes)} / {gib(store.current.data.mem_total_bytes)} GiB</b>
    </div>
    <div class="cores">
      {#each store.current.data.per_core as core}
        <i class="core" style="height: {Math.max(2, core)}%"></i>
      {/each}
    </div>
  </div>
{/if}

<style>
  .system { display: flex; flex-direction: column; gap: 0.4rem; height: 100%; }
  .row { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
  .cores { display: flex; align-items: flex-end; gap: 2px; flex: 1; min-height: 0; }
  .core { flex: 1; background: #4a9eff; border-radius: 1px; }
</style>
```

- [ ] **Step 8: Register the widget**

In `src/lib/registry.ts`, add the import and the map entry:

```ts
import System from "./widgets/System.svelte";
```

```ts
export const widgetRegistry: Record<string, Component<any>> = {
  clock: Clock,
  system: System,
};
```

- [ ] **Step 9: Run the app and confirm live data**

```bash
./run-dev.sh
```

Expected: the `system` cell shows a CPU percentage that changes every second, a RAM figure matching `free -h`, and a bar per CPU core. Close it.

- [ ] **Step 10: Confirm mock mode works**

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri dev -- -- --mock
```

Expected: the `system` cell shows a CPU value sweeping 1 → 100 and a fixed 12/32 GiB
RAM figure — synthetic, not the real machine. Close it.

- [ ] **Step 11: Commit**

```bash
git add -A
git commit -m "feat: system provider and CPU/RAM widget, bus wired into the app"
```

---

### Task 6: GPU provider and widget

**Files:**
- Create: `src-tauri/src/providers/gpu.rs`, `src/lib/widgets/Gpu.svelte`
- Modify: `src-tauri/src/providers/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/registry.ts`

**Interfaces:**
- Consumes: `Provider`, `ProviderError`
- Produces: `GpuProvider::new(interval: Duration) -> GpuProvider`, key `"gpu"`. Snapshot shape:
  `{ "name": String, "gpu_percent": u32, "mem_percent": u32, "vram_used_bytes": u64, "vram_total_bytes": u64, "temp_c": u32, "power_watts": f64 }`

NVML is cross-platform for NVIDIA, so like `system` this needs no `#[cfg]`. Non-NVIDIA hardware yields `ProviderError::Permanent` and a permanently greyed widget — accepted for v1 per the spec.

**Lifetime note for the implementer:** `nvml_wrapper::Device` borrows from `Nvml`, so you cannot store both in the same struct without self-referential gymnastics. Store only `Nvml` and call `device_by_index(0)` on each poll — it is a cheap handle lookup, not a device open.

- [ ] **Step 1: Add the dependency**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
nvml-wrapper = "0.12.1"
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/providers/gpu.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn key_and_interval_are_reported() {
        let p = GpuProvider::new(Duration::from_millis(750));
        assert_eq!(p.key(), "gpu");
        assert_eq!(p.interval(), Duration::from_millis(750));
    }

    #[tokio::test]
    async fn poll_either_returns_a_full_snapshot_or_fails_permanently() {
        // This machine has an NVIDIA card, but the test must also pass on a
        // machine without one — the contract is "full snapshot or Permanent".
        let mut p = GpuProvider::new(Duration::from_secs(1));
        match p.poll().await {
            Ok(v) => {
                for field in [
                    "name",
                    "gpu_percent",
                    "mem_percent",
                    "vram_used_bytes",
                    "vram_total_bytes",
                    "temp_c",
                    "power_watts",
                ] {
                    assert!(v.get(field).is_some(), "missing field {field}");
                }
                assert!(v["gpu_percent"].as_u64().unwrap() <= 100);
                assert!(v["vram_used_bytes"].as_u64().unwrap() <= v["vram_total_bytes"].as_u64().unwrap());

                // A discrete GPU idles above 1 W and never draws 10 kW; catches
                // a missing /1000 conversion, which would land in the thousands.
                let w = v["power_watts"].as_f64().unwrap();
                assert!((1.0..1000.0).contains(&w), "power_watts looks unconverted: {w}");
            }
            Err(e) => assert!(e.is_permanent(), "absent GPU must be permanent, got {e:?}"),
        }
    }
}
```

- [ ] **Step 3: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test gpu'
```

Expected: FAIL — `cannot find type GpuProvider in this scope`.

- [ ] **Step 4: Write the implementation**

Prepend to `src-tauri/src/providers/gpu.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;
use nvml_wrapper::Nvml;
use serde_json::{json, Value};
use std::time::Duration;

/// NVIDIA GPU telemetry via NVML, which behaves identically on Linux and
/// Windows. Non-NVIDIA hardware fails permanently and the widget stays greyed.
pub struct GpuProvider {
    /// `None` once NVML has failed to initialise — we do not retry, since a
    /// missing driver will not appear mid-session.
    nvml: Option<Nvml>,
    interval: Duration,
}

impl GpuProvider {
    pub fn new(interval: Duration) -> Self {
        GpuProvider { nvml: Nvml::init().ok(), interval }
    }
}

#[async_trait]
impl Provider for GpuProvider {
    fn key(&self) -> &'static str {
        "gpu"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let nvml = self.nvml.as_ref().ok_or_else(|| {
            ProviderError::Permanent("NVML unavailable — no NVIDIA driver".into())
        })?;

        // Device borrows from Nvml, so it is fetched per poll rather than stored.
        let device = nvml
            .device_by_index(0)
            .map_err(|e| ProviderError::Permanent(format!("no NVIDIA device at index 0: {e}")))?;

        let util = device
            .utilization_rates()
            .map_err(|e| ProviderError::Transient(format!("utilization query failed: {e}")))?;
        let mem = device
            .memory_info()
            .map_err(|e| ProviderError::Transient(format!("memory query failed: {e}")))?;
        let temp = device
            .temperature(TemperatureSensor::Gpu)
            .map_err(|e| ProviderError::Transient(format!("temperature query failed: {e}")))?;
        let power_mw = device
            .power_usage()
            .map_err(|e| ProviderError::Transient(format!("power query failed: {e}")))?;
        let name = device.name().unwrap_or_else(|_| "NVIDIA GPU".to_string());

        Ok(json!({
            "name": name,
            "gpu_percent": util.gpu,
            "mem_percent": util.memory,
            "vram_used_bytes": mem.used,
            "vram_total_bytes": mem.total,
            "temp_c": temp,
            "power_watts": f64::from(power_mw) / 1000.0,
        }))
    }
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod gpu;
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test gpu'
```

Expected: PASS, 2 tests. If NVML fails to load inside the container, install the driver library there: `distrobox enter os-dash -- sudo dnf install -y libnvidia-ml`. The host driver is exposed into distrobox automatically; the container only needs the userspace library.

- [ ] **Step 6: Spawn the provider**

In the `.setup()` closure in `src-tauri/src/lib.rs`, after the system provider:

```rust
spawn_provider_loop(
    Box::new(crate::providers::gpu::GpuProvider::new(interval_for("gpu", 1000))),
    handle.clone(),
);
```

- [ ] **Step 7: Add the widget**

Create `src/lib/widgets/Gpu.svelte`:

```svelte
<script lang="ts">
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type GpuData = {
    name: string;
    gpu_percent: number;
    mem_percent: number;
    vram_used_bytes: number;
    vram_total_bytes: number;
    temp_c: number;
    power_watts: number;
  };

  const store = snapshotStore<GpuData>("gpu");

  const gib = (b: number) => (b / 1024 ** 3).toFixed(1);
</script>

{#if !store.current}
  <Unavailable widget="gpu" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="gpu" message={store.current.message} />
{:else}
  <div class="gpu">
    <div class="name">{store.current.data.name}</div>
    <div class="row"><span>Load</span><b>{store.current.data.gpu_percent}%</b></div>
    <div class="row">
      <span>VRAM</span>
      <b>{gib(store.current.data.vram_used_bytes)} / {gib(store.current.data.vram_total_bytes)} GiB</b>
    </div>
    <div class="row"><span>Temp</span><b>{store.current.data.temp_c}°C</b></div>
    <div class="row"><span>Power</span><b>{store.current.data.power_watts.toFixed(0)} W</b></div>
  </div>
{/if}

<style>
  .gpu { display: flex; flex-direction: column; gap: 0.3rem; height: 100%; }
  .name { opacity: 0.6; font-size: 0.85rem; }
  .row { display: flex; justify-content: space-between; font-variant-numeric: tabular-nums; }
</style>
```

- [ ] **Step 8: Register the widget**

In `src/lib/registry.ts`:

```ts
import Gpu from "./widgets/Gpu.svelte";
```

```ts
  gpu: Gpu,
```

- [ ] **Step 9: Run the app and cross-check against nvidia-smi**

```bash
./run-dev.sh
```

Expected: the `gpu` cell reads "NVIDIA GeForce RTX 4070 Ti SUPER" with live load, VRAM, temperature and wattage. Compare against `nvidia-smi` in another terminal — the temperature and VRAM figures should agree. Close it.

- [ ] **Step 10: Commit**

```bash
git add -A
git commit -m "feat: NVML GPU provider and widget"
```

---

### Task 7: Audio provider, volume commands, and widget

**Files:**
- Create: `src-tauri/src/providers/audio/mod.rs`, `src-tauri/src/providers/audio/linux.rs`, `src-tauri/src/providers/audio/windows.rs`, `src/lib/widgets/Audio.svelte`
- Modify: `src-tauri/src/providers/mod.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/registry.ts`

**Interfaces:**
- Consumes: `Provider`, `ProviderError`
- Produces:
  - `AudioProvider::new(interval: Duration)`, key `"audio"`. Snapshot shape:
    `{ "volume": f64 (0.0–1.0), "muted": bool, "default_sink": String, "sinks": [{ "name": String, "description": String }] }`
  - Free functions used by commands: `set_volume(level: f64) -> Result<(), ProviderError>`, `set_mute(muted: bool) -> Result<(), ProviderError>`, `set_sink(name: &str) -> Result<(), ProviderError>`
  - Pure parsers, tested directly: `parse_wpctl_volume(&str) -> Option<(f64, bool)>`, `parse_pactl_sinks(&str) -> Result<Vec<SinkInfo>, String>`
  - Tauri commands: `set_volume(level: f64)`, `set_mute(muted: bool)`, `set_sink(name: String)`

Linux shells out to `wpctl` and `pactl` per the spec's MVP trade. Both ship with Bazzite. Real output captured from this machine:

```
$ wpctl get-volume @DEFAULT_AUDIO_SINK@
Volume: 0.55
$ pactl get-default-sink
alsa_output.pci-0000_01_00.1.hdmi-stereo-extra1
```

- [ ] **Step 1: Write the failing parser tests**

Create `src-tauri/src/providers/audio/linux.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_an_unmuted_volume_line() {
        assert_eq!(parse_wpctl_volume("Volume: 0.55\n"), Some((0.55, false)));
    }

    #[test]
    fn parses_a_muted_volume_line() {
        assert_eq!(parse_wpctl_volume("Volume: 0.55 [MUTED]\n"), Some((0.55, true)));
    }

    #[test]
    fn parses_full_and_zero_volume() {
        assert_eq!(parse_wpctl_volume("Volume: 1.00"), Some((1.0, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00"), Some((0.0, false)));
    }

    #[test]
    fn rejects_unrecognised_output() {
        assert_eq!(parse_wpctl_volume("Node not found"), None);
        assert_eq!(parse_wpctl_volume(""), None);
    }

    #[test]
    fn parses_sinks_from_pactl_json() {
        // Trimmed capture of `pactl -f json list sinks` from the target machine.
        let json = r#"[
          {"index":252,"name":"alsa_output.pci-0000_01_00.1.hdmi-stereo-extra1",
           "description":"Speakers","mute":false,
           "volume":{"front-left":{"value":36045,"value_percent":"55%","db":"-15.58 dB"}}},
          {"index":253,"name":"alsa_output.usb-headset","description":"Headset","mute":true,
           "volume":{"front-left":{"value":65536,"value_percent":"100%","db":"0.00 dB"}}}
        ]"#;
        let sinks = parse_pactl_sinks(json).unwrap();
        assert_eq!(sinks.len(), 2);
        assert_eq!(sinks[0].name, "alsa_output.pci-0000_01_00.1.hdmi-stereo-extra1");
        assert_eq!(sinks[0].description, "Speakers");
        assert_eq!(sinks[1].description, "Headset");
    }

    #[test]
    fn malformed_sink_json_is_an_error_not_a_panic() {
        assert!(parse_pactl_sinks("{ not json").is_err());
    }

    #[test]
    fn empty_sink_list_parses_to_an_empty_vec() {
        assert_eq!(parse_pactl_sinks("[]").unwrap().len(), 0);
    }
}
```

- [ ] **Step 2: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test audio'
```

Expected: FAIL — `cannot find function parse_wpctl_volume`.

- [ ] **Step 3: Implement the Linux backend**

Prepend to `src-tauri/src/providers/audio/linux.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::audio::{AudioSnapshot, SinkInfo};
use serde::Deserialize;
use tokio::process::Command;

/// Parses `wpctl get-volume @DEFAULT_AUDIO_SINK@`, which prints
/// `Volume: 0.55` or `Volume: 0.55 [MUTED]`.
pub fn parse_wpctl_volume(out: &str) -> Option<(f64, bool)> {
    let line = out.lines().next()?.trim();
    let rest = line.strip_prefix("Volume:")?.trim();
    let muted = rest.contains("[MUTED]");
    let number = rest.split_whitespace().next()?;
    let volume = number.parse::<f64>().ok()?;
    Some((volume, muted))
}

#[derive(Deserialize)]
struct PactlSink {
    name: String,
    description: String,
}

/// Parses `pactl -f json list sinks`. Only name and description are needed;
/// serde ignores the rest of each object.
pub fn parse_pactl_sinks(json: &str) -> Result<Vec<SinkInfo>, String> {
    let raw: Vec<PactlSink> = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(raw
        .into_iter()
        .map(|s| SinkInfo { name: s.name, description: s.description })
        .collect())
}

async fn run(program: &str, args: &[&str]) -> Result<String, ProviderError> {
    let output = Command::new(program)
        .args(args)
        .output()
        .await
        .map_err(|e| ProviderError::Permanent(format!("{program} not found: {e}")))?;

    if !output.status.success() {
        return Err(ProviderError::Transient(format!(
            "{program} {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub async fn snapshot() -> Result<AudioSnapshot, ProviderError> {
    let volume_out = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).await?;
    let (volume, muted) = parse_wpctl_volume(&volume_out).ok_or_else(|| {
        ProviderError::Transient(format!("unrecognised wpctl output: {}", volume_out.trim()))
    })?;

    let sinks_out = run("pactl", &["-f", "json", "list", "sinks"]).await?;
    let sinks = parse_pactl_sinks(&sinks_out).map_err(ProviderError::Transient)?;

    let default_sink = run("pactl", &["get-default-sink"]).await?.trim().to_string();

    Ok(AudioSnapshot { volume, muted, default_sink, sinks })
}

pub async fn set_volume(level: f64) -> Result<(), ProviderError> {
    let clamped = level.clamp(0.0, 1.0);
    run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{clamped:.2}")]).await?;
    Ok(())
}

pub async fn set_mute(muted: bool) -> Result<(), ProviderError> {
    run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", if muted { "1" } else { "0" }]).await?;
    Ok(())
}

pub async fn set_sink(name: &str) -> Result<(), ProviderError> {
    run("pactl", &["set-default-sink", name]).await?;
    Ok(())
}
```

- [ ] **Step 4: Write the Windows stub**

Create `src-tauri/src/providers/audio/windows.rs`:

```rust
//! Windows audio backend. Not yet implemented — see the design spec.
//! The real implementation uses the `windows` crate: `IMMDeviceEnumerator`
//! to list endpoints, `IAudioEndpointVolume` for level and mute, and
//! `IPolicyConfig` to change the default output device.

use crate::error::ProviderError;
use crate::providers::audio::AudioSnapshot;

fn unimplemented_err() -> ProviderError {
    ProviderError::Permanent("audio control is not implemented on Windows yet".into())
}

pub async fn snapshot() -> Result<AudioSnapshot, ProviderError> {
    Err(unimplemented_err())
}

pub async fn set_volume(_level: f64) -> Result<(), ProviderError> {
    Err(unimplemented_err())
}

pub async fn set_mute(_muted: bool) -> Result<(), ProviderError> {
    Err(unimplemented_err())
}

pub async fn set_sink(_name: &str) -> Result<(), ProviderError> {
    Err(unimplemented_err())
}
```

- [ ] **Step 5: Write the platform-neutral module**

Create `src-tauri/src/providers/audio/mod.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as backend;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as backend;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SinkInfo {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioSnapshot {
    /// 0.0 – 1.0.
    pub volume: f64,
    pub muted: bool,
    pub default_sink: String,
    pub sinks: Vec<SinkInfo>,
}

pub struct AudioProvider {
    interval: Duration,
}

impl AudioProvider {
    pub fn new(interval: Duration) -> Self {
        AudioProvider { interval }
    }
}

#[async_trait]
impl Provider for AudioProvider {
    fn key(&self) -> &'static str {
        "audio"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let snap = backend::snapshot().await?;
        serde_json::to_value(snap)
            .map_err(|e| ProviderError::Transient(format!("serialisation failed: {e}")))
    }
}

pub async fn set_volume(level: f64) -> Result<(), ProviderError> {
    backend::set_volume(level).await
}

pub async fn set_mute(muted: bool) -> Result<(), ProviderError> {
    backend::set_mute(muted).await
}

pub async fn set_sink(name: &str) -> Result<(), ProviderError> {
    backend::set_sink(name).await
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod audio;
```

- [ ] **Step 6: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test audio'
```

Expected: PASS, 7 tests.

- [ ] **Step 7: Add an integration test against the real daemon**

Append to the `tests` module in `src-tauri/src/providers/audio/linux.rs`:

```rust
    /// Requires a running PipeWire session. Run with:
    ///   cargo test -- --ignored
    #[tokio::test]
    #[ignore]
    async fn snapshot_reads_the_live_pipewire_session() {
        let snap = snapshot().await.expect("PipeWire session required");
        assert!((0.0..=1.5).contains(&snap.volume));
        assert!(!snap.default_sink.is_empty());
        assert!(!snap.sinks.is_empty());
        assert!(snap.sinks.iter().any(|s| s.name == snap.default_sink));
    }
```

Run it on the host session, not in the container — distrobox shares `$XDG_RUNTIME_DIR`, so it works from either, but the host is the honest check:

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test audio -- --ignored'
```

Expected: PASS, 1 test.

- [ ] **Step 8: Add the write-path commands**

Append to `src-tauri/src/commands.rs`:

```rust
use crate::providers::audio;

#[tauri::command]
pub async fn set_volume(level: f64) -> Result<(), String> {
    audio::set_volume(level).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_mute(muted: bool) -> Result<(), String> {
    audio::set_mute(muted).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_sink(name: String) -> Result<(), String> {
    audio::set_sink(&name).await.map_err(|e| e.to_string())
}
```

Update the handler registration in `src-tauri/src/lib.rs`:

```rust
.invoke_handler(tauri::generate_handler![
    commands::get_layout,
    commands::set_volume,
    commands::set_mute,
    commands::set_sink
])
```

And spawn the provider in `.setup()`:

```rust
spawn_provider_loop(
    Box::new(crate::providers::audio::AudioProvider::new(interval_for("audio", 2000))),
    handle.clone(),
);
```

- [ ] **Step 9: Add the widget**

If TypeScript complains that `store.current.data` may not exist inside an event handler, it is
failing to carry the template's narrowing into the closure. Hoist `const d = store.current.data`
into a local inside the `{:else}` block and use `d` in the handlers. The same applies to
the Media and Discord widgets in later tasks.

Create `src/lib/widgets/Audio.svelte`:

```svelte
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type SinkInfo = { name: string; description: string };
  type AudioData = {
    volume: number;
    muted: boolean;
    default_sink: string;
    sinks: SinkInfo[];
  };

  const store = snapshotStore<AudioData>("audio");
  let actionError = $state<string | null>(null);

  function onVolume(e: Event) {
    const level = Number((e.target as HTMLInputElement).value) / 100;
    invoke("set_volume", { level }).catch((err) => (actionError = String(err)));
  }

  function toggleMute(current: boolean) {
    invoke("set_mute", { muted: !current }).catch((err) => (actionError = String(err)));
  }

  function chooseSink(e: Event) {
    const name = (e.target as HTMLSelectElement).value;
    invoke("set_sink", { name }).catch((err) => (actionError = String(err)));
  }
</script>

{#if !store.current}
  <Unavailable widget="audio" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="audio" message={store.current.message} />
{:else}
  <div class="audio">
    <div class="row">
      <button onclick={() => toggleMute(store.current.data.muted)}>
        {store.current.data.muted ? "🔇" : "🔊"}
      </button>
      <input
        type="range" min="0" max="100"
        value={Math.round(store.current.data.volume * 100)}
        oninput={onVolume}
      />
      <b>{Math.round(store.current.data.volume * 100)}%</b>
    </div>
    <select value={store.current.data.default_sink} onchange={chooseSink}>
      {#each store.current.data.sinks as sink}
        <option value={sink.name}>{sink.description}</option>
      {/each}
    </select>
    {#if actionError}<p class="err">{actionError}</p>{/if}
  </div>
{/if}

<style>
  .audio { display: flex; flex-direction: column; gap: 0.6rem; height: 100%; justify-content: center; }
  .row { display: flex; align-items: center; gap: 0.6rem; }
  input[type="range"] { flex: 1; }
  button { background: none; border: none; font-size: 1.3rem; cursor: pointer; }
  select { background: #26262e; color: inherit; border: none; border-radius: 0.3rem; padding: 0.3rem; }
  .err { color: #ff8a8a; font-size: 0.8rem; margin: 0; }
</style>
```

- [ ] **Step 10: Register the widget**

In `src/lib/registry.ts`:

```ts
import Audio from "./widgets/Audio.svelte";
```

```ts
  audio: Audio,
```

- [ ] **Step 11: Run the app and exercise the controls**

```bash
./run-dev.sh
```

Expected: the slider reflects the current system volume; dragging it changes the volume, and KDE's own volume OSD agrees. The mute button toggles. The dropdown lists "Speakers" and any other sinks, and selecting one changes the default output. Close it.

- [ ] **Step 12: Commit**

```bash
git add -A
git commit -m "feat: audio provider with volume, mute, and output switching"
```

---

### Task 8: Media provider and widget

**Files:**
- Create: `src-tauri/src/providers/media/mod.rs`, `src-tauri/src/providers/media/linux.rs`, `src-tauri/src/providers/media/windows.rs`, `src/lib/widgets/Media.svelte`
- Modify: `src-tauri/src/providers/mod.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/registry.ts`

**Interfaces:**
- Consumes: `Provider`, `ProviderError`
- Produces:
  - `MediaProvider::new(interval: Duration)`, key `"media"`. Snapshot shape:
    `{ "player": String, "title": String, "artist": String, "album": String, "art_url": String, "status": "Playing"|"Paused"|"Stopped", "position_secs": f64, "length_secs": f64 }`
  - `play_pause()`, `next()`, `previous()`, each `-> Result<(), ProviderError>`
  - Pure function: `metadata_to_fields(&HashMap<String, OwnedValue>) -> MediaFields`
  - Tauri commands: `media_play_pause()`, `media_next()`, `media_prev()`

Linux uses MPRIS over the session bus. `org.mpris.MediaPlayer2.vivaldi.instance2` is live on this machine; Spotify's Flatpak also publishes MPRIS.

- [ ] **Step 1: Add the dependency**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
[target.'cfg(target_os = "linux")'.dependencies]
zbus = { version = "5.18", default-features = false, features = ["tokio"] }
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/providers/media/linux.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    fn owned(v: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(v).unwrap()
    }

    #[test]
    fn extracts_title_artist_album_and_art() {
        let mut md = HashMap::new();
        md.insert("xesam:title".to_string(), owned(Value::from("Windowlicker")));
        md.insert("xesam:artist".to_string(), owned(Value::from(vec!["Aphex Twin"])));
        md.insert("xesam:album".to_string(), owned(Value::from("Windowlicker")));
        md.insert("mpris:artUrl".to_string(), owned(Value::from("file:///tmp/art.png")));
        md.insert("mpris:length".to_string(), owned(Value::from(363_000_000i64)));

        let f = metadata_to_fields(&md);
        assert_eq!(f.title, "Windowlicker");
        assert_eq!(f.artist, "Aphex Twin");
        assert_eq!(f.album, "Windowlicker");
        assert_eq!(f.art_url, "file:///tmp/art.png");
        assert_eq!(f.length_secs, 363.0);
    }

    #[test]
    fn joins_multiple_artists_with_a_comma() {
        let mut md = HashMap::new();
        md.insert("xesam:artist".to_string(), owned(Value::from(vec!["A", "B"])));
        assert_eq!(metadata_to_fields(&md).artist, "A, B");
    }

    #[test]
    fn missing_metadata_yields_empty_strings_and_zero_length() {
        let f = metadata_to_fields(&HashMap::new());
        assert_eq!(f.title, "");
        assert_eq!(f.artist, "");
        assert_eq!(f.album, "");
        assert_eq!(f.art_url, "");
        assert_eq!(f.length_secs, 0.0);
    }

    #[test]
    fn length_is_converted_from_microseconds() {
        let mut md = HashMap::new();
        md.insert("mpris:length".to_string(), owned(Value::from(1_500_000i64)));
        assert_eq!(metadata_to_fields(&md).length_secs, 1.5);
    }

    #[test]
    fn a_string_valued_artist_is_accepted_as_well_as_an_array() {
        // Some players publish xesam:artist as a plain string, against spec.
        let mut md = HashMap::new();
        md.insert("xesam:artist".to_string(), owned(Value::from("Solo Artist")));
        assert_eq!(metadata_to_fields(&md).artist, "Solo Artist");
    }
}
```

- [ ] **Step 3: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test media'
```

Expected: FAIL — `cannot find function metadata_to_fields`.

- [ ] **Step 4: Implement the Linux backend**

Prepend to `src-tauri/src/providers/media/linux.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::media::MediaSnapshot;
use std::collections::HashMap;
use zbus::zvariant::OwnedValue;
use zbus::{proxy, Connection};

#[proxy(
    interface = "org.mpris.MediaPlayer2.Player",
    default_path = "/org/mpris/MediaPlayer2"
)]
trait Player {
    #[zbus(property)]
    fn metadata(&self) -> zbus::Result<HashMap<String, OwnedValue>>;

    #[zbus(property)]
    fn playback_status(&self) -> zbus::Result<String>;

    #[zbus(property)]
    fn position(&self) -> zbus::Result<i64>;

    fn play_pause(&self) -> zbus::Result<()>;
    fn next(&self) -> zbus::Result<()>;
    fn previous(&self) -> zbus::Result<()>;
}

#[derive(Debug, Default, PartialEq)]
pub struct MediaFields {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    pub length_secs: f64,
}

fn as_string(v: &OwnedValue) -> Option<String> {
    <&str>::try_from(v).ok().map(|s| s.to_string())
}

/// Reads the MPRIS metadata dict into flat fields. Missing keys become empty
/// strings rather than errors — players omit fields freely.
pub fn metadata_to_fields(md: &HashMap<String, OwnedValue>) -> MediaFields {
    let artist = md
        .get("xesam:artist")
        .and_then(|v| {
            // Spec says array of strings; some players send a bare string.
            Vec::<String>::try_from(v.clone())
                .ok()
                .map(|list| list.join(", "))
                .or_else(|| as_string(v))
        })
        .unwrap_or_default();

    let length_secs = md
        .get("mpris:length")
        .and_then(|v| i64::try_from(v.clone()).ok())
        .map(|us| us as f64 / 1_000_000.0)
        .unwrap_or(0.0);

    MediaFields {
        title: md.get("xesam:title").and_then(as_string).unwrap_or_default(),
        artist,
        album: md.get("xesam:album").and_then(as_string).unwrap_or_default(),
        art_url: md.get("mpris:artUrl").and_then(as_string).unwrap_or_default(),
        length_secs,
    }
}

/// The first bus name under `org.mpris.MediaPlayer2.`, preferring one that is
/// actually playing over one that is merely open.
async fn active_player(conn: &Connection) -> Result<String, ProviderError> {
    let dbus = zbus::fdo::DBusProxy::new(conn)
        .await
        .map_err(|e| ProviderError::Transient(format!("cannot reach the session bus: {e}")))?;
    let names = dbus
        .list_names()
        .await
        .map_err(|e| ProviderError::Transient(format!("ListNames failed: {e}")))?;

    let candidates: Vec<String> = names
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
        .collect();

    if candidates.is_empty() {
        return Err(ProviderError::Transient("no MPRIS player is running".into()));
    }

    for name in &candidates {
        if let Ok(p) = PlayerProxy::builder(conn).destination(name.as_str())
            .map_err(|e| ProviderError::Transient(e.to_string()))?
            .build()
            .await
        {
            if p.playback_status().await.as_deref() == Ok("Playing") {
                return Ok(name.clone());
            }
        }
    }
    Ok(candidates[0].clone())
}

async fn with_player<T, F, Fut>(f: F) -> Result<T, ProviderError>
where
    F: FnOnce(PlayerProxy<'static>) -> Fut,
    Fut: std::future::Future<Output = Result<T, ProviderError>>,
{
    let conn = Connection::session()
        .await
        .map_err(|e| ProviderError::Transient(format!("no session bus: {e}")))?;
    let name = active_player(&conn).await?;
    let proxy = PlayerProxy::builder(&conn)
        .destination(name)
        .map_err(|e| ProviderError::Transient(e.to_string()))?
        .build()
        .await
        .map_err(|e| ProviderError::Transient(format!("cannot bind player: {e}")))?;
    f(proxy).await
}

pub async fn snapshot() -> Result<MediaSnapshot, ProviderError> {
    let conn = Connection::session()
        .await
        .map_err(|e| ProviderError::Transient(format!("no session bus: {e}")))?;
    let name = active_player(&conn).await?;
    let proxy = PlayerProxy::builder(&conn)
        .destination(name.clone())
        .map_err(|e| ProviderError::Transient(e.to_string()))?
        .build()
        .await
        .map_err(|e| ProviderError::Transient(format!("cannot bind player: {e}")))?;

    let md = proxy.metadata().await.unwrap_or_default();
    let fields = metadata_to_fields(&md);
    let status = proxy.playback_status().await.unwrap_or_else(|_| "Stopped".into());
    let position_secs = proxy.position().await.unwrap_or(0) as f64 / 1_000_000.0;

    Ok(MediaSnapshot {
        player: name.trim_start_matches("org.mpris.MediaPlayer2.").to_string(),
        title: fields.title,
        artist: fields.artist,
        album: fields.album,
        art_url: fields.art_url,
        status,
        position_secs,
        length_secs: fields.length_secs,
    })
}

pub async fn play_pause() -> Result<(), ProviderError> {
    with_player(|p| async move {
        p.play_pause().await.map_err(|e| ProviderError::Transient(e.to_string()))
    })
    .await
}

pub async fn next() -> Result<(), ProviderError> {
    with_player(|p| async move {
        p.next().await.map_err(|e| ProviderError::Transient(e.to_string()))
    })
    .await
}

pub async fn previous() -> Result<(), ProviderError> {
    with_player(|p| async move {
        p.previous().await.map_err(|e| ProviderError::Transient(e.to_string()))
    })
    .await
}
```

- [ ] **Step 5: Write the Windows stub**

Create `src-tauri/src/providers/media/windows.rs`:

```rust
//! Windows media backend. Not yet implemented — see the design spec.
//! The real implementation uses the `windows` crate:
//! `GlobalSystemMediaTransportControlsSessionManager::RequestAsync`, then
//! `GetCurrentSession` for metadata, playback info and transport commands.

use crate::error::ProviderError;
use crate::providers::media::MediaSnapshot;

fn unimplemented_err() -> ProviderError {
    ProviderError::Permanent("media control is not implemented on Windows yet".into())
}

pub async fn snapshot() -> Result<MediaSnapshot, ProviderError> {
    Err(unimplemented_err())
}

pub async fn play_pause() -> Result<(), ProviderError> {
    Err(unimplemented_err())
}

pub async fn next() -> Result<(), ProviderError> {
    Err(unimplemented_err())
}

pub async fn previous() -> Result<(), ProviderError> {
    Err(unimplemented_err())
}
```

- [ ] **Step 6: Write the platform-neutral module**

Create `src-tauri/src/providers/media/mod.rs`:

```rust
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as backend;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as backend;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaSnapshot {
    pub player: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: String,
    /// "Playing", "Paused" or "Stopped".
    pub status: String,
    pub position_secs: f64,
    pub length_secs: f64,
}

pub struct MediaProvider {
    interval: Duration,
}

impl MediaProvider {
    pub fn new(interval: Duration) -> Self {
        MediaProvider { interval }
    }
}

#[async_trait]
impl Provider for MediaProvider {
    fn key(&self) -> &'static str {
        "media"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let snap = backend::snapshot().await?;
        serde_json::to_value(snap)
            .map_err(|e| ProviderError::Transient(format!("serialisation failed: {e}")))
    }
}

pub async fn play_pause() -> Result<(), ProviderError> {
    backend::play_pause().await
}

pub async fn next() -> Result<(), ProviderError> {
    backend::next().await
}

pub async fn previous() -> Result<(), ProviderError> {
    backend::previous().await
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod media;
```

- [ ] **Step 7: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test media'
```

Expected: PASS, 5 tests.

- [ ] **Step 8: Add the commands and spawn the provider**

Append to `src-tauri/src/commands.rs`:

```rust
use crate::providers::media;

#[tauri::command]
pub async fn media_play_pause() -> Result<(), String> {
    media::play_pause().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn media_next() -> Result<(), String> {
    media::next().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn media_prev() -> Result<(), String> {
    media::previous().await.map_err(|e| e.to_string())
}
```

Extend the handler list in `src-tauri/src/lib.rs`:

```rust
.invoke_handler(tauri::generate_handler![
    commands::get_layout,
    commands::set_volume,
    commands::set_mute,
    commands::set_sink,
    commands::media_play_pause,
    commands::media_next,
    commands::media_prev
])
```

And in `.setup()`:

```rust
spawn_provider_loop(
    Box::new(crate::providers::media::MediaProvider::new(interval_for("media", 2000))),
    handle.clone(),
);
```

- [ ] **Step 9: Add the widget**

Create `src/lib/widgets/Media.svelte`:

```svelte
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type MediaData = {
    player: string;
    title: string;
    artist: string;
    album: string;
    art_url: string;
    status: string;
    position_secs: number;
    length_secs: number;
  };

  const store = snapshotStore<MediaData>("media");

  const progress = (d: MediaData) =>
    d.length_secs > 0 ? (d.position_secs / d.length_secs) * 100 : 0;
</script>

{#if !store.current}
  <Unavailable widget="media" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="media" message={store.current.message} />
{:else}
  <div class="media">
    <div class="top">
      {#if store.current.data.art_url}
        <img class="art" src={store.current.data.art_url} alt="" />
      {/if}
      <div class="meta">
        <div class="title">{store.current.data.title || "Nothing playing"}</div>
        <div class="artist">{store.current.data.artist}</div>
        <div class="player">{store.current.data.player}</div>
      </div>
    </div>
    <div class="bar"><i style="width: {progress(store.current.data)}%"></i></div>
    <div class="controls">
      <button onclick={() => invoke("media_prev")}>⏮</button>
      <button onclick={() => invoke("media_play_pause")}>
        {store.current.data.status === "Playing" ? "⏸" : "▶"}
      </button>
      <button onclick={() => invoke("media_next")}>⏭</button>
    </div>
  </div>
{/if}

<style>
  .media { display: flex; flex-direction: column; gap: 0.5rem; height: 100%; }
  .top { display: flex; gap: 0.7rem; align-items: center; min-height: 0; flex: 1; }
  .art { width: 3.5rem; height: 3.5rem; border-radius: 0.3rem; object-fit: cover; }
  .meta { min-width: 0; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { opacity: 0.7; font-size: 0.9rem; }
  .player { opacity: 0.4; font-size: 0.75rem; }
  .bar { height: 3px; background: #2c2c36; border-radius: 2px; overflow: hidden; }
  .bar i { display: block; height: 100%; background: #4a9eff; }
  .controls { display: flex; gap: 0.8rem; justify-content: center; }
  button { background: none; border: none; color: inherit; font-size: 1.1rem; cursor: pointer; }
</style>
```

- [ ] **Step 10: Register the widget**

In `src/lib/registry.ts`:

```ts
import Media from "./widgets/Media.svelte";
```

```ts
  media: Media,
```

- [ ] **Step 11: Run the app against a real player**

Start Spotify or play a video in Vivaldi, then:

```bash
./run-dev.sh
```

Expected: the `media` cell shows the track title and artist, the progress bar advances, and the play/pause and skip buttons control the player. Close it.

- [ ] **Step 12: Commit**

```bash
git add -A
git commit -m "feat: MPRIS media provider with transport controls"
```

---

### Task 9: Weather provider and widget

**Files:**
- Create: `src-tauri/src/providers/weather.rs`, `src/lib/widgets/Weather.svelte`
- Modify: `src-tauri/src/providers/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/registry.ts`

**Interfaces:**
- Consumes: `Provider`, `ProviderError`, `Config` (for `location` and `units`)
- Produces:
  - `WeatherProvider::new(location: Location, units: Units, interval: Duration)`, key `"weather"`. Snapshot shape:
    `{ "temp": f64, "feels_like": f64, "humidity": u32, "wind": f64, "code": u32, "label": String, "unit": String, "daily": [{ "date": String, "min": f64, "max": f64, "code": u32, "label": String }] }`
  - Pure functions: `wmo_label(code: u32) -> &'static str`, `parse_forecast(&str, Units) -> Result<WeatherSnapshot, String>`

Open-Meteo needs no API key.

- [ ] **Step 1: Add the dependency**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
reqwest = { version = "0.12", default-features = false, features = ["json", "rustls-tls"] }
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/providers/weather.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Units;

    /// Trimmed but structurally faithful Open-Meteo response.
    const SAMPLE: &str = r#"{
      "current": {
        "time": "2026-08-01T15:00",
        "temperature_2m": 21.4,
        "relative_humidity_2m": 63,
        "apparent_temperature": 20.9,
        "weather_code": 3,
        "wind_speed_10m": 11.2
      },
      "daily": {
        "time": ["2026-08-01", "2026-08-02", "2026-08-03"],
        "weather_code": [3, 61, 0],
        "temperature_2m_max": [23.1, 19.8, 25.0],
        "temperature_2m_min": [14.2, 13.0, 15.5]
      }
    }"#;

    #[test]
    fn parses_current_conditions() {
        let s = parse_forecast(SAMPLE, Units::Metric).unwrap();
        assert_eq!(s.temp, 21.4);
        assert_eq!(s.feels_like, 20.9);
        assert_eq!(s.humidity, 63);
        assert_eq!(s.wind, 11.2);
        assert_eq!(s.code, 3);
        assert_eq!(s.label, "Overcast");
    }

    #[test]
    fn parses_the_daily_forecast() {
        let s = parse_forecast(SAMPLE, Units::Metric).unwrap();
        assert_eq!(s.daily.len(), 3);
        assert_eq!(s.daily[0].date, "2026-08-01");
        assert_eq!(s.daily[1].max, 19.8);
        assert_eq!(s.daily[1].label, "Slight rain");
        assert_eq!(s.daily[2].label, "Clear sky");
    }

    #[test]
    fn unit_label_follows_the_configured_units() {
        assert_eq!(parse_forecast(SAMPLE, Units::Metric).unwrap().unit, "°C");
        assert_eq!(parse_forecast(SAMPLE, Units::Imperial).unwrap().unit, "°F");
    }

    #[test]
    fn malformed_json_is_an_error_not_a_panic() {
        assert!(parse_forecast("{ not json", Units::Metric).is_err());
    }

    #[test]
    fn a_daily_array_shorter_than_the_dates_does_not_panic() {
        let ragged = r#"{
          "current": {"time":"t","temperature_2m":1.0,"relative_humidity_2m":1,
                      "apparent_temperature":1.0,"weather_code":0,"wind_speed_10m":1.0},
          "daily": {"time":["a","b"],"weather_code":[0],
                    "temperature_2m_max":[1.0],"temperature_2m_min":[0.0]}
        }"#;
        let s = parse_forecast(ragged, Units::Metric).unwrap();
        assert_eq!(s.daily.len(), 1, "should stop at the shortest array");
    }

    #[test]
    fn wmo_codes_map_to_readable_labels() {
        assert_eq!(wmo_label(0), "Clear sky");
        assert_eq!(wmo_label(45), "Fog");
        assert_eq!(wmo_label(95), "Thunderstorm");
        assert_eq!(wmo_label(999), "Unknown");
    }
}
```

- [ ] **Step 3: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test weather'
```

Expected: FAIL — `cannot find function parse_forecast`.

- [ ] **Step 4: Write the implementation**

Prepend to `src-tauri/src/providers/weather.rs`:

```rust
use crate::config::{Location, Units};
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DailyEntry {
    pub date: String,
    pub min: f64,
    pub max: f64,
    pub code: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WeatherSnapshot {
    pub temp: f64,
    pub feels_like: f64,
    pub humidity: u32,
    pub wind: f64,
    pub code: u32,
    pub label: String,
    pub unit: String,
    pub daily: Vec<DailyEntry>,
}

#[derive(Deserialize)]
struct ApiCurrent {
    temperature_2m: f64,
    relative_humidity_2m: u32,
    apparent_temperature: f64,
    weather_code: u32,
    wind_speed_10m: f64,
}

#[derive(Deserialize)]
struct ApiDaily {
    time: Vec<String>,
    weather_code: Vec<u32>,
    temperature_2m_max: Vec<f64>,
    temperature_2m_min: Vec<f64>,
}

#[derive(Deserialize)]
struct ApiResponse {
    current: ApiCurrent,
    daily: ApiDaily,
}

/// WMO 4677 weather codes, as used by Open-Meteo.
pub fn wmo_label(code: u32) -> &'static str {
    match code {
        0 => "Clear sky",
        1 => "Mainly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 => "Slight rain",
        63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 | 73 | 75 => "Snow",
        77 => "Snow grains",
        80 | 81 | 82 => "Rain showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm with hail",
        _ => "Unknown",
    }
}

pub fn parse_forecast(body: &str, units: Units) -> Result<WeatherSnapshot, String> {
    let api: ApiResponse = serde_json::from_str(body).map_err(|e| e.to_string())?;

    // Arrays are parallel but a truncated response must not panic.
    let n = api
        .daily
        .time
        .len()
        .min(api.daily.weather_code.len())
        .min(api.daily.temperature_2m_max.len())
        .min(api.daily.temperature_2m_min.len());

    let daily = (0..n)
        .map(|i| DailyEntry {
            date: api.daily.time[i].clone(),
            min: api.daily.temperature_2m_min[i],
            max: api.daily.temperature_2m_max[i],
            code: api.daily.weather_code[i],
            label: wmo_label(api.daily.weather_code[i]).to_string(),
        })
        .collect();

    Ok(WeatherSnapshot {
        temp: api.current.temperature_2m,
        feels_like: api.current.apparent_temperature,
        humidity: api.current.relative_humidity_2m,
        wind: api.current.wind_speed_10m,
        code: api.current.weather_code,
        label: wmo_label(api.current.weather_code).to_string(),
        unit: match units {
            Units::Metric => "°C".to_string(),
            Units::Imperial => "°F".to_string(),
        },
        daily,
    })
}

pub struct WeatherProvider {
    location: Location,
    units: Units,
    interval: Duration,
    client: reqwest::Client,
}

impl WeatherProvider {
    pub fn new(location: Location, units: Units, interval: Duration) -> Self {
        WeatherProvider { location, units, interval, client: reqwest::Client::new() }
    }

    fn url(&self) -> String {
        let temp_unit = match self.units {
            Units::Metric => "celsius",
            Units::Imperial => "fahrenheit",
        };
        format!(
            "https://api.open-meteo.com/v1/forecast\
             ?latitude={lat}&longitude={lon}\
             &current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m\
             &daily=weather_code,temperature_2m_max,temperature_2m_min\
             &temperature_unit={temp_unit}&timezone=auto&forecast_days=3",
            lat = self.location.latitude,
            lon = self.location.longitude,
        )
    }
}

#[async_trait]
impl Provider for WeatherProvider {
    fn key(&self) -> &'static str {
        "weather"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let body = self
            .client
            .get(self.url())
            .send()
            .await
            .map_err(|e| ProviderError::Transient(format!("weather request failed: {e}")))?
            .text()
            .await
            .map_err(|e| ProviderError::Transient(format!("weather body unreadable: {e}")))?;

        let snap = parse_forecast(&body, self.units.clone())
            .map_err(|e| ProviderError::Transient(format!("weather parse failed: {e}")))?;

        serde_json::to_value(snap)
            .map_err(|e| ProviderError::Transient(format!("serialisation failed: {e}")))
    }
}
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod weather;
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test weather'
```

Expected: PASS, 6 tests.

- [ ] **Step 6: Add a live network test**

Append to the `tests` module in `src-tauri/src/providers/weather.rs`:

```rust
    /// Hits the real Open-Meteo API. Run with: cargo test -- --ignored
    #[tokio::test]
    #[ignore]
    async fn fetches_a_live_forecast() {
        use crate::config::Location;
        let mut p = WeatherProvider::new(
            Location { latitude: 51.5072, longitude: -0.1276 },
            Units::Metric,
            Duration::from_secs(600),
        );
        let v = p.poll().await.expect("network required");
        assert!(v["temp"].as_f64().is_some());
        assert_eq!(v["daily"].as_array().unwrap().len(), 3);
    }
```

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test weather -- --ignored'
```

Expected: PASS, 1 test.

- [ ] **Step 7: Spawn the provider**

In `.setup()` in `src-tauri/src/lib.rs`:

```rust
spawn_provider_loop(
    Box::new(crate::providers::weather::WeatherProvider::new(
        cfg.location.clone(),
        cfg.units.clone(),
        interval_for("weather", 600_000),
    )),
    handle.clone(),
);
```

`Units` needs `Clone` — it already derives it in Task 2.

- [ ] **Step 8: Add the widget**

Create `src/lib/widgets/Weather.svelte`:

```svelte
<script lang="ts">
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type DailyEntry = { date: string; min: number; max: number; code: number; label: string };
  type WeatherData = {
    temp: number;
    feels_like: number;
    humidity: number;
    wind: number;
    code: number;
    label: string;
    unit: string;
    daily: DailyEntry[];
  };

  const store = snapshotStore<WeatherData>("weather");

  const dayName = (iso: string) =>
    new Date(iso).toLocaleDateString([], { weekday: "short" });
</script>

{#if !store.current}
  <Unavailable widget="weather" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="weather" message={store.current.message} />
{:else}
  <div class="weather">
    <div class="now">
      <span class="temp">{store.current.data.temp.toFixed(0)}{store.current.data.unit}</span>
      <span class="label">{store.current.data.label}</span>
    </div>
    <div class="detail">
      feels {store.current.data.feels_like.toFixed(0)}{store.current.data.unit} · {store.current.data.humidity}% ·
      {store.current.data.wind.toFixed(0)} km/h
    </div>
    <div class="days">
      {#each store.current.data.daily as d}
        <div class="day">
          <span>{dayName(d.date)}</span>
          <b>{d.max.toFixed(0)}°</b>
          <span class="min">{d.min.toFixed(0)}°</span>
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .weather { display: flex; flex-direction: column; gap: 0.3rem; height: 100%; }
  .now { display: flex; align-items: baseline; gap: 0.6rem; }
  .temp { font-size: 2.2rem; font-variant-numeric: tabular-nums; }
  .label { opacity: 0.7; }
  .detail { font-size: 0.8rem; opacity: 0.5; }
  .days { display: flex; gap: 1rem; margin-top: auto; font-size: 0.85rem; }
  .day { display: flex; flex-direction: column; }
  .min { opacity: 0.5; }
</style>
```

- [ ] **Step 9: Register the widget**

In `src/lib/registry.ts`:

```ts
import Weather from "./widgets/Weather.svelte";
```

```ts
  weather: Weather,
```

- [ ] **Step 10: Run the app and sanity-check the reading**

```bash
./run-dev.sh
```

Expected: the `weather` cell shows a plausible current temperature for the configured coordinates and three forecast days. Edit `latitude`/`longitude` in `~/.config/os-dashboard/config.json` and restart to confirm the reading changes. Close it.

- [ ] **Step 11: Commit**

```bash
git add -A
git commit -m "feat: Open-Meteo weather provider and widget"
```

---

### Task 10: Discord IPC frame codec

**Files:**
- Create: `src-tauri/src/providers/discord/mod.rs`, `src-tauri/src/providers/discord/codec.rs`
- Modify: `src-tauri/src/providers/mod.rs`

**Interfaces:**
- Consumes: nothing
- Produces:
  - `enum Opcode { Handshake = 0, Frame = 1, Close = 2, Ping = 3, Pong = 4 }`, with `Opcode::from_u32(u32) -> Option<Opcode>`
  - `encode_frame(op: Opcode, payload: &serde_json::Value) -> Vec<u8>`
  - `decode_frame(buf: &[u8]) -> Result<Option<(Opcode, serde_json::Value, usize)>, CodecError>` — returns `Ok(None)` when the buffer holds an incomplete frame, otherwise the opcode, payload, and number of bytes consumed
  - `enum CodecError { UnknownOpcode(u32), BadPayload(String) }`

The Discord IPC wire format is a little-endian `u32` opcode, a little-endian `u32` payload length, then that many bytes of UTF-8 JSON. This is pure logic and is fully unit-tested before any socket code exists.

- [ ] **Step 1: Write the failing tests**

Create `src-tauri/src/providers/discord/codec.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodes_opcode_and_length_as_little_endian_u32s() {
        let bytes = encode_frame(Opcode::Handshake, &json!({"v": 1}));
        assert_eq!(&bytes[0..4], &[0, 0, 0, 0], "opcode 0");
        let len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert_eq!(len, bytes.len() - 8);
        assert_eq!(&bytes[8..], br#"{"v":1}"#);
    }

    #[test]
    fn round_trips_a_frame() {
        let payload = json!({"cmd": "AUTHENTICATE", "nonce": "abc"});
        let bytes = encode_frame(Opcode::Frame, &payload);
        let (op, decoded, consumed) = decode_frame(&bytes).unwrap().unwrap();
        assert_eq!(op, Opcode::Frame);
        assert_eq!(decoded, payload);
        assert_eq!(consumed, bytes.len());
    }

    #[test]
    fn returns_none_when_the_header_is_incomplete() {
        assert_eq!(decode_frame(&[0, 0, 0]).unwrap(), None);
    }

    #[test]
    fn returns_none_when_the_body_is_incomplete() {
        let bytes = encode_frame(Opcode::Frame, &json!({"a": 1}));
        assert_eq!(decode_frame(&bytes[..bytes.len() - 2]).unwrap(), None);
    }

    #[test]
    fn decodes_only_the_first_of_two_concatenated_frames() {
        let mut buf = encode_frame(Opcode::Frame, &json!({"n": 1}));
        let first_len = buf.len();
        buf.extend(encode_frame(Opcode::Frame, &json!({"n": 2})));

        let (_, payload, consumed) = decode_frame(&buf).unwrap().unwrap();
        assert_eq!(payload, json!({"n": 1}));
        assert_eq!(consumed, first_len);

        let (_, second, _) = decode_frame(&buf[consumed..]).unwrap().unwrap();
        assert_eq!(second, json!({"n": 2}));
    }

    #[test]
    fn an_unknown_opcode_is_an_error() {
        let mut bytes = encode_frame(Opcode::Frame, &json!({}));
        bytes[0..4].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(decode_frame(&bytes), Err(CodecError::UnknownOpcode(99)));
    }

    #[test]
    fn a_non_json_body_is_an_error() {
        let body = b"not json";
        let mut bytes = Vec::new();
        bytes.extend(1u32.to_le_bytes());
        bytes.extend((body.len() as u32).to_le_bytes());
        bytes.extend(body);
        assert!(matches!(decode_frame(&bytes), Err(CodecError::BadPayload(_))));
    }

    #[test]
    fn every_known_opcode_maps_back_from_its_number() {
        assert_eq!(Opcode::from_u32(0), Some(Opcode::Handshake));
        assert_eq!(Opcode::from_u32(1), Some(Opcode::Frame));
        assert_eq!(Opcode::from_u32(2), Some(Opcode::Close));
        assert_eq!(Opcode::from_u32(3), Some(Opcode::Ping));
        assert_eq!(Opcode::from_u32(4), Some(Opcode::Pong));
        assert_eq!(Opcode::from_u32(5), None);
    }
}
```

- [ ] **Step 2: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test discord'
```

Expected: FAIL — `cannot find type Opcode in this scope`.

- [ ] **Step 3: Write the implementation**

Prepend to `src-tauri/src/providers/discord/codec.rs`:

```rust
use serde_json::Value;

const HEADER_LEN: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    Handshake = 0,
    Frame = 1,
    Close = 2,
    Ping = 3,
    Pong = 4,
}

impl Opcode {
    pub fn from_u32(n: u32) -> Option<Opcode> {
        match n {
            0 => Some(Opcode::Handshake),
            1 => Some(Opcode::Frame),
            2 => Some(Opcode::Close),
            3 => Some(Opcode::Ping),
            4 => Some(Opcode::Pong),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    UnknownOpcode(u32),
    BadPayload(String),
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodecError::UnknownOpcode(n) => write!(f, "unknown Discord IPC opcode {n}"),
            CodecError::BadPayload(d) => write!(f, "bad Discord IPC payload: {d}"),
        }
    }
}

/// `[u32 LE opcode][u32 LE length][UTF-8 JSON body]`.
pub fn encode_frame(op: Opcode, payload: &Value) -> Vec<u8> {
    let body = payload.to_string().into_bytes();
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend((op as u32).to_le_bytes());
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// Decodes the first complete frame in `buf`. `Ok(None)` means "need more
/// bytes" — the caller keeps reading and retries with a longer buffer.
pub fn decode_frame(buf: &[u8]) -> Result<Option<(Opcode, Value, usize)>, CodecError> {
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }
    let op_raw = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;

    let op = Opcode::from_u32(op_raw).ok_or(CodecError::UnknownOpcode(op_raw))?;

    let end = HEADER_LEN + len;
    if buf.len() < end {
        return Ok(None);
    }

    let payload: Value = serde_json::from_slice(&buf[HEADER_LEN..end])
        .map_err(|e| CodecError::BadPayload(e.to_string()))?;

    Ok(Some((op, payload, end)))
}
```

- [ ] **Step 4: Create the module and register it**

Create `src-tauri/src/providers/discord/mod.rs`:

```rust
pub mod codec;
```

Add to `src-tauri/src/providers/mod.rs`:

```rust
pub mod discord;
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test discord'
```

Expected: PASS, 8 tests.

- [ ] **Step 6: Commit**

```bash
git add -A
git commit -m "feat: Discord IPC frame codec"
```

---

### Task 11: Discord connection, voice state, and widget

**Files:**
- Create: `src-tauri/src/providers/discord/conn.rs`, `src/lib/widgets/Discord.svelte`
- Modify: `src-tauri/src/providers/discord/mod.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src/lib/registry.ts`, `README.md`

**Interfaces:**
- Consumes: `codec::{Opcode, encode_frame, decode_frame}`, `DiscordConfig`, `Provider`, `ProviderError`
- Produces:
  - `DiscordProvider::new(cfg: DiscordConfig, interval: Duration)`, key `"discord"`. Snapshot shape:
    `{ "connected": bool, "channel": String, "self_mute": bool, "self_deaf": bool, "participants": [{ "id": String, "name": String, "avatar_url": String, "speaking": bool, "muted": bool, "deafened": bool }] }`
  - `set_self_mute(bool)`, `set_self_deaf(bool)`, each `-> Result<(), ProviderError>`
  - Pure functions: `socket_candidates(runtime_dir: &Path) -> Vec<PathBuf>`, `apply_event(state: &mut VoiceState, event: &Value)`
  - Tauri commands: `discord_toggle_mute()`, `discord_toggle_deafen()`

**How this provider works:** unlike the others it holds a persistent connection. A background task owns the socket, applies incoming events to a shared `Arc<Mutex<VoiceState>>`, and `poll()` simply clones the current state. This keeps the bus uniform while the data stays event-driven.

**Setup the user must do once**, documented in the README by this task:
1. Create an application at `https://discord.com/developers/applications`.
2. Add `http://localhost/` as an OAuth2 redirect URI.
3. Copy the Client ID and Client Secret into `~/.config/os-dashboard/config.json` under `discord`.
4. On first connection Discord shows an in-client authorisation prompt. The `rpc*` scopes are restricted in general, but an application's owner may authorise them for their own app.

- [ ] **Step 1: Add dependencies**

In `src-tauri/Cargo.toml` under `[dependencies]`:

```toml
uuid = { version = "1", features = ["v4"] }
```

Extend the existing tokio feature list to include `io-util` and `net`:

```toml
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync", "process", "io-util", "net"] }
```

- [ ] **Step 2: Write the failing tests**

Create `src-tauri/src/providers/discord/conn.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    #[test]
    fn socket_candidates_cover_the_plain_and_flatpak_paths() {
        let paths = socket_candidates(&PathBuf::from("/run/user/1001"));
        assert!(paths.contains(&PathBuf::from("/run/user/1001/discord-ipc-0")));
        assert!(paths.contains(&PathBuf::from(
            "/run/user/1001/app/com.discordapp.Discord/discord-ipc-0"
        )));
    }

    #[test]
    fn socket_candidates_cover_indices_zero_through_nine() {
        let paths = socket_candidates(&PathBuf::from("/run/user/1001"));
        assert!(paths.contains(&PathBuf::from("/run/user/1001/discord-ipc-9")));
        // Two directories times ten indices.
        assert_eq!(paths.len(), 20);
    }

    #[test]
    fn voice_channel_select_sets_the_channel_and_connected_flag() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_CHANNEL_SELECT", "data": {"channel_id": "42"}}),
        );
        assert!(s.connected);
        assert_eq!(s.channel_id.as_deref(), Some("42"));
    }

    #[test]
    fn a_null_channel_id_means_the_call_was_left() {
        let mut s = VoiceState { connected: true, channel_id: Some("42".into()), ..Default::default() };
        apply_event(&mut s, &json!({"evt": "VOICE_CHANNEL_SELECT", "data": {"channel_id": null}}));
        assert!(!s.connected);
        assert!(s.participants.is_empty());
    }

    #[test]
    fn voice_state_create_adds_a_participant() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_STATE_CREATE", "data": {
                "user": {"id": "7", "username": "toby", "avatar": "abc"},
                "nick": "Toby",
                "voice_state": {"mute": false, "deaf": false}
            }}),
        );
        assert_eq!(s.participants.len(), 1);
        assert_eq!(s.participants[0].id, "7");
        assert_eq!(s.participants[0].name, "Toby");
        assert_eq!(
            s.participants[0].avatar_url,
            "https://cdn.discordapp.com/avatars/7/abc.png?size=64"
        );
    }

    #[test]
    fn a_participant_without_a_nick_falls_back_to_the_username() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_STATE_CREATE", "data": {
                "user": {"id": "7", "username": "toby", "avatar": null},
                "voice_state": {"mute": false, "deaf": false}
            }}),
        );
        assert_eq!(s.participants[0].name, "toby");
        assert_eq!(s.participants[0].avatar_url, "");
    }

    #[test]
    fn voice_state_update_replaces_rather_than_duplicates() {
        let mut s = VoiceState::default();
        let create = json!({"evt": "VOICE_STATE_CREATE", "data": {
            "user": {"id": "7", "username": "toby", "avatar": null},
            "voice_state": {"mute": false, "deaf": false}
        }});
        apply_event(&mut s, &create);
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_STATE_UPDATE", "data": {
                "user": {"id": "7", "username": "toby", "avatar": null},
                "voice_state": {"mute": true, "deaf": false}
            }}),
        );
        assert_eq!(s.participants.len(), 1);
        assert!(s.participants[0].muted);
    }

    #[test]
    fn voice_state_delete_removes_the_participant() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_STATE_CREATE", "data": {
                "user": {"id": "7", "username": "toby", "avatar": null},
                "voice_state": {"mute": false, "deaf": false}
            }}),
        );
        apply_event(&mut s, &json!({"evt": "VOICE_STATE_DELETE", "data": {"user": {"id": "7"}}}));
        assert!(s.participants.is_empty());
    }

    #[test]
    fn speaking_start_and_stop_toggle_the_speaking_flag() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_STATE_CREATE", "data": {
                "user": {"id": "7", "username": "toby", "avatar": null},
                "voice_state": {"mute": false, "deaf": false}
            }}),
        );
        apply_event(&mut s, &json!({"evt": "SPEAKING_START", "data": {"user_id": "7"}}));
        assert!(s.participants[0].speaking);
        apply_event(&mut s, &json!({"evt": "SPEAKING_STOP", "data": {"user_id": "7"}}));
        assert!(!s.participants[0].speaking);
    }

    #[test]
    fn speaking_events_for_unknown_users_are_ignored() {
        let mut s = VoiceState::default();
        apply_event(&mut s, &json!({"evt": "SPEAKING_START", "data": {"user_id": "ghost"}}));
        assert!(s.participants.is_empty());
    }

    #[test]
    fn voice_settings_update_records_own_mute_and_deafen() {
        let mut s = VoiceState::default();
        apply_event(
            &mut s,
            &json!({"evt": "VOICE_SETTINGS_UPDATE", "data": {"mute": true, "deaf": false}}),
        );
        assert!(s.self_mute);
        assert!(!s.self_deaf);
    }

    #[test]
    fn unrecognised_events_leave_the_state_untouched() {
        let mut s = VoiceState::default();
        let before = s.clone();
        apply_event(&mut s, &json!({"evt": "SOMETHING_ELSE", "data": {}}));
        assert_eq!(s, before);
    }
}
```

- [ ] **Step 3: Run them to verify they fail**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test discord'
```

Expected: FAIL — `cannot find function socket_candidates`, `cannot find type VoiceState`.

- [ ] **Step 4: Implement the state machine and socket discovery**

Prepend to `src-tauri/src/providers/discord/conn.rs`:

```rust
use crate::config::DiscordConfig;
use crate::error::ProviderError;
use crate::providers::discord::codec::{decode_frame, encode_frame, Opcode};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Participant {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
    pub speaking: bool,
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VoiceState {
    pub connected: bool,
    #[serde(skip)]
    pub channel_id: Option<String>,
    pub channel: String,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub participants: Vec<Participant>,
}

/// Discord listens on `discord-ipc-0` through `discord-ipc-9`. The Flatpak
/// build puts its socket under `app/com.discordapp.Discord/` and usually
/// symlinks it to the top level, but the symlink can dangle when Discord is
/// closed, so both locations are probed.
pub fn socket_candidates(runtime_dir: &Path) -> Vec<PathBuf> {
    let dirs = [
        runtime_dir.to_path_buf(),
        runtime_dir.join("app/com.discordapp.Discord"),
    ];
    dirs.iter()
        .flat_map(|d| (0..10).map(move |i| d.join(format!("discord-ipc-{i}"))))
        .collect()
}

fn participant_from(data: &Value) -> Participant {
    let user = &data["user"];
    let id = user["id"].as_str().unwrap_or_default().to_string();
    let avatar_url = match user["avatar"].as_str() {
        Some(hash) if !id.is_empty() => {
            format!("https://cdn.discordapp.com/avatars/{id}/{hash}.png?size=64")
        }
        _ => String::new(),
    };
    Participant {
        name: data["nick"]
            .as_str()
            .filter(|n| !n.is_empty())
            .or_else(|| user["username"].as_str())
            .unwrap_or_default()
            .to_string(),
        id,
        avatar_url,
        speaking: false,
        muted: data["voice_state"]["mute"].as_bool().unwrap_or(false),
        deafened: data["voice_state"]["deaf"].as_bool().unwrap_or(false),
    }
}

/// Folds one RPC event into the voice state. Pure — this is where all the
/// protocol semantics live, and it is fully unit-tested.
pub fn apply_event(state: &mut VoiceState, event: &Value) {
    let data = &event["data"];
    match event["evt"].as_str().unwrap_or_default() {
        "VOICE_CHANNEL_SELECT" => match data["channel_id"].as_str() {
            Some(id) => {
                state.connected = true;
                state.channel_id = Some(id.to_string());
            }
            None => {
                state.connected = false;
                state.channel_id = None;
                state.channel.clear();
                state.participants.clear();
            }
        },
        "VOICE_STATE_CREATE" | "VOICE_STATE_UPDATE" => {
            let incoming = participant_from(data);
            match state.participants.iter_mut().find(|p| p.id == incoming.id) {
                // Preserve `speaking`: it arrives on a different event stream.
                Some(existing) => {
                    let speaking = existing.speaking;
                    *existing = incoming;
                    existing.speaking = speaking;
                }
                None => state.participants.push(incoming),
            }
        }
        "VOICE_STATE_DELETE" => {
            let id = data["user"]["id"].as_str().unwrap_or_default();
            state.participants.retain(|p| p.id != id);
        }
        "SPEAKING_START" | "SPEAKING_STOP" => {
            let speaking = event["evt"] == "SPEAKING_START";
            let id = data["user_id"].as_str().unwrap_or_default();
            if let Some(p) = state.participants.iter_mut().find(|p| p.id == id) {
                p.speaking = speaking;
            }
        }
        "VOICE_SETTINGS_UPDATE" => {
            state.self_mute = data["mute"].as_bool().unwrap_or(state.self_mute);
            state.self_deaf = data["deaf"].as_bool().unwrap_or(state.self_deaf);
        }
        _ => {}
    }
}
```

- [ ] **Step 5: Run the tests to verify they pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test discord'
```

Expected: PASS, 20 tests (8 codec + 12 conn).

- [ ] **Step 6: Commit the tested core before adding I/O**

```bash
git add -A
git commit -m "feat: Discord voice state machine and socket discovery"
```

- [ ] **Step 7: Add the connection driver**

Append to `src-tauri/src/providers/discord/conn.rs`, above the test module:

```rust
/// Owns the socket. All I/O lives here; the protocol semantics live in
/// `apply_event`, which is why this part has no unit tests of its own.
pub struct Connection {
    stream: UnixStream,
    buf: Vec<u8>,
}

impl Connection {
    pub async fn open() -> Result<Connection, ProviderError> {
        let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .map_err(|_| ProviderError::Permanent("XDG_RUNTIME_DIR is not set".into()))?;

        for path in socket_candidates(&runtime_dir) {
            if let Ok(stream) = UnixStream::connect(&path).await {
                return Ok(Connection { stream, buf: Vec::new() });
            }
        }
        Err(ProviderError::Transient("Discord is not running".into()))
    }

    async fn send(&mut self, op: Opcode, payload: &Value) -> Result<(), ProviderError> {
        self.stream
            .write_all(&encode_frame(op, payload))
            .await
            .map_err(|e| ProviderError::Transient(format!("write failed: {e}")))
    }

    /// Reads until one complete frame is available.
    async fn recv(&mut self) -> Result<Value, ProviderError> {
        loop {
            match decode_frame(&self.buf) {
                Ok(Some((op, payload, consumed))) => {
                    self.buf.drain(..consumed);
                    if op == Opcode::Close {
                        return Err(ProviderError::Transient(format!("Discord closed: {payload}")));
                    }
                    return Ok(payload);
                }
                Ok(None) => {
                    let mut chunk = [0u8; 4096];
                    let n = self
                        .stream
                        .read(&mut chunk)
                        .await
                        .map_err(|e| ProviderError::Transient(format!("read failed: {e}")))?;
                    if n == 0 {
                        return Err(ProviderError::Transient("Discord closed the socket".into()));
                    }
                    self.buf.extend_from_slice(&chunk[..n]);
                }
                Err(e) => return Err(ProviderError::Transient(e.to_string())),
            }
        }
    }

    async fn command(&mut self, cmd: &str, args: Value) -> Result<Value, ProviderError> {
        let nonce = uuid::Uuid::new_v4().to_string();
        self.send(Opcode::Frame, &json!({"cmd": cmd, "args": args, "nonce": nonce})).await?;
        // Events can interleave with the reply; skip until the nonce matches.
        loop {
            let msg = self.recv().await?;
            if msg["nonce"].as_str() == Some(nonce.as_str()) {
                if msg["evt"] == "ERROR" {
                    return Err(ProviderError::Transient(format!(
                        "{cmd} failed: {}",
                        msg["data"]["message"].as_str().unwrap_or("unknown error")
                    )));
                }
                return Ok(msg["data"].clone());
            }
        }
    }

    async fn subscribe(&mut self, evt: &str, args: Value) -> Result<(), ProviderError> {
        let nonce = uuid::Uuid::new_v4().to_string();
        self.send(
            Opcode::Frame,
            &json!({"cmd": "SUBSCRIBE", "evt": evt, "args": args, "nonce": nonce}),
        )
        .await
    }

    /// Handshake, then OAuth authorise/authenticate.
    pub async fn connect_and_authenticate(
        cfg: &DiscordConfig,
    ) -> Result<Connection, ProviderError> {
        if cfg.client_id.is_empty() || cfg.client_secret.is_empty() {
            return Err(ProviderError::Permanent(
                "discord.client_id and discord.client_secret are not set in config.json".into(),
            ));
        }

        let mut conn = Connection::open().await?;
        conn.send(Opcode::Handshake, &json!({"v": 1, "client_id": cfg.client_id})).await?;
        conn.recv().await?; // READY

        // Shows an approval prompt inside Discord the first time.
        let auth = conn
            .command(
                "AUTHORIZE",
                json!({
                    "client_id": cfg.client_id,
                    "scopes": ["rpc", "rpc.voice.read", "rpc.voice.write"]
                }),
            )
            .await?;
        let code = auth["code"]
            .as_str()
            .ok_or_else(|| ProviderError::Transient("AUTHORIZE returned no code".into()))?;

        let token = exchange_code_for_token(cfg, code).await?;
        conn.command("AUTHENTICATE", json!({"access_token": token})).await?;

        Ok(conn)
    }
}

async fn exchange_code_for_token(
    cfg: &DiscordConfig,
    code: &str,
) -> Result<String, ProviderError> {
    let res: Value = reqwest::Client::new()
        .post("https://discord.com/api/oauth2/token")
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", "http://localhost/"),
        ])
        .send()
        .await
        .map_err(|e| ProviderError::Transient(format!("token request failed: {e}")))?
        .json()
        .await
        .map_err(|e| ProviderError::Transient(format!("token response unreadable: {e}")))?;

    res["access_token"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| ProviderError::Permanent(format!("token exchange rejected: {res}")))
}

/// Background task: connect, seed the current channel, subscribe, then fold
/// every incoming event into the shared state until the socket dies.
pub async fn run_connection(
    cfg: DiscordConfig,
    shared: Arc<Mutex<Result<VoiceState, ProviderError>>>,
) {
    // Declared outside the loop, otherwise every reconnect resets the delay to
    // one second and a permanently-absent Discord is retried forever at 1 Hz.
    let mut backoff = crate::backoff::Backoff::new();

    loop {
        match Connection::connect_and_authenticate(&cfg).await {
            Ok(mut conn) => {
                backoff.reset();
                if let Err(e) = seed_and_subscribe(&mut conn, &shared).await {
                    *shared.lock().unwrap() = Err(e);
                    tokio::time::sleep(backoff.next_delay()).await;
                    continue;
                }
                loop {
                    match conn.recv().await {
                        Ok(msg) => {
                            let mut guard = shared.lock().unwrap();
                            let state = match &mut *guard {
                                Ok(s) => s,
                                Err(_) => {
                                    *guard = Ok(VoiceState::default());
                                    guard.as_mut().unwrap()
                                }
                            };
                            apply_event(state, &msg);
                        }
                        Err(e) => {
                            *shared.lock().unwrap() = Err(e);
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                let permanent = e.is_permanent();
                *shared.lock().unwrap() = Err(e);
                if permanent {
                    return;
                }
            }
        }
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

async fn seed_and_subscribe(
    conn: &mut Connection,
    shared: &Arc<Mutex<Result<VoiceState, ProviderError>>>,
) -> Result<(), ProviderError> {
    let mut state = VoiceState::default();

    let channel = conn.command("GET_SELECTED_VOICE_CHANNEL", json!({})).await?;
    if let Some(id) = channel["id"].as_str() {
        state.connected = true;
        state.channel_id = Some(id.to_string());
        state.channel = channel["name"].as_str().unwrap_or_default().to_string();
        // `unwrap_or(&vec![])` would not compile here — the temporary Vec is
        // dropped at the end of the expression while still borrowed.
        if let Some(voice_states) = channel["voice_states"].as_array() {
            for v in voice_states {
                state.participants.push(participant_from(v));
            }
        }
    }

    let settings = conn.command("GET_VOICE_SETTINGS", json!({})).await?;
    state.self_mute = settings["mute"].as_bool().unwrap_or(false);
    state.self_deaf = settings["deaf"].as_bool().unwrap_or(false);

    conn.subscribe("VOICE_CHANNEL_SELECT", json!({})).await?;
    conn.subscribe("VOICE_SETTINGS_UPDATE", json!({})).await?;
    if let Some(id) = &state.channel_id {
        for evt in ["VOICE_STATE_CREATE", "VOICE_STATE_UPDATE", "VOICE_STATE_DELETE",
                    "SPEAKING_START", "SPEAKING_STOP"] {
            conn.subscribe(evt, json!({"channel_id": id})).await?;
        }
    }

    *shared.lock().unwrap() = Ok(state);
    Ok(())
}

/// One-shot connection used by the write path. Cheap enough for a button press.
pub async fn set_voice_settings(cfg: &DiscordConfig, args: Value) -> Result<(), ProviderError> {
    let mut conn = Connection::connect_and_authenticate(cfg).await?;
    conn.command("SET_VOICE_SETTINGS", args).await?;
    Ok(())
}
```

- [ ] **Step 8: Write the provider**

Replace `src-tauri/src/providers/discord/mod.rs`:

```rust
pub mod codec;
pub mod conn;

use crate::config::DiscordConfig;
use crate::error::ProviderError;
use crate::providers::Provider;
use async_trait::async_trait;
use conn::VoiceState;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Unlike the polling providers this one holds a persistent connection: a
/// background task folds RPC events into shared state, and `poll` just reads
/// the latest value. That keeps the bus uniform while the data stays live.
pub struct DiscordProvider {
    shared: Arc<Mutex<Result<VoiceState, ProviderError>>>,
    interval: Duration,
}

impl DiscordProvider {
    pub fn new(cfg: DiscordConfig, interval: Duration) -> Self {
        let shared = Arc::new(Mutex::new(Err(ProviderError::Transient("connecting…".into()))));
        tokio::spawn(conn::run_connection(cfg, shared.clone()));
        DiscordProvider { shared, interval }
    }
}

#[async_trait]
impl Provider for DiscordProvider {
    fn key(&self) -> &'static str {
        "discord"
    }

    fn interval(&self) -> Duration {
        self.interval
    }

    async fn poll(&mut self) -> Result<Value, ProviderError> {
        let state = self.shared.lock().unwrap().clone()?;
        serde_json::to_value(state)
            .map_err(|e| ProviderError::Transient(format!("serialisation failed: {e}")))
    }
}

pub async fn set_self_mute(cfg: &DiscordConfig, muted: bool) -> Result<(), ProviderError> {
    conn::set_voice_settings(cfg, json!({"mute": muted})).await
}

pub async fn set_self_deaf(cfg: &DiscordConfig, deafened: bool) -> Result<(), ProviderError> {
    conn::set_voice_settings(cfg, json!({"deaf": deafened})).await
}
```

`VoiceState` must derive `Clone` for `poll` — it does, from Step 4. `ProviderError` must also be `Clone` for `.clone()?` on the `Result` — it derives `Clone` from Task 1.

- [ ] **Step 9: Verify the crate compiles and all tests still pass**

```bash
distrobox enter os-dash -- bash -lc 'cd /var/home/toby/os-dashboard/src-tauri && cargo test'
```

Expected: PASS. All previously passing tests plus the 20 Discord tests.

- [ ] **Step 10: Add the commands and spawn the provider**

Append to `src-tauri/src/commands.rs`:

```rust
use crate::config::Config;
use crate::providers::discord;

fn discord_config() -> Result<crate::config::DiscordConfig, String> {
    Config::load_from(&config_dir())
        .map(|c| c.discord)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn discord_toggle_mute(muted: bool) -> Result<(), String> {
    let cfg = discord_config()?;
    discord::set_self_mute(&cfg, muted).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn discord_toggle_deafen(deafened: bool) -> Result<(), String> {
    let cfg = discord_config()?;
    discord::set_self_deaf(&cfg, deafened).await.map_err(|e| e.to_string())
}
```

Extend the handler list in `src-tauri/src/lib.rs`:

```rust
.invoke_handler(tauri::generate_handler![
    commands::get_layout,
    commands::set_volume,
    commands::set_mute,
    commands::set_sink,
    commands::media_play_pause,
    commands::media_next,
    commands::media_prev,
    commands::discord_toggle_mute,
    commands::discord_toggle_deafen
])
```

And in `.setup()`:

```rust
spawn_provider_loop(
    Box::new(crate::providers::discord::DiscordProvider::new(
        cfg.discord.clone(),
        interval_for("discord", 500),
    )),
    handle.clone(),
);
```

- [ ] **Step 11: Add the widget**

Create `src/lib/widgets/Discord.svelte`:

```svelte
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { snapshotStore } from "$lib/snapshot-store.svelte";
  import Unavailable from "./Unavailable.svelte";

  type Participant = {
    id: string;
    name: string;
    avatar_url: string;
    speaking: boolean;
    muted: boolean;
    deafened: boolean;
  };
  type DiscordData = {
    connected: boolean;
    channel: string;
    self_mute: boolean;
    self_deaf: boolean;
    participants: Participant[];
  };

  const store = snapshotStore<DiscordData>("discord");
  let actionError = $state<string | null>(null);

  const act = (cmd: string, arg: Record<string, boolean>) =>
    invoke(cmd, arg).catch((e) => (actionError = String(e)));
</script>

{#if !store.current}
  <Unavailable widget="discord" message="waiting…" />
{:else if store.current.status === "unavailable"}
  <Unavailable widget="discord" message={store.current.message} />
{:else if !store.current.data.connected}
  <Unavailable widget="discord" message="not in a call" />
{:else}
  <div class="discord">
    <div class="head">
      <span class="channel">{store.current.data.channel}</span>
      <span class="actions">
        <button class:on={store.current.data.self_mute}
          onclick={() => act("discord_toggle_mute", { muted: !store.current.data.self_mute })}>
          {store.current.data.self_mute ? "🔇" : "🎤"}
        </button>
        <button class:on={store.current.data.self_deaf}
          onclick={() => act("discord_toggle_deafen", { deafened: !store.current.data.self_deaf })}>
          {store.current.data.self_deaf ? "🔕" : "🎧"}
        </button>
      </span>
    </div>
    <ul class="people">
      {#each store.current.data.participants as p (p.id)}
        <li class:speaking={p.speaking}>
          {#if p.avatar_url}<img src={p.avatar_url} alt="" />{/if}
          <span class="name">{p.name}</span>
          {#if p.muted}<span class="badge">muted</span>{/if}
          {#if p.deafened}<span class="badge">deaf</span>{/if}
        </li>
      {/each}
    </ul>
    {#if actionError}<p class="err">{actionError}</p>{/if}
  </div>
{/if}

<style>
  .discord { display: flex; flex-direction: column; gap: 0.5rem; height: 100%; }
  .head { display: flex; justify-content: space-between; align-items: center; }
  .channel { opacity: 0.7; font-size: 0.9rem; }
  .actions button { background: none; border: none; font-size: 1.1rem; cursor: pointer; opacity: 0.6; }
  .actions button.on { opacity: 1; }
  .people { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 0.5rem; }
  .people li {
    display: flex; align-items: center; gap: 0.4rem;
    padding: 0.25rem 0.5rem; border-radius: 1rem;
    background: #24242c; border: 2px solid transparent;
  }
  .people li.speaking { border-color: #3ba55d; }
  .people img { width: 1.5rem; height: 1.5rem; border-radius: 50%; }
  .name { font-size: 0.85rem; }
  .badge { font-size: 0.65rem; opacity: 0.5; text-transform: uppercase; }
  .err { color: #ff8a8a; font-size: 0.8rem; margin: 0; }
</style>
```

- [ ] **Step 12: Register the widget**

In `src/lib/registry.ts`:

```ts
import Discord from "./widgets/Discord.svelte";
```

```ts
  discord: Discord,
```

- [ ] **Step 13: Document the Discord setup**

Append to `README.md`:

```markdown
## Discord setup

The Discord widget talks to the local Discord client over its official RPC socket,
which requires an application you own:

1. Create an application at <https://discord.com/developers/applications>.
2. Under OAuth2, add `http://localhost/` as a redirect URI.
3. Copy the Client ID and Client Secret into `~/.config/os-dashboard/config.json`:

       "discord": { "client_id": "…", "client_secret": "…" }

4. Start Discord, then start the dashboard. Discord shows an authorisation prompt
   the first time. The `rpc` scopes are restricted in general, but an application's
   owner can authorise them for their own app.

If Discord is closed the widget reads "Discord is not running" and reconnects
automatically when it starts.
```

- [ ] **Step 14: Verify against a live call**

Join a Discord voice channel with at least one other person, then:

```bash
./run-dev.sh
```

Expected: the `discord` cell shows the channel name and a pill per participant. A green border appears around whoever is speaking, within a fraction of a second. The mic and headphone buttons toggle your own mute and deafen, and Discord's own UI agrees. Leave the call — the cell changes to "not in a call". Close Discord — it changes to "Discord is not running". Reopen Discord and it recovers without restarting the dashboard.

- [ ] **Step 15: Commit**

```bash
git add -A
git commit -m "feat: Discord voice provider with roster, speaking, and self mute/deafen"
```

---

## Verification

After Task 11 the dashboard is feature-complete for v1. Confirm the whole thing:

- [ ] `distrobox enter os-dash -- bash -lc 'cd src-tauri && cargo test'` — all unit tests pass
- [ ] `distrobox enter os-dash -- bash -lc 'cd src-tauri && cargo test -- --ignored'` — live PipeWire and Open-Meteo tests pass
- [ ] `npm test` — frontend tests pass
- [ ] `./run-dev.sh` shows all seven widgets with live data
- [ ] `WEBKIT_DISABLE_DMABUF_RENDERER=1 npm run tauri dev -- -- --mock` shows all seven
      widgets with synthetic data, with Discord closed and no network
- [ ] Editing `~/.config/os-dashboard/layout.json` and restarting rearranges the grid
- [ ] Closing Discord and Spotify greys only their widgets; everything else keeps updating

## Out of scope for v1

Per the design spec: drag-and-drop layout editing, non-NVIDIA GPUs, per-app volume, microphone
control, remote display, and theming. The Windows backends for `audio` and `media` are stubs that
return a permanent error; `system`, `gpu` and `weather` are already cross-platform.
