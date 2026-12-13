# Changelog

All notable changes to **Filo** are documented here.

## [1.1.1] — 2026-12-13

### Fixed
- **Prevent `0xc0000409` crash when inspecting real-world PDFs in release builds**
  - Switched `[profile.release]` from `panic = "abort"` to `panic = "unwind"` so `std::panic::catch_unwind` catches internal parser panics cleanly instead of terminating `filo.exe`.
  - Added a safe `lopdf` page-by-page fallback tier between `pdf-extract` and Windows OCR (`pdf-extract` → `lopdf` → Windows OCR).
  - Wrapped Office archive parsing (`.docx`/`.xlsx`/`.pptx`/`.odt`) in `catch_unwind` and clamped Windows OCR render dimensions proportionally to `OcrEngine::MaxImageDimension()`.

## [1.1.0] — 2026-12-12

### Added
- **PDF & Office Document Content Conditions (`Contents` field)**
  - Pure-Rust text extraction for digital `.pdf` files via `pdf-extract` (supports `contains`, `doesNotContain`, and `matchesRegex` with `{match:1}` capture groups).
  - Direct XML text extraction for `.docx`, `.xlsx`, `.pptx`, and `.odt`/`.ods`/`.odp` documents.
  - Built-in offline **Windows OCR fallback** (`Windows.Data.Pdf` + `Windows.Media.Ocr`) for scanned / image-only PDFs, capped to a configurable page limit (default 3 pages).
  - Persistent SQLite `extracted_text_cache` keyed by `(path, size, mtime)` so scanned PDFs are OCR'd only once across folder sweeps.
  - **Settings → Document & PDF Content Scanning**: toggles for enabling Windows OCR, max OCR pages (`1–20`), and max content scan size (`MB`) in English and Vietnamese.
  - Smart Rule Wizard sample analyzer now populates `text_preview` from PDF and Office samples.
- **Microsoft Store & Documentation**
  - Configured official Microsoft Store Partner Center Product Identity (`hntu1995.Filo-VisualFileOrganizer`, Store ID `9NFXTGSBQB6K`) and added Store badge/links in `README.md`.
  - Emphasized zero-subscription BYOK AI design and added a step-by-step Google Gemini API setup guide.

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
