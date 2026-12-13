<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Filo Logo" width="112" height="112" />

# Filo

### Your Windows folders, organized automatically.

**Stop sorting messy `Downloads` and `Desktop` folders by hand.**  
**Filo** is a free, open-source, Hazel-inspired background file organizer built natively for Windows with **Rust + Tauri v2** — delivering instant automation in a **3.8 MB installer**, **100% offline rule generation + BYOK (Bring Your Own Key) AI with zero subscriptions**, and one-click SQLite Undo.

[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%2F%2011%20(x64)-0078D4?logo=windows)](https://github.com/hntu1995/Filo/releases)
[![Microsoft Store](https://img.shields.io/badge/Microsoft%20Store-Get%20it%20from%20Microsoft-0078D4?logo=microsoft)](https://apps.microsoft.com/detail/9NFXTGSBQB6K)
[![Built with Rust](https://img.shields.io/badge/Engine-Rust%20%2B%20Tauri%20v2-orange?logo=rust)](src-tauri/Cargo.toml)
[![React 19](https://img.shields.io/badge/UI-React%2019%20%2B%20TypeScript-61DAFB?logo=react)](package.json)
[![AI BYOK](https://img.shields.io/badge/AI-BYOK%20(Gemini%20%7C%20OpenAI%20%7C%20Ollama)-8b5cf6)](https://github.com/hntu1995/Filo#byok-ai--google-gemini-setup-guide)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg)](LICENSE)
[![CI](https://github.com/hntu1995/Filo/actions/workflows/ci.yml/badge.svg)](https://github.com/hntu1995/Filo/actions/workflows/ci.yml)
[![Release](https://github.com/hntu1995/Filo/actions/workflows/release.yml/badge.svg)](https://github.com/hntu1995/Filo/releases)

**[Download Installer](https://github.com/hntu1995/Filo/releases)** · **[Why Filo vs. Alternatives](#how-filo-compares)** · **[Gemini BYOK Setup](#byok-ai--google-gemini-setup-guide)** · **[Automation Recipes](#real-world-automation-recipes)** · **[Microsoft Store](https://apps.microsoft.com/detail/9NFXTGSBQB6K)** · **[Privacy](PRIVACY.md)**

*Full bilingual UI & plain-language rule generator: **English** & **Tiếng Việt** (`EN` / `VI` instant toggle)*

<br />

<img src="docs/screenshots/01-workspace-midnight.png" alt="Filo Visual Rule Workspace (Midnight Theme) with Live Rule Tester" width="900" />

</div>

---

## Set It, Preview Safely, and Never Look Back

Every week your `Downloads` folder fills up with PDF invoices, setup `.exe` installers, phone photos, ZIP archives, and duplicate downloads like `report (1).pdf`.

**Filo** sits quietly in your Windows System Tray, watches the folders you pick, waits until browser downloads finish writing, checks **39 rich file & metadata attributes**, and runs your visual **IF → THEN** rules automatically. Unlike blind sorting scripts, you can **Dry-Run Preview** every rule first and revert mistakes in one click from the built-in **SQLite Undo Log**.

---

## How Filo Compares

Traditional desktop organizers force a tradeoff between macOS-only polish (**Hazel**), paid legacy Windows utilities (**File Juggler**), or manual filename-only sorters (**DropIt**). **Filo** combines deep native metadata with a modern visual builder for free:

| Capability | **Filo (Windows)** | Hazel (macOS) | File Juggler (Windows) | DropIt (Windows) |
|---|---|---|---|---|
| **Price & License** | **Free & Open Source (MIT)** | Paid ($42, Mac-only) | Paid (~$40) | Free (Open-source) |
| **Native Footprint** | **Rust + Tauri (3.8 MB setup)** | Native macOS | .NET Desktop | AutoIt / Portable |
| **Automatic Background Watcher** | **Yes + Stability Delay** | Yes | Yes | Manual drag target |
| **Nested `ALL / ANY / NONE` Visual Builder** | **Yes + Full Drag & Drop** | Yes | Basic lists | No |
| **NTFS Download Source (`Zone.Identifier`)** | **Yes (`{source_domain}`, URL)** | macOS `kMDItemWhereFroms` | No | No |
| **PDF / DOCX / EXIF / ID3 / Video Metadata** | **Yes (39 fields, pure Rust)** | Spotlight + plugins | PDF/Text layers | No |
| **Exact Duplicate Detection (`SHA-256`)** | **Yes (size-bucketed hash)** | No | No | No |
| **Sample-File + Plain-Language / AI Wizard** | **Yes (EN & VI, Offline + BYOK AI — $0 subscription)** | No | No | No |
| **Dry-Run Preview & 1-Click Undo Log** | **Yes (SQLite Undo)** | Rule Preview only | Log only | No |
| **Themes & Color-Tagged Rules** | **4 Themes × 6 Accents** | System light/dark | Classic Windows | Minimal |

---

## How It Works in 3 Steps

1. **Pick a Folder** — Point Filo at `Downloads`, `Desktop`, `Screenshots`, or any project directory (with optional subfolder depth limits).
2. **Build Visually or Describe in Plain Words** — Snap together **IF / THEN** blocks with drag-and-drop handles, *or* pick a few sample files and type *"Move PDF invoices older than 7 days to Documents/Invoices"* (in English or Vietnamese).
3. **Dry-Run & Automate** — Verify exact matches with **Dry-Run Preview** and **Live Rule Tester**, then let Filo run quietly in the Windows System Tray with 1-click Undo protection.

---

## Real-World Automation Recipes

| What Piles Up | Your Filo Rule (`IF` → `THEN`) |
|---|---|
| **Browser Downloads by Website** | `Download Domain is github.com` → `Sort into Subfolder: Code/{source_domain}` |
| **Camera Photos & Screenshots** | `Kind is Image` → `Rename: {date_taken:YYYY-MM-DD} - {name}.{ext}` → `Sort: Photos/{date_taken:YYYY}/{camera}` |
| **Duplicate Files (`copy (1).pdf`)** | `Is Duplicate File is Yes` → `Sort into Subfolder: Duplicates/{sha256_short}` |
| **Long Reports & PDFs** | `Extension is pdf` AND `Page Count > 20` → `Sort into Subfolder: Reading/{doc_author}` |
| **Music Downloads (MP3 / FLAC)** | `Kind is Audio` → `Sort into Subfolder: Music/{artist}/{album}/{track} - {title}.{ext}` |
| **Forgotten Installers** | `Kind is Installer` AND `Date Last Opened not in last 14 days` → `Move to Recycle Bin` |

---

## Deep Capabilities Under the Hood

### Visual Drag-and-Drop Builder
- Nest unlimited `ALL` (`AND`), `ANY` (`OR`), and `NONE` (`NOR`) condition groups.
- Dedicated drag handles let you reorder rules, drag-copy rules across folders, move conditions into sub-groups, reorder actions, and drag token pills (`{date_taken:YYYY}`, `{source_domain}`, `{match:1}`, `{counter}`) directly into path inputs.
- Customize your workspace with **4 themes** (`Midnight`, `Daylight`, `Nordic`, `Sunset`), **6 accent palettes** (`Indigo`, `Ocean`, `Emerald`, `Amber`, `Rose`, `Violet`), and **per-rule color stripes**.

### 39 Lazy-Evaluated File & Metadata Attributes
Every extractor runs lazily on demand via per-file `OnceLock` caching — so fast filename/extension rules never waste CPU reading EXIF, tags, or hashes:

- **File & Location (10):** `Name`, `Full Name`, `Extension`, `Kind` (11 types), `Size`, `Parent Folder Name`, `Full File Path`, `Subfolder Depth`, `Hidden File`, `Read-Only File`
- **Dates (5):** `Date Added to Folder`, `Date Modified`, `Date Created`, `Date Last Opened (Accessed)`, `Date Taken (EXIF)`
- **Download Source (2):** `Download Domain` & `Download Source URL` from Windows NTFS `Zone.Identifier` streams
- **Photos & Images (4):** `Camera Make / Model`, `Width (px)`, `Height (px)`, `Orientation` (`landscape` / `portrait` / `square`) via header & EXIF parsing
- **Documents & PDFs (4):** `Author`, `Document Title`, `Subject / Keywords`, `Page Count` (pure-Rust PDF & OOXML/ODF `docx`/`xlsx`/`pptx`/`odt`)
- **Audio & Music (6):** `Artist`, `Album`, `Track Title`, `Genre`, `Release Year`, `Bitrate (kbps)` via `lofty`
- **Video & Media (4):** `Video Resolution Tier` (`4K`, `1440p`, `1080p`, `720p`, `480p`, `SD`), `Video Codec` (`H.264`, `HEVC`, `AV1`, `VP9`), `FPS`, `Duration (seconds)` (header-only MP4/M4V/MOV, MKV/WebM, AVI — multi-GB videos parse in milliseconds)
- **Deduplication, Content & Archives (4):** `Is Duplicate File` (size-bucketed SHA-256 preserving earliest/cleanest original), `SHA-256 Hash`, `Contents` (plain text, digital PDFs, Office `.docx`/`.xlsx`/`.pptx`/`.odt`, plus SQLite-cached Windows OCR fallback for scanned PDFs), `Archive Contents (ZIP)`

### Architecture Flow

```mermaid
flowchart LR
    A["Windows Folder (notify + sweep)"] --> B["Download & Stability Guard (.crdownload / delay)"]
    B --> C["Lazy OnceLock Metadata (EXIF / PDF / ID3 / Video / Zone.Identifier / SHA-256)"]
    C --> D["Nested ALL / ANY / NONE Rule Engine"]
    D --> E["Safe Executor (Move, Copy, Rename, ZIP, Recycle Bin, Cmd)"]
    E --> F["SQLite Activity & 1-Click Undo Log"]
```

---

## BYOK AI & Google Gemini Setup Guide

Filo is strictly **BYOK (Bring Your Own Key)** — there are **no subscriptions, no accounts, and no Filo proxy servers**.

- **Zero key required to start:** The built-in plain-English / Tiếng Việt compiler works **100% offline** out of the box.
- **Direct connection & local key storage:** When you plug in your own API key, it stays strictly on your own PC inside `%APPDATA%\Filo\rules.json` and calls your chosen provider directly — only when you click **Generate** inside the Smart Rule Wizard.
- **Built-in resilience & safety:** Filo automatically prioritizes fast **Flash-Lite** Gemini models for free-tier speed, falls back cleanly if a model returns HTTP `503` overload, and forces manual confirmation (`confirmed: false`) before any AI-generated rule can permanently delete files.

### Setup Google Gemini API Key (Free Tier — 2 Minutes)

1. **Get a free Gemini API key**
   - Go to **[Google AI Studio (`aistudio.google.com/apikey`)](https://aistudio.google.com/apikey)** and sign in with your Google account.
   - Click **Create API key** and copy your key (starts with `AIza...`). *(Google AI Studio offers a generous free tier for personal API usage — see current rate limits on Google AI Studio).*
2. **Open Filo Settings**
   - Click the **Settings (gear)** icon in the top-right corner of Filo and scroll to **AI Rule Generation (Optional)**.
3. **Select `Google Gemini` & Paste Your Key**
   - Set **Provider** to **`Google Gemini`**.
   - Paste your key into **API Key**.
4. **Pick Your Model & Save**
   - Filo automatically queries your key's available `generateContent` models into the **Model** dropdown (click the **`↻` refresh** button anytime to reload).
   - **Recommended:** Keep a **`gemini-*-flash-lite`** model selected (listed first automatically — fast response times and friendly free-tier quotas).
   - Click **Save Settings**.
5. **Generate & Verify Rules from Real Files**
   - Click **Describe Rule** (`Tạo Bằng Lời` in Vietnamese), optionally select a few sample files so Filo extracts their extensions/metadata, type a complex or multi-rule prompt (in **English or Tiếng Việt**), and inspect the **Sample & Folder Dry-Run verification** before adding the rule.

### Supported BYOK Providers

| Provider | API Key Needed? | How It Works |
|---|---|---|
| **Offline Built-in Only** *(Default)* | No | Instant local English & Vietnamese rule compiler |
| **Google Gemini** | Free / Paid BYOK (`AIza...`) | Auto-loads live models, prioritizes `Flash-Lite`, auto-fallback on 503 spikes |
| **OpenAI-Compatible API** | Yes (`sk-...`) | Works with OpenAI, OpenRouter, Groq, DeepSeek, or LM Studio via custom Base URL |
| **Local Ollama** | No | Connects to `http://localhost:11434` — runs 100% locally on your own GPU/CPU |

---

## Screenshots

| **Dry-Run Simulation Before Touching Files** | **Smart Rule Wizard + Real-File Verification** |
| :---: | :---: |
| <img src="docs/screenshots/02-dryrun-preview.png" alt="Dry-Run Preview Modal" width="440" /> | <img src="docs/screenshots/03-rule-wizard.png" alt="Smart Rule Wizard Step 3 Verification" width="440" /> |
| *Preview every matched file & destination path (`Zone.Identifier`, EXIF, SHA-256 duplicates, installers).* | *Pick sample files, describe rules in English or Vietnamese, and verify matches before saving.* |

<div align="center">

**4 Themes × 6 Accent Colors + Instant `Tiếng Việt` / `English` Switching**

<img src="docs/screenshots/04-daylight-vietnamese.png" alt="Filo Daylight Theme with Emerald Accent and Vietnamese UI" width="840" />

</div>

---

## Installation (Windows 10 / 11 x64)

Install directly from the **[Microsoft Store](https://apps.microsoft.com/detail/9NFXTGSBQB6K)** (auto-updates & Microsoft-signed MSIX) or download any ready-to-run build from **[GitHub Releases](https://github.com/hntu1995/Filo/releases)**:

| Package | Best For | Notes |
|---|---|---|
| **[Microsoft Store (`9NFXTGSBQB6K`)](https://apps.microsoft.com/detail/9NFXTGSBQB6K)** | **One-click Store install & auto-updates** | Official Microsoft-signed MSIX package (`Filo - Visual File Organizer`) |
| `Filo_1.1.1_x64-setup.exe` | **Most users (Recommended)** | 5.33 MiB NSIS installer with Start Menu shortcut & uninstaller |
| `Filo_1.1.1_x64_en-US.msi` | Enterprise / GPO / Intune | 7.44 MiB Windows Installer package |
| `Filo_1.1.1_x64_portable.zip` | Portable / USB | Extract and run `filo.exe` with no installation |
| `Filo_1.1.1.0_x64.msix` | Microsoft Store / Sideloading | Packaged Windows App bundle — see [Microsoft Store Guide](docs/MICROSOFT_STORE.md) |

---

## Building From Source

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) (stable MSVC toolchain)
- Windows 10/11 SDK *(only required for `makeappx.exe` MSIX packaging)*

```powershell
# Run in development mode
npm install
npm run tauri dev

# Frontend checks & production bundle
npx tsc --noEmit
npm run build

# Backend checks, metadata tests & 1,000-file stress test
Set-Location src-tauri
cargo check --all-targets
cargo test -- --nocapture

# Build release .exe + .msi + .msix
Set-Location ..
npm run tauri build
powershell -ExecutionPolicy Bypass -File .\scripts\build_msix.ps1 -SkipTauriBuild
```

> **Benchmark (`cargo test`):** Scans `1,010` files, evaluates regex/content/size/date rules, and executes `1,150` file actions with `0` errors in **~0.9s** (`42 passed; 0 failed`).

---

## Microsoft Store & Privacy

- **[Microsoft Store — Filo - Visual File Organizer (`9NFXTGSBQB6K`)](https://apps.microsoft.com/detail/9NFXTGSBQB6K)** (`ms-windows-store://pdp/?productid=9NFXTGSBQB6K`)
- Ready-to-paste **English & Vietnamese Microsoft Store listing copy, feature bullets, keywords, and screenshot plan**: **[docs/STORE_LISTING.md](docs/STORE_LISTING.md)**
- **Partner Center packaging & certification walkthrough**: **[docs/MICROSOFT_STORE.md](docs/MICROSOFT_STORE.md)**
- **100% Local-First Privacy**: Zero telemetry or tracking; all configs and SQLite undo logs stay in `%APPDATA%\Filo`. See **[PRIVACY.md](PRIVACY.md)**.

## Contributing & License

- [Report a Bug](https://github.com/hntu1995/Filo/issues/new?template=bug_report.md) · [Request a Feature](https://github.com/hntu1995/Filo/issues/new?template=feature_request.md) · [Changelog](CHANGELOG.md)
- Released under the **[MIT License](LICENSE)** © 2026 Tu Hoang.
