use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::sync::{Mutex, OnceLock};

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use regex::{Regex, RegexBuilder};

use crate::engine::file_info::FileInfo;
use crate::engine::metadata::check_single_file_duplicate;
use crate::models::{
    AppSettings, ConditionEvalResult, ConditionField, ConditionNode, ConditionOperator,
    ConditionValue, DurationUnit, FileKind, MatchMode, SizeUnit,
};

#[derive(Debug, Clone)]
pub struct EvaluationOutput {
    pub matched: bool,
    pub condition_results: Vec<ConditionEvalResult>,
    pub captures: HashMap<usize, String>,
}

fn rule_targets_folders(conditions: &[ConditionNode]) -> bool {
    conditions.iter().any(|node| match node {
        ConditionNode::Condition {
            field: ConditionField::Kind,
            operator: ConditionOperator::Is,
            value,
            ..
        } => value.kind == Some(FileKind::Folder),
        ConditionNode::Group { children, .. } => rule_targets_folders(children),
        _ => false,
    })
}

pub fn evaluate_rule_conditions(
    match_mode: MatchMode,
    conditions: &[ConditionNode],
    file: &FileInfo,
    settings: &AppSettings,
) -> EvaluationOutput {
    if conditions.is_empty() || (file.is_dir && !rule_targets_folders(conditions)) {
        return EvaluationOutput {
            matched: false,
            condition_results: Vec::new(),
            captures: HashMap::new(),
        };
    }

    let mut captures = HashMap::new();
    let mut results = Vec::with_capacity(conditions.len());
    for node in conditions {
        results.push(evaluate_node(node, file, settings, &mut captures));
    }

    let matched = combine_match_mode(match_mode, &results);
    EvaluationOutput {
        matched,
        condition_results: results,
        captures,
    }
}

fn evaluate_node(
    node: &ConditionNode,
    file: &FileInfo,
    settings: &AppSettings,
    captures: &mut HashMap<usize, String>,
) -> ConditionEvalResult {
    match node {
        ConditionNode::Group {
            id,
            match_mode,
            children,
        } => {
            if children.is_empty() {
                return ConditionEvalResult {
                    node_id: id.clone(),
                    matched: false,
                    detail: "Empty condition group".to_string(),
                    children: Vec::new(),
                };
            }
            let mut child_results = Vec::with_capacity(children.len());
            for child in children {
                child_results.push(evaluate_node(child, file, settings, captures));
            }
            let matched = combine_match_mode(*match_mode, &child_results);
            let pass_count = child_results.iter().filter(|r| r.matched).count();
            ConditionEvalResult {
                node_id: id.clone(),
                matched,
                detail: format!("{}/{} matched ({:?})", pass_count, child_results.len(), match_mode),
                children: child_results,
            }
        }
        ConditionNode::Condition {
            id,
            field,
            operator,
            value,
            case_sensitive,
        } => {
            let (matched, detail) =
                evaluate_leaf(*field, *operator, value, *case_sensitive, file, settings, captures);
            ConditionEvalResult {
                node_id: id.clone(),
                matched,
                detail,
                children: Vec::new(),
            }
        }
    }
}

fn combine_match_mode(mode: MatchMode, results: &[ConditionEvalResult]) -> bool {
    match mode {
        MatchMode::All => results.iter().all(|r| r.matched),
        MatchMode::Any => results.iter().any(|r| r.matched),
        MatchMode::None => results.iter().all(|r| !r.matched),
    }
}

fn evaluate_leaf(
    field: ConditionField,
    operator: ConditionOperator,
    value: &ConditionValue,
    case_sensitive: bool,
    file: &FileInfo,
    settings: &AppSettings,
    captures: &mut HashMap<usize, String>,
) -> (bool, String) {
    match field {
        ConditionField::Name => {
            eval_text(&file.name, operator, value, case_sensitive, captures, "Name")
        }
        ConditionField::FullName => {
            eval_text(&file.full_name, operator, value, case_sensitive, captures, "Full Name")
        }
        ConditionField::Extension => {
            let target = value
                .text
                .as_deref()
                .unwrap_or("")
                .trim()
                .trim_start_matches('.')
                .to_string();
            let mut normalized_val = value.clone();
            normalized_val.text = Some(target);
            eval_text(&file.extension, operator, &normalized_val, case_sensitive, captures, "Extension")
        }
        ConditionField::Kind => {
            let expected = value.kind;
            match (operator, expected) {
                (ConditionOperator::Is, Some(k)) => (
                    file.kind == k,
                    format!("Kind is {:?} (actual: {:?})", k, file.kind),
                ),
                (ConditionOperator::IsNot, Some(k)) => (
                    file.kind != k,
                    format!("Kind is not {:?} (actual: {:?})", k, file.kind),
                ),
                _ => (false, "Select a file kind".to_string()),
            }
        }
        ConditionField::Size => {
            if file.is_dir {
                return (false, "Folders do not have a direct file size".to_string());
            }
            let unit = value.size_unit.unwrap_or(SizeUnit::Mb);
            let mult = size_unit_multiplier(unit);
            let actual = file.size_bytes as f64;
            let n1 = value.number.unwrap_or(0.0) * mult;
            let n2 = value.number_max.unwrap_or(0.0) * mult;
            eval_number(actual, operator, n1, n2, &format!("{} bytes", file.size_bytes))
        }
        ConditionField::SubfolderDepth => {
            let actual = file.subfolder_depth as f64;
            let n1 = value.number.unwrap_or(0.0);
            let n2 = value.number_max.unwrap_or(0.0);
            eval_number(actual, operator, n1, n2, &format!("depth {}", file.subfolder_depth))
        }
        ConditionField::DateCreated => eval_date(file.created_at, operator, value, "Created"),
        ConditionField::DateModified => eval_date(file.modified_at, operator, value, "Modified"),
        ConditionField::DateAdded => eval_date(file.added_at, operator, value, "Added"),
        ConditionField::Contents => {
            if file.is_dir {
                return (false, "Cannot read contents of a folder".to_string());
            }
            if file.size_bytes > settings.max_content_scan_bytes {
                return (
                    false,
                    format!(
                        "File exceeds content scan limit ({} > {} bytes)",
                        file.size_bytes, settings.max_content_scan_bytes
                    ),
                );
            }
            match read_text_safely(&file.path, settings.max_content_scan_bytes) {
                Ok(Some(text)) => {
                    eval_text(&text, operator, value, case_sensitive, captures, "Contents")
                }
                Ok(None) => (false, "Skipped binary file for content check".to_string()),
                Err(err) => (false, err),
            }
        }
        ConditionField::SourceUrl => {
            let url = file
                .zone_meta()
                .host_url
                .as_deref()
                .or(file.zone_meta().referrer_url.as_deref());
            eval_optional_text(url, operator, value, case_sensitive, captures, "Source URL")
        }
        ConditionField::SourceDomain => eval_optional_text(
            file.zone_meta().domain.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Source Domain",
        ),
        ConditionField::DateTaken => match file.image_meta().date_taken {
            Some(dt) => eval_date(dt, operator, value, "Date Taken"),
            None => (false, "No EXIF Date Taken metadata".to_string()),
        },
        ConditionField::Camera => eval_optional_text(
            file.image_meta().camera.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Camera",
        ),
        ConditionField::ImageWidth => {
            match file.image_meta().width.or_else(|| file.video_meta().width) {
                Some(w) => {
                    let n1 = value.number.unwrap_or(0.0);
                    let n2 = value.number_max.unwrap_or(0.0);
                    eval_number(w as f64, operator, n1, n2, &format!("{} px wide", w))
                }
                None => (false, "No width metadata".to_string()),
            }
        }
        ConditionField::ImageHeight => {
            match file.image_meta().height.or_else(|| file.video_meta().height) {
                Some(h) => {
                    let n1 = value.number.unwrap_or(0.0);
                    let n2 = value.number_max.unwrap_or(0.0);
                    eval_number(h as f64, operator, n1, n2, &format!("{} px tall", h))
                }
                None => (false, "No height metadata".to_string()),
            }
        }
        ConditionField::ImageOrientation => eval_optional_text(
            file.image_meta().orientation.as_deref(),
            operator,
            value,
            false,
            captures,
            "Orientation",
        ),
        ConditionField::DocAuthor => eval_optional_text(
            file.doc_meta().author.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Document Author",
        ),
        ConditionField::DocTitle => eval_optional_text(
            file.doc_meta().title.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Document Title",
        ),
        ConditionField::DocSubject => eval_optional_text(
            file.doc_meta().subject.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Document Subject",
        ),
        ConditionField::PageCount => match file.doc_meta().page_count {
            Some(pages) => {
                let n1 = value.number.unwrap_or(0.0);
                let n2 = value.number_max.unwrap_or(0.0);
                eval_number(pages as f64, operator, n1, n2, &format!("{} pages", pages))
            }
            None => (false, "No page count metadata".to_string()),
        },
        ConditionField::AudioArtist => eval_optional_text(
            file.audio_meta().artist.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Artist",
        ),
        ConditionField::AudioAlbum => eval_optional_text(
            file.audio_meta().album.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Album",
        ),
        ConditionField::AudioTitle => eval_optional_text(
            file.audio_meta().title.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Track Title",
        ),
        ConditionField::AudioGenre => eval_optional_text(
            file.audio_meta().genre.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Genre",
        ),
        ConditionField::AudioYear => match file.audio_meta().year {
            Some(yr) => {
                let n1 = value.number.unwrap_or(0.0);
                let n2 = value.number_max.unwrap_or(0.0);
                eval_number(yr as f64, operator, n1, n2, &format!("year {}", yr))
            }
            None => (false, "No audio year metadata".to_string()),
        },
        ConditionField::AudioBitrate => match file.audio_meta().bitrate_kbps {
            Some(kbps) => {
                let n1 = value.number.unwrap_or(0.0);
                let n2 = value.number_max.unwrap_or(0.0);
                eval_number(kbps as f64, operator, n1, n2, &format!("{} kbps", kbps))
            }
            None => (false, "No audio bitrate metadata".to_string()),
        },
        ConditionField::VideoResolution => eval_optional_text(
            file.video_meta().resolution.as_deref(),
            operator,
            value,
            false,
            captures,
            "Video Resolution",
        ),
        ConditionField::VideoCodec => eval_optional_text(
            file.video_meta().codec.as_deref(),
            operator,
            value,
            case_sensitive,
            captures,
            "Video Codec",
        ),
        ConditionField::VideoFps => match file.video_meta().fps {
            Some(fps) => {
                let n1 = value.number.unwrap_or(0.0);
                let n2 = value.number_max.unwrap_or(0.0);
                eval_number(fps, operator, n1, n2, &format!("{:.2} fps", fps))
            }
            None => (false, "No video frame rate metadata".to_string()),
        },
        ConditionField::MediaDuration => {
            let secs = if file.kind == FileKind::Audio {
                file.audio_meta()
                    .duration_secs
                    .or_else(|| file.video_meta().duration_secs)
            } else {
                file.video_meta()
                    .duration_secs
                    .or_else(|| file.audio_meta().duration_secs)
            };
            match secs {
                Some(s) => {
                    let n1 = value.number.unwrap_or(0.0);
                    let n2 = value.number_max.unwrap_or(0.0);
                    eval_number(s, operator, n1, n2, &format!("{:.1}s", s))
                }
                None => (false, "No media duration metadata".to_string()),
            }
        }
        ConditionField::Sha256 => eval_optional_text(
            file.sha256(),
            operator,
            value,
            false,
            captures,
            "SHA-256",
        ),
        ConditionField::IsDuplicate => {
            let actual = file
                .is_duplicate
                .unwrap_or_else(|| check_single_file_duplicate(file));
            let expected = value.bool_val.unwrap_or(true);
            eval_bool(actual, operator, expected, "Duplicate")
        }
        ConditionField::ParentFolder => eval_text(
            &file.parent_name,
            operator,
            value,
            case_sensitive,
            captures,
            "Parent Folder",
        ),
        ConditionField::FullPath => {
            let full = file.path.to_string_lossy();
            eval_text(&full, operator, value, case_sensitive, captures, "Full Path")
        }
        ConditionField::DateAccessed => {
            eval_date(file.accessed_at, operator, value, "Last Accessed")
        }
        ConditionField::IsHidden => {
            eval_bool(file.is_hidden, operator, value.bool_val.unwrap_or(true), "Hidden")
        }
        ConditionField::IsReadOnly => {
            eval_bool(file.is_read_only, operator, value.bool_val.unwrap_or(true), "Read-Only")
        }
        ConditionField::ArchiveContents => eval_optional_text(
            file.archive_entries(),
            operator,
            value,
            case_sensitive,
            captures,
            "Archive Contents",
        ),
    }
}

fn eval_optional_text(
    actual: Option<&str>,
    operator: ConditionOperator,
    value: &ConditionValue,
    case_sensitive: bool,
    captures: &mut HashMap<usize, String>,
    label: &str,
) -> (bool, String) {
    match actual {
        Some(text) if !text.is_empty() => {
            eval_text(text, operator, value, case_sensitive, captures, label)
        }
        _ => match operator {
            ConditionOperator::IsNot | ConditionOperator::DoesNotContain => {
                (true, format!("No {} metadata present", label))
            }
            _ => (false, format!("No {} metadata available", label)),
        },
    }
}

fn eval_bool(
    actual: bool,
    operator: ConditionOperator,
    expected: bool,
    label: &str,
) -> (bool, String) {
    let ok = match operator {
        ConditionOperator::Is | ConditionOperator::Equals => actual == expected,
        ConditionOperator::IsNot => actual != expected,
        _ => false,
    };
    (ok, format!("{} is {} (expected {:?}: {})", label, actual, operator, expected))
}

fn eval_text(
    actual: &str,
    operator: ConditionOperator,
    value: &ConditionValue,
    case_sensitive: bool,
    captures: &mut HashMap<usize, String>,
    label: &str,
) -> (bool, String) {
    let needle = value.text.as_deref().unwrap_or("");
    if operator == ConditionOperator::MatchesRegex {
        if needle.is_empty() {
            return (false, "Empty regex pattern".to_string());
        }
        return match compile_regex(needle, case_sensitive) {
            Ok(re) => {
                if let Some(caps) = re.captures(actual) {
                    for idx in 1..caps.len().min(10) {
                        if let Some(m) = caps.get(idx) {
                            captures.insert(idx, m.as_str().to_string());
                        }
                    }
                    (true, format!("{} matched regex /{}/", label, needle))
                } else {
                    (false, format!("{} did not match regex /{}/", label, needle))
                }
            }
            Err(e) => (false, format!("Invalid regex: {}", e)),
        };
    }

    let (a_cmp, n_cmp): (Cow<'_, str>, Cow<'_, str>) = if case_sensitive {
        (Cow::Borrowed(actual), Cow::Borrowed(needle))
    } else {
        (Cow::Owned(actual.to_lowercase()), Cow::Owned(needle.to_lowercase()))
    };

    match operator {
        ConditionOperator::Is | ConditionOperator::Equals => {
            let ok = a_cmp == n_cmp;
            (ok, format!("{} '{}' == '{}'", label, truncate_preview(actual), needle))
        }
        ConditionOperator::IsNot => {
            let ok = a_cmp != n_cmp;
            (ok, format!("{} '{}' != '{}'", label, truncate_preview(actual), needle))
        }
        ConditionOperator::Contains => {
            let ok = !n_cmp.is_empty() && a_cmp.contains(n_cmp.as_ref());
            (ok, format!("{} contains '{}'", label, needle))
        }
        ConditionOperator::DoesNotContain => {
            let ok = n_cmp.is_empty() || !a_cmp.contains(n_cmp.as_ref());
            (ok, format!("{} does not contain '{}'", label, needle))
        }
        ConditionOperator::StartsWith => {
            let ok = !n_cmp.is_empty() && a_cmp.starts_with(n_cmp.as_ref());
            (ok, format!("{} starts with '{}'", label, needle))
        }
        ConditionOperator::EndsWith => {
            let ok = !n_cmp.is_empty() && a_cmp.ends_with(n_cmp.as_ref());
            (ok, format!("{} ends with '{}'", label, needle))
        }
        _ => (false, format!("Unsupported text operator {:?}", operator)),
    }
}

fn eval_number(
    actual: f64,
    operator: ConditionOperator,
    n1: f64,
    n2: f64,
    actual_label: &str,
) -> (bool, String) {
    let ok = match operator {
        ConditionOperator::Equals | ConditionOperator::Is => (actual - n1).abs() < 0.0001,
        ConditionOperator::IsNot => (actual - n1).abs() >= 0.0001,
        ConditionOperator::GreaterThan => actual > n1,
        ConditionOperator::LessThan => actual < n1,
        ConditionOperator::Between => {
            let low = n1.min(n2);
            let high = n1.max(n2);
            actual >= low && actual <= high
        }
        _ => false,
    };
    (ok, format!("Actual {} ({:?})", actual_label, operator))
}

fn eval_date(
    actual: DateTime<Utc>,
    operator: ConditionOperator,
    value: &ConditionValue,
    label: &str,
) -> (bool, String) {
    let now = Utc::now();
    match operator {
        ConditionOperator::InLast => {
            let amount = value.duration_amount.unwrap_or(1);
            let unit = value.duration_unit.unwrap_or(DurationUnit::Days);
            let cutoff = now - duration_from(amount, unit);
            let ok = actual >= cutoff;
            (ok, format!("{} in last {} {:?}", label, amount, unit))
        }
        ConditionOperator::NotInLast => {
            let amount = value.duration_amount.unwrap_or(1);
            let unit = value.duration_unit.unwrap_or(DurationUnit::Days);
            let cutoff = now - duration_from(amount, unit);
            let ok = actual < cutoff;
            (ok, format!("{} older than {} {:?}", label, amount, unit))
        }
        ConditionOperator::Before => match parse_target_date(value.date.as_deref()) {
            Some(target) => (actual < target, format!("{} before {}", label, target.date_naive())),
            None => (false, "Invalid target date".to_string()),
        },
        ConditionOperator::After => match parse_target_date(value.date.as_deref()) {
            Some(target) => (actual > target, format!("{} after {}", label, target.date_naive())),
            None => (false, "Invalid target date".to_string()),
        },
        ConditionOperator::Is | ConditionOperator::Equals => {
            match parse_target_date(value.date.as_deref()) {
                Some(target) => {
                    let ok = actual.with_timezone(&Local).date_naive()
                        == target.with_timezone(&Local).date_naive();
                    (ok, format!("{} is {}", label, target.date_naive()))
                }
                None => (false, "Invalid target date".to_string()),
            }
        }
        _ => (false, format!("Unsupported date operator {:?}", operator)),
    }
}

fn size_unit_multiplier(unit: SizeUnit) -> f64 {
    match unit {
        SizeUnit::Bytes => 1.0,
        SizeUnit::Kb => 1024.0,
        SizeUnit::Mb => 1024.0 * 1024.0,
        SizeUnit::Gb => 1024.0 * 1024.0 * 1024.0,
    }
}

fn duration_from(amount: u64, unit: DurationUnit) -> Duration {
    let amt = amount as i64;
    match unit {
        DurationUnit::Minutes => Duration::minutes(amt),
        DurationUnit::Hours => Duration::hours(amt),
        DurationUnit::Days => Duration::days(amt),
        DurationUnit::Weeks => Duration::weeks(amt),
        DurationUnit::Months => Duration::days(amt * 30),
    }
}

fn parse_target_date(raw: Option<&str>) -> Option<DateTime<Utc>> {
    let s = raw?.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(nd) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        let naive_dt = nd.and_hms_opt(0, 0, 0)?;
        return Local
            .from_local_datetime(&naive_dt)
            .single()
            .map(|dt| dt.with_timezone(&Utc))
            .or_else(|| Some(DateTime::<Utc>::from_naive_utc_and_offset(naive_dt, Utc)));
    }
    None
}

fn compile_regex(pattern: &str, case_sensitive: bool) -> Result<Regex, regex::Error> {
    static REGEX_CACHE: OnceLock<Mutex<HashMap<(String, bool), Regex>>> = OnceLock::new();
    let cache = REGEX_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (pattern.to_string(), case_sensitive);

    if let Ok(guard) = cache.lock() {
        if let Some(re) = guard.get(&key) {
            return Ok(re.clone());
        }
    }

    let compiled = RegexBuilder::new(pattern)
        .case_insensitive(!case_sensitive)
        .size_limit(1024 * 1024)
        .build()?;

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= 256 {
            guard.clear();
        }
        guard.insert(key, compiled.clone());
    }
    Ok(compiled)
}

fn read_text_safely(path: &std::path::Path, max_bytes: u64) -> Result<Option<String>, String> {
    let file = File::open(path)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
    let mut buf = Vec::new();
    file.take(max_bytes)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;

    let probe_len = buf.len().min(4096);
    if buf[..probe_len].contains(&0) {
        return Ok(None);
    }

    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn truncate_preview(s: &str) -> String {
    if s.chars().count() > 36 {
        let short: String = s.chars().take(33).collect();
        format!("{}...", short)
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::path::PathBuf;
    use tempfile::NamedTempFile;

    use crate::models::FileKind;

    fn make_file_info(name: &str, ext: &str, size_bytes: u64, age_days: i64) -> FileInfo {
        let now = Utc::now();
        let ts = now - Duration::days(age_days);
        FileInfo {
            path: PathBuf::from(format!(r"C:\Downloads\{}.{}", name, ext)),
            folder_root: PathBuf::from(r"C:\Downloads"),
            name: name.to_string(),
            full_name: format!("{}.{}", name, ext),
            extension: ext.to_string(),
            kind: crate::engine::file_info::classify_kind(false, ext),
            size_bytes,
            is_dir: false,
            created_at: ts,
            modified_at: ts,
            accessed_at: ts,
            added_at: ts,
            subfolder_depth: 0,
            parent_name: "Downloads".to_string(),
            is_hidden: false,
            is_read_only: false,
            is_duplicate: None,
            meta_cache: std::sync::Arc::new(Default::default()),
        }
    }

    #[test]
    fn nested_all_any_none_groups_and_captures() {
        let file = make_file_info("Invoice_2026_09", "pdf", 1_500_000, 10);
        let settings = AppSettings::default();

        let conditions = vec![
            ConditionNode::Condition {
                id: "c1".into(),
                field: ConditionField::Kind,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    kind: Some(FileKind::Document),
                    ..Default::default()
                },
                case_sensitive: false,
            },
            ConditionNode::Group {
                id: "g1".into(),
                match_mode: MatchMode::Any,
                children: vec![
                    ConditionNode::Condition {
                        id: "c2".into(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::MatchesRegex,
                        value: ConditionValue {
                            text: Some(r"invoice_(\d{4})_(\d{2})".into()),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                    ConditionNode::Condition {
                        id: "c3".into(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::Contains,
                        value: ConditionValue {
                            text: Some("receipt".into()),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                ],
            },
            ConditionNode::Group {
                id: "g2".into(),
                match_mode: MatchMode::None,
                children: vec![ConditionNode::Condition {
                    id: "c4".into(),
                    field: ConditionField::Size,
                    operator: ConditionOperator::GreaterThan,
                    value: ConditionValue {
                        number: Some(10.0),
                        size_unit: Some(SizeUnit::Mb),
                        ..Default::default()
                    },
                    case_sensitive: false,
                }],
            },
        ];

        let res = evaluate_rule_conditions(MatchMode::All, &conditions, &file, &settings);
        assert!(res.matched);
        assert_eq!(res.captures.get(&1).map(String::as_str), Some("2026"));
        assert_eq!(res.captures.get(&2).map(String::as_str), Some("09"));
    }

    #[test]
    fn empty_conditions_never_match() {
        let file = make_file_info("anything", "txt", 10, 0);
        let res = evaluate_rule_conditions(MatchMode::All, &[], &file, &AppSettings::default());
        assert!(!res.matched);
    }

    #[test]
    fn date_not_in_last_and_contents_skip_binary() {
        let mut text_tmp = NamedTempFile::new().unwrap();
        writeln!(text_tmp, "Total Due: $199.00").unwrap();

        let mut file = FileInfo::from_path(text_tmp.path(), text_tmp.path().parent().unwrap(), None).unwrap();
        file.added_at = Utc::now() - Duration::days(12);

        let conditions = vec![
            ConditionNode::Condition {
                id: "d1".into(),
                field: ConditionField::DateAdded,
                operator: ConditionOperator::NotInLast,
                value: ConditionValue {
                    duration_amount: Some(7),
                    duration_unit: Some(DurationUnit::Days),
                    ..Default::default()
                },
                case_sensitive: false,
            },
            ConditionNode::Condition {
                id: "t1".into(),
                field: ConditionField::Contents,
                operator: ConditionOperator::Contains,
                value: ConditionValue {
                    text: Some("Total Due".into()),
                    ..Default::default()
                },
                case_sensitive: true,
            },
        ];

        let res = evaluate_rule_conditions(MatchMode::All, &conditions, &file, &AppSettings::default());
        assert!(res.matched);

        // Binary file with NUL bytes should not match Contents
        let mut bin_tmp = NamedTempFile::new().unwrap();
        bin_tmp.write_all(&[0x00, 0x01, 0x02, b'T', b'o', b't', b'a', b'l']).unwrap();
        let bin_file = FileInfo::from_path(bin_tmp.path(), bin_tmp.path().parent().unwrap(), None).unwrap();
        let bin_res = evaluate_rule_conditions(
            MatchMode::All,
            &conditions[1..],
            &bin_file,
            &AppSettings::default(),
        );
        assert!(!bin_res.matched);
    }

    #[test]
    fn directories_do_not_match_unless_folder_kind_is_explicit() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("Invoices");
        std::fs::create_dir_all(&sub).unwrap();
        let folder_info = FileInfo::from_path(&sub, dir.path(), None).unwrap();

        let name_only = vec![ConditionNode::Condition {
            id: "c1".into(),
            field: ConditionField::Name,
            operator: ConditionOperator::Contains,
            value: ConditionValue {
                text: Some("invoice".into()),
                ..Default::default()
            },
            case_sensitive: false,
        }];
        let res1 = evaluate_rule_conditions(
            MatchMode::All,
            &name_only,
            &folder_info,
            &AppSettings::default(),
        );
        assert!(!res1.matched);

        let with_folder_kind = vec![
            ConditionNode::Condition {
                id: "c0".into(),
                field: ConditionField::Kind,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    kind: Some(FileKind::Folder),
                    ..Default::default()
                },
                case_sensitive: false,
            },
            name_only[0].clone(),
        ];
        let res2 = evaluate_rule_conditions(
            MatchMode::All,
            &with_folder_kind,
            &folder_info,
            &AppSettings::default(),
        );
        assert!(res2.matched);
    }
}
