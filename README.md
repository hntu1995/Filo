<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Filo Logo" width="110" height="110" />

# Filo

**A fast, local-first visual file organizer for Windows — inspired by macOS Hazel.**

[![Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11%20(x64)-0078D4?logo=windows)](https://github.com/hntu1995/Filo/releases)
[![Rust](https://img.shields.io/badge/Backend-Rust%20%2B%20Tauri%20v2-orange?logo=rust)](src-tauri/Cargo.toml)
[![React](https://img.shields.io/badge/Frontend-React%2019%20%2B%20TypeScript-61DAFB?logo=react)](package.json)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![CI](https://github.com/hntu1995/Filo/actions/workflows/ci.yml/badge.svg)](https://github.com/hntu1995/Filo/actions/workflows/ci.yml)
[![Release](https://github.com/hntu1995/Filo/actions/workflows/release.yml/badge.svg)](https://github.com/hntu1995/Filo/releases)

*Bilingual UI & Rule Wizard: **English** & **Tiếng Việt** (`EN` / `VI` 1-click toggle)*

[Download Latest Release](https://github.com/hntu1995/Filo/releases) · [Microsoft Store Guide](docs/MICROSOFT_STORE.md) · [Privacy Policy](PRIVACY.md) · [Report a Bug](https://github.com/hntu1995/Filo/issues)

</div>

---

## Why Filo?

Desktop folders like `Downloads` and `Desktop` turn messy fast. Traditional Windows tools either lack a visual condition tree or force you to write fragile scripts.

**Filo** brings Hazel-style **IF → THEN** automation natively to Windows using a lightweight Rust background watcher + clean React UI:

- **Visual IF / THEN Builder with Full Drag & Drop**
  - Nest unlimited `ALL` / `ANY` / `NONE` condition groups.
  - Drag to reorder rules, copy rules across folders, reorder conditions & nested groups, reorder actions, and drag pattern tokens directly into target paths.
  - Color-tag rules (`Indigo`, `Ocean`, `Emerald`, `Amber`, `Rose`, `Violet`) for instant scanning.
- **39 File & Rich Metadata Attributes (Lazy-Evaluated)**
  - **File & Path:** `Name`, `Full Name`, `Extension`, `Kind` (11 categories), `Size`, `Parent Folder`, `Full Path`, `Subfolder Depth`, `Hidden`, `Read-Only`, `Contents (text)`, `Archive Contents (ZIP)`.
  - **Dates:** `Date Added`, `Date Modified`, `Date Created`, `Date Last Opened (Accessed)`, `Date Taken (EXIF)`.
  - **Download Source *(Windows NTFS `Zone.Identifier`)*:** Match or sort files by the exact website they were downloaded from (`{source_domain}`, `Source URL`).
  - **Photos & Images:** EXIF `Date Taken`, `Camera Make / Model`, `Width`, `Height`, `Orientation` (`landscape` / `portrait` / `square`).
  - **Documents & PDFs:** Pure-Rust extraction for PDF & Office (`docx`/`xlsx`/`pptx`/`odt`) `Author`, `Title`, `Subject / Keywords`, `Page Count`.
  - **Music & Video:** Audio `Artist`, `Album`, `Track Title`, `Genre`, `Year`, `Bitrate`; header-only MP4/MKV/WebM/AVI `Resolution Tier` (`4K`, `1440p`, `1080p`, `720p`, `480p`), `Codec`, `FPS`, and `Duration`.
  - **Deduplication & Hashing:** `Is Duplicate File` (fast size-bucketed SHA-256 comparison keeping the earliest/cleanest original) and `SHA-256 Hash`.
- **Guided Rule Wizard (Plain English & Tiếng Việt)**
  - Pick sample files from your folder → Filo inspects extensions, names, sizes, metadata & text previews → describe what you want in plain English or Vietnamese → preview real matches before saving.
  - Works **100% offline** out of the box, with optional **Google Gemini**, **OpenAI-compatible**, or **local Ollama** support.
- **Safe by Default**
  - **Dry-Run Preview** simulates every rule before touching any file.
  - **Live Single-File Tester** shows per-condition Pass/Fail badges as you edit.
  - **SQLite Activity & Undo Log** lets you revert file moves/renames with one click.
  - **Recycle Bin first**, download stability delay + `.crdownload`/`.part`/`.tmp` ignore guards, self-nested folder move/ZIP protection, and `confirmed` guard on permanent deletes.
- **Beautiful Themes & Windows Integration**
  - **4 Themes** (`Midnight`, `Daylight`, `Nordic`, `Sunset`) × **6 Accent Palettes**.
  - Single-instance lock, **System Tray** background runner (`Pause`, `Run All Rules Now`, `Open Filo`), and optional **Start with Windows** auto-launch.

---

## Installation (Windows 10 / 11 x64)

Download the installer you prefer from **[GitHub Releases](https://github.com/hntu1995/Filo/releases)**:

| Package | Best For | Notes |
|---|---|---|
| `Filo_1.0.0_x64-setup.exe` | **Most users (Recommended)** | Fast NSIS Windows installer with Start Menu shortcut & uninstaller |
| `Filo_1.0.0_x64_en-US.msi` | Enterprise / GPO / Intune | Standard Windows Installer MSI |
| `Filo_1.0.0_x64_portable.zip` | USB / No-install usage | Extract and run `filo.exe` directly |
| `Filo_1.0.0.0_x64.msix` | Microsoft Store / Sideloading | Packaged Windows App bundle (see [Microsoft Store Guide](docs/MICROSOFT_STORE.md)) |

---

## Building From Source

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) (stable MSVC toolchain on Windows)
- Windows 10/11 SDK *(only needed if building `.msix` packages via `makeappx.exe`)*

### Development

```powershell
npm install
npm run tauri dev
```

### Run Tests & Stress Benchmarks

```powershell
# Frontend typecheck & production bundle
npx tsc --noEmit
npm run build

# Backend unit tests, metadata extractors & 1,000-file stress test
Set-Location src-tauri
cargo check
cargo test -- --nocapture
```

> **Measured Throughput (`cargo test` debug build):** `stress_1000_files_multi_rule_throughput` scans `1,010` files, evaluates regex/content/size/date rules, executes `1,150` file actions with `0` errors in **~0.9s** — and lazy `OnceLock` metadata ensures non-metadata rules pay zero extraction overhead.

### Build Release Installers & MSIX

```powershell
# Builds filo.exe + NSIS setup.exe + MSI installer
npm run tauri build

# Optional: Package Microsoft Store .msix bundle (uses packaging/msix/)
powershell -ExecutionPolicy Bypass -File .\scripts\build_msix.ps1 -SkipTauriBuild
```

---

## Architecture & Tech Stack

| Layer | Technology | Role |
|---|---|---|
| **Desktop Shell** | [Tauri v2](https://v2.tauri.app/) | Native Windows window, single-instance lock, dialogs, system tray, autostart |
| **Rule Engine** | Rust (`notify`, `regex`, `walkdir`, `sha2`, `lofty`, `kamadak-exif`, `imagesize`, `zip`) | File watching, lazy metadata extraction, regex cache, safe execution & ZIP archiving |
| **Persistence** | SQLite (`rusqlite` bundled) + JSON | Activity/undo history, per-folder first-seen timestamps, portable rule configs |
| **Frontend UI** | React 19 + TypeScript + Vite 6 + Lucide | Visual IF/THEN builder, drag-and-drop tree, theme/i18n engine, Live Rule Tester |

---

## Publishing to Microsoft Store

Complete instructions for packaging with Partner Center Store Identity (`Name` / `Publisher` CN) and submitting either the `.msix` package or Win32 `.exe`/`.msi` installer are in **[docs/MICROSOFT_STORE.md](docs/MICROSOFT_STORE.md)**.

---

## Contributing & Support

- Found a bug or metadata edge case? [Open a Bug Report](https://github.com/hntu1995/Filo/issues/new?template=bug_report.md).
- Have a rule condition or action idea? [Open a Feature Request](https://github.com/hntu1995/Filo/issues/new?template=feature_request.md).

## License

Released under the **MIT License** — see [LICENSE](LICENSE).
