# Directory Scan & Rule Recommendations Design

**Date:** 2026-12-17  
**Project:** Filo (`d:\Personal_projects\Window app\Filo`)  
**Status:** Approved

---

## 1. Overview

Add a **Scan & Recommend** feature to Filo that inspects a directory's actual files and metadata, summarizes what is inside, and generates ready-to-add Filo rules tailored to that folder. Users can preview matching files and add any recommended rule (or all of them) in one click.

The feature is **100% offline-first** via deterministic Rust heuristics, with an **optional BYOK AI enhancement** ("Ask AI for More Ideas") when the user has configured Gemini, OpenAI-compatible, or Ollama in Settings.

---

## 2. Backend Design (`src-tauri/src/dir_scanner.rs`)

### 2.1 Data Models (`src-tauri/src/models.rs`)

- `DirScanSummary`:
  - `folderPath: String`
  - `totalFiles: usize`
  - `totalDirs: usize`
  - `totalBytes: u64`
  - `truncated: bool` (true when file scan hits the 1,000-file cap)
  - `kindCounts: Vec<KindCount>` (`kind: FileKind`, `count: usize`, `bytes: u64`)
  - `topExtensions: Vec<ExtensionCount>` (`extension: String`, `count: usize`, `bytes: u64`)
  - `topDomains: Vec<DomainCount>` (`domain: String`, `count: usize`)
  - `recurringTokens: Vec<TokenCount>` (`token: String`, `count: usize`)
- `RuleRecommendation`:
  - `id: String`
  - `title: String`
  - `reason: String`
  - `category: String` (`"Cleanup" | "Media" | "Documents" | "Archives" | "Downloads" | "Organization" | "AI"`)
  - `source: String` (`"heuristic" | "ai"`)
  - `matchedCount: usize`
  - `matchedBytes: u64`
  - `sampleFiles: Vec<String>` (up to 5 file names)
  - `alreadyCovered: bool`
  - `rule: Rule`
- `DirScanResult`:
  - `summary: DirScanSummary`
  - `recommendations: Vec<RuleRecommendation>`

### 2.2 Bounded Directory Scanning

`scan_directory_recommendations(folder_path, recursive, max_depth, existing_rules, settings)`:
- Validates that `folder_path` exists and is a directory; returns a descriptive error otherwise.
- Uses `collect_folder_items` with `MAX_SCAN_FILES = 1000` (setting `truncated = true` if exceeded) so large directories stay fast.
- Evaluates `FileInfo::from_path` lazily:
  - Always reads: `kind`, `extension`, `size`, `modified_at`, `accessed_at`, `name`.
  - Runs `zone_meta()` on demand for `Zone.Identifier` download domain clustering.
  - Runs `image_meta()` only on `FileKind::Image` files to check if EXIF `date_taken` is present.
  - Computes size-bucketed SHA-256 duplicates (`is_duplicate`) only for sizes that appear ≥ 2 times in the scanned set.

### 2.3 Heuristic Detectors

Each detector inspects the scanned `FileInfo` entries and emits a `RuleRecommendation` when thresholds are met:

1. **Stale Installers (`Cleanup`)**: `Kind is Installer` AND `Date Last Opened not in last 7 days` (≥ 1 file) → `Move to Recycle Bin` (`confirmed: false` safety or standard Recycle Bin action).
2. **Exact Duplicates (`Cleanup`)**: `Is Duplicate File is Yes` (≥ 1 duplicate) → `Sort into Subfolder: Duplicates/{sha256_short}` (`AutoRename`).
3. **Photos & Images (`Media`)**: `Kind is Image` (≥ 3 files) → `Sort into Subfolder: Images/{date_taken:YYYY}/{date_taken:MM}` if EXIF dates exist, else `Images/{date_modified:YYYY}/{date_modified:MM}`.
4. **Documents & Spreadsheets (`Documents`)**: `Kind is Document` OR `Kind is Spreadsheet` (≥ 3 files) → `Sort into Subfolder: Documents`.
5. **Archives (`Archives`)**: `Kind is Archive` (≥ 2 files) → `Sort into Subfolder: Archives`.
6. **Audio / Video (`Media`)**: `Kind is Audio` (≥ 3 files) → `Sort into Subfolder: Music/{artist}` (or `Audio`); `Kind is Video` (≥ 3 files) → `Sort into Subfolder: Videos`.
7. **Download Source Domains (`Downloads`)**: Top `Zone.Identifier` domains with ≥ 3 files (up to top 2 domains) → `Sort into Subfolder: Downloads/{source_domain}` where `Download Domain is <domain>`.
8. **Large Stale Files (`Cleanup`)**: `Size > 100 MB` AND `Date Modified not in last 30 days` (≥ 2 files) → `Sort into Subfolder: Large Archive`.
9. **Recurring Filename Prefix/Token (`Organization`)**: Meaningful stem token (length ≥ 3, not a stopword) appearing in ≥ 4 files → `Name contains <token>` → `Sort into Subfolder: <Token>`.

`alreadyCovered` is set to `true` if any rule in `existing_rules` already matches the same primary `FileKind` or `IsDuplicate` / `DownloadDomain` condition.

### 2.4 Optional AI Enhancement

`recommend_rules_with_ai(folder_path, summary, existing_rules, settings)`:
- Requires `settings.ai.provider != AiProvider::None`.
- Builds a concise prompt from `DirScanSummary` (counts, top extensions, top domains, recurring tokens — never raw file contents) and calls `ai_generator::generate_with_ai`.
- Evaluates each returned `Rule` against the folder's scanned files via `evaluate_folder_rules_for_file` to populate `matchedCount`, `matchedBytes`, and `sampleFiles` (filtering out rules that match 0 files).

---

## 3. Tauri Commands & Frontend API

- `src-tauri/src/commands.rs` & `lib.rs`:
  - `scan_directory_recommendations(folder_path: String, recursive: bool, max_depth: Option<u32>, existing_rules: Vec<Rule>, state: State<'_, AppState>) -> Result<DirScanResult, String>`
  - `recommend_rules_with_ai(folder_path: String, summary: DirScanSummary, existing_rules: Vec<Rule>, state: State<'_, AppState>) -> Result<Vec<RuleRecommendation>, String>`
- `src/types.ts`, `src/api.ts`, `src/demoApi.ts`: matching TypeScript interfaces and invoke/demo implementations.

---

## 4. Frontend UI (`src/components/RecommendationsModal.tsx`)

- **Entry Points:**
  - `RuleList.tsx`: **"Scan & Recommend"** button in the header next to **Describe Rule** and **Templates**.
  - Inside `RecommendationsModal.tsx`: **"Scan Another Folder..."** button (`api.pickFolder()`) to scan any directory on disk. If the scanned directory is not yet a watched folder, show a **"Watch Folder"** toggle/button (and automatically add it to watched folders if the user adds a rule from it).
- **Modal Content:**
  - **Folder Summary Bar:** Path, total files, total size, truncation notice (if > 1,000 files), and top kind chips.
  - **Recommendation Cards:** Title, reason, `matchedCount` + `matchedBytes`, up to 5 sample filenames, localized `IF → THEN` summary, `"Already Covered"` badge if applicable, **"Preview"** (inline expandable dry-run match list or opens Preview), and **"Add Rule"** (1-click).
  - **Footer Actions:** **"Add All Recommended"** (adds all non-covered, non-added heuristic/AI rules), **"Ask AI for More Ideas"** (when BYOK AI is configured).
- **i18n (`src/i18n/translations.ts`):** Full English (`en`) and Vietnamese (`vi`) translations.

---

## 5. Verification

- Rust unit tests in `dir_scanner.rs` using `tempfile::tempdir()` for:
  - Empty / non-existent folder handling
  - Stale installer detection
  - Duplicate file detection
  - Image/document/archive clustering
  - Recurring filename token detection
  - `alreadyCovered` flag accuracy
- `cargo test` in `Filo/src-tauri`
- `npm run build` (`tsc && vite build`) in `Filo`
