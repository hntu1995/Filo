use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};

use crate::engine::file_info::FileInfo;
use crate::models::FileKind;

#[derive(Debug, Clone, Default)]
pub struct TokenContext {
    pub captures: HashMap<usize, String>,
    pub counter: u32,
}

pub fn expand_tokens(pattern: &str, file: &FileInfo, ctx: &TokenContext) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '}') {
                let end = i + 1 + end_rel;
                let token_raw: String = chars[i + 1..end].iter().collect();
                if let Some(replacement) = resolve_token(&token_raw, file, ctx) {
                    out.push_str(&replacement);
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    out
}

fn resolve_token(token: &str, file: &FileInfo, ctx: &TokenContext) -> Option<String> {
    let trimmed = token.trim();
    if let Some((key, arg)) = trimmed.split_once(':') {
        match key.trim().to_ascii_lowercase().as_str() {
            "date_created" | "created" => Some(format_date(file.created_at, Some(arg.trim()))),
            "date_modified" | "modified" => Some(format_date(file.modified_at, Some(arg.trim()))),
            "date_added" | "added" => Some(format_date(file.added_at, Some(arg.trim()))),
            "date_accessed" | "accessed" => Some(format_date(file.accessed_at, Some(arg.trim()))),
            "date_taken" | "taken" => {
                let dt = file.image_meta().date_taken.unwrap_or(file.created_at);
                Some(format_date(dt, Some(arg.trim())))
            }
            "date_today" | "today" | "now" => Some(format_date(Utc::now(), Some(arg.trim()))),
            "match" => {
                let idx = arg.trim().parse::<usize>().ok()?;
                Some(ctx.captures.get(&idx).cloned().unwrap_or_default())
            }
            _ => None,
        }
    } else {
        match trimmed.to_ascii_lowercase().as_str() {
            "name" => Some(file.name.clone()),
            "ext" => Some(file.extension.clone()),
            "fullname" => Some(file.full_name.clone()),
            "kind" => Some(file.kind.display_name().to_string()),
            "parent" => Some(file.parent_name.clone()),
            "date_created" | "created" => Some(format_date(file.created_at, None)),
            "date_modified" | "modified" => Some(format_date(file.modified_at, None)),
            "date_added" | "added" => Some(format_date(file.added_at, None)),
            "date_accessed" | "accessed" => Some(format_date(file.accessed_at, None)),
            "date_taken" | "taken" => {
                let dt = file.image_meta().date_taken.unwrap_or(file.created_at);
                Some(format_date(dt, None))
            }
            "date_today" | "today" | "now" => Some(format_date(Utc::now(), None)),
            "counter" => Some(format!("{:03}", ctx.counter.max(1))),
            // Download source tokens
            "source_domain" => Some(
                file.zone_meta()
                    .domain
                    .clone()
                    .unwrap_or_else(|| "unknown".into()),
            ),
            "source_url" => Some(
                file.zone_meta()
                    .host_url
                    .clone()
                    .or_else(|| file.zone_meta().referrer_url.clone())
                    .unwrap_or_default(),
            ),
            // Photo & image tokens
            "camera" => Some(
                file.image_meta()
                    .camera
                    .clone()
                    .unwrap_or_else(|| "Unknown Camera".into()),
            ),
            "width" => Some(
                file.image_meta()
                    .width
                    .or_else(|| file.video_meta().width)
                    .map(|w| w.to_string())
                    .unwrap_or_default(),
            ),
            "height" => Some(
                file.image_meta()
                    .height
                    .or_else(|| file.video_meta().height)
                    .map(|h| h.to_string())
                    .unwrap_or_default(),
            ),
            "orientation" => Some(match file.image_meta().orientation.as_deref() {
                Some("landscape") => "Landscape".into(),
                Some("portrait") => "Portrait".into(),
                Some("square") => "Square".into(),
                _ => "Unknown".into(),
            }),
            // Document tokens
            "doc_author" | "author" => Some(
                file.doc_meta()
                    .author
                    .clone()
                    .unwrap_or_else(|| "Unknown Author".into()),
            ),
            "doc_title" => Some(
                file.doc_meta()
                    .title
                    .clone()
                    .unwrap_or_else(|| file.name.clone()),
            ),
            "pages" => Some(
                file.doc_meta()
                    .page_count
                    .map(|p| p.to_string())
                    .unwrap_or_default(),
            ),
            // Audio tokens
            "artist" => Some(
                file.audio_meta()
                    .artist
                    .clone()
                    .unwrap_or_else(|| "Unknown Artist".into()),
            ),
            "album" => Some(
                file.audio_meta()
                    .album
                    .clone()
                    .unwrap_or_else(|| "Unknown Album".into()),
            ),
            "title" => Some(
                file.audio_meta()
                    .title
                    .clone()
                    .or_else(|| file.doc_meta().title.clone())
                    .unwrap_or_else(|| file.name.clone()),
            ),
            "genre" => Some(
                file.audio_meta()
                    .genre
                    .clone()
                    .unwrap_or_else(|| "Unknown Genre".into()),
            ),
            "year" => Some(
                file.audio_meta()
                    .year
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| format_date(file.created_at, Some("YYYY"))),
            ),
            "track" => Some(
                file.audio_meta()
                    .track
                    .map(|t| format!("{:02}", t))
                    .unwrap_or_else(|| "00".into()),
            ),
            "bitrate" => Some(
                file.audio_meta()
                    .bitrate_kbps
                    .map(|b| format!("{}kbps", b))
                    .unwrap_or_default(),
            ),
            // Video & media tokens
            "resolution" => Some(
                file.video_meta()
                    .resolution
                    .clone()
                    .unwrap_or_else(|| "Unknown".into()),
            ),
            "codec" => Some(
                file.video_meta()
                    .codec
                    .clone()
                    .unwrap_or_else(|| "Unknown".into()),
            ),
            "fps" => Some(
                file.video_meta()
                    .fps
                    .map(|f| format!("{:.0}fps", f))
                    .unwrap_or_default(),
            ),
            "duration" => {
                let secs = if file.kind == FileKind::Audio {
                    file.audio_meta()
                        .duration_secs
                        .or_else(|| file.video_meta().duration_secs)
                } else {
                    file.video_meta()
                        .duration_secs
                        .or_else(|| file.audio_meta().duration_secs)
                };
                Some(
                    secs.map(|s| format!("{}s", s.round() as u64))
                        .unwrap_or_default(),
                )
            }
            // Hash tokens
            "sha256" => Some(file.sha256().unwrap_or_default().to_string()),
            "sha256_short" => Some(
                file.sha256()
                    .map(|h| h.chars().take(8).collect())
                    .unwrap_or_default(),
            ),
            _ => None,
        }
    }
}

pub fn format_date(dt: DateTime<Utc>, custom_fmt: Option<&str>) -> String {
    let local = dt.with_timezone(&Local);
    let fmt = match custom_fmt {
        Some(f) if !f.is_empty() => translate_date_format(f),
        _ => "%Y-%m-%d".to_string(),
    };
    local.format(&fmt).to_string()
}

fn translate_date_format(user_fmt: &str) -> String {
    if user_fmt.contains('%') {
        return user_fmt.to_string();
    }
    user_fmt
        .replace("YYYY", "%Y")
        .replace("YY", "%y")
        .replace("MMMM", "%B")
        .replace("MMM", "%b")
        .replace("MM", "%m")
        .replace("DD", "%d")
        .replace("HH", "%H")
        .replace("mm", "%M")
        .replace("ss", "%S")
}

/// Sanitize a single filename or folder segment so it is safe on Windows filesystems.
pub fn sanitize_filename_segment(input: &str) -> String {
    let mut cleaned = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => cleaned.push('_'),
            c if c.is_control() => {}
            c => cleaned.push(c),
        }
    }
    let trimmed = cleaned.trim().trim_end_matches(|c| c == '.' || c == ' ');
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Sanitize a relative subfolder pattern (e.g. `Images/{date_created:YYYY}/{date_created:MM}`),
/// preventing traversal (`..`) or absolute path escapes.
pub fn sanitize_relative_subpath(expanded: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for raw_seg in expanded.split(['/', '\\']) {
        let seg = raw_seg.trim();
        if seg.is_empty() || seg == "." || seg == ".." {
            continue;
        }
        // Strip Windows drive prefixes like C:
        let no_drive = if seg.len() >= 2 && seg.as_bytes()[1] == b':' {
            &seg[2..]
        } else {
            seg
        };
        let sanitized = sanitize_filename_segment(no_drive);
        if !sanitized.is_empty() {
            out.push(sanitized);
        }
    }
    out
}

pub fn resolve_destination_path(base_dir: &Path, expanded: &str) -> PathBuf {
    let p = PathBuf::from(expanded);
    if p.is_absolute() {
        p
    } else {
        base_dir.join(sanitize_relative_subpath(expanded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sample_file() -> FileInfo {
        let dt = Utc.with_ymd_and_hms(2026, 5, 14, 10, 30, 0).unwrap();
        FileInfo {
            path: PathBuf::from(r"C:\Users\Test\Downloads\Invoice_2026.pdf"),
            folder_root: PathBuf::from(r"C:\Users\Test\Downloads"),
            name: "Invoice_2026".to_string(),
            full_name: "Invoice_2026.pdf".to_string(),
            extension: "pdf".to_string(),
            kind: crate::models::FileKind::Document,
            size_bytes: 2048,
            is_dir: false,
            created_at: dt,
            modified_at: dt,
            accessed_at: dt,
            added_at: dt,
            subfolder_depth: 0,
            parent_name: "Downloads".to_string(),
            is_hidden: false,
            is_read_only: false,
            is_duplicate: None,
            meta_cache: std::sync::Arc::new(Default::default()),
        }
    }

    #[test]
    fn expands_basic_and_capture_tokens() {
        let file = sample_file();
        let mut ctx = TokenContext {
            captures: HashMap::new(),
            counter: 4,
        };
        ctx.captures.insert(1, "2026".to_string());

        let result = expand_tokens(
            "{date_created:YYYY}/{match:1}/{name}-{counter}.{ext}",
            &file,
            &ctx,
        );
        assert_eq!(result, "2026/2026/Invoice_2026-004.pdf");
    }

    #[test]
    fn sanitizes_windows_illegal_chars_and_traversal() {
        assert_eq!(sanitize_filename_segment("bad:name*?.txt."), "bad_name__.txt");
        let sub = sanitize_relative_subpath("../../Windows/System32/2026:05");
        assert_eq!(sub, PathBuf::from("Windows").join("System32").join("2026_05"));
    }
}
