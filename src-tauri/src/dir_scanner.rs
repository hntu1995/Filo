use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{Duration, Utc};
use uuid::Uuid;

use crate::ai_generator::generate_with_ai;
use crate::engine::executor::evaluate_folder_rules_for_file;
use crate::engine::file_info::{is_ignored_file, FileInfo};
use crate::engine::metadata::detect_duplicates_in_paths;
use crate::models::{
    Action, AiProvider, AppSettings, ConditionField, ConditionNode, ConditionOperator,
    ConditionValue, ConflictPolicy, DirScanResult, DirScanSummary, DomainCount, DurationUnit,
    ExtensionCount, FileKind, KindCount, MatchMode, Rule, RuleRecommendation, SizeUnit, TokenCount,
    WatchedFolder,
};
use crate::watcher::collect_folder_items;

const MAX_SCAN_FILES: usize = 1000;
const MAX_SAMPLE_FILES: usize = 5;

const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "new", "copy", "final", "file", "doc", "img", "dsc",
    "vid", "mov", "untitled", "download", "downloads", "document", "report", "version", "ver",
    "rev", "backup", "temp", "tmp", "part",
];

/// Scans a directory (bounded at MAX_SCAN_FILES) and returns a summary plus
/// offline heuristic rule recommendations tailored to the folder's contents.
pub fn scan_directory_recommendations(
    folder_path: &str,
    recursive: bool,
    max_depth: Option<u32>,
    existing_rules: &[Rule],
    settings: &AppSettings,
) -> Result<DirScanResult, String> {
    let root = PathBuf::from(folder_path);
    if !root.exists() {
        return Err(format!("Folder '{}' does not exist", folder_path));
    }
    if !root.is_dir() {
        return Err(format!("'{}' is not a directory", folder_path));
    }

    let temp_folder = WatchedFolder {
        id: "scan".into(),
        name: root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| folder_path.to_string()),
        path: folder_path.to_string(),
        enabled: true,
        recursive,
        max_depth: max_depth.unwrap_or(1),
        rules: Vec::new(),
    };

    let raw_items = collect_folder_items(&root, &temp_folder);
    let mut total_dirs = 0usize;
    let mut file_paths = Vec::new();
    let mut truncated = false;

    for path in raw_items {
        if path.is_dir() {
            total_dirs += 1;
            continue;
        }
        if is_ignored_file(&path, settings).is_some() {
            continue;
        }
        if file_paths.len() >= MAX_SCAN_FILES {
            truncated = true;
            break;
        }
        file_paths.push(path);
    }

    let dup_set = detect_duplicates_in_paths(&file_paths);

    let mut files = Vec::with_capacity(file_paths.len());
    for path in &file_paths {
        if let Ok(mut info) = FileInfo::from_path(path, &root, None) {
            info.is_duplicate = Some(dup_set.contains(path));
            files.push(info);
        }
    }

    let summary = build_summary(folder_path, &files, total_dirs, truncated);
    let recommendations = build_heuristic_recommendations(&files, &summary, existing_rules);

    Ok(DirScanResult {
        summary,
        recommendations,
    })
}

/// Calls the configured BYOK AI provider with only the compact DirScanSummary
/// (never raw file contents) to suggest additional custom rules.
pub fn recommend_rules_with_ai(
    folder_path: &str,
    summary: &DirScanSummary,
    existing_rules: &[Rule],
    settings: &AppSettings,
) -> Result<Vec<RuleRecommendation>, String> {
    if settings.ai.provider == AiProvider::None {
        return Err("AI provider is disabled in Settings".into());
    }

    let folder_name = Path::new(folder_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| folder_path.to_string());

    let prompt = build_ai_recommendation_prompt(summary, existing_rules);
    let generated = generate_with_ai(
        &prompt,
        Some(&folder_name),
        Some(folder_path),
        None,
        &settings.ai,
    )?;

    let root = PathBuf::from(folder_path);
    let temp_folder = WatchedFolder {
        id: "ai-scan".into(),
        name: folder_name,
        path: folder_path.to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules: Vec::new(),
    };
    let raw_items = collect_folder_items(&root, &temp_folder);
    let file_paths: Vec<PathBuf> = raw_items
        .into_iter()
        .filter(|p| !p.is_dir() && is_ignored_file(p, settings).is_none())
        .take(MAX_SCAN_FILES)
        .collect();
    let dup_set = detect_duplicates_in_paths(&file_paths);

    let mut files = Vec::with_capacity(file_paths.len());
    for path in &file_paths {
        if let Ok(mut info) = FileInfo::from_path(path, &root, None) {
            info.is_duplicate = Some(dup_set.contains(path));
            files.push(info);
        }
    }

    let mut recs = Vec::new();
    for mut rule in generated.rules {
        rule.id = Uuid::new_v4().to_string();
        let mut matched_count = 0usize;
        let mut matched_bytes = 0u64;
        let mut sample_files = Vec::new();
        let single_rule = [rule.clone()];

        for f in &files {
            let eval = evaluate_folder_rules_for_file(f, &single_rule, settings);
            if eval.matched {
                matched_count += 1;
                matched_bytes += f.size_bytes;
                if sample_files.len() < MAX_SAMPLE_FILES {
                    sample_files.push(f.full_name.clone());
                }
            }
        }

        if matched_count == 0 {
            continue;
        }

        let covered = is_rule_covered(&rule, existing_rules);
        let reason = if !generated.explanation.trim().is_empty() {
            format!(
                "AI suggestion matching {} file{} ({})",
                matched_count,
                if matched_count == 1 { "" } else { "s" },
                format_bytes(matched_bytes)
            )
        } else {
            format!(
                "Matches {} file{} ({})",
                matched_count,
                if matched_count == 1 { "" } else { "s" },
                format_bytes(matched_bytes)
            )
        };

        recs.push(RuleRecommendation {
            id: format!("rec-ai-{}", Uuid::new_v4()),
            title: rule.name.clone(),
            reason,
            category: "AI".into(),
            source: "ai".into(),
            matched_count,
            matched_bytes,
            sample_files,
            already_covered: covered,
            rule,
        });
    }

    Ok(recs)
}

fn build_summary(
    folder_path: &str,
    files: &[FileInfo],
    total_dirs: usize,
    truncated: bool,
) -> DirScanSummary {
    let mut total_bytes = 0u64;
    let mut kind_map: HashMap<String, (FileKind, usize, u64)> = HashMap::new();
    let mut ext_map: HashMap<String, (usize, u64)> = HashMap::new();
    let mut domain_map: HashMap<String, usize> = HashMap::new();
    let mut token_map: HashMap<String, usize> = HashMap::new();

    for f in files {
        total_bytes += f.size_bytes;

        let kind_key = f.kind.display_name().to_string();
        let entry = kind_map.entry(kind_key).or_insert((f.kind, 0, 0));
        entry.1 += 1;
        entry.2 += f.size_bytes;

        if !f.extension.is_empty() {
            let ext_entry = ext_map.entry(f.extension.clone()).or_insert((0, 0));
            ext_entry.0 += 1;
            ext_entry.1 += f.size_bytes;
        }

        if let Some(ref domain) = f.zone_meta().domain {
            let normalized = domain.trim().to_lowercase();
            if !normalized.is_empty() {
                *domain_map.entry(normalized).or_insert(0) += 1;
            }
        }

        let mut seen_tokens = HashSet::new();
        for tok in tokenize_stem(&f.name) {
            if seen_tokens.insert(tok.clone()) {
                *token_map.entry(tok).or_insert(0) += 1;
            }
        }
    }

    let mut kind_counts: Vec<KindCount> = kind_map
        .into_values()
        .map(|(kind, count, bytes)| KindCount { kind, count, bytes })
        .collect();
    kind_counts.sort_by(|a, b| b.count.cmp(&a.count).then(b.bytes.cmp(&a.bytes)));

    let mut top_extensions: Vec<ExtensionCount> = ext_map
        .into_iter()
        .map(|(extension, (count, bytes))| ExtensionCount {
            extension,
            count,
            bytes,
        })
        .collect();
    top_extensions.sort_by(|a, b| b.count.cmp(&a.count).then(b.bytes.cmp(&a.bytes)));
    top_extensions.truncate(10);

    let mut top_domains: Vec<DomainCount> = domain_map
        .into_iter()
        .map(|(domain, count)| DomainCount { domain, count })
        .collect();
    top_domains.sort_by(|a, b| b.count.cmp(&a.count).then(a.domain.cmp(&b.domain)));
    top_domains.truncate(6);

    let mut recurring_tokens: Vec<TokenCount> = token_map
        .into_iter()
        .filter(|(_, count)| *count >= 3)
        .map(|(token, count)| TokenCount { token, count })
        .collect();
    recurring_tokens.sort_by(|a, b| b.count.cmp(&a.count).then(a.token.cmp(&b.token)));
    recurring_tokens.truncate(8);

    DirScanSummary {
        folder_path: folder_path.to_string(),
        total_files: files.len(),
        total_dirs,
        total_bytes,
        truncated,
        kind_counts,
        top_extensions,
        top_domains,
        recurring_tokens,
    }
}

fn build_heuristic_recommendations(
    files: &[FileInfo],
    summary: &DirScanSummary,
    existing_rules: &[Rule],
) -> Vec<RuleRecommendation> {
    let mut recs = Vec::new();
    let now = Utc::now();

    // 1. Stale Installers (Kind is Installer AND DateAccessed not in last 7 days)
    let stale_installers: Vec<&FileInfo> = files
        .iter()
        .filter(|f| {
            f.kind == FileKind::Installer && (now - f.accessed_at) > Duration::days(7)
        })
        .collect();
    if !stale_installers.is_empty() {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Recycle Old Installers (7+ Days)".into(),
            enabled: true,
            color: Some("rose".into()),
            match_mode: MatchMode::All,
            conditions: vec![
                cond_kind(FileKind::Installer),
                ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::DateAccessed,
                    operator: ConditionOperator::NotInLast,
                    value: ConditionValue {
                        duration_amount: Some(7),
                        duration_unit: Some(DurationUnit::Days),
                        ..Default::default()
                    },
                    case_sensitive: false,
                },
            ],
            actions: vec![Action::Trash {
                id: Uuid::new_v4().to_string(),
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&stale_installers);
        recs.push(RuleRecommendation {
            id: "rec-stale-installers".into(),
            title: "Recycle Old Installers (7+ Days)".into(),
            reason: format!(
                "Found {} installer{} not opened in the last 7 days ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Cleanup".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 2. Exact Duplicates (IsDuplicate is true)
    let duplicates: Vec<&FileInfo> = files
        .iter()
        .filter(|f| f.is_duplicate == Some(true))
        .collect();
    if !duplicates.is_empty() {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Isolate Duplicate Files".into(),
            enabled: true,
            color: Some("amber".into()),
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::IsDuplicate,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    bool_val: Some(true),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Duplicates/{sha256_short}".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&duplicates);
        recs.push(RuleRecommendation {
            id: "rec-duplicates".into(),
            title: "Isolate Duplicate Files".into(),
            reason: format!(
                "Found {} exact duplicate file{} wasting {}",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Cleanup".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 3. Photos & Images (>= 3)
    let images: Vec<&FileInfo> = files.iter().filter(|f| f.kind == FileKind::Image).collect();
    if images.len() >= 3 {
        let has_exif_date = images.iter().any(|f| f.image_meta().date_taken.is_some());
        let pattern = if has_exif_date {
            "Images/{date_taken:YYYY}/{date_taken:MM}".to_string()
        } else {
            "Images/{date_modified:YYYY}/{date_modified:MM}".to_string()
        };
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Sort Images by Year & Month".into(),
            enabled: true,
            color: Some("indigo".into()),
            match_mode: MatchMode::All,
            conditions: vec![cond_kind(FileKind::Image)],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern,
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&images);
        recs.push(RuleRecommendation {
            id: "rec-images".into(),
            title: "Sort Images by Year & Month".into(),
            reason: format!(
                "Found {} image{} ({}){}",
                count,
                plural(count),
                format_bytes(bytes),
                if has_exif_date {
                    " with EXIF capture dates"
                } else {
                    ""
                }
            ),
            category: "Media".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 4. Documents & Spreadsheets (>= 3)
    let docs: Vec<&FileInfo> = files
        .iter()
        .filter(|f| f.kind == FileKind::Document || f.kind == FileKind::Spreadsheet)
        .collect();
    if docs.len() >= 3 {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Organize Documents & Spreadsheets".into(),
            enabled: true,
            color: Some("emerald".into()),
            match_mode: MatchMode::Any,
            conditions: vec![
                cond_kind(FileKind::Document),
                cond_kind(FileKind::Spreadsheet),
            ],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Documents".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&docs);
        recs.push(RuleRecommendation {
            id: "rec-documents".into(),
            title: "Organize Documents & Spreadsheets".into(),
            reason: format!(
                "Found {} document/spreadsheet file{} ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Documents".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 5. Archives (>= 2)
    let archives: Vec<&FileInfo> = files
        .iter()
        .filter(|f| f.kind == FileKind::Archive)
        .collect();
    if archives.len() >= 2 {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Group Archives".into(),
            enabled: true,
            color: Some("violet".into()),
            match_mode: MatchMode::All,
            conditions: vec![cond_kind(FileKind::Archive)],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Archives".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&archives);
        recs.push(RuleRecommendation {
            id: "rec-archives".into(),
            title: "Group Archives".into(),
            reason: format!(
                "Found {} compressed archive{} ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Archives".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 6. Audio (>= 3)
    let audio: Vec<&FileInfo> = files.iter().filter(|f| f.kind == FileKind::Audio).collect();
    if audio.len() >= 3 {
        let has_artist = audio.iter().any(|f| f.audio_meta().artist.is_some());
        let pattern = if has_artist {
            "Music/{artist}".to_string()
        } else {
            "Audio".to_string()
        };
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Organize Audio Files".into(),
            enabled: true,
            color: Some("ocean".into()),
            match_mode: MatchMode::All,
            conditions: vec![cond_kind(FileKind::Audio)],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern,
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&audio);
        recs.push(RuleRecommendation {
            id: "rec-audio".into(),
            title: "Organize Audio Files".into(),
            reason: format!(
                "Found {} audio file{} ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Media".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 7. Video (>= 3)
    let videos: Vec<&FileInfo> = files.iter().filter(|f| f.kind == FileKind::Video).collect();
    if videos.len() >= 3 {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Organize Video Files".into(),
            enabled: true,
            color: Some("ocean".into()),
            match_mode: MatchMode::All,
            conditions: vec![cond_kind(FileKind::Video)],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Videos".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&videos);
        recs.push(RuleRecommendation {
            id: "rec-videos".into(),
            title: "Organize Video Files".into(),
            reason: format!(
                "Found {} video file{} ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Media".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 8. Top Download Source Domains (up to 2 domains with >= 3 files)
    for dom in summary.top_domains.iter().filter(|d| d.count >= 3).take(2) {
        let matching: Vec<&FileInfo> = files
            .iter()
            .filter(|f| {
                f.zone_meta()
                    .domain
                    .as_deref()
                    .map(|d| d.eq_ignore_ascii_case(&dom.domain))
                    .unwrap_or(false)
            })
            .collect();
        if matching.len() < 3 {
            continue;
        }
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: format!("Group Downloads from {}", dom.domain),
            enabled: true,
            color: Some("indigo".into()),
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::SourceDomain,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some(dom.domain.clone()),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Downloads/{source_domain}".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&matching);
        recs.push(RuleRecommendation {
            id: format!("rec-domain-{}", dom.domain),
            title: format!("Group Downloads from {}", dom.domain),
            reason: format!(
                "Found {} file{} downloaded from {} ({})",
                count,
                plural(count),
                dom.domain,
                format_bytes(bytes)
            ),
            category: "Downloads".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 9. Large Stale Files (> 100 MB and not modified in 30+ days, >= 2)
    let large_stale: Vec<&FileInfo> = files
        .iter()
        .filter(|f| {
            f.size_bytes >= 100 * 1024 * 1024 && (now - f.modified_at) > Duration::days(30)
        })
        .collect();
    if large_stale.len() >= 2 {
        let rule = Rule {
            id: Uuid::new_v4().to_string(),
            name: "Archive Large Stale Files (100+ MB)".into(),
            enabled: true,
            color: Some("amber".into()),
            match_mode: MatchMode::All,
            conditions: vec![
                ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Size,
                    operator: ConditionOperator::GreaterThan,
                    value: ConditionValue {
                        number: Some(100.0),
                        size_unit: Some(SizeUnit::Mb),
                        ..Default::default()
                    },
                    case_sensitive: false,
                },
                ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::DateModified,
                    operator: ConditionOperator::NotInLast,
                    value: ConditionValue {
                        duration_amount: Some(30),
                        duration_unit: Some(DurationUnit::Days),
                        ..Default::default()
                    },
                    case_sensitive: false,
                },
            ],
            actions: vec![Action::SortIntoSubfolder {
                id: Uuid::new_v4().to_string(),
                pattern: "Large Archive".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };
        let (count, bytes, samples) = stats_for_slice(&large_stale);
        recs.push(RuleRecommendation {
            id: "rec-large-stale".into(),
            title: "Archive Large Stale Files (100+ MB)".into(),
            reason: format!(
                "Found {} large file{} (>100 MB) untouched for 30+ days ({})",
                count,
                plural(count),
                format_bytes(bytes)
            ),
            category: "Cleanup".into(),
            source: "heuristic".into(),
            matched_count: count,
            matched_bytes: bytes,
            sample_files: samples,
            already_covered: is_rule_covered(&rule, existing_rules),
            rule,
        });
    }

    // 10. Recurring Filename Token (>= 4 files, top 1 token)
    if let Some(tok) = summary.recurring_tokens.iter().find(|t| t.count >= 4) {
        let matching: Vec<&FileInfo> = files
            .iter()
            .filter(|f| f.name.to_lowercase().contains(&tok.token))
            .collect();
        if matching.len() >= 4 {
            let folder_label = title_case(&tok.token);
            let rule = Rule {
                id: Uuid::new_v4().to_string(),
                name: format!("Group '{}' Files", folder_label),
                enabled: true,
                color: Some("emerald".into()),
                match_mode: MatchMode::All,
                conditions: vec![ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Name,
                    operator: ConditionOperator::Contains,
                    value: ConditionValue {
                        text: Some(tok.token.clone()),
                        ..Default::default()
                    },
                    case_sensitive: false,
                }],
                actions: vec![Action::SortIntoSubfolder {
                    id: Uuid::new_v4().to_string(),
                    pattern: folder_label.clone(),
                    conflict_policy: ConflictPolicy::AutoRename,
                }],
            };
            let (count, bytes, samples) = stats_for_slice(&matching);
            recs.push(RuleRecommendation {
                id: format!("rec-token-{}", tok.token),
                title: format!("Group '{}' Files", folder_label),
                reason: format!(
                    "Found {} file{} containing '{}' in filename ({})",
                    count,
                    plural(count),
                    tok.token,
                    format_bytes(bytes)
                ),
                category: "Organization".into(),
                source: "heuristic".into(),
                matched_count: count,
                matched_bytes: bytes,
                sample_files: samples,
                already_covered: is_rule_covered(&rule, existing_rules),
                rule,
            });
        }
    }

    recs
}

fn cond_kind(kind: FileKind) -> ConditionNode {
    ConditionNode::Condition {
        id: Uuid::new_v4().to_string(),
        field: ConditionField::Kind,
        operator: ConditionOperator::Is,
        value: ConditionValue {
            kind: Some(kind),
            ..Default::default()
        },
        case_sensitive: false,
    }
}

fn stats_for_slice(items: &[&FileInfo]) -> (usize, u64, Vec<String>) {
    let count = items.len();
    let bytes: u64 = items.iter().map(|f| f.size_bytes).sum();
    let samples: Vec<String> = items
        .iter()
        .take(MAX_SAMPLE_FILES)
        .map(|f| f.full_name.clone())
        .collect();
    (count, bytes, samples)
}

fn is_rule_covered(candidate: &Rule, existing: &[Rule]) -> bool {
    let cand_sig = primary_signature(candidate);
    if cand_sig.is_empty() {
        return false;
    }
    existing.iter().any(|r| {
        if r.name.eq_ignore_ascii_case(&candidate.name) {
            return true;
        }
        let ex_sig = primary_signature(r);
        !ex_sig.is_empty() && cand_sig.iter().all(|s| ex_sig.contains(s))
    })
}

fn primary_signature(rule: &Rule) -> Vec<String> {
    let mut sig = Vec::new();
    for node in &rule.conditions {
        if let ConditionNode::Condition { field, value, .. } = node {
            match field {
                ConditionField::Kind => {
                    if let Some(k) = value.kind {
                        sig.push(format!("kind:{:?}", k));
                    }
                }
                ConditionField::IsDuplicate => {
                    if value.bool_val == Some(true) {
                        sig.push("dup:true".into());
                    }
                }
                ConditionField::SourceDomain => {
                    if let Some(ref d) = value.text {
                        sig.push(format!("domain:{}", d.to_lowercase()));
                    }
                }
                ConditionField::Extension => {
                    if let Some(ref e) = value.text {
                        sig.push(format!("ext:{}", e.to_lowercase()));
                    }
                }
                ConditionField::Name => {
                    if let Some(ref t) = value.text {
                        sig.push(format!("name:{}", t.to_lowercase()));
                    }
                }
                _ => {}
            }
        }
    }
    sig
}

fn tokenize_stem(stem: &str) -> Vec<String> {
    stem.split(|c: char| !c.is_alphanumeric())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| s.len() >= 3 && !s.chars().all(|c| c.is_ascii_digit()))
        .filter(|s| !STOPWORDS.contains(&s.as_str()))
        .collect()
}

fn title_case(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn build_ai_recommendation_prompt(summary: &DirScanSummary, existing_rules: &[Rule]) -> String {
    let kinds: Vec<String> = summary
        .kind_counts
        .iter()
        .map(|k| format!("{:?}: {}", k.kind, k.count))
        .collect();
    let exts: Vec<String> = summary
        .top_extensions
        .iter()
        .take(8)
        .map(|e| format!(".{} ({})", e.extension, e.count))
        .collect();
    let domains: Vec<String> = summary
        .top_domains
        .iter()
        .map(|d| format!("{} ({})", d.domain, d.count))
        .collect();
    let tokens: Vec<String> = summary
        .recurring_tokens
        .iter()
        .map(|t| format!("{} ({})", t.token, t.count))
        .collect();
    let existing: Vec<String> = existing_rules.iter().map(|r| r.name.clone()).collect();

    format!(
        "Recommend 2 to 4 practical Filo organization rules for this folder based on its scan summary.\n\
         Total files: {}, Total size: {}\n\
         File kinds: {}\n\
         Top extensions: {}\n\
         Download domains: {}\n\
         Recurring filename tokens: {}\n\
         Existing rules to avoid duplicating: {}\n\
         Use SortIntoSubfolder with AutoRename (or Trash only for clear temporary/installer cleanup).",
        summary.total_files,
        format_bytes(summary.total_bytes),
        if kinds.is_empty() { "none".into() } else { kinds.join(", ") },
        if exts.is_empty() { "none".into() } else { exts.join(", ") },
        if domains.is_empty() { "none".into() } else { domains.join(", ") },
        if tokens.is_empty() { "none".into() } else { tokens.join(", ") },
        if existing.is_empty() { "none".into() } else { existing.join(", ") },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn scan_nonexistent_folder_returns_error() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("__nonexistent_filo_dir_12345__");
        let settings = AppSettings::default();
        let res = scan_directory_recommendations(
            missing.to_str().unwrap(),
            false,
            None,
            &[],
            &settings,
        );
        assert!(res.is_err());
    }

    #[test]
    fn scan_empty_folder_returns_zero_recommendations() {
        let dir = tempdir().unwrap();
        let settings = AppSettings::default();
        let res = scan_directory_recommendations(
            dir.path().to_str().unwrap(),
            false,
            None,
            &[],
            &settings,
        )
        .unwrap();
        assert_eq!(res.summary.total_files, 0);
        assert!(res.recommendations.is_empty());
    }

    #[test]
    fn scan_detects_duplicates_documents_archives_and_tokens() {
        let dir = tempdir().unwrap();
        let settings = AppSettings::default();

        // 4 documents with recurring token "invoice"
        for i in 1..=4 {
            let p = dir.path().join(format!("invoice_2026_{}.pdf", i));
            fs::write(&p, format!("PDF content {}", i)).unwrap();
        }
        // 1 exact duplicate of invoice_2026_1.pdf
        fs::write(dir.path().join("invoice_2026_1_copy.pdf"), "PDF content 1").unwrap();

        // 2 archives
        for i in 1..=2 {
            let mut f = fs::File::create(dir.path().join(format!("bundle_{}.zip", i))).unwrap();
            f.write_all(b"PK\x03\x04dummy").unwrap();
        }

        let res = scan_directory_recommendations(
            dir.path().to_str().unwrap(),
            false,
            None,
            &[],
            &settings,
        )
        .unwrap();

        let ids: Vec<&str> = res.recommendations.iter().map(|r| r.id.as_str()).collect();
        assert!(ids.contains(&"rec-duplicates"), "missing rec-duplicates: {:?}", ids);
        assert!(ids.contains(&"rec-documents"), "missing rec-documents: {:?}", ids);
        assert!(ids.contains(&"rec-archives"), "missing rec-archives: {:?}", ids);
        assert!(
            ids.iter().any(|id| id.starts_with("rec-token-invoice")),
            "missing recurring token invoice: {:?}",
            ids
        );
    }

    #[test]
    fn marks_already_covered_when_matching_rule_exists() {
        let dir = tempdir().unwrap();
        let settings = AppSettings::default();
        for i in 1..=3 {
            fs::write(dir.path().join(format!("archive_{}.zip", i)), b"PK").unwrap();
        }

        let existing = vec![Rule {
            id: "r1".into(),
            name: "Existing Archive Rule".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![cond_kind(FileKind::Archive)],
            actions: vec![Action::SortIntoSubfolder {
                id: "a1".into(),
                pattern: "Archives".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        }];

        let res = scan_directory_recommendations(
            dir.path().to_str().unwrap(),
            false,
            None,
            &existing,
            &settings,
        )
        .unwrap();

        let arch_rec = res
            .recommendations
            .iter()
            .find(|r| r.id == "rec-archives")
            .expect("expected archive recommendation");
        assert!(arch_rec.already_covered);
    }
}
