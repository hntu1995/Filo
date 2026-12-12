# Changelog

All notable changes to **Filo** are documented here.

## [1.0.0] — 2026-12-12

### Added
- **Visual Hazel-style Rule Engine (Rust + Tauri v2 + React 19)**
  - Real-time folder watching via `notify` + periodic age sweeps + download stability delay.
  - Nested `ALL` / `ANY` / `NONE` condition groups and sequential actions (`Move`, `Copy`, `Rename`, `Sort into Subfolder`, `Archive as ZIP`, `Move to Recycle Bin`, `Delete Permanently`, `Run Shell Command`, `Continue Matching`).
  - Full visual drag-and-drop for rules, cross-folder rule copying, conditions/sub-groups, actions, and pattern token pills.
- **39 File & Rich Metadata Attributes (Lazy `OnceLock` Caching)**
  - Windows NTFS `Zone.Identifier` download source domain & URL (`{source_domain}`, `{source_url}`).
  - Image dimensions, orientation (`landscape`/`portrait`/`square`), and EXIF camera/date taken (`{date_taken}`, `{camera}`, `{width}`, `{height}`, `{orientation}`).
  - Pure-Rust PDF and OOXML/ODF (`docx`, `xlsx`, `pptx`, `odt`) author, title, subject, and page count extraction.
  - Audio ID3/FLAC/M4A/OGG tag & bitrate inspection via `lofty`.
  - Header-only MP4/M4V/MOV, MKV/WebM, and AVI video resolution, codec, FPS, and duration inspection.
  - Size-bucketed SHA-256 duplicate detection (`isDuplicate`, `{sha256_short}`) and ZIP `Archive Contents` matching.
  - Filesystem fields: `Parent Folder`, `Full Path`, `Date Last Opened`, `Hidden`, `Read-Only`.
- **Smart Rule Wizard & Bilingual Support (`English` & `Tiếng Việt`)**
  - Guided 3-step wizard: sample file analysis → English/Vietnamese natural-language or AI rule generation (offline built-in + optional Gemini / OpenAI-compatible / Ollama) → per-file & folder dry-run verification.
  - Full UI translations and Vietnamese offline parser (`preprocess_vietnamese_prompt`) + live `EN` / `VI` TopBar toggle.
- **Themes, Safety, Testing & Windows Packaging**
  - 4 themes (`Midnight`, `Daylight`, `Nordic`, `Sunset`) × 6 accent palettes + per-rule color stripes.
  - Single-instance lock (`tauri-plugin-single-instance`) and explicit Windows tray cleanup.
  - 37 Rust unit & stress tests (including 1,000-file throughput benchmark).
  - NSIS `.exe`, WiX `.msi`, Portable `.zip`, Microsoft Store `.msix` manifest/assets/script (`scripts/build_msix.ps1`), and GitHub Actions CI/Release workflows.
