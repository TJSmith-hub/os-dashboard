# OS Dashboard — Design

Date: 2026-08-01
Status: approved

## Purpose

A glanceable system dashboard that shows — and controls
— the state of the machine it runs on: time, weather, CPU/RAM/GPU load, currently playing media,
audio volume and output device, and the current Discord voice call.

Runs on Linux and Windows from one codebase. Linux is built and tested first; Windows backends are
designed in from the start but filled in later.

## Revision, 2026-08-01

Originally specced as a fullscreen kiosk on a spare monitor. Changed to an ordinary
decorated, resizable window (1280x800) after seeing it run — the owner wanted to move it
around. Nothing else in the design depends on the window mode; the grid fills whatever
size it is given.

## Constraints and context

- Development machine: Bazzite (Fedora 44 atomic, KDE Kinoite, Wayland), NVIDIA RTX 4070 Ti SUPER.
- Bazzite is an immutable image — build dependencies cannot be installed on the host.
- Discord and Spotify are installed as Flatpaks. Discord already exposes its IPC socket at the
  standard `$XDG_RUNTIME_DIR/discord-ipc-0` path; Spotify publishes MPRIS on the session bus.
- Priority is a minimum functioning product. Visual polish is explicitly deferred.
- The layout must be a modular grid so widgets can be rearranged without code changes.

## Stack

**Tauri** — Rust core, web frontend (Svelte + plain CSS grid).

Chosen because the risky half of this project is OS integration, and Rust has strong, maintained,
cross-platform crates for every domain involved (`sysinfo`, `nvml-wrapper`, `zbus`, `windows-rs`),
while the web layer gives a cheap flexible visual surface. Electron was rejected because its
Windows media/audio bindings (NodeRT) are unmaintained and would require a native addon anyway.
Pure-Rust GUI (egui/iced/slint) was rejected because hand-building the visual layer is several
times the work for no benefit here.

Frontend framework is Svelte: no virtual DOM overhead for a dashboard that re-renders at 1 Hz, and
minimal ceremony per widget.

## Architecture

Three layers in the Rust core, plus a dumb-renderer frontend.

```
┌─────────────────────────────────────────────────────┐
│ Frontend (Svelte)                                   │
│   layout.json → grid → widget components            │
│   subscribes to snapshot:* events                   │
│   invokes commands for the write path               │
└───────────────▲──────────────────────┬──────────────┘
                │ Tauri events         │ Tauri commands
┌───────────────┴──────────────────────▼──────────────┐
│ bus/          — poll scheduler, event emitter       │
│ commands/     — write-path #[command] handlers      │
├─────────────────────────────────────────────────────┤
│ providers/    — one module per domain, trait-backed │
│   system  gpu  media  audio  discord  weather       │
└─────────────────────────────────────────────────────┘
```

### Providers

Each provider is a trait with a platform-specific implementation selected by `#[cfg(target_os)]`.
Each exposes a `poll() -> Result<Snapshot>` and, where applicable, command methods.

| Provider  | Data | Linux impl | Windows impl |
|-----------|------|------------|--------------|
| `system`  | CPU % total + per-core, RAM used/total, uptime | `sysinfo` | `sysinfo` (same code) |
| `gpu`     | Utilisation %, VRAM used/total, temp, power draw, clocks | `nvml-wrapper` | `nvml-wrapper` (same code) |
| `media`   | Title, artist, album, art, position, duration, play state | MPRIS over `zbus` | `windows-rs` GSMTC |
| `audio`   | Master volume, mute, active sink, available sinks | shell out to `wpctl` | `windows-rs` CoreAudio |
| `discord` | Voice channel name, participant roster, speaking state, own mute/deafen | Unix socket IPC | named-pipe IPC (same protocol) |
| `weather` | Current conditions + short forecast | Open-Meteo HTTP | same (no cfg) |

The clock is not a provider. The frontend renders local time itself.

Notes on specific providers:

- **gpu** targets NVIDIA via NVML only. Non-NVIDIA hardware yields a provider error and a disabled
  widget — acceptable for v1 given the target machine. AMD (`amdgpu` sysfs / ROCm) is a later
  addition behind the same trait.
- **audio** on Linux shells out to `wpctl` rather than binding PipeWire natively. This is a
  deliberate MVP trade: far less code, and `wpctl` ships with Bazzite. It is a known point to
  revisit if latency or robustness disappoints.
- **discord** speaks the same length-prefixed JSON RPC protocol on both platforms; only the
  transport differs. The socket scan must check both `$XDG_RUNTIME_DIR/discord-ipc-{0..9}` and
  `$XDG_RUNTIME_DIR/app/com.discordapp.Discord/discord-ipc-{0..9}` to cover Flatpak layouts.
  Requires a self-registered Discord application; its client ID goes in config. Scopes: `rpc`,
  `rpc.voice.read`, `rpc.voice.write`. These are restricted scopes in general, but an application's
  owner may authorise them for their own app.
- **weather** uses Open-Meteo, which needs no API key. Location is fixed lat/lon from config.

### Bus

A scheduler owns each provider and polls it on its own interval, emitting a Tauri event carrying a
typed JSON payload:

| Provider | Cadence |
|----------|---------|
| system, gpu | 1 s poll |
| media | 2 s poll (Linux also subscribes to MPRIS `PropertiesChanged`) |
| audio | event-driven where available, otherwise 2 s poll |
| discord | event-driven — RPC subscriptions, no polling |
| weather | 10 min poll |

Events are named `snapshot:<provider>`. The frontend subscribes; there is no request/response read
path.

### Commands

The write path uses Tauri `#[command]` handlers, one per action:

- `set_volume(level: f32)`, `set_mute(bool)`, `set_sink(id: String)`
- `media_play_pause()`, `media_next()`, `media_prev()`
- `discord_toggle_mute()`, `discord_toggle_deafen()`

Commands return `Result`; a failure surfaces as a transient error state on the widget and does not
affect the rest of the app.

## Failure isolation

This is the load-bearing property of the design. Six independent OS integrations, several of which
depend on software that may not be running (Discord closed, PipeWire restarting, no NVIDIA driver,
no network for weather).

Rules:

1. A provider that errors marks its widget **unavailable**; the app and all other widgets continue.
2. Failed providers retry with exponential backoff, capped at 60 s.
3. Provider construction failures (e.g. NVML absent) disable that provider permanently for the
   session and log once, rather than retrying forever.
4. No provider error may panic the Rust core.

## Modular grid layout

`layout.json` in the app config directory is the source of truth for arrangement:

```json
[
  { "widget": "clock",   "x": 0, "y": 0, "w": 4, "h": 2 },
  { "widget": "weather", "x": 4, "y": 0, "w": 4, "h": 2 },
  { "widget": "gpu",     "x": 8, "y": 0, "w": 4, "h": 2 }
]
```

A 12-column CSS grid. The frontend maps each entry's `widget` key to a component in a registry.

**Adding a widget is: write one Svelte component, add one line to the registry.** A widget receives
only its own snapshot as a prop and knows nothing about transport, polling, or other widgets.

Drag-and-drop rearrangement is explicitly **not** in v1. Layout changes are made by editing
`layout.json`, which hot-reloads. Drag-to-arrange is a later feature writing to the same file
format — additive, not a rewrite.

## Configuration

`~/.config/os-dashboard/config.json` (and the platform equivalent on Windows):

- `location`: lat/lon for weather
- `units`: metric or imperial
- `discord.client_id`
- `intervals`: per-provider poll overrides
- layout lives alongside in `layout.json`

Missing config falls back to documented defaults; a malformed config is reported in-app rather than
preventing startup.

## Testing

- **Provider traits enable mock implementations.** A `--mock` flag runs the app against synthetic
  snapshots, so the entire frontend can be developed and demoed with no hardware or running Discord.
- **Rust unit tests** cover the pieces with real logic rather than I/O: the Discord IPC frame codec
  (length-prefix framing, opcode handling), config and layout parsing including malformed input, and
  the backoff schedule.
- **Real provider probes are verified manually** against live hardware — they are thin wrappers over
  OS APIs and mocking them would test nothing.

## Build environment

Bazzite cannot host the build dependencies. Builds run inside a **distrobox Fedora 44 container**
with `webkit2gtk4.1-devel`, `libappindicator-gtk3-devel`, rustup and node; the resulting binary is
run on the host.

`WEBKIT_DISABLE_DMABUF_RENDERER=1` must be set at runtime, or WebKitGTK renders a black window on
NVIDIA + Wayland.

## Build order

Each step leaves a runnable dashboard.

1. Tauri shell, config loading, grid layout engine, clock widget
2. `system` provider + CPU/RAM widget — proves the bus and event pipeline end to end
3. `gpu` provider + widget
4. `audio` provider + widget — first write-path command, proves commands end to end
5. `media` provider + widget
6. `weather` provider + widget
7. `discord` provider + widget — highest risk, done last against a proven shell

## Out of scope for v1

- Drag-and-drop layout editing
- Non-NVIDIA GPUs
- Per-application volume mixing and microphone control
- Network-accessible / remote-display mode
- Themes and visual customisation beyond layout
