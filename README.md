<div align="center">

<img src="docs/assets/hero-banner.png" alt="Mochi — The Native Windows Notch & AI Agent Companion" width="100%" />

<br />
<br />

# Mochi

**A native, GPU-accelerated 100 Hz Windows notch overlay, system command center, and AI coding agent companion built in pure Rust.**

[![Version](https://img.shields.io/badge/Release-v1.0.0-F59E0B?style=for-the-badge)](https://github.com/FahmiBahtiar/mochi-notch/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D4?style=for-the-badge&logo=windows&logoColor=white)](#installation)
[![Rust](https://img.shields.io/badge/Rust-1.97%2B%20(Edition%202024)-EA580C?style=for-the-badge&logo=rust&logoColor=white)](#build--verify)
[![Renderer](https://img.shields.io/badge/Direct3D%2011%20%2B%20DirectComposition-100%20Hz-8AB4FF?style=for-the-badge)](#why-mochi)
[![License](https://img.shields.io/badge/License-MIT-34D399?style=for-the-badge)](LICENSE)

[Features](#why-mochi) · [What's New in v1.0](#whats-new-in-v10) · [Compact States](#always-on-compact--ambient-states) · [12 Interactive Tabs](#12-interactive-notch-tabs) · [AI Agents & CLI](#ai-coding-agents--mochi-cli) · [Performance](#performance--benchmarks) · [Shortcuts](#keyboard-shortcuts--controls) · [Install](#installation) · [Architecture](#architecture)

</div>

---

## Why Mochi?

Mochi turns the top edge of your Windows display into a living, hardware-accelerated command center — **without Electron, WebView2, or background bloat**.

| Pillar | How Mochi Delivers It |
| :--- | :--- |
| **Hardware Direct3D 11 + DirectComposition** | GPU-accelerated `ID2D1DeviceContext` over Direct3D 11 and DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) using a high-water flip-sequential premultiplied-alpha DXGI swapchain — zero swapchain resize stutter, automatic device-lost recovery, concave Bezier ears, cached 9-slice soft shadows, and automatic `WS_EX_LAYERED` fallback for headless/Settings windows. |
| **100 Hz Spring Physics** | Locked to `DwmFlush()` vblank with `1/240s` damped spring substeps (`mochi-spring`), dropping to **0.00% CPU** (`0` renders) via `GetMessageW` when settled. Includes an optional **Calm Motion** mode. |
| **Focus-Free Interaction** | Uses `WS_EX_NOACTIVATE` and dynamic click-through (`WS_EX_TRANSPARENT` outside interactive hit targets) so hovering, scrubbing music, toggling Wi-Fi/Bluetooth, or checking tasks never steals focus from your game, IDE, or terminal — switching to keyboard mode only when typing in an input field. |
| **Cozmo Expressive Companion** | Cursor-tracking eye gaze (`mochi-gaze`), autonomous glances, natural single/double blinks, sleep breathing, reactive expressions (`idle`, `yes`, `jump`, `alert`, `no`, `thinking`, `sleep`), and completion celebrations for finished agent runs, focus sessions, and water goals. |
| **Local-First, Zero-Panic & Hardened** | Workspace-wide `unwrap_used` & `expect_used` denied in production code, `#![forbid(unsafe_code)]` across all 18 domain crates, `zeroize` secret scrubbing on OAuth tokens/verifiers, **Windows DPAPI** encryption for `google.dat` & `clipboard.dat`, SHA-256 verified silent auto-updates, user-SID-scoped Named Pipe ACL (`PIPE_REJECT_REMOTE_CLIENTS`), and screen-capture exclusion (`SetWindowDisplayAffinity`). |

---

## What's New in v1.0

- **Hardware GPU Rendering Pipeline** — Upgraded the notch compositor to **Direct3D 11 + Direct2D (`ID2D1DeviceContext`) + DirectComposition**, cutting average transition render time by **2.4×** (`2.94 ms → 1.23 ms`) with zero swapchain resize jank.
- **12 Interactive Tabs (+2 New Tabs)** — Added **Action** (quick volume/brightness sliders, audio output switcher, Wi-Fi, Bluetooth, Keep Awake, Dark Mode, Power Plan, and Lock/Display Off/Sleep) and **System** (real-time CPU, per-core load, GPU/VRAM/temp/power, RAM, Disk volumes/I/O, Network, and Battery telemetry).
- **Google Antigravity First-Class Support** — Native protojson lifecycle hook translation (`mochi-cli hook antigravity`), custom vector mark, Jump-to-Window (`Ctrl+Alt+J`), skill sync to `%USERPROFILE%\.gemini\config\skills\`, and one-click toggle in **Settings → AI agents**.
- **Leaner & Hardened Binaries** — Trimmed release binaries to **`2.31 MB`** (`Mochi.exe`, −22%) and **`258 KB`** (`mochi-cli.exe`, −33%) via zero-dependency CLI routing, packed Q8.8 SVG bytecode, and removal of redundant crates, alongside strict panic-free lints and `zeroize` OAuth memory hygiene.

---

## Always-On Compact & Ambient States

<div align="center">
  <img src="docs/assets/showcase-compact.png" alt="Mochi Compact and Ambient States" width="100%" />
</div>

<br />

When collapsed, Mochi adapts automatically to what matters right now:

- **Clock & Ambient Robo Visor** — Displays the live time (or Cozmo's cursor-tracking eyes when idle, transitioning to a sleeping visor with `z` after inactivity).
- **Live Media & Equalizer** — Shows album art, track title or live synced lyric line, and a 100 Hz 5-bar waveform driven by Windows SMTC.
- **Focus & Meeting Bubbles** — Surfaces a live Pomodoro countdown ring or upcoming Google Calendar meeting alert (`in 12 min`) right beside the notch.
- **System HUD Overlays** — Smooth, non-intrusive pills for **Volume**, **Brightness**, **Charger & Low Battery**, **Audio Output Device**, **Caps Lock**, **Keyboard Layout**, **Network**, and **Camera/Mic Privacy Dots** (hollow mic dot when muted).
- **AI Agent Live Status** — Displays real-time progress rings, tool activity, attention alerts, and completion celebrations from **GitHub Copilot**, **Claude Code**, **Cursor**, **Codex**, **Google Antigravity**, or any script via `mochi-cli`.
- **While You Were Away** — Delivers a concise summary card of missed meetings, finished agent runs, and reminders when you return to your desk.

---

## 12 Interactive Notch Tabs

<div align="center">
  <img src="docs/assets/showcase-tabs.png" alt="Mochi Interactive Notch Tabs" width="100%" />
</div>

<br />

Hover the notch or press **`Ctrl+Alt+Y`** to expand into **12** purpose-built tabs:

| # | Tab | Highlights |
| :-: | :--- | :--- |
| **01** | **Media** | WinRT SMTC playback controls, player switcher, seekable progress bar, dynamic album-art accent extraction, and synced LRC lyrics via **LRCLIB** with local SHA-1 caching. |
| **02** | **Agenda** | Interactive month calendar grid, read-only **Google Calendar** sync, SafeLinks unwrapping, upcoming meeting countdowns, and one-click **Join** meeting links. |
| **03** | **Focus** | Pomodoro timer (`Focus`, `Short Break`, `Long Break`), task linking, automatic away-pause (returning unattended time), and a 7-day focus bar chart. |
| **04** | **Water** | One-tap hydration logging (`+cup`), instant undo, 7-day intake bars, and configurable hourly reminders (`08:00–22:00`). |
| **05** | **Pray** | **Celestial Horizon** astronomical prayer times, Hijri date, sunset progress arc, live countdown pill, per-prayer mute toggles, pre-alerts, and 5 calculation methods (`Kemenag RI`, `MWL`, `ISNA`, `Umm al-Qura`, `Egyptian`). |
| **06** | **Tasks** | Quick to-do list with natural trailing time parsing (`"Call Ana at 3pm"`, `"15:30"`, `"pukul 9"`), due reminders, undo toast, and optional two-way **Google Tasks** sync. |
| **07** | **Shelf** | Magnetic drag-and-drop file shelf with image thumbnails, shell icons, availability checks, drag-out support, and undo on clear. |
| **08** | **Notifications** | Windows toast notification listener + Mochi reminder history, unread badge counter, mark-all-read, and dismiss/clear sync. |
| **09** | **Clipboard** | Live clipboard history capturing text, file drops, and bitmaps (encrypted at rest via DPAPI) with pinning, one-click copy flash, and a live preview pane. |
| **10** | **Weather** | **Atmospheric Horizon** powered by **Open-Meteo** (no account required) with animated weather scenes, hourly temperature curve, rain warnings (`>60%` in 2h), city search, and coarse (`~1 km`) Windows location lookup. |
| **11** | **Action** | Quick system control center: master volume & WMI/DDC-CI brightness sliders, Core Audio output switcher & mic mute, Wi-Fi, Bluetooth, Keep Awake, Windows Dark Mode, Power Plan cycling, and two-step confirmed Lock / Display Off / Sleep actions. |
| **12** | **System** | Live hardware telemetry dashboard across 5 sub-tabs (**Overview**, **CPU** per-core load/clocks/temp/uptime, **GPU** adapter/VRAM/temp/power/clocks/fan, **Memory & Disk** commit/cache/volumes/throughput, and **Network** Wi-Fi SSID/signal/IP/Rx-Tx speeds & battery health). |

---

## AI Coding Agents & `mochi-cli`

<div align="center">
  <img src="docs/assets/showcase-agents.png" alt="Mochi AI Coding Agents and CLI Integration" width="100%" />
</div>

<br />

Mochi ships with **`mochi-cli.exe`**, a lightweight zero-dependency console companion that communicates with `Mochi.exe` over a user-scoped Windows named pipe (`\\.\pipe\Mochi.{UserSID}.{SessionID}` with fail-closed current-user SID allow, `NetworkSid` deny ACL, and `PIPE_REJECT_REMOTE_CLIENTS`).

### Supported AI Agents

| Agent | CLI Target | Global Hook Config | Skill Location | Highlights |
| :--- | :--- | :--- | :--- | :--- |
| **GitHub Copilot** | `copilot` | `%USERPROFILE%\.copilot\hooks\mochi.json` | `%USERPROFILE%\.copilot\skills\mochi-notch\` | Live prompt/tool status, celebration, VS Code window jump, **Ask Copilot…** bar |
| **Claude Code** | `claude` | `%USERPROFILE%\.claude\settings.json` (or plugin) | `%USERPROFILE%\.claude\skills\mochi-notch\` | Working, permission prompt, waiting/idle, done/failed states |
| **Cursor** | `cursor` | `%USERPROFILE%\.cursor\hooks.json` | `%USERPROFILE%\.agents\skills\mochi-notch\` | Prompt, tool, shell/MCP/file edit, and completion/error tracking |
| **Codex** | `codex` | `%USERPROFILE%\.codex\hooks.json` (or `config.toml`) | `%USERPROFILE%\.agents\skills\mochi-notch\` | Prompt, tool, permission request, interrupt, and turn-complete notify |
| **Google Antigravity** | `antigravity` | `%USERPROFILE%\.gemini\config\hooks.json` | `%USERPROFILE%\.gemini\config\skills\mochi-notch\` | Native protojson hooks (`SessionStart`, `PreInvocation`, `PreToolUse`, `PostToolUse`, `Stop`), custom vector mark, celebration & IDE window jump |

### One-Command Agent Setup

```powershell
# Print hooks configuration for any supported AI coding agent
mochi-cli hook setup copilot
mochi-cli hook setup claude
mochi-cli hook setup cursor
mochi-cli hook setup codex
mochi-cli hook setup antigravity

# Install the mochi-notch skill for Copilot, Claude Code, Cursor, Codex, and Antigravity
mochi-cli skill install
```

> **Tip:** You can toggle hooks for all five agents (**GitHub Copilot**, **Claude Code**, **Cursor**, **Codex**, and **Antigravity**) with a single click from **Mochi Settings → AI agents**, and send prompts straight to VS Code Copilot from the notch's **Ask Copilot…** bar. Existing user hooks in your config files are preserved, and Mochi automatically keeps hook command paths upgraded on startup.

### Script & Build Progress Reporting

```powershell
mochi-cli activity set deploy --title "Deploy" --text "building release" --progress 35% --icon build
mochi-cli activity set deploy --title "Deploy" --text "uploading artifacts" --progress 80% --icon upload
mochi-cli activity attention deploy --title "Deploy" --text "approve production rollout?"
mochi-cli activity done deploy --title "Deploy" --text "live"
mochi-cli activity fail deploy --title "Deploy" --text "tests failed"
mochi-cli activity end deploy
```

- **Supported icons:** `activity`, `code`, `build`, `download`, `upload`, `sync`, `agent`, `bell`, `timer`, `claude`, `cursor`, `codex`, `copilot`, `antigravity`
- **Exit codes:** `0` shown · `1` bad arguments · `2` Mochi not running · `3` refused

---

## Keyboard Shortcuts & Controls

| Shortcut / Gesture | Action |
| :--- | :--- |
| **`Ctrl+Alt+Y`** | Open or close the notch from anywhere |
| **`Ctrl+Alt+J`** | Jump to the window of the AI agent or activity that needs you (cycles on repeat press) |
| **`Ctrl+Alt+M`** | Mute or unmute the system microphone across Windows |
| **Hover top edge** | Expand the notch after the configured hover delay |
| **Scroll header / dock** | Cycle smoothly across all 12 tabs |
| **Drag files to notch** | Magnetic approach glow → drop onto the **Shelf** |
| **Right-click notch / tray** | Quick menu (`Open`, `Hide`, `Settings…`, `Mochi demo`, `Check for updates`, `Quit`) |

---

## Performance & Benchmarks

<div align="center">
  <img src="docs/assets/showcase-performance.png" alt="Mochi Task Manager Footprint and Direct2D Frame Budget" width="100%" />
</div>

<br />

Measured on Windows 11 (8 logical cores) using the v1.0 release LTO build (`Mochi.exe` **`2.31 MB`**, `mochi-cli.exe` **`258 KB`**) with **Hardware Direct3D 11 + DirectComposition**:

| Metric | Measured Result | Notes |
| :--- | :--- | :--- |
| **Release Binary Size** | **`2.31 MB`** / **`258 KB`** | `Mochi.exe` (`2,421,760` B) & `mochi-cli.exe` (`264,704` B) — `opt-level="z"` + `opt-level=3` hot crates + LTO + stripped |
| **CPU (Idle Gaze / Settled)** | **`0.05%`** / **`0.00%`** | Active cursor-tracking gaze (`--bench idle`); drops to `0.00%` (`0` renders) via `GetMessageW` when settled (`--bench open-weather`) |
| **Disk & Network** | **`0 MB/s`** · **`0 Mbps`** | Zero background polling when idle; network runs only on scheduled syncs |
| **GPU Render Work** | **`1.23 ms`** avg | Measured across `3,619` frames (`12` full transition cycles via `--bench transitions`; **2.4× faster** than legacy software rendering) |
| **Frame Interval** | **`9.85 ms`** avg | Locked to DWM composition vblank (`DwmFlush()`, ~100 Hz) |

<details>
<summary><strong>Per-transition Hardware Direct3D 11 + DirectComposition frame timing breakdown</strong></summary>

| Transition | Frames | Avg Work | p95 Work | Avg Interval |
| :--- | :---: | :---: | :---: | :---: |
| `hud-exit` (HUD exit) | 574 | `0.83 ms` | `1.52 ms` | `9.88 ms` |
| `hud` (HUD enter) | 576 | `0.87 ms` | `1.41 ms` | `9.80 ms` |
| `close` (Collapse) | 620 | `1.06 ms` | `2.18 ms` | `9.89 ms` |
| `tab-agenda` (Agenda tab) | 370 | `1.31 ms` | `1.96 ms` | `9.82 ms` |
| `open` (Expand) | 743 | `1.38 ms` | `2.48 ms` | `9.88 ms` |
| `tab-tasks` (Tasks tab) | 363 | `1.56 ms` | `2.84 ms` | `9.96 ms` |
| `tab-media` (Media + Lyrics) | 373 | `1.96 ms` | `4.32 ms` | `9.73 ms` |

</details>

---

## Installation

### Windows Installer (Recommended)

Download and run **`Mochi-Setup.exe`** (or the versioned **`Mochi-Setup-1.0.0.exe`** from [Releases](https://github.com/FahmiBahtiar/mochi-notch/releases/latest)):

- **Per-user install** into `%LOCALAPPDATA%\Programs\Mochi` — **no administrator rights required**.
- Optional tasks during setup: **Start Mochi with Windows**, **Create desktop shortcut**, and **Add `mochi-cli` to user `PATH`**.
- **Built-in Silent Auto-Updates:** Checks GitHub Releases in the background, verifies the installer's SHA-256 checksum from `SHA256SUMS.txt` against strict size limits, and updates silently when enabled in Settings.
- **Clean uninstall:** Automatically removes Mochi's AI agent hooks (`--remove-agent-hooks`), autostart registry entry, and `PATH` entry while preserving your personal data in `%LOCALAPPDATA%\Mochi`.
- **Languages:** English (`en`) and Indonesian (`id`), auto-detected from Windows or selectable in Settings.

### Optional: Google Calendar & Tasks OAuth

To enable Google Calendar and Google Tasks sync:
1. Create a **Desktop App** OAuth client in Google Cloud Console.
2. Place `google-client.json` in `%LOCALAPPDATA%\Mochi\` (or pass `MOCHI_GOOGLE_CLIENT_ID` and `MOCHI_GOOGLE_CLIENT_SECRET` when building from source).
3. Click **Connect with Google** in **Mochi Settings**. Tokens are stored encrypted via Windows DPAPI in `%LOCALAPPDATA%\Mochi\google.dat`, and in-memory secrets are scrubbed with `zeroize` on drop.

### Useful Launch Flags

```powershell
Mochi.exe --settings                            # Open the Settings window directly
Mochi.exe --show weather 30                     # Open a specific tab for 30 seconds
Mochi.exe --demo                                # Preview Mochi with simulated idle companion state
Mochi.exe --ambient                             # Preview the ambient Robo visor
Mochi.exe --bench transitions --frames out.csv  # Measure 12 full transition cycles into CSV
Mochi.exe --remove-agent-hooks                  # Cleanly remove Mochi's hooks from all AI agents
```

---

## Architecture

Mochi follows a strict **3-layer modular Rust workspace (22 crates)** separating `#![forbid(unsafe_code)]` domain logic, Windows OS bindings, and the GPU-accelerated Direct2D UI layer:

```mermaid
flowchart TB
    subgraph Apps["Binaries (apps/)"]
        Desktop["mochi-desktop (Mochi.exe)"]
        CLI["mochi-cli (mochi-cli.exe)"]
    end

    subgraph UI["UI Layer (crates/mochi-ui)"]
        Host["Win32 Host · Direct3D 11 · Direct2D · DirectComposition · 100 Hz DwmFlush"]
        Features["src/features/* (17 per-feature UI modules)"]
    end

    subgraph Platform["Platform Layer (crates/mochi-winrt)"]
        WinRT["WinRT SMTC · CoreAudio · WMI/PDH · DPAPI · WinHTTP · Named Pipe · Registry"]
    end

    subgraph Domain["Pure Domain Crates (#![forbid(unsafe_code)])"]
        Crates["18 Per-Feature Crates: activities · calendar · clipboard · focus · gaze · lyrics · media · notifications · prayer · presence · shelf · spring · store · system · tasks · updates · water · weather"]
    end

    Desktop --> UI
    Desktop --> Platform
    CLI -->|"Named Pipe IPC"| Platform
    CLI --> Crates
    UI --> Platform
    Platform --> Crates
```

<details>
<summary><strong>Explore the full 22-crate workspace layout</strong></summary>

```text
.
├── apps/
│   ├── mochi-desktop/        # Desktop notch overlay binary (Mochi.exe)
│   └── mochi-cli/            # CLI & AI agent hook client (mochi-cli.exe) + 38 trycmd tests
├── crates/
│   ├── mochi-activities/     # Activity request parsing & AI agent hook translation (5 agents)
│   ├── mochi-calendar/       # Google Calendar parsing, SafeLinks unwrap & reminders
│   ├── mochi-clipboard/      # Clipboard history metadata, pinning & trimming
│   ├── mochi-focus/          # Pomodoro focus timer state machine
│   ├── mochi-gaze/           # Eye gaze controller, blink curves & Robo visor geometry
│   ├── mochi-lyrics/         # LRC parser & timestamp lookup
│   ├── mochi-media/          # Media player selection, naming & album art accent extraction
│   ├── mochi-notifications/  # Notification center deduplication & unread tracking
│   ├── mochi-prayer/         # Astronomical prayer times, Hijri date & countdowns
│   ├── mochi-presence/       # Idle/away tracking & away summary report types
│   ├── mochi-shelf/          # File shelf path deduplication & image extension helpers
│   ├── mochi-spring/         # Damped spring physics & notch opacity curves
│   ├── mochi-store/          # StoreData schema & JSON normalization/clamping
│   ├── mochi-system/         # Quick system actions & hardware telemetry state models
│   ├── mochi-tasks/          # Task list operations, natural time parsing & sync merge
│   ├── mochi-updates/        # Semantic version comparison & SHA-256 release verification
│   ├── mochi-water/          # Daily water tracker simulation & reminders
│   ├── mochi-weather/        # Open-Meteo weather/geocoding parsing & icon mapping
│   ├── mochi-winrt/          # Win32/WinRT/COM/CoreAudio/WMI/DPAPI/WinHTTP platform layer
│   └── mochi-ui/             # Direct3D 11 + Direct2D/DirectComposition renderer, host & Settings UI
├── docs/
│   ├── assets/               # Production README showcase visuals
│   ├── DECISIONS.md          # Architecture Decision Records (ADR-001 .. ADR-004)
│   └── GLOSSARY.md           # Domain & symbol glossary
├── installer/                # Inno Setup 6 script & DPI-matched wizard artwork
├── integrations/             # Claude Code plugin & shared mochi-notch agent skill
└── tools/                    # Release installer & artwork build scripts
```

</details>

---

## Build & Verify

### Prerequisites

- **OS:** Windows 10 (`19041+`) or Windows 11 (`x64`)
- **Toolchain:** Rust `1.97+` (Edition `2024`) with `rustfmt` and `clippy`
- **Installer (optional):** [Inno Setup 6](https://jrsoftware.org/isdl.php) (`winget install JRSoftware.InnoSetup`)

### Quality Gate & Release Build

```powershell
# Format, lint (zero warnings, unwrap/expect denied), and run all unit, Direct2D offscreen, doctest, and 38 CLI trycmd tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo test --workspace --doc

# Build release binaries (opt-level="z" + opt-level=3 hot crates, LTO, panic="abort", stripped)
cargo build --release --workspace
```

Release binaries are produced at `target\release\Mochi.exe` and `target\release\mochi-cli.exe`.

### Package the Windows Installer

```powershell
./tools/build-installer.ps1
# Or specify an explicit version:
./tools/build-installer.ps1 -Version 1.0.0
```

Outputs `dist\Mochi-Setup-1.0.0.exe`, `dist\Mochi-Setup.exe`, and `dist\SHA256SUMS.txt`.

---

## Documentation & License

- [Architecture Decision Records](docs/DECISIONS.md) — Workspace boundaries, Hardware Direct2D/DirectComposition renderer design, IPC/storage compatibility, and quality gates.
- [Workspace Glossary](docs/GLOSSARY.md) — Key domain concepts and crate/symbol mapping.
- Licensed under the [MIT License](LICENSE).
