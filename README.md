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
