use std::path::PathBuf;

use regex::Regex;
use uuid::Uuid;

use crate::models::{
    Action, ConditionField, ConditionNode, ConditionOperator, ConditionValue, ConflictPolicy,
    DurationUnit, FileKind, GeneratedRulesResult, MatchMode, Rule, SampleFilesSummary, SizeUnit,
};

pub fn parse_plain_english(
    prompt: &str,
    folder_path: Option<&str>,
    sample_summary: Option<&SampleFilesSummary>,
) -> GeneratedRulesResult {
    let normalized_prompt = preprocess_vietnamese_prompt(prompt);
    let clauses = split_into_rule_clauses(&normalized_prompt);
    let mut rules = Vec::new();
    let mut warnings = Vec::new();
    let mut summaries = Vec::new();

    for (idx, clause) in clauses.iter().enumerate() {
        let (rule, clause_warnings, clause_summary) =
            parse_single_clause(clause, idx, folder_path, sample_summary);
        warnings.extend(clause_warnings);
        summaries.push(clause_summary);
        rules.push(rule);
    }

    if rules.is_empty() {
        warnings.push("Enter a description of what files to match and what to do with them.".into());
    }

    let explanation = if summaries.is_empty() {
        "No rules generated.".to_string()
    } else if summaries.len() == 1 {
        summaries[0].clone()
    } else {
        format!(
            "Generated {} rules: {}",
            summaries.len(),
            summaries.join(" | ")
        )
    };

    GeneratedRulesResult {
        rules,
        engine_used: "offline".to_string(),
        explanation,
        warnings,
        verifications: Vec::new(),
        sample_summary: sample_summary.cloned(),
    }
}

fn split_into_rule_clauses(prompt: &str) -> Vec<String> {
    let bullet_re = Regex::new(r"^\s*(?:[-*•]|\d+[.)])\s+").unwrap();
    let mut out = Vec::new();

    for line in prompt.lines() {
        for part in line.split(';') {
            let cleaned = bullet_re.replace(part.trim(), "").trim().to_string();
            if !cleaned.is_empty() {
                out.push(cleaned);
            }
        }
    }
    out
}

fn parse_single_clause(
    clause: &str,
    index: usize,
    _folder_path: Option<&str>,
    sample_summary: Option<&SampleFilesSummary>,
) -> (Rule, Vec<String>, String) {
    let mut warnings = Vec::new();
    let lower = clause.to_lowercase();

    // First extract actions and note any destination target text so we don't mistake
    // folder names like "Documents/Invoices" or "Screenshots" for condition keywords.
    let (actions, dest_span_lower, action_warnings) = parse_actions(clause, &lower);
    warnings.extend(action_warnings);

    // Build condition-only text by removing trailing destination phrases if present
    let cond_text = if let Some(ref span) = dest_span_lower {
        lower.replace(span, " ")
    } else {
        lower.clone()
    };

    let mut conditions = parse_conditions(clause, &cond_text, &lower);
    let mut inferred_from_samples = false;
    if let Some(summary) = sample_summary.filter(|s| !s.files.is_empty()) {
        inferred_from_samples = enrich_conditions_from_samples(&mut conditions, summary);
    }

    if conditions.is_empty() {
        warnings.push(format!(
            "Rule #{} ('{}'): could not detect specific file conditions; please add a condition in the visual editor.",
            index + 1,
            truncate(clause, 42)
        ));
    }
    if actions.is_empty() {
        warnings.push(format!(
            "Rule #{} ('{}'): could not detect an action (move, rename, sort, zip, recycle); please add an action.",
            index + 1,
            truncate(clause, 42)
        ));
    }

    let name = build_rule_name(clause, &conditions, &actions, index);
    let summary = if inferred_from_samples {
        format!(
            "'{}' ({} condition group/row(s) inferred with sample file traits → {} action(s))",
            name,
            conditions.len(),
            actions.len()
        )
    } else {
        format!(
            "'{}' ({} condition group/row(s) → {} action(s))",
            name,
            conditions.len(),
            actions.len()
        )
    };

    let rule = Rule {
        id: Uuid::new_v4().to_string(),
        name,
        enabled: true,
        color: None,
        match_mode: MatchMode::All,
        conditions,
        actions,
    };

    (rule, warnings, summary)
}

fn enrich_conditions_from_samples(
    conditions: &mut Vec<ConditionNode>,
    summary: &SampleFilesSummary,
) -> bool {
    let mut changed = false;
    let has_type = has_condition_field(conditions, &[ConditionField::Extension, ConditionField::Kind]);
    let has_name = has_condition_field(
        conditions,
        &[
            ConditionField::Name,
            ConditionField::FullName,
            ConditionField::Contents,
        ],
    );

    if !has_type {
        if summary.shared_extensions.len() == 1 {
            conditions.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Extension,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some(summary.shared_extensions[0].clone()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
            changed = true;
        } else if (2..=4).contains(&summary.shared_extensions.len()) {
            let children = summary
                .shared_extensions
                .iter()
                .map(|ext| ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Extension,
                    operator: ConditionOperator::Is,
                    value: ConditionValue {
                        text: Some(ext.clone()),
                        ..Default::default()
                    },
                    case_sensitive: false,
                })
                .collect();
            conditions.push(ConditionNode::Group {
                id: Uuid::new_v4().to_string(),
                match_mode: MatchMode::Any,
                children,
            });
            changed = true;
        } else if let Some(kind) = summary.shared_kind {
            conditions.push(kind_condition(kind));
            changed = true;
        }
    }

    if !has_name && !summary.common_tokens.is_empty() {
        if summary.files.len() >= 2 {
            // Prefer tokens that appear in every picked sample file; otherwise OR up to 3 common tokens.
            let universal: Vec<String> = summary
                .common_tokens
                .iter()
                .filter(|tok| {
                    summary
                        .files
                        .iter()
                        .all(|f| f.stem.to_lowercase().contains(tok.as_str()))
                })
                .take(2)
                .cloned()
                .collect();

            if !universal.is_empty() {
                for tok in universal {
                    conditions.push(ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::Contains,
                        value: ConditionValue {
                            text: Some(tok),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    });
                }
                changed = true;
            } else {
                let picked: Vec<ConditionNode> = summary
                    .common_tokens
                    .iter()
                    .take(3)
                    .map(|tok| ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::Contains,
                        value: ConditionValue {
                            text: Some(tok.clone()),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    })
                    .collect();
                if picked.len() == 1 {
                    conditions.extend(picked);
                } else if !picked.is_empty() {
                    conditions.push(ConditionNode::Group {
                        id: Uuid::new_v4().to_string(),
                        match_mode: MatchMode::Any,
                        children: picked,
                    });
                }
                changed = true;
            }
        } else if conditions.is_empty() || summary.shared_extensions.is_empty() {
            conditions.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Name,
                operator: ConditionOperator::Contains,
                value: ConditionValue {
                    text: Some(summary.common_tokens[0].clone()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
            changed = true;
        }
    }

    changed
}

fn has_condition_field(nodes: &[ConditionNode], fields: &[ConditionField]) -> bool {
    nodes.iter().any(|n| match n {
        ConditionNode::Condition { field, .. } => fields.contains(field),
        ConditionNode::Group { children, .. } => has_condition_field(children, fields),
    })
}

fn parse_conditions(raw: &str, cond_lower: &str, full_lower: &str) -> Vec<ConditionNode> {
    let mut nodes = Vec::new();

    // 1. Extensions (.pdf, .exe, .msi, or bare uppercase/known extension names)
    let exts = extract_extensions(cond_lower);
    if exts.len() == 1 {
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::Extension,
            operator: ConditionOperator::Is,
            value: ConditionValue {
                text: Some(exts[0].clone()),
                ..Default::default()
            },
            case_sensitive: false,
        });
    } else if exts.len() > 1 {
        let children = exts
            .into_iter()
            .map(|ext| ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Extension,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some(ext),
                    ..Default::default()
                },
                case_sensitive: false,
            })
            .collect();
        nodes.push(ConditionNode::Group {
            id: Uuid::new_v4().to_string(),
            match_mode: MatchMode::Any,
            children,
        });
    }

    // 2. File Kinds (if not already strictly matched by extension, or when kind words are used)
    let detected_kinds = extract_kinds(cond_lower);
    if nodes.is_empty() || has_explicit_kind_word(cond_lower) {
        if detected_kinds.len() == 1 {
            // Avoid redundant Kind condition if a single extension already uniquely defines it
            // unless it's screenshots/explicit kind
            if nodes.is_empty() || full_lower.contains("screenshot") {
                nodes.push(kind_condition(detected_kinds[0]));
            }
        } else if detected_kinds.len() > 1 {
            nodes.push(ConditionNode::Group {
                id: Uuid::new_v4().to_string(),
                match_mode: MatchMode::Any,
                children: detected_kinds.into_iter().map(kind_condition).collect(),
            });
        }
    }

    // 3. Explicit Name / FullName / Contents / Regex phrases
    let mut has_explicit_name = false;

    // Contents contain "..."
    let contents_re =
        Regex::new(r#"(?i)(?:contents?|text|inside)\s+(?:contain|contains|include|includes|with|matching)\s+["']([^"']+)["']"#)
            .unwrap();
    for cap in contents_re.captures_iter(raw) {
        if let Some(m) = cap.get(1) {
            nodes.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Contents,
                operator: ConditionOperator::Contains,
                value: ConditionValue {
                    text: Some(m.as_str().to_string()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
        }
    }

    // Regex /.../
    let regex_re = Regex::new(r"(?i)(?:matching\s+regex|regex)\s+/([^/]+)/").unwrap();
    for cap in regex_re.captures_iter(raw) {
        if let Some(m) = cap.get(1) {
            has_explicit_name = true;
            nodes.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Name,
                operator: ConditionOperator::MatchesRegex,
                value: ConditionValue {
                    text: Some(m.as_str().to_string()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
        }
    }

    // Negative contains: not containing "..." / excluding "..."
    let not_contains_re =
        Regex::new(r#"(?i)(?:not\s+containing|doesn't\s+contain|does\s+not\s+contain|excluding)\s+["']?([A-Za-z0-9_.\- ]+)["']?"#)
            .unwrap();
    for cap in not_contains_re.captures_iter(raw) {
        if let Some(m) = cap.get(1) {
            let txt = m.as_str().trim();
            if !txt.is_empty() {
                has_explicit_name = true;
                nodes.push(ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Name,
                    operator: ConditionOperator::DoesNotContain,
                    value: ConditionValue {
                        text: Some(txt.to_string()),
                        ..Default::default()
                    },
                    case_sensitive: false,
                });
            }
        }
    }

    // Starts with / Ends with / Contains / Named
    let name_phrase_re = Regex::new(
        r#"(?i)\b(starts?\s+with|starting\s+with|ends?\s+with|ending\s+with|containing|contains|named|called)\s+["']([^"']+)["']"#,
    )
    .unwrap();
    for cap in name_phrase_re.captures_iter(raw) {
        let op_word = cap.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
        let val = cap.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
        if val.is_empty() {
            continue;
        }
        has_explicit_name = true;
        let operator = if op_word.starts_with("start") {
            ConditionOperator::StartsWith
        } else if op_word.starts_with("end") {
            ConditionOperator::EndsWith
        } else {
            ConditionOperator::Contains
        };
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::Name,
            operator,
            value: ConditionValue {
                text: Some(val),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    // Unquoted starts/ends/containing single word
    if !has_explicit_name {
        let unquoted_re = Regex::new(
            r"(?i)\b(starts?\s+with|starting\s+with|ends?\s+with|ending\s+with|containing|contains|named|called)\s+([A-Za-z0-9_.\-]+)",
        )
        .unwrap();
        for cap in unquoted_re.captures_iter(raw) {
            let op_word = cap.get(1).map(|m| m.as_str().to_lowercase()).unwrap_or_default();
            let val = cap.get(2).map(|m| m.as_str().trim().to_string()).unwrap_or_default();
            if val.is_empty() || matches!(val.to_lowercase().as_str(), "the" | "a" | "an") {
                continue;
            }
            // Skip if this phrase was part of a contents check
            if cond_lower.contains(&format!("contents {}", op_word)) {
                continue;
            }
            has_explicit_name = true;
            let operator = if op_word.starts_with("start") {
                ConditionOperator::StartsWith
            } else if op_word.starts_with("end") {
                ConditionOperator::EndsWith
            } else {
                ConditionOperator::Contains
            };
            nodes.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::Name,
                operator,
                value: ConditionValue {
                    text: Some(val),
                    ..Default::default()
                },
                case_sensitive: false,
            });
        }
    }

    // 4. Semantic filename keywords (only if not already covered by explicit name)
    if !has_explicit_name {
        let semantic_keywords = [
            ("screenshot", "screenshot"),
            ("invoice", "invoice"),
            ("receipt", "receipt"),
            ("resume", "resume"),
            ("contract", "contract"),
            ("report", "report"),
            ("backup", "backup"),
            ("statement", "statement"),
            ("budget", "budget"),
            ("tax", "tax"),
        ];
        for (needle, token) in semantic_keywords {
            let kw_re = Regex::new(&format!(r"\b{}s?\b", needle)).unwrap();
            if kw_re.is_match(cond_lower) {
                nodes.push(ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Name,
                    operator: ConditionOperator::Contains,
                    value: ConditionValue {
                        text: Some(token.to_string()),
                        ..Default::default()
                    },
                    case_sensitive: false,
                });
                break;
            }
        }
    }

    // 5. Size conditions
    if let Some(size_cond) = parse_size_condition(cond_lower) {
        nodes.push(size_cond);
    }

    // 6. Date / Age conditions
    if let Some(date_cond) = parse_date_condition(cond_lower) {
        nodes.push(date_cond);
    }

    // 7. Rich metadata conditions (Download source, duplicates, orientation, resolution, flags)
    let source_re = Regex::new(
        r"(?i)\b(?:downloaded\s+from|from\s+domain|from\s+site|from)\s+([a-z0-9\-]+(?:\.[a-z0-9\-]+)+)",
    )
    .unwrap();
    if let Some(cap) = source_re.captures(cond_lower) {
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::SourceDomain,
            operator: ConditionOperator::Contains,
            value: ConditionValue {
                text: Some(cap[1].trim_start_matches("www.").to_string()),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    if Regex::new(r"\bduplicates?\b").unwrap().is_match(cond_lower) {
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::IsDuplicate,
            operator: ConditionOperator::Is,
            value: ConditionValue {
                bool_val: Some(true),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    if Regex::new(r"\bhidden\b").unwrap().is_match(cond_lower) {
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::IsHidden,
            operator: ConditionOperator::Is,
            value: ConditionValue {
                bool_val: Some(true),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    if Regex::new(r"\bread[- ]?only\b").unwrap().is_match(cond_lower) {
        nodes.push(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::IsReadOnly,
            operator: ConditionOperator::Is,
            value: ConditionValue {
                bool_val: Some(true),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    for orient in ["landscape", "portrait", "square"] {
        if Regex::new(&format!(r"\b{}\b", orient)).unwrap().is_match(cond_lower) {
            nodes.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::ImageOrientation,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some(orient.to_string()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
            break;
        }
    }

    for (pat, res_label) in [
        (r"\b4k\b", "4K"),
        (r"\b1440p\b", "1440p"),
        (r"\b1080p\b", "1080p"),
        (r"\b720p\b", "720p"),
        (r"\b480p\b", "480p"),
    ] {
        if Regex::new(pat).unwrap().is_match(cond_lower) {
            nodes.push(ConditionNode::Condition {
                id: Uuid::new_v4().to_string(),
                field: ConditionField::VideoResolution,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some(res_label.to_string()),
                    ..Default::default()
                },
                case_sensitive: false,
            });
            break;
        }
    }

    nodes
}

fn kind_condition(kind: FileKind) -> ConditionNode {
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

fn extract_extensions(lower: &str) -> Vec<String> {
    let known = [
        "pdf", "docx", "doc", "xlsx", "xls", "csv", "tsv", "pptx", "ppt", "png", "jpg", "jpeg",
        "webp", "gif", "svg", "bmp", "heic", "ico", "avif", "mp4", "mkv", "mov", "avi", "webm",
        "mp3", "wav", "flac", "aac", "ogg", "m4a", "exe", "msi", "msix", "bat", "ps1", "zip",
        "rar", "7z", "tar", "gz", "txt", "md", "log", "json", "yaml", "yml", "xml", "html", "css",
        "js", "ts", "py", "rs", "psd", "iso",
    ];
    let mut found = Vec::new();

    // Dotted extensions like .exe, .msi, .pdf
    let dot_re = Regex::new(r"(?:^|[\s,(/])\.([a-z0-9]{1,8})\b").unwrap();
    for cap in dot_re.captures_iter(lower) {
        let ext = cap[1].to_string();
        if known.contains(&ext.as_str()) && !found.contains(&ext) {
            found.push(ext);
        }
    }

    // Bare extension words like "pdf invoices", "csv files", "mp4s"
    for ext in known {
        let bare_re = Regex::new(&format!(r"\b{}s?\b", regex::escape(ext))).unwrap();
        if bare_re.is_match(lower) && !found.contains(&ext.to_string()) {
            // Avoid matching "doc" if "document" matched
            if ext == "doc" && Regex::new(r"\bdocuments?\b").unwrap().is_match(lower) {
                continue;
            }
            if ext == "log" && Regex::new(r"\blogin\b").unwrap().is_match(lower) {
                continue;
            }
            found.push(ext.to_string());
        }
    }

    found
}

fn has_explicit_kind_word(lower: &str) -> bool {
    let re = Regex::new(
        r"\b(images?|photos?|pictures?|pics?|screenshots?|documents?|spreadsheets?|presentations?|videos?|movies?|clips?|audio|music|songs?|archives?|installers?|executables?|programs?|folders?)\b",
    )
    .unwrap();
    re.is_match(lower)
}

fn extract_kinds(lower: &str) -> Vec<FileKind> {
    let mut kinds = Vec::new();
    let checks: &[(&str, FileKind)] = &[
        (r"\b(images?|photos?|pictures?|pics?|screenshots?)\b", FileKind::Image),
        (r"\b(documents?|ebooks?)\b", FileKind::Document),
        (r"\b(spreadsheets?|excel|workbooks?)\b", FileKind::Spreadsheet),
        (r"\b(presentations?|powerpoints?|slides?)\b", FileKind::Presentation),
        (r"\b(videos?|movies?|clips?|recordings?)\b", FileKind::Video),
        (r"\b(audio|music|songs?|podcasts?)\b", FileKind::Audio),
        (r"\b(archives?|compressed)\b", FileKind::Archive),
        (r"\b(installers?|setup\s+files?|executables?|programs?)\b", FileKind::Installer),
        (r"\b(code|source\s+files?|scripts?)\b", FileKind::Code),
        (r"\b(folders?|directories)\b", FileKind::Folder),
    ];
    for (pat, kind) in checks {
        if Regex::new(pat).unwrap().is_match(lower) && !kinds.contains(kind) {
            kinds.push(*kind);
        }
    }
    kinds
}

fn parse_size_condition(lower: &str) -> Option<ConditionNode> {
    let between_re = Regex::new(
        r"\bbetween\s+(\d+(?:\.\d+)?)\s*(b|bytes?|kb|mb|gb)?\s+and\s+(\d+(?:\.\d+)?)\s*(b|bytes?|kb|mb|gb)\b",
    )
    .unwrap();
    if let Some(cap) = between_re.captures(lower) {
        let n1 = cap[1].parse::<f64>().ok()?;
        let n2 = cap[3].parse::<f64>().ok()?;
        let unit = parse_size_unit(&cap[4]);
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::Size,
            operator: ConditionOperator::Between,
            value: ConditionValue {
                number: Some(n1),
                number_max: Some(n2),
                size_unit: Some(unit),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    let gt_re = Regex::new(
        r"(?:larger\s+than|bigger\s+than|greater\s+than|more\s+than|over|above|>)\s+(\d+(?:\.\d+)?)\s*(b|bytes?|kb|mb|gb)\b",
    )
    .unwrap();
    if let Some(cap) = gt_re.captures(lower) {
        let n = cap[1].parse::<f64>().ok()?;
        let unit = parse_size_unit(&cap[2]);
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::Size,
            operator: ConditionOperator::GreaterThan,
            value: ConditionValue {
                number: Some(n),
                size_unit: Some(unit),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    let lt_re = Regex::new(
        r"(?:smaller\s+than|less\s+than|under|below|<)\s+(\d+(?:\.\d+)?)\s*(b|bytes?|kb|mb|gb)\b",
    )
    .unwrap();
    if let Some(cap) = lt_re.captures(lower) {
        let n = cap[1].parse::<f64>().ok()?;
        let unit = parse_size_unit(&cap[2]);
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field: ConditionField::Size,
            operator: ConditionOperator::LessThan,
            value: ConditionValue {
                number: Some(n),
                size_unit: Some(unit),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    None
}

fn parse_size_unit(raw: &str) -> SizeUnit {
    match raw.trim() {
        "b" | "byte" | "bytes" => SizeUnit::Bytes,
        "kb" => SizeUnit::Kb,
        "gb" => SizeUnit::Gb,
        _ => SizeUnit::Mb,
    }
}

fn parse_date_condition(lower: &str) -> Option<ConditionNode> {
    let field = if lower.contains("taken") || lower.contains("shot") {
        ConditionField::DateTaken
    } else if lower.contains("untouched")
        || lower.contains("not opened")
        || lower.contains("not accessed")
        || lower.contains("opened")
        || lower.contains("accessed")
    {
        ConditionField::DateAccessed
    } else if lower.contains("modified") || lower.contains("updated") || lower.contains("touched") {
        ConditionField::DateModified
    } else if lower.contains("created") {
        ConditionField::DateCreated
    } else {
        ConditionField::DateAdded
    };

    let older_re = Regex::new(
        r"(?:older\s+than|more\s+than|not\s+(?:modified|updated|touched|added|created|opened|accessed)\s+in(?:\s+the\s+last)?|untouched\s+for|unused\s+for)\s+(\d+)\s+(minute|hour|day|week|month)s?",
    )
    .unwrap();
    if let Some(cap) = older_re.captures(lower) {
        let amt = cap[1].parse::<u64>().ok()?;
        let unit = parse_duration_unit(&cap[2]);
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field,
            operator: ConditionOperator::NotInLast,
            value: ConditionValue {
                duration_amount: Some(amt),
                duration_unit: Some(unit),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    let in_last_re = Regex::new(
        r"(?:in\s+the\s+last|within(?:\s+the\s+last)?|newer\s+than|last)\s+(\d+)\s+(minute|hour|day|week|month)s?",
    )
    .unwrap();
    if let Some(cap) = in_last_re.captures(lower) {
        let amt = cap[1].parse::<u64>().ok()?;
        let unit = parse_duration_unit(&cap[2]);
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field,
            operator: ConditionOperator::InLast,
            value: ConditionValue {
                duration_amount: Some(amt),
                duration_unit: Some(unit),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    let before_re = Regex::new(r"\bbefore\s+(\d{4}-\d{2}-\d{2})\b").unwrap();
    if let Some(cap) = before_re.captures(lower) {
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field,
            operator: ConditionOperator::Before,
            value: ConditionValue {
                date: Some(cap[1].to_string()),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    let after_re = Regex::new(r"\bafter\s+(\d{4}-\d{2}-\d{2})\b").unwrap();
    if let Some(cap) = after_re.captures(lower) {
        return Some(ConditionNode::Condition {
            id: Uuid::new_v4().to_string(),
            field,
            operator: ConditionOperator::After,
            value: ConditionValue {
                date: Some(cap[1].to_string()),
                ..Default::default()
            },
            case_sensitive: false,
        });
    }

    None
}

fn parse_duration_unit(raw: &str) -> DurationUnit {
    match raw {
        "minute" => DurationUnit::Minutes,
        "hour" => DurationUnit::Hours,
        "week" => DurationUnit::Weeks,
        "month" => DurationUnit::Months,
        _ => DurationUnit::Days,
    }
}

fn parse_actions(raw: &str, lower: &str) -> (Vec<Action>, Option<String>, Vec<String>) {
    let mut actions = Vec::new();
    let mut warnings = Vec::new();
    let mut dest_span_lower: Option<String> = None;

    // 1. Rename action (runs before move/sort)
    if let Some(rename_act) = parse_rename_action(raw, lower) {
        actions.push(rename_act);
    }

    // 2. Archive ZIP
    let wants_zip = Regex::new(r"\b(zip|compress)\b").unwrap().is_match(lower)
        || lower.contains("archive") && lower.contains("zip");
    if wants_zip {
        let delete_orig = Regex::new(r"\b(delete|remove|trash)\s+(?:the\s+)?originals?\b")
            .unwrap()
            .is_match(lower);
        let zip_dest = extract_zip_destination(raw).unwrap_or_else(|| "Archives/{name}.zip".into());
        actions.push(Action::ArchiveZip {
            id: Uuid::new_v4().to_string(),
            destination_pattern: zip_dest,
            delete_original: delete_orig,
            conflict_policy: ConflictPolicy::AutoRename,
        });
        return (actions, dest_span_lower, warnings);
    }

    // 3. Explicit Recycle Bin / Delete (when not "delete original")
    if lower.contains("permanently delete") || lower.contains("delete permanently") {
        actions.push(Action::DeletePermanently {
            id: Uuid::new_v4().to_string(),
            confirmed: false,
        });
        warnings.push(
            "Permanent delete was left unconfirmed for safety — check the confirmation box in the rule editor to activate it."
                .into(),
        );
        return (actions, dest_span_lower, warnings);
    }

    let wants_trash = lower.contains("recycle bin")
        || Regex::new(r"\b(trash|recycle)\b").unwrap().is_match(lower)
        || Regex::new(r"\b(delete|remove)\b").unwrap().is_match(lower)
            && !lower.contains("delete original");
    if wants_trash {
        actions.push(Action::Trash {
            id: Uuid::new_v4().to_string(),
        });
        return (actions, dest_span_lower, warnings);
    }

    // 4. Sort by Year/Month/Type/Extension OR explicit Move/Copy/Sort target
    let is_copy = Regex::new(r"\b(copy|duplicate|back\s*up)\b").unwrap().is_match(lower);

    if let Some((pattern, span)) = parse_sort_by_pattern(raw, lower) {
        dest_span_lower = span;
        actions.push(Action::SortIntoSubfolder {
            id: Uuid::new_v4().to_string(),
            pattern,
            conflict_policy: ConflictPolicy::AutoRename,
        });
        return (actions, dest_span_lower, warnings);
    }

    if let Some((target_raw, span)) = extract_destination_phrase(raw) {
        dest_span_lower = Some(span.to_lowercase());
        let cleaned = target_raw
            .trim()
            .trim_matches(|c| c == '"' || c == '\'' || c == '.' || c == ',')
            .to_string();

        if !cleaned.is_empty() {
            if let Some(abs) = resolve_absolute_or_library_path(&cleaned, lower) {
                if is_copy {
                    actions.push(Action::Copy {
                        id: Uuid::new_v4().to_string(),
                        destination: abs,
                        conflict_policy: ConflictPolicy::AutoRename,
                    });
                } else {
                    actions.push(Action::Move {
                        id: Uuid::new_v4().to_string(),
                        destination: abs,
                        conflict_policy: ConflictPolicy::AutoRename,
                    });
                }
            } else if is_copy {
                actions.push(Action::Copy {
                    id: Uuid::new_v4().to_string(),
                    destination: cleaned,
                    conflict_policy: ConflictPolicy::AutoRename,
                });
            } else {
                actions.push(Action::SortIntoSubfolder {
                    id: Uuid::new_v4().to_string(),
                    pattern: cleaned.replace('\\', "/"),
                    conflict_policy: ConflictPolicy::AutoRename,
                });
            }
        }
    }

    (actions, dest_span_lower, warnings)
}

fn parse_rename_action(raw: &str, lower: &str) -> Option<Action> {
    if lower.contains("date prefix")
        || lower.contains("prefix with date")
        || lower.contains("prefix with the date")
        || (lower.contains("rename") && lower.contains("date"))
    {
        return Some(Action::Rename {
            id: Uuid::new_v4().to_string(),
            pattern: "{date_created:YYYY-MM-DD} - {name}.{ext}".to_string(),
            conflict_policy: ConflictPolicy::AutoRename,
        });
    }

    let rename_to_re = Regex::new(r#"(?i)\brename\b.*?\bto\s+["']([^"']+)["']"#).unwrap();
    if let Some(cap) = rename_to_re.captures(raw) {
        let pat = normalize_friendly_tokens(&cap[1]);
        return Some(Action::Rename {
            id: Uuid::new_v4().to_string(),
            pattern: pat,
            conflict_policy: ConflictPolicy::AutoRename,
        });
    }

    None
}

fn normalize_friendly_tokens(input: &str) -> String {
    input
        .replace("<date>", "{date_created:YYYY-MM-DD}")
        .replace("[date]", "{date_created:YYYY-MM-DD}")
        .replace("<year>", "{date_created:YYYY}")
        .replace("<month>", "{date_created:MM}")
        .replace("<name>", "{name}")
        .replace("[name]", "{name}")
        .replace("<ext>", "{ext}")
        .replace("[ext]", "{ext}")
}

fn parse_sort_by_pattern(raw: &str, lower: &str) -> Option<(String, Option<String>)> {
    let prefix_re = Regex::new(
        r#"(?i)\b(?:sort|organize|file|put|move)\b.*?(\b(?:into|to|in)\s+["']?([A-Za-z0-9_.\-/\\ ]+?)["']?\s+(?:by|grouped\s+by)\s+(year\s*(?:and|/)\s*month|year|month|type|kind|extension))"#,
    )
    .unwrap();

    if let Some(cap) = prefix_re.captures(raw) {
        let span = cap[1].to_lowercase();
        let folder_part = cap[2].trim().replace('\\', "/");
        let by_part = cap[3].to_lowercase();
        let date_tokens = by_phrase_to_tokens(&by_part);
        let pattern = if folder_part.is_empty() {
            date_tokens
        } else {
            format!("{}/{}", folder_part.trim_end_matches('/'), date_tokens)
        };
        return Some((pattern, Some(span)));
    }

    let by_re = Regex::new(
        r"(?i)\b(?:by|grouped\s+by|into\s+folders?\s+by)\s+(year\s*(?:and|/)\s*month|year|month|type|kind|extension)\b",
    )
    .unwrap();
    if let Some(cap) = by_re.captures(lower) {
        let tokens = by_phrase_to_tokens(&cap[1]);
        return Some((tokens, None));
    }

    None
}

fn by_phrase_to_tokens(by_part: &str) -> String {
    if by_part.contains("year") && by_part.contains("month") {
        "{date_modified:YYYY}/{date_modified:MM}".into()
    } else if by_part.contains("year") {
        "{date_modified:YYYY}".into()
    } else if by_part.contains("month") {
        "{date_modified:YYYY-MM}".into()
    } else if by_part.contains("extension") {
        "{ext}".into()
    } else {
        "{kind}".into()
    }
}

fn extract_zip_destination(raw: &str) -> Option<String> {
    let re = Regex::new(r#"(?i)\b(?:into|to|as)\s+["']?([A-Za-z0-9_.\-:/\\ ]+\.zip)["']?"#).unwrap();
    re.captures(raw).map(|c| c[1].trim().to_string())
}

fn extract_destination_phrase(raw: &str) -> Option<(String, String)> {
    // Match explicit move/copy/sort destination: "... (move|copy|sort|put|organize|file) ... (to|into|in) <dest>"
    let quoted_re = Regex::new(
        r#"(?i)\b(?:move|copy|duplicate|back\s*up|sort|organize|put|file|archive)\b.*?(\b(?:into|to|in)\s+(?:the\s+)?(?:folder\s+|subfolder\s+)?["']([^"']+)["'])"#,
    )
    .unwrap();
    if let Some(cap) = quoted_re.captures(raw) {
        return Some((cap[2].to_string(), cap[1].to_string()));
    }

    let unquoted_re = Regex::new(
        r"(?i)\b(?:move|copy|duplicate|back\s*up|sort|organize|put|file|archive)\b.*?(\b(?:into|to|in)\s+(?:the\s+)?(?:folder\s+|subfolder\s+)?([A-Za-z]:[\\/][^\n,;]+|[A-Za-z0-9_.\-/\\]+(?:/[A-Za-z0-9_.\-/\\ ]+)?))",
    )
    .unwrap();
    if let Some(cap) = unquoted_re.captures(raw) {
        let dest = cap[2]
            .trim()
            .trim_end_matches(" folder")
            .trim_end_matches(" subfolder")
            .trim()
            .to_string();
        if !dest.eq_ignore_ascii_case("recycle") && !dest.eq_ignore_ascii_case("trash") {
            return Some((dest, cap[1].to_string()));
        }
    }

    None
}

fn resolve_absolute_or_library_path(cleaned: &str, lower: &str) -> Option<String> {
    // Explicit Windows drive path or UNC path
    if (cleaned.len() >= 3 && cleaned.as_bytes()[1] == b':') || cleaned.starts_with(r"\\") {
        return Some(cleaned.to_string());
    }

    // Resolve well-known Windows user libraries when the user says "move ... to Documents/Invoices"
    let wants_external_move = Regex::new(r"\b(move|copy|back\s*up)\b").unwrap().is_match(lower)
        && !lower.contains("subfolder");
    if !wants_external_move {
        return None;
    }

    let normalized = cleaned.replace('\\', "/");
    let mut parts = normalized.splitn(2, '/');
    let first = parts.next()?.trim();
    let rest = parts.next().unwrap_or("").trim();

    let base: Option<PathBuf> = match first.to_lowercase().as_str() {
        "documents" => dirs::document_dir(),
        "pictures" => dirs::picture_dir(),
        "videos" => dirs::video_dir(),
        "music" => dirs::audio_dir(),
        "desktop" => dirs::desktop_dir(),
        "downloads" => dirs::download_dir(),
        _ => None,
    };

    base.map(|mut b| {
        if !rest.is_empty() {
            for seg in rest.split('/').filter(|s| !s.is_empty()) {
                b.push(seg);
            }
        }
        b.to_string_lossy().to_string()
    })
}

fn build_rule_name(
    clause: &str,
    _conditions: &[ConditionNode],
    actions: &[Action],
    index: usize,
) -> String {
    let trimmed = clause.trim();
    if !trimmed.is_empty() && trimmed.chars().count() <= 44 {
        let mut chars = trimmed.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_uppercase(), chars.as_str());
        }
    }
    if let Some(first_act) = actions.first() {
        let verb = match first_act {
            Action::Move { .. } => "Move Rule",
            Action::Copy { .. } => "Copy Rule",
            Action::Rename { .. } => "Rename Rule",
            Action::SortIntoSubfolder { .. } => "Sort Rule",
            Action::Trash { .. } => "Recycle Rule",
            Action::DeletePermanently { .. } => "Delete Rule",
            Action::ArchiveZip { .. } => "Archive ZIP Rule",
            Action::RunCommand { .. } => "Command Rule",
            Action::ContinueMatching { .. } => "Chained Rule",
        };
        return format!("{} #{}", verb, index + 1);
    }
    format!("Generated Rule #{}", index + 1)
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() > max_chars {
        let prefix: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{}...", prefix)
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pdf_invoices_older_than_7_days_to_documents() {
        let res = parse_plain_english(
            "Move PDF invoices older than 7 days to Documents/Invoices",
            None,
            None,
        );
        assert_eq!(res.engine_used, "offline");
        assert_eq!(res.rules.len(), 1);
        let rule = &res.rules[0];
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Extension,
                value: ConditionValue { text: Some(t), .. },
                ..
            } if t == "pdf"
        )));
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Name,
                operator: ConditionOperator::Contains,
                value: ConditionValue { text: Some(t), .. },
                ..
            } if t == "invoice"
        )));
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::DateAdded,
                operator: ConditionOperator::NotInLast,
                value: ConditionValue { duration_amount: Some(7), duration_unit: Some(DurationUnit::Days), .. },
                ..
            }
        )));
        assert!(matches!(rule.actions.first(), Some(Action::Move { .. })));
    }

    #[test]
    fn parses_multiple_extensions_into_any_group_and_trash() {
        let res = parse_plain_english(
            "Trash .exe and .msi installers not modified in 14 days",
            None,
            None,
        );
        assert_eq!(res.rules.len(), 1);
        let rule = &res.rules[0];
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Group {
                match_mode: MatchMode::Any,
                children,
                ..
            } if children.len() == 2
        )));
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::DateModified,
                operator: ConditionOperator::NotInLast,
                value: ConditionValue { duration_amount: Some(14), .. },
                ..
            }
        )));
        assert!(matches!(rule.actions.as_slice(), [Action::Trash { .. }]));
    }

    #[test]
    fn parses_screenshots_rename_and_sort_by_year() {
        let res = parse_plain_english(
            "Rename screenshots with date prefix and sort into Screenshots by year",
            None,
            None,
        );
        assert_eq!(res.rules.len(), 1);
        let rule = &res.rules[0];
        assert_eq!(rule.actions.len(), 2);
        assert!(matches!(&rule.actions[0], Action::Rename { pattern, .. } if pattern.contains("{date_created:YYYY-MM-DD}")));
        assert!(matches!(&rule.actions[1], Action::SortIntoSubfolder { pattern, .. } if pattern == "Screenshots/{date_modified:YYYY}"));
    }

    #[test]
    fn parses_large_videos_zip_and_delete_original() {
        let res = parse_plain_english(
            "Compress videos larger than 500 MB into zip and delete original",
            None,
            None,
        );
        assert_eq!(res.rules.len(), 1);
        let rule = &res.rules[0];
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Size,
                operator: ConditionOperator::GreaterThan,
                value: ConditionValue { number: Some(n), size_unit: Some(SizeUnit::Mb), .. },
                ..
            } if (*n - 500.0).abs() < 0.001
        )));
        assert!(matches!(
            rule.actions.as_slice(),
            [Action::ArchiveZip { delete_original: true, .. }]
        ));
    }

    #[test]
    fn permanent_delete_requires_confirmation() {
        let res = parse_plain_english("Permanently delete .tmp files older than 3 days", None, None);
        assert_eq!(res.rules.len(), 1);
        assert!(matches!(
            res.rules[0].actions.as_slice(),
            [Action::DeletePermanently { confirmed: false, .. }]
        ));
        assert!(!res.warnings.is_empty());
    }

    #[test]
    fn splits_multiline_prompts_into_multiple_rules() {
        let res = parse_plain_english(
            "1. Sort images by year and month\n2. Move .pdf files into PDFs",
            None,
            None,
        );
        assert_eq!(res.rules.len(), 2);
        assert!(matches!(
            res.rules[0].actions.as_slice(),
            [Action::SortIntoSubfolder { pattern, .. }] if pattern == "{date_modified:YYYY}/{date_modified:MM}"
        ));
        assert!(matches!(
            res.rules[1].actions.as_slice(),
            [Action::SortIntoSubfolder { pattern, .. }] if pattern == "PDFs"
        ));
    }

    #[test]
    fn enriches_vague_prompt_from_analyzed_sample_files() {
        use crate::models::SampleFileAnalysis;

        let summary = SampleFilesSummary {
            files: vec![
                SampleFileAnalysis {
                    path: r"C:\Downloads\Lesson 01 - Dialog.pdf".into(),
                    file_name: "Lesson 01 - Dialog.pdf".into(),
                    stem: "Lesson 01 - Dialog".into(),
                    extension: "pdf".into(),
                    kind: FileKind::Document,
                    size_bytes: 1024,
                    created_at: String::new(),
                    modified_at: String::new(),
                    text_preview: None,
                    metadata_hints: Vec::new(),
                },
                SampleFileAnalysis {
                    path: r"C:\Downloads\Lesson 02 - Dialog.pdf".into(),
                    file_name: "Lesson 02 - Dialog.pdf".into(),
                    stem: "Lesson 02 - Dialog".into(),
                    extension: "pdf".into(),
                    kind: FileKind::Document,
                    size_bytes: 2048,
                    created_at: String::new(),
                    modified_at: String::new(),
                    text_preview: None,
                    metadata_hints: Vec::new(),
                },
            ],
            shared_extensions: vec!["pdf".into()],
            shared_kind: Some(FileKind::Document),
            common_tokens: vec!["lesson".into(), "dialog".into()],
        };

        let res = parse_plain_english("Move these into English", None, Some(&summary));
        assert_eq!(res.rules.len(), 1);
        assert!(res.warnings.is_empty());
        let rule = &res.rules[0];
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Extension,
                value: ConditionValue { text: Some(t), .. },
                ..
            } if t == "pdf"
        )));
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Name,
                operator: ConditionOperator::Contains,
                value: ConditionValue { text: Some(t), .. },
                ..
            } if t == "lesson"
        )));
        assert!(matches!(
            rule.actions.as_slice(),
            [Action::SortIntoSubfolder { pattern, .. }] if pattern == "English"
        ));
    }

    #[test]
    fn parses_vietnamese_prompts() {
        let res = parse_plain_english("Di chuyển tệp PDF cũ hơn 7 ngày vào TaiLieu", None, None);
        assert_eq!(res.rules.len(), 1);
        let rule = &res.rules[0];
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                field: ConditionField::Extension,
                value: ConditionValue { text: Some(t), .. },
                ..
            } if t == "pdf"
        )));
        assert!(rule.conditions.iter().any(|c| matches!(
            c,
            ConditionNode::Condition {
                operator: ConditionOperator::NotInLast,
                value: ConditionValue { duration_amount: Some(7), duration_unit: Some(DurationUnit::Days), .. },
                ..
            }
        )));
        assert!(matches!(
            rule.actions.as_slice(),
            [Action::SortIntoSubfolder { pattern, .. }] if pattern == "TaiLieu"
        ));

        let res2 = parse_plain_english(
            "Đưa tệp cài đặt .exe và .msi cũ hơn 14 ngày vào thùng rác",
            None,
            None,
        );
        assert!(matches!(res2.rules[0].actions.as_slice(), [Action::Trash { .. }]));
    }
}

fn preprocess_vietnamese_prompt(raw: &str) -> String {
    if raw.is_ascii() {
        return raw.to_string();
    }

    let mut out = String::with_capacity(raw.len() + 32);
    let mut in_quotes = false;
    let mut quote_char = '"';
    let mut segment = String::new();

    for ch in raw.chars() {
        if in_quotes {
            out.push(ch);
            if ch == quote_char {
                in_quotes = false;
            }
        } else if ch == '"' || ch == '\'' {
            out.push_str(&translate_vi_segment(&segment));
            segment.clear();
            in_quotes = true;
            quote_char = ch;
            out.push(ch);
        } else {
            segment.push(ch);
        }
    }
    if !segment.is_empty() {
        out.push_str(&translate_vi_segment(&segment));
    }
    out
}

fn translate_vi_segment(segment: &str) -> String {
    const VI_REPLACEMENTS: &[(&str, &str)] = &[
        ("với ngày tháng", "with date prefix"),
        ("kèm ngày tháng", "with date prefix"),
        ("ảnh chụp màn hình", "screenshots"),
        ("các tệp giống mẫu này", "files like these"),
        ("tệp giống mẫu này", "files like these"),
        ("tệp giống mẫu", "files like these"),
        ("đưa vào thùng rác", "trash"),
        ("cho vào thùng rác", "trash"),
        ("bỏ vào thùng rác", "trash"),
        ("vào thùng rác", "trash"),
        ("xóa vĩnh viễn", "permanently delete"),
        ("tệp cài đặt", "installers"),
        ("sắp xếp vào thư mục con", "to"),
        ("phân loại vào thư mục con", "to"),
        ("vào thư mục con", "to"),
        ("vào thư mục", "to"),
        ("theo năm và tháng", "by year and month"),
        ("theo năm tháng", "by year and month"),
        ("theo năm", "by year"),
        ("nén thành zip", "zip"),
        ("nén zip", "zip"),
        ("bắt đầu bằng", "starts with"),
        ("kết thúc bằng", "ends with"),
        ("không mở", "not opened"),
        ("chưa mở", "not opened"),
        ("chưa truy cập", "not accessed"),
        ("tải xuống từ", "downloaded from"),
        ("tải từ", "downloaded from"),
        ("di chuyển", "move"),
        ("sắp xếp", "organize"),
        ("phân loại", "organize"),
        ("sao chép", "copy"),
        ("đổi tên", "rename"),
        ("trùng lặp", "duplicates"),
        ("tài liệu", "documents"),
        ("bảng tính", "spreadsheets"),
        ("hình ảnh", "images"),
        ("bộ cài đặt", "installers"),
        ("bộ cài", "installers"),
        ("tệp nén", "archives"),
        ("âm thanh", "audio"),
        ("tệp ẩn", "hidden"),
        ("file ẩn", "hidden"),
        ("chỉ đọc", "read-only"),
        ("cũ hơn", "older than"),
        ("lớn hơn", "larger than"),
        ("nhỏ hơn", "smaller than"),
        ("chứa", "contains"),
        ("chuyển", "move"),
        ("nhạc", "audio"),
        ("ảnh", "images"),
        ("nén", "zip"),
        ("vào", "to"),
        ("sang", "to"),
        ("tệp", "file"),
        ("những", ""),
        ("các", ""),
        ("của", ""),
        ("phút", "minutes"),
        ("giờ", "hours"),
        ("ngày", "days"),
        ("tuần", "weeks"),
        ("tháng", "months"),
        ("và", "and"),
    ];

    let mut result = segment.to_string();
    for (vi, en) in VI_REPLACEMENTS {
        let re = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(vi))).unwrap();
        result = re.replace_all(&result, *en).into_owned();
    }
    result
}
