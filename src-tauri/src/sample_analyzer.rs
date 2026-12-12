use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::engine::executor::evaluate_folder_rules_for_file;
use crate::engine::file_info::FileInfo;
use crate::models::{
    AppSettings, FileKind, GeneratedRuleVerification, Rule, SampleFileAnalysis, SampleFilesSummary,
    SampleMatchDetail, WatchedFolder,
};
use crate::watcher::collect_folder_items;

const MAX_PREVIEW_FILE_BYTES: u64 = 2 * 1024 * 1024;
const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "from", "new", "copy", "final", "file", "doc",
];

pub fn analyze_sample_files(folder_path: &str, file_paths: &[String]) -> SampleFilesSummary {
    let root = PathBuf::from(folder_path);
    let mut files = Vec::new();
    let mut ext_set = HashSet::new();
    let mut kinds = Vec::new();
    let mut token_doc_freq: HashMap<String, usize> = HashMap::new();
    let mut token_order: Vec<String> = Vec::new();

    for raw in file_paths {
        let p = PathBuf::from(raw);
        if !p.exists() {
            continue;
        }
        let Ok(info) = FileInfo::from_path(&p, &root, None) else {
            continue;
        };

        if !info.extension.is_empty() {
            ext_set.insert(info.extension.clone());
        }
        kinds.push(info.kind);

        let text_preview = if !info.is_dir && info.size_bytes <= MAX_PREVIEW_FILE_BYTES {
            extract_safe_text_preview(&p)
        } else {
            None
        };

        let mut metadata_hints = Vec::new();
        if let Some(ref domain) = info.zone_meta().domain {
            metadata_hints.push(format!("source: {}", domain));
        }
        if info.kind == FileKind::Image {
            let img = info.image_meta();
            if let (Some(w), Some(h)) = (img.width, img.height) {
                let orient = img.orientation.as_deref().unwrap_or("");
                metadata_hints.push(format!("{}x{} ({})", w, h, orient));
            }
            if let Some(ref cam) = img.camera {
                metadata_hints.push(format!("camera: {}", cam));
            }
        } else if info.kind == FileKind::Document || info.kind == FileKind::Presentation || info.kind == FileKind::Spreadsheet {
            let doc = info.doc_meta();
            if let Some(ref author) = doc.author {
                metadata_hints.push(format!("author: {}", author));
            }
            if let Some(pages) = doc.page_count {
                metadata_hints.push(format!("{} pages", pages));
            }
        } else if info.kind == FileKind::Audio {
            let aud = info.audio_meta();
            if let Some(ref artist) = aud.artist {
                metadata_hints.push(format!("artist: {}", artist));
            }
            if let Some(ref album) = aud.album {
                metadata_hints.push(format!("album: {}", album));
            }
        } else if info.kind == FileKind::Video {
            let vid = info.video_meta();
            if let Some(ref res) = vid.resolution {
                let codec = vid.codec.as_deref().unwrap_or("");
                metadata_hints.push(format!("{} {}", res, codec).trim().to_string());
            }
        }

        let mut seen_in_file = HashSet::new();
        for tok in tokenize_stem(&info.name) {
            if seen_in_file.insert(tok.clone()) {
                if !token_doc_freq.contains_key(&tok) {
                    token_order.push(tok.clone());
                }
                *token_doc_freq.entry(tok).or_insert(0) += 1;
            }
        }

        files.push(SampleFileAnalysis {
            path: info.path.to_string_lossy().to_string(),
            file_name: info.full_name,
            stem: info.name,
            extension: info.extension,
            kind: info.kind,
            size_bytes: info.size_bytes,
            created_at: info.created_at.to_rfc3339(),
            modified_at: info.modified_at.to_rfc3339(),
            text_preview,
            metadata_hints,
        });
    }

    let mut shared_extensions: Vec<String> = ext_set.into_iter().collect();
    shared_extensions.sort();

    let shared_kind: Option<FileKind> = if let Some(first) = kinds.first().copied() {
        if kinds.iter().all(|&k| k == first) {
            Some(first)
        } else {
            None
        }
    } else {
        None
    };

    let common_tokens = select_common_tokens(files.len(), &token_doc_freq, &token_order);

    SampleFilesSummary {
        files,
        shared_extensions,
        shared_kind,
        common_tokens,
    }
}

fn select_common_tokens(
    file_count: usize,
    freq: &HashMap<String, usize>,
    order: &[String],
) -> Vec<String> {
    if file_count == 0 {
        return Vec::new();
    }
    if file_count == 1 {
        return order.iter().take(4).cloned().collect();
    }
    let threshold = (file_count + 1) / 2;
    let mut matched: Vec<(usize, usize, String)> = order
        .iter()
        .enumerate()
        .filter_map(|(pos, tok)| {
            let count = freq.get(tok).copied().unwrap_or(0);
            if count >= threshold {
                Some((count, pos, tok.clone()))
            } else {
                None
            }
        })
        .collect();

    matched.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    matched.into_iter().take(6).map(|(_, _, t)| t).collect()
}

fn tokenize_stem(stem: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in stem.chars() {
        if ch.is_alphanumeric() {
            cur.extend(ch.to_lowercase());
        } else if !cur.is_empty() {
            push_if_meaningful(&mut tokens, std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        push_if_meaningful(&mut tokens, cur);
    }
    tokens
}

fn push_if_meaningful(out: &mut Vec<String>, token: String) {
    if token.chars().count() < 3 {
        return;
    }
    if token.chars().all(|c| c.is_ascii_digit()) {
        return;
    }
    if STOPWORDS.contains(&token.as_str()) {
        return;
    }
    out.push(token);
}

fn extract_safe_text_preview(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(4096).read_to_end(&mut buf).ok()?;
    if buf.is_empty() || buf.contains(&0) {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let truncated: String = collapsed.chars().take(400).collect();
    Some(truncated)
}

pub fn verify_generated_rules(
    folder: Option<&WatchedFolder>,
    folder_path: Option<&str>,
    sample_paths: &[String],
    rules: &[Rule],
    settings: &AppSettings,
) -> Vec<GeneratedRuleVerification> {
    let root_str = folder
        .map(|f| f.path.as_str())
        .or(folder_path)
        .unwrap_or("");
    let root = PathBuf::from(root_str);

    let folder_items: Vec<PathBuf> = if let Some(f) = folder {
        if root.exists() {
            collect_folder_items(&root, f).into_iter().take(200).collect()
        } else {
            Vec::new()
        }
    } else if !root_str.is_empty() && root.exists() {
        let dummy = WatchedFolder {
            id: String::new(),
            name: String::new(),
            path: root_str.to_string(),
            enabled: true,
            recursive: false,
            max_depth: 1,
            rules: Vec::new(),
        };
        collect_folder_items(&root, &dummy)
            .into_iter()
            .take(200)
            .collect()
    } else {
        Vec::new()
    };

    let dup_set = if crate::engine::metadata::rules_need_duplicate_check(rules) {
        Some(crate::engine::metadata::detect_duplicates_in_paths(&folder_items))
    } else {
        None
    };
    let mut folder_infos = Vec::new();
    for item in &folder_items {
        if let Ok(mut info) = FileInfo::from_path(item, &root, None) {
            if let Some(ref dups) = dup_set {
                info.is_duplicate = Some(dups.contains(item));
            }
            folder_infos.push(info);
        }
    }

    let mut sample_infos = Vec::new();
    for raw in sample_paths {
        let p = PathBuf::from(raw);
        if p.exists() {
            if let Ok(info) = FileInfo::from_path(&p, &root, None) {
                sample_infos.push(info);
            }
        }
    }

    rules
        .iter()
        .map(|rule| {
            let mut active_rule = rule.clone();
            active_rule.enabled = true;
            let rule_slice = std::slice::from_ref(&active_rule);

            let mut sample_results = Vec::with_capacity(sample_infos.len());
            let mut sample_matches = 0usize;
            for info in &sample_infos {
                let preview = evaluate_folder_rules_for_file(info, rule_slice, settings);
                if preview.matched {
                    sample_matches += 1;
                }
                sample_results.push(SampleMatchDetail {
                    file_name: preview.file_name,
                    path: preview.source_path,
                    matched: preview.matched,
                    target_path: preview.final_target_path,
                });
            }

            let mut folder_matches = 0usize;
            let mut folder_examples = Vec::new();
            for info in &folder_infos {
                let preview = evaluate_folder_rules_for_file(info, rule_slice, settings);
                if preview.matched {
                    folder_matches += 1;
                    if folder_examples.len() < 8 {
                        folder_examples.push(SampleMatchDetail {
                            file_name: preview.file_name,
                            path: preview.source_path,
                            matched: true,
                            target_path: preview.final_target_path,
                        });
                    }
                }
            }

            GeneratedRuleVerification {
                rule_id: rule.id.clone(),
                sample_matches,
                sample_total: sample_infos.len(),
                sample_results,
                folder_matches,
                folder_scanned: folder_infos.len(),
                folder_examples,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    use crate::models::{
        Action, ConditionField, ConditionNode, ConditionOperator, ConditionValue, ConflictPolicy,
        MatchMode,
    };

    #[test]
    fn analyzes_multiple_samples_and_extracts_shared_traits() {
        let dir = tempdir().unwrap();
        let f1 = dir.path().join("Lesson 01 - Dialog.pdf");
        let f2 = dir.path().join("Lesson 02 - Dialog.pdf");
        fs::write(&f1, b"English conversation lesson 1").unwrap();
        fs::write(&f2, b"English conversation lesson 2").unwrap();

        let summary = analyze_sample_files(
            &dir.path().to_string_lossy(),
            &[
                f1.to_string_lossy().to_string(),
                f2.to_string_lossy().to_string(),
            ],
        );

        assert_eq!(summary.files.len(), 2);
        assert_eq!(summary.shared_extensions, vec!["pdf"]);
        assert_eq!(summary.shared_kind, Some(FileKind::Document));
        assert!(summary.common_tokens.contains(&"lesson".to_string()));
        assert!(summary.common_tokens.contains(&"dialog".to_string()));
        assert!(summary.files[0].text_preview.as_deref().unwrap().contains("English conversation"));
    }

    #[test]
    fn skips_binary_text_preview() {
        let dir = tempdir().unwrap();
        let bin = dir.path().join("clip.mp4");
        fs::write(&bin, &[0x00, 0x00, 0x01, b'f', b't', b'y', b'p']).unwrap();

        let summary = analyze_sample_files(
            &dir.path().to_string_lossy(),
            &[bin.to_string_lossy().to_string()],
        );
        assert_eq!(summary.files.len(), 1);
        assert!(summary.files[0].text_preview.is_none());
    }

    #[test]
    fn verifies_generated_rules_against_samples_and_folder() {
        let dir = tempdir().unwrap();
        let f1 = dir.path().join("Lesson 01.pdf");
        let f2 = dir.path().join("Lesson 02.pdf");
        let other = dir.path().join("photo.png");
        fs::write(&f1, b"a").unwrap();
        fs::write(&f2, b"b").unwrap();
        fs::write(&other, b"c").unwrap();

        let rule = Rule {
            id: "r1".into(),
            name: "Move Lessons".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: "c1".into(),
                field: ConditionField::Extension,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some("pdf".into()),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: "a1".into(),
                pattern: "English".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };

        let verifications = verify_generated_rules(
            None,
            Some(&dir.path().to_string_lossy()),
            &[f1.to_string_lossy().to_string()],
            &[rule],
            &AppSettings::default(),
        );
        assert_eq!(verifications.len(), 1);
        assert_eq!(verifications[0].sample_matches, 1);
        assert_eq!(verifications[0].sample_total, 1);
        assert_eq!(verifications[0].folder_matches, 2);
        assert_eq!(verifications[0].folder_scanned, 3);
        assert!(verifications[0].sample_results[0]
            .target_path
            .as_deref()
            .unwrap()
            .ends_with(r"English\Lesson 01.pdf"));
    }
}
