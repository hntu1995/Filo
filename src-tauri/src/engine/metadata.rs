use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Utc};
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::engine::file_info::FileInfo;
use crate::engine::text_extract::ExtractedContent;
use crate::models::{ConditionField, ConditionNode, Rule};

#[derive(Debug, Clone, Default)]
pub struct ZoneMetadata {
    pub host_url: Option<String>,
    pub referrer_url: Option<String>,
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ImageMetadata {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub orientation: Option<String>,
    pub date_taken: Option<DateTime<Utc>>,
    pub camera: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentMetadata {
    pub author: Option<String>,
    pub title: Option<String>,
    pub subject: Option<String>,
    pub page_count: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct AudioMetadata {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub title: Option<String>,
    pub genre: Option<String>,
    pub year: Option<u32>,
    pub track: Option<u32>,
    pub duration_secs: Option<f64>,
    pub bitrate_kbps: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct VideoMetadata {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub resolution: Option<String>,
    pub duration_secs: Option<f64>,
    pub codec: Option<String>,
    pub fps: Option<f64>,
}

#[derive(Debug, Default)]
pub struct MetadataCache {
    pub zone: OnceLock<ZoneMetadata>,
    pub image: OnceLock<ImageMetadata>,
    pub doc: OnceLock<DocumentMetadata>,
    pub audio: OnceLock<AudioMetadata>,
    pub video: OnceLock<VideoMetadata>,
    pub sha256: OnceLock<Option<String>>,
    pub archive_entries: OnceLock<Option<String>>,
    pub extracted_text: OnceLock<ExtractedContent>,
}

pub fn extract_zone_metadata(path: &Path) -> ZoneMetadata {
    #[cfg(windows)]
    {
        let ads_path = format!("{}:Zone.Identifier", path.display());
        if let Ok(content) = fs::read_to_string(&ads_path) {
            return parse_zone_identifier(&content);
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    ZoneMetadata::default()
}

pub fn parse_zone_identifier(text: &str) -> ZoneMetadata {
    let mut host_url = None;
    let mut referrer_url = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            match key.as_str() {
                "hosturl" => host_url = Some(val.to_string()),
                "referrerurl" => referrer_url = Some(val.to_string()),
                _ => {}
            }
        }
    }

    let domain = host_url
        .as_deref()
        .and_then(extract_domain_from_url)
        .or_else(|| referrer_url.as_deref().and_then(extract_domain_from_url));

    ZoneMetadata {
        host_url,
        referrer_url,
        domain,
    }
}

pub fn extract_domain_from_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:internet") {
        return None;
    }
    let after_scheme = if let Some((_, rest)) = trimmed.split_once("://") {
        rest
    } else if trimmed.starts_with("http:") || trimmed.starts_with("https:") {
        return None;
    } else {
        trimmed
    };
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim();
    if authority.is_empty() {
        return None;
    }
    let host_port = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .unwrap_or(host_port)
            .trim_start_matches('[')
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let clean = lower.strip_prefix("www.").unwrap_or(&lower);
    if clean.is_empty() || !clean.contains('.') {
        return if clean == "localhost" {
            Some("localhost".to_string())
        } else {
            None
        };
    }
    Some(clean.to_string())
}

pub fn extract_image_metadata(path: &Path) -> ImageMetadata {
    let mut meta = ImageMetadata::default();
    if let Ok(dim) = imagesize::size(path) {
        if dim.width > 0 && dim.height > 0 {
            let w = dim.width as u32;
            let h = dim.height as u32;
            meta.width = Some(w);
            meta.height = Some(h);
            meta.orientation = Some(if w > h {
                "landscape".to_string()
            } else if h > w {
                "portrait".to_string()
            } else {
                "square".to_string()
            });
        }
    }

    if let Ok(file) = File::open(path) {
        let mut reader = BufReader::new(file);
        if let Ok(exif_data) = exif::Reader::new().read_from_container(&mut reader) {
            let make = exif_string(&exif_data, exif::Tag::Make);
            let model = exif_string(&exif_data, exif::Tag::Model);
            meta.camera = combine_make_model(make.as_deref(), model.as_deref());

            let raw_dt = exif_string(&exif_data, exif::Tag::DateTimeOriginal)
                .or_else(|| exif_string(&exif_data, exif::Tag::DateTimeDigitized))
                .or_else(|| exif_string(&exif_data, exif::Tag::DateTime));
            if let Some(dt_str) = raw_dt {
                meta.date_taken = parse_exif_datetime(&dt_str);
            }
        }
    }

    meta
}

fn exif_string(exif_data: &exif::Exif, tag: exif::Tag) -> Option<String> {
    let field = exif_data.get_field(tag, exif::In::PRIMARY)?;
    let raw = match &field.value {
        exif::Value::Ascii(chunks) => chunks
            .iter()
            .filter_map(|bytes| {
                let s = String::from_utf8_lossy(bytes)
                    .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                    .to_string();
                if s.is_empty() { None } else { Some(s) }
            })
            .collect::<Vec<_>>()
            .join(" "),
        _ => field
            .display_value()
            .to_string()
            .trim_matches('"')
            .trim()
            .to_string(),
    };
    let clean = raw.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

fn combine_make_model(make: Option<&str>, model: Option<&str>) -> Option<String> {
    match (make.map(str::trim).filter(|s| !s.is_empty()), model.map(str::trim).filter(|s| !s.is_empty())) {
        (Some(mk), Some(md)) => {
            if md.to_ascii_lowercase().starts_with(&mk.to_ascii_lowercase()) {
                Some(md.to_string())
            } else {
                Some(format!("{} {}", mk, md))
            }
        }
        (Some(mk), None) => Some(mk.to_string()),
        (None, Some(md)) => Some(md.to_string()),
        (None, None) => None,
    }
}

fn parse_exif_datetime(raw: &str) -> Option<DateTime<Utc>> {
    let prefix: String = raw.trim().chars().take(19).collect();
    let naive = NaiveDateTime::parse_from_str(&prefix, "%Y:%m:%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(&prefix, "%Y-%m-%d %H:%M:%S"))
        .ok()?;
    match Local.from_local_datetime(&naive).single() {
        Some(local_dt) => Some(DateTime::<Utc>::from(local_dt)),
        None => Some(Utc.from_utc_datetime(&naive)),
    }
}

pub fn extract_document_metadata(path: &Path, ext: &str) -> DocumentMetadata {
    match ext.to_ascii_lowercase().as_str() {
        "docx" | "xlsx" | "pptx" => extract_ooxml_metadata(path),
        "odt" | "ods" | "odp" => extract_odf_metadata(path),
        "pdf" => extract_pdf_metadata(path),
        _ => DocumentMetadata::default(),
    }
}

fn extract_ooxml_metadata(path: &Path) -> DocumentMetadata {
    let Ok(file) = File::open(path) else {
        return DocumentMetadata::default();
    };
    let Ok(mut archive) = ZipArchive::new(file) else {
        return DocumentMetadata::default();
    };

    let mut doc = DocumentMetadata::default();
    if let Some(core_xml) = read_zip_text(&mut archive, "docProps/core.xml", 256 * 1024) {
        doc.author = extract_xml_tag(&core_xml, "dc:creator");
        doc.title = extract_xml_tag(&core_xml, "dc:title");
        let subj = extract_xml_tag(&core_xml, "dc:subject");
        let kw = extract_xml_tag(&core_xml, "cp:keywords");
        doc.subject = merge_subject_keywords(subj, kw);
    }
    if let Some(app_xml) = read_zip_text(&mut archive, "docProps/app.xml", 256 * 1024) {
        doc.page_count = extract_xml_tag(&app_xml, "Pages")
            .or_else(|| extract_xml_tag(&app_xml, "Slides"))
            .and_then(|s| s.parse::<u32>().ok());
    }
    doc
}

fn extract_odf_metadata(path: &Path) -> DocumentMetadata {
    let Ok(file) = File::open(path) else {
        return DocumentMetadata::default();
    };
    let Ok(mut archive) = ZipArchive::new(file) else {
        return DocumentMetadata::default();
    };

    let mut doc = DocumentMetadata::default();
    if let Some(meta_xml) = read_zip_text(&mut archive, "meta.xml", 256 * 1024) {
        doc.author = extract_xml_tag(&meta_xml, "dc:creator")
            .or_else(|| extract_xml_tag(&meta_xml, "meta:initial-creator"));
        doc.title = extract_xml_tag(&meta_xml, "dc:title");
        let subj = extract_xml_tag(&meta_xml, "dc:subject");
        let kw = extract_xml_tag(&meta_xml, "meta:keyword");
        doc.subject = merge_subject_keywords(subj, kw);
        if let Some(idx) = meta_xml.find("meta:page-count=\"") {
            let rest = &meta_xml[idx + "meta:page-count=\"".len()..];
            if let Some(end) = rest.find('"') {
                doc.page_count = rest[..end].parse::<u32>().ok();
            }
        }
    }
    doc
}

fn read_zip_text(archive: &mut ZipArchive<File>, entry_name: &str, max_bytes: usize) -> Option<String> {
    let mut entry = archive.by_name(entry_name).ok()?;
    let mut buf = Vec::new();
    let mut limited = entry.by_ref().take(max_bytes as u64);
    limited.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).to_string())
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open_prefix = format!("<{}", tag);
    let close_tag = format!("</{}>", tag);
    let start_pos = xml.find(&open_prefix)?;
    let after_open = &xml[start_pos + open_prefix.len()..];
    let gt_rel = after_open.find('>')?;
    if gt_rel > 0 && after_open.as_bytes()[gt_rel - 1] == b'/' {
        return None;
    }
    let body_start = start_pos + open_prefix.len() + gt_rel + 1;
    let body_rel_end = xml[body_start..].find(&close_tag)?;
    let decoded = decode_xml_entities(xml[body_start..body_start + body_rel_end].trim());
    if decoded.is_empty() { None } else { Some(decoded) }
}

fn decode_xml_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn merge_subject_keywords(subj: Option<String>, kw: Option<String>) -> Option<String> {
    match (subj, kw) {
        (Some(s), Some(k)) if s.eq_ignore_ascii_case(&k) => Some(s),
        (Some(s), Some(k)) => Some(format!("{}; {}", s, k)),
        (Some(s), None) => Some(s),
        (None, Some(k)) => Some(k),
        (None, None) => None,
    }
}

fn extract_pdf_metadata(path: &Path) -> DocumentMetadata {
    let Ok(mut file) = File::open(path) else {
        return DocumentMetadata::default();
    };
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut data = Vec::new();
    if len <= 2 * 1024 * 1024 {
        let _ = file.read_to_end(&mut data);
    } else {
        let mut head = vec![0u8; 96 * 1024];
        if let Ok(n) = file.read(&mut head) {
            data.extend_from_slice(&head[..n]);
        }
        data.extend_from_slice(b"\n");
        let tail_size = 192 * 1024;
        if file.seek(SeekFrom::End(-(tail_size as i64))).is_ok() {
            let mut tail = Vec::new();
            let _ = file.take(tail_size as u64).read_to_end(&mut tail);
            data.extend_from_slice(&tail);
        }
    }

    let author = extract_pdf_info_field(&data, b"/Author");
    let title = extract_pdf_info_field(&data, b"/Title");
    let subj = extract_pdf_info_field(&data, b"/Subject");
    let kw = extract_pdf_info_field(&data, b"/Keywords");
    let page_count = extract_pdf_page_count(&data);

    DocumentMetadata {
        author,
        title,
        subject: merge_subject_keywords(subj, kw),
        page_count,
    }
}

fn extract_pdf_info_field(data: &[u8], key: &[u8]) -> Option<String> {
    let mut offset = 0;
    while let Some(pos) = find_subslice(&data[offset..], key) {
        let abs = offset + pos + key.len();
        if abs >= data.len() {
            break;
        }
        let next_b = data[abs];
        if next_b.is_ascii_alphanumeric() {
            offset = abs;
            continue;
        }
        let mut i = abs;
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        if data[i] == b'(' {
            if let Some(s) = parse_pdf_literal_string(&data[i..]) {
                if !s.is_empty() {
                    return Some(s);
                }
            }
        } else if data[i] == b'<' && i + 1 < data.len() && data[i + 1] != b'<' {
            if let Some(s) = parse_pdf_hex_string(&data[i..]) {
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        offset = abs;
    }
    None
}

fn parse_pdf_literal_string(slice: &[u8]) -> Option<String> {
    if slice.first() != Some(&b'(') {
        return None;
    }
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = 0usize;
    while i < slice.len() {
        let b = slice[i];
        if b == b'\\' && i + 1 < slice.len() {
            let esc = slice[i + 1];
            match esc {
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'(' | b')' | b'\\' => out.push(esc),
                _ => out.push(esc),
            }
            i += 2;
            continue;
        }
        if b == b'(' {
            depth += 1;
            if depth > 1 {
                out.push(b);
            }
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
            out.push(b);
        } else {
            out.push(b);
        }
        i += 1;
        if out.len() > 2048 {
            break;
        }
    }
    let text = if out.starts_with(&[0xFE, 0xFF]) {
        decode_utf16_be(&out[2..])
    } else {
        String::from_utf8_lossy(&out).to_string()
    };
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

fn parse_pdf_hex_string(slice: &[u8]) -> Option<String> {
    if slice.first() != Some(&b'<') {
        return None;
    }
    let end = slice[1..].iter().position(|&b| b == b'>')?;
    let hex_chars: Vec<u8> = slice[1..1 + end]
        .iter()
        .copied()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut bytes = Vec::with_capacity(hex_chars.len() / 2);
    for pair in hex_chars.chunks(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = if pair.len() == 2 { hex_nibble(pair[1])? } else { 0 };
        bytes.push((hi << 4) | lo);
    }
    let text = if bytes.starts_with(&[0xFE, 0xFF]) {
        decode_utf16_be(&bytes[2..])
    } else {
        String::from_utf8_lossy(&bytes).to_string()
    };
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn extract_pdf_page_count(data: &[u8]) -> Option<u32> {
    let text = String::from_utf8_lossy(data);
    let mut best: Option<u32> = None;
    let mut idx = 0;
    while let Some(pos) = text[idx..].find("/Pages") {
        let abs = idx + pos + "/Pages".len();
        let window_start = abs.saturating_sub(48);
        let window_end = (abs + 220).min(text.len());
        let window = &text[window_start..window_end];
        if let Some(cnt_pos) = window.find("/Count") {
            let after_cnt = window[cnt_pos + "/Count".len()..].trim_start();
            let digits: String = after_cnt.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u32>() {
                if n > 0 {
                    best = Some(best.map_or(n, |cur| cur.max(n)));
                }
            }
        }
        idx = abs;
    }
    if best.is_some() {
        return best;
    }

    let mut page_hits = 0u32;
    let mut p_idx = 0;
    while let Some(pos) = text[p_idx..].find("/Type") {
        let abs = p_idx + pos + "/Type".len();
        let after = text[abs..].trim_start();
        if let Some(rem) = after.strip_prefix("/Page") {
            if !rem.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                page_hits += 1;
            }
        }
        p_idx = abs;
    }
    if page_hits > 0 { Some(page_hits) } else { None }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub fn extract_audio_metadata(path: &Path) -> AudioMetadata {
    let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) else {
        return AudioMetadata::default();
    };

    let props = tagged.properties();
    let secs = props.duration().as_secs_f64();
    let duration_secs = if secs > 0.0 { Some(secs) } else { None };
    let bitrate_kbps = props.audio_bitrate().filter(|&b| b > 0);

    let mut out = AudioMetadata {
        duration_secs,
        bitrate_kbps,
        ..Default::default()
    };

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        out.artist = tag.artist().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        out.album = tag.album().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        out.title = tag.title().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        out.genre = tag.genre().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        out.year = tag.year();
        out.track = tag.track();
    }

    out
}

pub fn extract_video_metadata(path: &Path, ext: &str) -> VideoMetadata {
    let mut meta = match ext.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mov" => parse_mp4_video(path),
        "avi" => parse_avi_video(path),
        "mkv" | "webm" => parse_mkv_video(path),
        _ => VideoMetadata::default(),
    };
    if meta.resolution.is_none() {
        if let (Some(w), Some(h)) = (meta.width, meta.height) {
            meta.resolution = Some(classify_resolution(w, h).to_string());
        }
    }
    meta
}

pub fn classify_resolution(width: u32, height: u32) -> &'static str {
    if height >= 2160 || width >= 3840 {
        "4K"
    } else if height >= 1440 || width >= 2560 {
        "1440p"
    } else if height >= 1080 || width >= 1920 {
        "1080p"
    } else if height >= 720 || width >= 1280 {
        "720p"
    } else if height >= 480 {
        "480p"
    } else {
        "SD"
    }
}

fn friendly_video_codec(fourcc: &[u8]) -> Option<String> {
    let tag = std::str::from_utf8(fourcc).ok()?.trim();
    if tag.is_empty() {
        return None;
    }
    let mapped = match tag.to_ascii_lowercase().as_str() {
        "avc1" | "avc3" | "h264" | "x264" => "H.264".to_string(),
        "hvc1" | "hev1" | "hevc" | "h265" | "x265" => "HEVC".to_string(),
        "av01" => "AV1".to_string(),
        "vp09" => "VP9".to_string(),
        "vp08" => "VP8".to_string(),
        "mp4v" | "xvid" | "divx" => "MPEG-4".to_string(),
        _ => tag.to_string(),
    };
    Some(mapped)
}

fn parse_mp4_video(path: &Path) -> VideoMetadata {
    let Ok(file) = File::open(path) else {
        return VideoMetadata::default();
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return VideoMetadata::default();
    };
    let mut reader = BufReader::new(file);
    let mut meta = VideoMetadata::default();
    let _ = parse_mp4_boxes(&mut reader, 0, len, 0, &mut meta);
    meta
}

#[derive(Default)]
struct Mp4TrackState {
    width: Option<u32>,
    height: Option<u32>,
    mdhd_timescale: Option<u32>,
    fps: Option<f64>,
    codec: Option<String>,
    is_video: bool,
}

fn parse_mp4_boxes(
    reader: &mut BufReader<File>,
    start: u64,
    end: u64,
    depth: u32,
    meta: &mut VideoMetadata,
) -> std::io::Result<()> {
    if depth > 6 {
        return Ok(());
    }
    let mut pos = start;
    while pos + 8 <= end {
        reader.seek(SeekFrom::Start(pos))?;
        let mut hdr = [0u8; 8];
        if reader.read_exact(&mut hdr).is_err() {
            break;
        }
        let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let (box_end, payload_start) = if size32 == 1 {
            if pos + 16 > end {
                break;
            }
            let mut ext = [0u8; 8];
            reader.read_exact(&mut ext)?;
            let sz = u64::from_be_bytes(ext);
            if sz < 16 {
                break;
            }
            (pos.saturating_add(sz).min(end), pos + 16)
        } else if size32 == 0 {
            (end, pos + 8)
        } else if size32 < 8 {
            break;
        } else {
            (pos.saturating_add(size32).min(end), pos + 8)
        };

        if payload_start <= box_end {
            match &box_type {
                b"moov" => {
                    parse_mp4_boxes(reader, payload_start, box_end, depth + 1, meta)?;
                }
                b"mvhd" => {
                    let payload_len = (box_end - payload_start).min(64) as usize;
                    let mut buf = vec![0u8; payload_len];
                    if reader.read_exact(&mut buf).is_ok() && !buf.is_empty() {
                        let ver = buf[0];
                        if ver == 0 && buf.len() >= 20 {
                            let ts = u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]);
                            let dur = u32::from_be_bytes([buf[16], buf[17], buf[18], buf[19]]);
                            if ts > 0 && dur > 0 {
                                meta.duration_secs = Some(dur as f64 / ts as f64);
                            }
                        } else if ver == 1 && buf.len() >= 32 {
                            let ts = u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]]);
                            let dur = u64::from_be_bytes([
                                buf[24], buf[25], buf[26], buf[27], buf[28], buf[29], buf[30], buf[31],
                            ]);
                            if ts > 0 && dur > 0 {
                                meta.duration_secs = Some(dur as f64 / ts as f64);
                            }
                        }
                    }
                }
                b"trak" => {
                    let mut track = Mp4TrackState::default();
                    parse_mp4_track(reader, payload_start, box_end, depth + 1, &mut track)?;
                    if track.is_video || (track.width.unwrap_or(0) > 0 && track.height.unwrap_or(0) > 0) {
                        if meta.width.is_none() {
                            meta.width = track.width;
                            meta.height = track.height;
                        }
                        if meta.codec.is_none() {
                            meta.codec = track.codec;
                        }
                        if meta.fps.is_none() {
                            meta.fps = track.fps;
                        }
                    }
                }
                _ => {}
            }
        }
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    Ok(())
}

fn parse_mp4_track(
    reader: &mut BufReader<File>,
    start: u64,
    end: u64,
    depth: u32,
    track: &mut Mp4TrackState,
) -> std::io::Result<()> {
    if depth > 8 {
        return Ok(());
    }
    let mut pos = start;
    while pos + 8 <= end {
        reader.seek(SeekFrom::Start(pos))?;
        let mut hdr = [0u8; 8];
        if reader.read_exact(&mut hdr).is_err() {
            break;
        }
        let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let box_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
        if size32 < 8 {
            break;
        }
        let box_end = pos.saturating_add(size32).min(end);
        let payload_start = pos + 8;

        match &box_type {
            b"mdia" | b"minf" | b"stbl" => {
                parse_mp4_track(reader, payload_start, box_end, depth + 1, track)?;
            }
            b"tkhd" => {
                let len = (box_end - payload_start).min(128) as usize;
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_ok() && !buf.is_empty() {
                    let ver = buf[0];
                    let off = if ver == 0 { 76 } else { 88 };
                    if buf.len() >= off + 8 {
                        let w = u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) >> 16;
                        let h = u32::from_be_bytes([buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]]) >> 16;
                        if w > 0 && h > 0 {
                            track.width = Some(w);
                            track.height = Some(h);
                        }
                    }
                }
            }
            b"hdlr" => {
                let len = (box_end - payload_start).min(32) as usize;
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_ok() && buf.len() >= 12 {
                    if &buf[8..12] == b"vide" {
                        track.is_video = true;
                    }
                }
            }
            b"mdhd" => {
                let len = (box_end - payload_start).min(48) as usize;
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_ok() && !buf.is_empty() {
                    let ver = buf[0];
                    let ts = if ver == 0 && buf.len() >= 16 {
                        u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]])
                    } else if ver == 1 && buf.len() >= 24 {
                        u32::from_be_bytes([buf[20], buf[21], buf[22], buf[23]])
                    } else {
                        0
                    };
                    if ts > 0 {
                        track.mdhd_timescale = Some(ts);
                    }
                }
            }
            b"stsd" => {
                let len = (box_end - payload_start).min(32) as usize;
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_ok() && buf.len() >= 16 {
                    if track.codec.is_none() {
                        track.codec = friendly_video_codec(&buf[12..16]);
                    }
                }
            }
            b"stts" => {
                let len = (box_end - payload_start).min(24) as usize;
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_ok() && buf.len() >= 16 {
                    let count = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]);
                    let delta = u32::from_be_bytes([buf[12], buf[13], buf[14], buf[15]]);
                    if count > 0 && delta > 0 {
                        if let Some(ts) = track.mdhd_timescale {
                            let fps = ts as f64 / delta as f64;
                            if (1.0..=240.0).contains(&fps) {
                                track.fps = Some((fps * 100.0).round() / 100.0);
                            }
                        }
                    }
                }
            }
            _ => {}
        }

        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    Ok(())
}

fn parse_avi_video(path: &Path) -> VideoMetadata {
    let Ok(mut file) = File::open(path) else {
        return VideoMetadata::default();
    };
    let mut buf = vec![0u8; 64 * 1024];
    let Ok(n) = file.read(&mut buf) else {
        return VideoMetadata::default();
    };
    let data = &buf[..n];
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"AVI " {
        return VideoMetadata::default();
    }

    let mut meta = VideoMetadata::default();
    if let Some(avih_pos) = find_subslice(data, b"avih") {
        let p = avih_pos + 8;
        if p + 40 <= data.len() {
            let microsec_per_frame = u32::from_le_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
            let total_frames = u32::from_le_bytes([data[p + 16], data[p + 17], data[p + 18], data[p + 19]]);
            let width = u32::from_le_bytes([data[p + 32], data[p + 33], data[p + 34], data[p + 35]]);
            let height = u32::from_le_bytes([data[p + 36], data[p + 37], data[p + 38], data[p + 39]]);
            if width > 0 && height > 0 {
                meta.width = Some(width);
                meta.height = Some(height);
            }
            if microsec_per_frame > 0 {
                let fps = 1_000_000.0 / microsec_per_frame as f64;
                if (1.0..=240.0).contains(&fps) {
                    meta.fps = Some((fps * 100.0).round() / 100.0);
                }
                if total_frames > 0 {
                    meta.duration_secs = Some((total_frames as f64 * microsec_per_frame as f64) / 1_000_000.0);
                }
            }
        }
    }

    if let Some(vids_pos) = find_subslice(data, b"vids") {
        if vids_pos + 8 <= data.len() {
            meta.codec = friendly_video_codec(&data[vids_pos + 4..vids_pos + 8]);
        }
    }

    meta
}

fn parse_mkv_video(path: &Path) -> VideoMetadata {
    let Ok(mut file) = File::open(path) else {
        return VideoMetadata::default();
    };
    let mut buf = vec![0u8; 512 * 1024];
    let Ok(n) = file.read(&mut buf) else {
        return VideoMetadata::default();
    };
    let data = &buf[..n];
    let cluster_limit = find_subslice(data, &[0x1F, 0x43, 0xB6, 0x75]).unwrap_or(data.len());
    let header_slice = &data[..cluster_limit];

    let mut meta = VideoMetadata::default();
    let mut timecode_scale_ns: u64 = 1_000_000;
    let mut raw_duration: Option<f64> = None;

    scan_ebml(header_slice, &mut timecode_scale_ns, &mut raw_duration, &mut meta, 0);

    if let Some(dur) = raw_duration {
        let secs = dur * (timecode_scale_ns as f64) / 1_000_000_000.0;
        if secs > 0.0 {
            meta.duration_secs = Some(secs);
        }
    }
    meta
}

fn read_ebml_id(data: &[u8], pos: usize) -> Option<(u32, usize)> {
    let first = *data.get(pos)?;
    let len = first.leading_zeros() as usize + 1;
    if len == 0 || len > 4 || pos + len > data.len() {
        return None;
    }
    let mut id = 0u32;
    for &b in &data[pos..pos + len] {
        id = (id << 8) | (b as u32);
    }
    Some((id, pos + len))
}

fn read_ebml_size(data: &[u8], pos: usize) -> Option<(u64, usize)> {
    let first = *data.get(pos)?;
    if first == 0 {
        return None;
    }
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || pos + len > data.len() {
        return None;
    }
    let mask = if len == 8 { 0 } else { 1u8 << (8 - len) };
    let mut val = (first & !mask) as u64;
    for &b in &data[pos + 1..pos + len] {
        val = (val << 8) | (b as u64);
    }
    Some((val, pos + len))
}

fn read_ebml_uint(slice: &[u8]) -> Option<u64> {
    if slice.is_empty() || slice.len() > 8 {
        return None;
    }
    let mut v = 0u64;
    for &b in slice {
        v = (v << 8) | (b as u64);
    }
    Some(v)
}

fn scan_ebml(
    data: &[u8],
    timecode_scale: &mut u64,
    raw_duration: &mut Option<f64>,
    meta: &mut VideoMetadata,
    depth: u32,
) {
    if depth > 6 {
        return;
    }
    let mut pos = 0usize;
    while pos < data.len() {
        let Some((id, after_id)) = read_ebml_id(data, pos) else {
            break;
        };
        let Some((size, after_size)) = read_ebml_size(data, after_id) else {
            break;
        };
        let elem_end = after_size.saturating_add(size as usize).min(data.len());
        let payload = &data[after_size..elem_end];

        match id {
            // Segment (0x18538067), Info (0x1549A966), Tracks (0x1654AE6B), TrackEntry (0xAE), Video (0xE0)
            0x18538067 | 0x1549A966 | 0x1654AE6B | 0xAE | 0xE0 => {
                // Segment size in streaming files can be unknown/large; still parse within data slice
                let inner_end = if size == 0x00FF_FFFF_FFFF_FFFF || size == 0x0FFF_FFFF {
                    data.len()
                } else {
                    elem_end
                };
                scan_ebml(&data[after_size..inner_end], timecode_scale, raw_duration, meta, depth + 1);
                if inner_end == data.len() {
                    break;
                }
            }
            0x2AD7B1 => {
                if let Some(v) = read_ebml_uint(payload) {
                    if v > 0 {
                        *timecode_scale = v;
                    }
                }
            }
            0x4489 => {
                if payload.len() == 4 {
                    let f = f32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as f64;
                    if f > 0.0 {
                        *raw_duration = Some(f);
                    }
                } else if payload.len() == 8 {
                    let f = f64::from_be_bytes([
                        payload[0], payload[1], payload[2], payload[3], payload[4], payload[5], payload[6], payload[7],
                    ]);
                    if f > 0.0 {
                        *raw_duration = Some(f);
                    }
                }
            }
            0xB0 => {
                if let Some(v) = read_ebml_uint(payload) {
                    if meta.width.is_none() && v > 0 {
                        meta.width = Some(v as u32);
                    }
                }
            }
            0xBA => {
                if let Some(v) = read_ebml_uint(payload) {
                    if meta.height.is_none() && v > 0 {
                        meta.height = Some(v as u32);
                    }
                }
            }
            0x23E383 => {
                if let Some(ns) = read_ebml_uint(payload) {
                    if meta.fps.is_none() && ns > 0 {
                        let fps = 1_000_000_000.0 / ns as f64;
                        if (1.0..=240.0).contains(&fps) {
                            meta.fps = Some((fps * 100.0).round() / 100.0);
                        }
                    }
                }
            }
            0x86 => {
                let raw = String::from_utf8_lossy(payload).trim_matches('\0').trim().to_string();
                if meta.codec.is_none() && !raw.is_empty() && raw.starts_with("V_") {
                    let mapped = match raw.as_str() {
                        "V_MPEG4/ISO/AVC" => "H.264",
                        "V_MPEGH/ISO/HEVC" => "HEVC",
                        "V_VP9" => "VP9",
                        "V_VP8" => "VP8",
                        "V_AV1" => "AV1",
                        other => other,
                    };
                    meta.codec = Some(mapped.to_string());
                }
            }
            _ => {}
        }

        if elem_end <= pos {
            break;
        }
        pos = elem_end;
    }
}

pub fn compute_sha256(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{:02x}", byte);
    }
    Some(hex)
}

pub fn extract_archive_entries(path: &Path, ext: &str) -> Option<String> {
    if !ext.eq_ignore_ascii_case("zip") {
        return None;
    }
    let file = File::open(path).ok()?;
    let archive = ZipArchive::new(file).ok()?;
    let count = archive.len().min(2000);
    let mut names = Vec::with_capacity(count);
    for i in 0..count {
        if let Some(name) = archive.name_for_index(i) {
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        None
    } else {
        Some(names.join("\n"))
    }
}

pub fn rules_need_duplicate_check(rules: &[Rule]) -> bool {
    fn nodes_need_dup(nodes: &[ConditionNode]) -> bool {
        nodes.iter().any(|n| match n {
            ConditionNode::Condition { field, .. } => *field == ConditionField::IsDuplicate,
            ConditionNode::Group { children, .. } => nodes_need_dup(children),
        })
    }
    rules.iter().any(|r| r.enabled && nodes_need_dup(&r.conditions))
}

pub fn detect_duplicates_in_paths(paths: &[PathBuf]) -> HashSet<PathBuf> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for p in paths {
        if let Ok(m) = fs::metadata(p) {
            if !m.is_dir() {
                by_size.entry(m.len()).or_default().push(p.clone());
            }
        }
    }

    let mut duplicates = HashSet::new();
    for (_size, group) in by_size {
        if group.len() < 2 {
            continue;
        }
        let mut by_hash: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in group {
            if let Some(hash) = compute_sha256(&p) {
                by_hash.entry(hash).or_default().push(p);
            }
        }
        for (_hash, mut files) in by_hash {
            if files.len() < 2 {
                continue;
            }
            files.sort_by_key(|p| duplicate_sort_key(p));
            for dup in files.into_iter().skip(1) {
                duplicates.insert(dup);
            }
        }
    }
    duplicates
}

fn duplicate_sort_key(path: &Path) -> (i64, usize, String) {
    let created_ms = fs::metadata(path)
        .ok()
        .and_then(|m| m.created().ok().or_else(|| m.modified().ok()))
        .map(|t| DateTime::<Utc>::from(t).timestamp_millis())
        .unwrap_or(i64::MAX);
    let fname_len = path
        .file_name()
        .map(|s| s.to_string_lossy().len())
        .unwrap_or(usize::MAX);
    let lower = path.to_string_lossy().to_lowercase();
    (created_ms, fname_len, lower)
}

pub fn check_single_file_duplicate(file: &FileInfo) -> bool {
    if file.is_dir {
        return false;
    }
    let parent = file.path.parent().unwrap_or(&file.folder_root);
    let Ok(rd) = fs::read_dir(parent) else {
        return false;
    };
    let mut same_size_paths = vec![file.path.clone()];
    for entry in rd.flatten() {
        let p = entry.path();
        if p == file.path {
            continue;
        }
        if let Ok(m) = entry.metadata() {
            if !m.is_dir() && m.len() == file.size_bytes {
                same_size_paths.push(p);
            }
        }
    }
    if same_size_paths.len() < 2 {
        return false;
    }
    let Some(target_hash) = file.sha256() else {
        return false;
    };
    let mut matching: Vec<PathBuf> = same_size_paths
        .into_iter()
        .filter(|p| {
            if *p == file.path {
                true
            } else {
                compute_sha256(p).as_deref() == Some(target_hash)
            }
        })
        .collect();
    if matching.len() < 2 {
        return false;
    }
    matching.sort_by_key(|p| duplicate_sort_key(p));
    matching.first().map(|orig| orig != &file.path).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    use crate::engine::evaluator::evaluate_rule_conditions;
    use crate::engine::file_info::FileInfo;
    use crate::engine::tokens::{expand_tokens, TokenContext};
    use crate::models::{
        Action, AppSettings, ConditionOperator, ConditionValue, ConflictPolicy, MatchMode, Rule,
        WatchedFolder,
    };
    use crate::storage::Storage;
    use crate::watcher::run_folder_pass;

    #[test]
    fn zone_identifier_and_domain_parsing() {
        let sample = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://news.ycombinator.com/item?id=1\r\nHostUrl=https://www.GitHub.com:443/org/repo/releases/download/v1/app.zip\r\n";
        let meta = parse_zone_identifier(sample);
        assert_eq!(meta.domain.as_deref(), Some("github.com"));
        assert!(meta.host_url.as_deref().unwrap().contains("GitHub.com"));

        let ref_only = "[ZoneTransfer]\nHostUrl=about:internet\nReferrerUrl=https://cdn.example.org/files/x.pdf\n";
        let meta2 = parse_zone_identifier(ref_only);
        assert_eq!(meta2.domain.as_deref(), Some("cdn.example.org"));

        #[cfg(windows)]
        {
            let dir = tempdir().unwrap();
            let file = dir.path().join("downloaded.zip");
            fs::write(&file, b"zipdata").unwrap();
            let ads = format!("{}:Zone.Identifier", file.display());
            if fs::write(&ads, sample).is_ok() {
                let extracted = extract_zone_metadata(&file);
                assert_eq!(extracted.domain.as_deref(), Some("github.com"));
            }
        }
    }

    fn build_minimal_exif_jpeg() -> Vec<u8> {
        let mut tiff = Vec::new();
        // TIFF header (LE): II, 0x002A, offset to IFD0 = 8
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());

        // IFD0 @ 8: 3 entries => 2 + 3*12 + 4 = 42 bytes -> ends at 50
        let make_val = b"Canon\0"; // 6 bytes @ 50..56
        let model_val = b"Canon EOS R5\0"; // 13 bytes @ 56..69
        let exif_ifd_off = 70u32;
        // Exif SubIFD @ 70: 1 entry => 2 + 12 + 4 = 18 bytes -> ends at 88
        let dt_val = b"2025:06:15 10:30:00\0"; // 20 bytes @ 88

        tiff.extend_from_slice(&3u16.to_le_bytes());
        // Tag 0x010F Make, ASCII(2), count=6, offset=50
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&6u32.to_le_bytes());
        tiff.extend_from_slice(&50u32.to_le_bytes());
        // Tag 0x0110 Model, ASCII(2), count=13, offset=56
        tiff.extend_from_slice(&0x0110u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&13u32.to_le_bytes());
        tiff.extend_from_slice(&56u32.to_le_bytes());
        // Tag 0x8769 ExifIFDPointer, LONG(4), count=1, value=exif_ifd_off
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&exif_ifd_off.to_le_bytes());
        // Next IFD = 0
        tiff.extend_from_slice(&0u32.to_le_bytes());

        tiff.extend_from_slice(make_val);
        tiff.extend_from_slice(model_val);
        tiff.push(0); // pad to 70

        // Exif SubIFD @ 70
        tiff.extend_from_slice(&1u16.to_le_bytes());
        // Tag 0x9003 DateTimeOriginal, ASCII(2), count=20, offset=88
        tiff.extend_from_slice(&0x9003u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&20u32.to_le_bytes());
        tiff.extend_from_slice(&88u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(dt_val);

        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let app1_len = (2 + 6 + tiff.len()) as u16;
        jpg.extend_from_slice(&app1_len.to_be_bytes());
        jpg.extend_from_slice(b"Exif\0\0");
        jpg.extend_from_slice(&tiff);
        jpg.extend_from_slice(&[0xFF, 0xD9]);
        jpg
    }

    #[test]
    fn image_dimensions_and_exif_extraction() {
        let dir = tempdir().unwrap();

        let png_path = dir.path().join("wide.png");
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1920u32.to_be_bytes());
        png.extend_from_slice(&1080u32.to_be_bytes());
        png.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0]);
        fs::write(&png_path, png).unwrap();

        let img = extract_image_metadata(&png_path);
        assert_eq!(img.width, Some(1920));
        assert_eq!(img.height, Some(1080));
        assert_eq!(img.orientation.as_deref(), Some("landscape"));

        let jpg_path = dir.path().join("photo.jpg");
        fs::write(&jpg_path, build_minimal_exif_jpeg()).unwrap();
        let exif_img = extract_image_metadata(&jpg_path);
        assert_eq!(exif_img.camera.as_deref(), Some("Canon EOS R5"));
        assert!(exif_img.date_taken.is_some());
    }

    #[test]
    fn document_ooxml_and_pdf_metadata() {
        let dir = tempdir().unwrap();

        let docx_path = dir.path().join("spec.docx");
        {
            let file = File::create(&docx_path).unwrap();
            let mut zw = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zw.start_file("docProps/core.xml", opts).unwrap();
            zw.write_all(
                br#"<?xml version="1.0"?><cp:coreProperties><dc:title>Architecture Spec</dc:title><dc:creator>Alice &amp; Bob</dc:creator><dc:subject>Backend</dc:subject></cp:coreProperties>"#,
            )
            .unwrap();
            zw.start_file("docProps/app.xml", opts).unwrap();
            zw.write_all(br#"<?xml version="1.0"?><Properties><Pages>24</Pages></Properties>"#)
                .unwrap();
            zw.finish().unwrap();
        }
        let doc = extract_document_metadata(&docx_path, "docx");
        assert_eq!(doc.author.as_deref(), Some("Alice & Bob"));
        assert_eq!(doc.title.as_deref(), Some("Architecture Spec"));
        assert_eq!(doc.subject.as_deref(), Some("Backend"));
        assert_eq!(doc.page_count, Some(24));

        let pdf_path = dir.path().join("report.pdf");
        fs::write(
            &pdf_path,
            b"%PDF-1.4\n1 0 obj << /Author (Jane Doe) /Title (Annual Report (2026)) /Subject (Finance) >> endobj\n2 0 obj << /Type /Pages /Count 12 >> endobj\n%%EOF",
        )
        .unwrap();
        let pdf = extract_document_metadata(&pdf_path, "pdf");
        assert_eq!(pdf.author.as_deref(), Some("Jane Doe"));
        assert_eq!(pdf.title.as_deref(), Some("Annual Report (2026)"));
        assert_eq!(pdf.subject.as_deref(), Some("Finance"));
        assert_eq!(pdf.page_count, Some(12));
    }

    #[test]
    fn audio_id3_tag_extraction() {
        let dir = tempdir().unwrap();
        let mp3_path = dir.path().join("track.mp3");

        let mut frames = Vec::new();
        for (id, text) in [
            (b"TPE1", "Daft Punk"),
            (b"TALB", "Discovery"),
            (b"TIT2", "Aerodynamic"),
            (b"TRCK", "02"),
            (b"TYER", "2001"),
            (b"TCON", "Electronic"),
        ] {
            let payload_len = 1 + text.len();
            frames.extend_from_slice(id);
            frames.extend_from_slice(&(payload_len as u32).to_be_bytes());
            frames.extend_from_slice(&[0u8, 0u8]); // flags
            frames.push(0x00); // ISO-8859-1 encoding
            frames.extend_from_slice(text.as_bytes());
        }

        let sz = frames.len() as u32;
        let syncsafe = [
            ((sz >> 21) & 0x7F) as u8,
            ((sz >> 14) & 0x7F) as u8,
            ((sz >> 7) & 0x7F) as u8,
            (sz & 0x7F) as u8,
        ];
        let mut mp3 = Vec::new();
        mp3.extend_from_slice(b"ID3");
        mp3.extend_from_slice(&[3, 0, 0]); // ID3v2.3
        mp3.extend_from_slice(&syncsafe);
        mp3.extend_from_slice(&frames);
        // Two valid MPEG-1 Layer III 128kbps 44.1kHz frames (417 bytes each)
        for _ in 0..2 {
            let mut frame = vec![0u8; 417];
            frame[0] = 0xFF;
            frame[1] = 0xFB;
            frame[2] = 0x90;
            frame[3] = 0x00;
            mp3.extend_from_slice(&frame);
        }
        fs::write(&mp3_path, mp3).unwrap();

        let audio = extract_audio_metadata(&mp3_path);
        assert_eq!(audio.artist.as_deref(), Some("Daft Punk"));
        assert_eq!(audio.album.as_deref(), Some("Discovery"));
        assert_eq!(audio.title.as_deref(), Some("Aerodynamic"));
        assert_eq!(audio.genre.as_deref(), Some("Electronic"));
        assert_eq!(audio.track, Some(2));
        assert_eq!(audio.year, Some(2001));
    }

    fn mp4_box(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn video_mp4_and_avi_header_extraction() {
        let dir = tempdir().unwrap();

        let mut mvhd = vec![0u8; 20];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes()); // timescale
        mvhd[16..20].copy_from_slice(&15000u32.to_be_bytes()); // 15 sec

        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());

        let mut hdlr = vec![0u8; 16];
        hdlr[8..12].copy_from_slice(b"vide");

        let mut mdhd = vec![0u8; 20];
        mdhd[12..16].copy_from_slice(&60000u32.to_be_bytes());

        let mut stsd = vec![0u8; 16];
        stsd[4..8].copy_from_slice(&1u32.to_be_bytes());
        stsd[12..16].copy_from_slice(b"avc1");

        let mut stts = vec![0u8; 16];
        stts[4..8].copy_from_slice(&1u32.to_be_bytes());
        stts[8..12].copy_from_slice(&900u32.to_be_bytes());
        stts[12..16].copy_from_slice(&1000u32.to_be_bytes()); // 60 fps

        let mut stbl_payload = Vec::new();
        stbl_payload.extend_from_slice(&mp4_box(b"stsd", &stsd));
        stbl_payload.extend_from_slice(&mp4_box(b"stts", &stts));
        let minf = mp4_box(b"minf", &mp4_box(b"stbl", &stbl_payload));

        let mut mdia_payload = Vec::new();
        mdia_payload.extend_from_slice(&mp4_box(b"mdhd", &mdhd));
        mdia_payload.extend_from_slice(&mp4_box(b"hdlr", &hdlr));
        mdia_payload.extend_from_slice(&minf);
        let mdia = mp4_box(b"mdia", &mdia_payload);

        let mut trak_payload = Vec::new();
        trak_payload.extend_from_slice(&mp4_box(b"tkhd", &tkhd));
        trak_payload.extend_from_slice(&mdia);
        let trak = mp4_box(b"trak", &trak_payload);

        let mut moov_payload = Vec::new();
        moov_payload.extend_from_slice(&mp4_box(b"mvhd", &mvhd));
        moov_payload.extend_from_slice(&trak);
        let mp4_path = dir.path().join("clip.mp4");
        let mut mp4_bytes = mp4_box(b"ftyp", b"isom\0\0\0\x01");
        mp4_bytes.extend_from_slice(&mp4_box(b"moov", &moov_payload));
        fs::write(&mp4_path, mp4_bytes).unwrap();

        let vid = extract_video_metadata(&mp4_path, "mp4");
        assert_eq!(vid.width, Some(1920));
        assert_eq!(vid.height, Some(1080));
        assert_eq!(vid.resolution.as_deref(), Some("1080p"));
        assert_eq!(vid.codec.as_deref(), Some("H.264"));
        assert_eq!(vid.duration_secs, Some(15.0));
        assert_eq!(vid.fps, Some(60.0));

        // Synthetic AVI header
        let avi_path = dir.path().join("legacy.avi");
        let mut avi = Vec::new();
        avi.extend_from_slice(b"RIFF");
        avi.extend_from_slice(&128u32.to_le_bytes());
        avi.extend_from_slice(b"AVI ");
        avi.extend_from_slice(b"avih");
        avi.extend_from_slice(&40u32.to_le_bytes());
        let mut avih = [0u8; 40];
        avih[0..4].copy_from_slice(&33333u32.to_le_bytes()); // ~30 fps
        avih[16..20].copy_from_slice(&300u32.to_le_bytes()); // 300 frames -> 10s
        avih[32..36].copy_from_slice(&1280u32.to_le_bytes());
        avih[36..40].copy_from_slice(&720u32.to_le_bytes());
        avi.extend_from_slice(&avih);
        avi.extend_from_slice(b"vidsH264");
        fs::write(&avi_path, avi).unwrap();

        let avi_meta = extract_video_metadata(&avi_path, "avi");
        assert_eq!(avi_meta.resolution.as_deref(), Some("720p"));
        assert_eq!(avi_meta.codec.as_deref(), Some("H.264"));
    }

    #[test]
    fn duplicate_pass_archive_contents_and_tokens_end_to_end() {
        let dir = tempdir().unwrap();
        let watch_dir = dir.path().join("Inbox");
        fs::create_dir_all(&watch_dir).unwrap();
        let store = Storage::open_in_dir(dir.path().join("db")).unwrap();

        let f1 = watch_dir.join("invoice.txt");
        let f2 = watch_dir.join("invoice (copy).txt");
        fs::write(&f1, b"identical payload 123456").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(25));
        fs::write(&f2, b"identical payload 123456").unwrap();

        let zip_path = watch_dir.join("bundle.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zw.start_file("README.md", opts).unwrap();
            zw.write_all(b"hello").unwrap();
            zw.finish().unwrap();
        }

        let dup_rule = Rule {
            id: "dup".into(),
            name: "Quarantine Duplicates".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: "c-dup".into(),
                field: ConditionField::IsDuplicate,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    bool_val: Some(true),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: "a-dup".into(),
                pattern: "Duplicates/{sha256_short}".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };

        let archive_rule = Rule {
            id: "zip".into(),
            name: "ZIP with README".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: "c-zip".into(),
                field: ConditionField::ArchiveContents,
                operator: ConditionOperator::Contains,
                value: ConditionValue {
                    text: Some("README.md".into()),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: "a-zip".into(),
                pattern: "Projects".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        };

        let folder = WatchedFolder {
            id: "f-meta".into(),
            name: "Inbox".into(),
            path: watch_dir.to_string_lossy().to_string(),
            enabled: true,
            recursive: false,
            max_depth: 1,
            rules: vec![dup_rule, archive_rule],
        };

        let summary = run_folder_pass(&folder, &AppSettings::default(), &store, None);
        assert_eq!(summary.errors, 0);
        // Only ONE copy moved to Duplicates/{sha256_short} (cleanest/earliest remains)
        assert!(f1.exists());
        assert!(!f2.exists());
        let expected_hash_short: String = compute_sha256(&f1).unwrap().chars().take(8).collect();
        assert!(watch_dir
            .join("Duplicates")
            .join(&expected_hash_short)
            .join("invoice (copy).txt")
            .exists());
        // Archive rule matched bundle.zip
        assert!(watch_dir.join("Projects").join("bundle.zip").exists());

        // Token & ParentFolder / FullPath check
        let info = FileInfo::from_path(&f1, &watch_dir, None).unwrap();
        let expanded = expand_tokens("{parent}/{sha256_short}/{name}.{ext}", &info, &TokenContext::default());
        assert_eq!(
            expanded,
            format!("Inbox/{}/invoice.txt", expected_hash_short)
        );

        let parent_cond = Rule {
            id: "p".into(),
            name: "Parent Check".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: "cp".into(),
                field: ConditionField::ParentFolder,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    text: Some("Inbox".into()),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions: vec![],
        };
        let out = evaluate_rule_conditions(
            parent_cond.match_mode,
            &parent_cond.conditions,
            &info,
            &AppSettings::default(),
        );
        assert!(out.matched);
    }
}
