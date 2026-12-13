use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use chrono::{DateTime, Utc};
use zip::ZipArchive;

use crate::models::AppSettings;
use crate::storage::Storage;

const MAX_DOC_SCAN_FLOOR_BYTES: u64 = 25 * 1024 * 1024;
const MAX_STORED_TEXT_BYTES: usize = 512 * 1024;

static TEXT_CACHE: OnceLock<Arc<Storage>> = OnceLock::new();

pub fn set_text_cache(storage: Arc<Storage>) {
    let _ = TEXT_CACHE.set(storage);
}

#[derive(Debug, Clone)]
pub struct ExtractedContent {
    pub text: Option<String>,
    pub source: &'static str,
    pub skipped_reason: Option<String>,
}

pub fn extract_file_content(
    path: &Path,
    extension: &str,
    size_bytes: u64,
    modified_at: DateTime<Utc>,
    settings: &AppSettings,
) -> ExtractedContent {
    let ext = extension.to_ascii_lowercase();
    let modified_ns = modified_at
        .timestamp_nanos_opt()
        .unwrap_or_else(|| modified_at.timestamp_millis().saturating_mul(1_000_000));

    match ext.as_str() {
        "pdf" => extract_pdf_content(path, size_bytes, modified_ns, settings),
        "docx" | "pptx" | "xlsx" | "odt" | "ods" | "odp" => {
            extract_office_content(path, &ext, size_bytes, modified_ns, settings)
        }
        _ => extract_plain_text_content(path, size_bytes, settings),
    }
}

fn extract_plain_text_content(
    path: &Path,
    size_bytes: u64,
    settings: &AppSettings,
) -> ExtractedContent {
    if size_bytes > settings.max_content_scan_bytes {
        return ExtractedContent {
            text: None,
            source: "text",
            skipped_reason: Some(format!(
                "File exceeds content scan limit ({} > {} bytes)",
                size_bytes, settings.max_content_scan_bytes
            )),
        };
    }

    let Ok(file) = File::open(path) else {
        return ExtractedContent {
            text: None,
            source: "text",
            skipped_reason: Some(format!("Failed to read '{}'", path.display())),
        };
    };

    let mut buf = Vec::new();
    if let Err(err) = file.take(settings.max_content_scan_bytes).read_to_end(&mut buf) {
        return ExtractedContent {
            text: None,
            source: "text",
            skipped_reason: Some(format!("Failed to read '{}': {}", path.display(), err)),
        };
    }

    let probe_len = buf.len().min(4096);
    if buf[..probe_len].contains(&0) {
        return ExtractedContent {
            text: None,
            source: "binary",
            skipped_reason: Some("Skipped binary file for content check".to_string()),
        };
    }

    ExtractedContent {
        text: Some(String::from_utf8_lossy(&buf).into_owned()),
        source: "text",
        skipped_reason: None,
    }
}

fn extract_pdf_content(
    path: &Path,
    size_bytes: u64,
    modified_ns: i64,
    settings: &AppSettings,
) -> ExtractedContent {
    let max_doc_bytes = settings.max_content_scan_bytes.max(MAX_DOC_SCAN_FLOOR_BYTES);
    if size_bytes > max_doc_bytes {
        return ExtractedContent {
            text: None,
            source: "PDF",
            skipped_reason: Some(format!(
                "PDF exceeds document scan limit ({} > {} bytes)",
                size_bytes, max_doc_bytes
            )),
        };
    }

    let max_pages = settings.pdf_ocr_max_pages.clamp(1, 20);
    if let Some(cache) = TEXT_CACHE.get() {
        if let Some((cached_text, ocr_used)) =
            cache.get_cached_text(path, size_bytes, modified_ns, settings.enable_pdf_ocr, max_pages)
        {
            let source = if ocr_used { "PDF OCR" } else { "PDF" };
            if cached_text.is_empty() {
                return ExtractedContent {
                    text: None,
                    source,
                    skipped_reason: Some("No readable text in PDF".to_string()),
                };
            }
            return ExtractedContent {
                text: Some(cached_text),
                source,
                skipped_reason: None,
            };
        }
    }

    let Ok(bytes) = fs::read(path) else {
        return ExtractedContent {
            text: None,
            source: "PDF",
            skipped_reason: Some(format!("Failed to open PDF '{}'", path.display())),
        };
    };

    // Guard against plain-text files saved with a .pdf extension
    let header_probe = &bytes[..bytes.len().min(1024)];
    if !header_probe.windows(5).any(|w| w == b"%PDF-") {
        if !bytes[..bytes.len().min(4096)].contains(&0) {
            let text = normalize_extracted_text(&String::from_utf8_lossy(&bytes));
            if !text.is_empty() {
                return ExtractedContent {
                    text: Some(text),
                    source: "PDF",
                    skipped_reason: None,
                };
            }
        }
    }

    let raw_pdf_text = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::extract_text_from_mem(&bytes).ok()
    }))
    .ok()
    .flatten()
    .unwrap_or_default();

    let mut cleaned = normalize_extracted_text(&raw_pdf_text);
    if !has_meaningful_text(&cleaned) {
        let lopdf_raw = extract_pdf_text_lopdf(&bytes);
        let lopdf_cleaned = normalize_extracted_text(&lopdf_raw);
        let cleaned_alnum = cleaned.chars().filter(|c| c.is_alphanumeric()).count();
        let lopdf_alnum = lopdf_cleaned.chars().filter(|c| c.is_alphanumeric()).count();
        if lopdf_alnum > cleaned_alnum {
            cleaned = lopdf_cleaned;
        }
    }

    if has_meaningful_text(&cleaned) || (!cleaned.is_empty() && !settings.enable_pdf_ocr) {
        if let Some(cache) = TEXT_CACHE.get() {
            cache.put_cached_text(path, size_bytes, modified_ns, false, 0, &cleaned);
        }
        return ExtractedContent {
            text: Some(cleaned),
            source: "PDF",
            skipped_reason: None,
        };
    }

    if settings.enable_pdf_ocr {
        match extract_pdf_text_windows_ocr(path, max_pages) {
            Ok(ocr_raw) => {
                let ocr_cleaned = normalize_extracted_text(&ocr_raw);
                let final_text = if ocr_cleaned.is_empty() {
                    cleaned.clone()
                } else {
                    ocr_cleaned
                };
                if let Some(cache) = TEXT_CACHE.get() {
                    cache.put_cached_text(path, size_bytes, modified_ns, true, max_pages, &final_text);
                }
                if !final_text.is_empty() {
                    let source = if final_text == cleaned && !cleaned.is_empty() {
                        "PDF"
                    } else {
                        "PDF OCR"
                    };
                    return ExtractedContent {
                        text: Some(final_text),
                        source,
                        skipped_reason: None,
                    };
                }
                return ExtractedContent {
                    text: None,
                    source: "PDF OCR",
                    skipped_reason: Some("No readable text found in PDF (even after OCR)".to_string()),
                };
            }
            Err(err) => {
                if !cleaned.is_empty() {
                    return ExtractedContent {
                        text: Some(cleaned),
                        source: "PDF",
                        skipped_reason: None,
                    };
                }
                return ExtractedContent {
                    text: None,
                    source: "PDF OCR",
                    skipped_reason: Some(format!("PDF OCR failed: {}", err)),
                };
            }
        }
    }

    if let Some(cache) = TEXT_CACHE.get() {
        cache.put_cached_text(path, size_bytes, modified_ns, false, 0, "");
    }
    ExtractedContent {
        text: None,
        source: "PDF",
        skipped_reason: Some(
            "PDF has no embedded text layer (enable PDF OCR in Settings for scanned PDFs)".to_string(),
        ),
    }
}

fn extract_office_content(
    path: &Path,
    ext: &str,
    size_bytes: u64,
    modified_ns: i64,
    settings: &AppSettings,
) -> ExtractedContent {
    let source = match ext {
        "docx" => "DOCX",
        "pptx" => "PPTX",
        "xlsx" => "XLSX",
        _ => "ODF",
    };

    let max_doc_bytes = settings.max_content_scan_bytes.max(MAX_DOC_SCAN_FLOOR_BYTES);
    if size_bytes > max_doc_bytes {
        return ExtractedContent {
            text: None,
            source,
            skipped_reason: Some(format!(
                "{} exceeds document scan limit ({} > {} bytes)",
                source, size_bytes, max_doc_bytes
            )),
        };
    }

    if let Some(cache) = TEXT_CACHE.get() {
        if let Some((cached_text, _)) = cache.get_cached_text(path, size_bytes, modified_ns, false, 0) {
            if cached_text.is_empty() {
                return ExtractedContent {
                    text: None,
                    source,
                    skipped_reason: Some(format!("No readable text in {} document", source)),
                };
            }
            return ExtractedContent {
                text: Some(cached_text),
                source,
                skipped_reason: None,
            };
        }
    }

    let Ok(file) = File::open(path) else {
        return ExtractedContent {
            text: None,
            source,
            skipped_reason: Some(format!("Failed to open '{}'", path.display())),
        };
    };

    let raw = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Ok(mut archive) = ZipArchive::new(file) else {
            return Err(format!("Invalid {} archive", source));
        };
        let extracted = match ext {
            "docx" => extract_docx_text(&mut archive),
            "pptx" => extract_pptx_text(&mut archive),
            "xlsx" => extract_xlsx_text(&mut archive),
            _ => extract_odf_text(&mut archive),
        };
        Ok(extracted)
    }))
    .unwrap_or_else(|_| Err(format!("Failed to parse {} archive", source)));

    let raw = match raw {
        Ok(text) => text,
        Err(reason) => {
            return ExtractedContent {
                text: None,
                source,
                skipped_reason: Some(reason),
            };
        }
    };

    let cleaned = normalize_extracted_text(&raw);
    if let Some(cache) = TEXT_CACHE.get() {
        cache.put_cached_text(path, size_bytes, modified_ns, false, 0, &cleaned);
    }

    if cleaned.is_empty() {
        ExtractedContent {
            text: None,
            source,
            skipped_reason: Some(format!("No readable text in {} document", source)),
        }
    } else {
        ExtractedContent {
            text: Some(cleaned),
            source,
            skipped_reason: None,
        }
    }
}

fn extract_docx_text(archive: &mut ZipArchive<File>) -> String {
    let mut headers = Vec::new();
    let mut footers = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if name.starts_with("word/header") && name.ends_with(".xml") {
                headers.push(name);
            } else if name.starts_with("word/footer") && name.ends_with(".xml") {
                footers.push(name);
            }
        }
    }
    headers.sort();
    footers.sort();

    let mut chunks = Vec::new();
    for name in headers {
        if let Some(xml) = read_zip_xml(archive, &name, 2 * 1024 * 1024) {
            chunks.push(strip_xml_text(&xml, &["/w:p", "/w:tr", "w:br", "w:tab"]));
        }
    }
    if let Some(xml) = read_zip_xml(archive, "word/document.xml", 8 * 1024 * 1024) {
        chunks.push(strip_xml_text(&xml, &["/w:p", "/w:tr", "w:br", "w:tab"]));
    }
    for name in footers {
        if let Some(xml) = read_zip_xml(archive, &name, 2 * 1024 * 1024) {
            chunks.push(strip_xml_text(&xml, &["/w:p", "/w:tr", "w:br", "w:tab"]));
        }
    }
    chunks.join("\n")
}

fn extract_pptx_text(archive: &mut ZipArchive<File>) -> String {
    let mut slides: Vec<(u32, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
                let num = name
                    .trim_start_matches("ppt/slides/slide")
                    .trim_end_matches(".xml")
                    .parse::<u32>()
                    .unwrap_or(u32::MAX);
                slides.push((num, name));
            }
        }
    }
    slides.sort_by_key(|(num, _)| *num);

    let mut chunks = Vec::new();
    for (_, name) in slides {
        if let Some(xml) = read_zip_xml(archive, &name, 2 * 1024 * 1024) {
            let txt = strip_xml_text(&xml, &["/a:p", "a:br"]);
            if !txt.trim().is_empty() {
                chunks.push(txt);
            }
        }
    }
    chunks.join("\n\n")
}

fn extract_xlsx_text(archive: &mut ZipArchive<File>) -> String {
    let mut chunks = Vec::new();
    if let Some(xml) = read_zip_xml(archive, "xl/sharedStrings.xml", 8 * 1024 * 1024) {
        let txt = strip_xml_text(&xml, &["/si"]);
        if !txt.trim().is_empty() {
            chunks.push(txt);
        }
    }
    if chunks.is_empty() {
        let mut sheets = Vec::new();
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name().to_string();
                if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
                    sheets.push(name);
                }
            }
        }
        sheets.sort();
        for name in sheets.into_iter().take(20) {
            if let Some(xml) = read_zip_xml(archive, &name, 4 * 1024 * 1024) {
                let txt = strip_xml_text(&xml, &["/row", "/c"]);
                if !txt.trim().is_empty() {
                    chunks.push(txt);
                }
            }
        }
    }
    chunks.join("\n")
}

fn extract_odf_text(archive: &mut ZipArchive<File>) -> String {
    read_zip_xml(archive, "content.xml", 8 * 1024 * 1024)
        .map(|xml| strip_xml_text(&xml, &["/text:p", "/table:table-row", "text:line-break", "text:tab"]))
        .unwrap_or_default()
}

fn read_zip_xml(archive: &mut ZipArchive<File>, entry_name: &str, max_bytes: usize) -> Option<String> {
    let mut entry = archive.by_name(entry_name).ok()?;
    let mut buf = Vec::new();
    entry.by_ref().take(max_bytes as u64).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn strip_xml_text(xml: &str, break_tags: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    let bytes = xml.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            if let Some(rel_end) = xml[start..].find('>') {
                let tag_body = xml[start..start + rel_end].trim();
                let tag_name = tag_body
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches('/');
                if break_tags.iter().any(|bt| tag_name.eq_ignore_ascii_case(bt)) {
                    if tag_name.ends_with("tab") {
                        out.push(' ');
                    } else if !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                i = start + rel_end + 1;
                continue;
            }
        }
        if let Some(next_lt) = xml[i..].find('<') {
            let chunk = &xml[i..i + next_lt];
            if !chunk.is_empty() {
                out.push_str(&decode_xml_entities_basic(chunk));
            }
            i += next_lt;
        } else {
            out.push_str(&decode_xml_entities_basic(&xml[i..]));
            break;
        }
    }
    out
}

fn decode_xml_entities_basic(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut res = s
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'");

    if res.contains("&#") {
        let mut out = String::with_capacity(res.len());
        let mut rest = res.as_str();
        while let Some(pos) = rest.find("&#") {
            out.push_str(&rest[..pos]);
            let after = &rest[pos + 2..];
            if let Some(semi) = after.find(';') {
                let code_str = &after[..semi];
                let parsed = if let Some(hex) = code_str.strip_prefix('x').or_else(|| code_str.strip_prefix('X')) {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    code_str.parse::<u32>().ok()
                };
                if let Some(ch) = parsed.and_then(char::from_u32) {
                    out.push(ch);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
            out.push_str("&#");
            rest = after;
        }
        out.push_str(rest);
        res = out;
    }
    res
}

fn extract_pdf_text_lopdf(bytes: &[u8]) -> String {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Ok(doc) = lopdf::Document::load_mem(bytes) else {
            return String::new();
        };
        let pages = doc.get_pages();
        let mut chunks = Vec::new();
        let mut total_bytes = 0usize;
        for &page_num in pages.keys().take(100) {
            let page_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                doc.extract_text(&[page_num])
            }));
            if let Ok(Ok(page_text)) = page_res {
                let trimmed = page_text.trim();
                if !trimmed.is_empty() {
                    total_bytes += trimmed.len();
                    chunks.push(trimmed.to_string());
                    if total_bytes >= MAX_STORED_TEXT_BYTES {
                        break;
                    }
                }
            }
        }
        chunks.join("\n\n")
    }))
    .unwrap_or_default()
}

fn has_meaningful_text(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).count() >= 10
}

fn normalize_extracted_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_STORED_TEXT_BYTES));
    let mut empty_line_run = 0u32;

    for raw_line in raw.lines() {
        let cleaned_line: String = raw_line
            .chars()
            .filter(|&c| c == '\t' || !c.is_control())
            .collect();
        let trimmed = cleaned_line.trim();
        if trimmed.is_empty() {
            if !out.is_empty() && empty_line_run == 0 {
                if out.len() + 1 > MAX_STORED_TEXT_BYTES {
                    break;
                }
                out.push('\n');
                empty_line_run = 1;
            }
            continue;
        }
        empty_line_run = 0;
        let needed = trimmed.len() + if out.is_empty() { 0 } else { 1 };
        if out.len() + needed > MAX_STORED_TEXT_BYTES {
            let remaining = MAX_STORED_TEXT_BYTES.saturating_sub(out.len());
            if remaining > 16 {
                if !out.is_empty() {
                    out.push('\n');
                }
                let mut end = remaining.saturating_sub(1).min(trimmed.len());
                while end > 0 && !trimmed.is_char_boundary(end) {
                    end -= 1;
                }
                out.push_str(&trimmed[..end]);
            }
            break;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(trimmed);
    }

    out.trim().to_string()
}

#[cfg(windows)]
pub(crate) fn extract_pdf_text_windows_ocr(path: &Path, max_pages: u32) -> Result<String, String> {
    let win_path = to_winrt_path(path)?;
    let handle = std::thread::Builder::new()
        .name("filo-pdf-ocr".into())
        .spawn(move || run_windows_pdf_ocr(&win_path, max_pages))
        .map_err(|e| format!("Failed to spawn OCR worker: {}", e))?;

    handle
        .join()
        .map_err(|_| "OCR worker thread panicked".to_string())?
}

#[cfg(not(windows))]
pub(crate) fn extract_pdf_text_windows_ocr(_path: &Path, _max_pages: u32) -> Result<String, String> {
    Ok(String::new())
}

#[cfg(windows)]
fn to_winrt_path(path: &Path) -> Result<String, String> {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(path)
        } else {
            path.to_path_buf()
        }
    });
    let s = abs.to_string_lossy();
    let stripped = if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{}", unc)
    } else if let Some(local) = s.strip_prefix(r"\\?\") {
        local.to_string()
    } else {
        s.into_owned()
    };
    Ok(stripped.replace('/', "\\"))
}

#[cfg(windows)]
struct ComGuard(bool);

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn run_windows_pdf_ocr(win_path: &str, max_pages: u32) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::InMemoryRandomAccessStream;
    use windows::Storage::StorageFile;
    use windows::Win32::Foundation::{S_FALSE, S_OK};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let _com_guard = ComGuard(hr == S_OK || hr == S_FALSE);

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(win_path))
        .map_err(|e| format!("StorageFile lookup failed: {}", e))?
        .join()
        .map_err(|e| format!("StorageFile open failed: {}", e))?;

    let pdf_doc = PdfDocument::LoadFromFileAsync(&file)
        .map_err(|e| format!("PdfDocument load start failed: {}", e))?
        .join()
        .map_err(|e| format!("PdfDocument load failed: {}", e))?;

    let total_pages = pdf_doc.PageCount().map_err(|e| format!("PageCount failed: {}", e))?;
    let scan_pages = total_pages.min(max_pages.max(1));
    if scan_pages == 0 {
        return Ok(String::new());
    }

    let engine = match OcrEngine::TryCreateFromUserProfileLanguages() {
        Ok(e) => e,
        Err(first_err) => {
            let langs = OcrEngine::AvailableRecognizerLanguages()
                .map_err(|e| format!("No Windows OCR languages available ({}; {})", first_err, e))?;
            let count = langs.Size().unwrap_or(0);
            if count == 0 {
                return Err("No Windows OCR language pack installed on this PC".to_string());
            }
            let first_lang = langs
                .GetAt(0)
                .map_err(|e| format!("Failed to read OCR language: {}", e))?;
            OcrEngine::TryCreateFromLanguage(&first_lang)
                .map_err(|e| format!("Failed to initialize Windows OCR engine: {}", e))?
        }
    };

    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).min(2400) as f64;
    let mut page_texts = Vec::with_capacity(scan_pages as usize);
    for page_idx in 0..scan_pages {
        let page = pdf_doc
            .GetPage(page_idx)
            .map_err(|e| format!("GetPage({}) failed: {}", page_idx, e))?;
        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("Stream alloc failed: {}", e))?;

        let rendered = if let Ok(opts) = PdfPageRenderOptions::new() {
            if let Ok(sz) = page.Size() {
                let w = sz.Width as f64;
                let h = sz.Height as f64;
                if w > 0.0 && h > 0.0 {
                    let longest = w.max(h);
                    let scale = if longest * 1.5 < 1000.0 {
                        (1000.0 / longest).min(max_dim / longest)
                    } else {
                        1.5_f64.min(max_dim / longest)
                    };
                    let target_w = ((w * scale).round() as u32).clamp(1, max_dim as u32);
                    let target_h = ((h * scale).round() as u32).clamp(1, max_dim as u32);
                    let _ = opts.SetDestinationWidth(target_w);
                    let _ = opts.SetDestinationHeight(target_h);
                }
            }
            page.RenderWithOptionsToStreamAsync(&stream, &opts)
                .map_err(|e| format!("RenderWithOptions failed: {}", e))?
                .join()
        } else {
            page.RenderToStreamAsync(&stream)
                .map_err(|e| format!("RenderToStream failed: {}", e))?
                .join()
        };
        rendered.map_err(|e| format!("PDF page {} render failed: {}", page_idx + 1, e))?;
        let _ = stream.Seek(0);

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| format!("BitmapDecoder start failed: {}", e))?
            .join()
            .map_err(|e| format!("BitmapDecoder failed: {}", e))?;

        let bitmap = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| format!("GetSoftwareBitmap start failed: {}", e))?
            .join()
            .map_err(|e| format!("GetSoftwareBitmap failed: {}", e))?;

        let ocr_result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| format!("OCR start failed: {}", e))?
            .join()
            .map_err(|e| format!("OCR recognize failed: {}", e))?;

        let page_text = if let Ok(lines) = ocr_result.Lines() {
            let line_count = lines.Size().unwrap_or(0);
            let mut joined = Vec::with_capacity(line_count as usize);
            for i in 0..line_count {
                if let Ok(line) = lines.GetAt(i) {
                    if let Ok(t) = line.Text() {
                        let s = t.to_string_lossy();
                        if !s.trim().is_empty() {
                            joined.push(s);
                        }
                    }
                }
            }
            joined.join("\n")
        } else {
            ocr_result
                .Text()
                .map(|t| t.to_string_lossy())
                .unwrap_or_default()
        };

        if !page_text.trim().is_empty() {
            page_texts.push(page_text);
        }
    }

    Ok(page_texts.join("\n\n"))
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
    use crate::models::{
        ConditionField, ConditionNode, ConditionOperator, ConditionValue, MatchMode,
    };

    fn build_minimal_pdf(text: &str) -> Vec<u8> {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        let stream_body = format!("BT /F1 16 Tf 72 700 Td ({}) Tj ET", escaped);
        let obj1 = "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n";
        let obj2 = "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n";
        let obj3 = "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n";
        let obj4 = "4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n";
        let obj5 = format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n",
            stream_body.len(),
            stream_body
        );

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        for obj in [obj1, obj2, obj3, obj4, obj5.as_str()] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj.as_bytes());
        }
        let xref_offset = pdf.len();
        pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
                xref_offset
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn extracts_digital_pdf_and_matches_contents_with_regex_capture() {
        let dir = tempdir().unwrap();
        let pdf_path = dir.path().join("vendor_bill.pdf");
        let pdf_bytes = build_minimal_pdf("Invoice INV-2026-042 Total USD 199.00");
        fs::write(&pdf_path, pdf_bytes).unwrap();

        let settings = AppSettings::default();
        let info = FileInfo::from_path(&pdf_path, dir.path(), None).unwrap();
        let extracted = info.extracted_content(&settings);
        let text = extracted.text.as_deref().expect("PDF text extracted");
        assert!(text.contains("INV-2026-042"));
        assert_eq!(extracted.source, "PDF");

        let cond_contains = vec![ConditionNode::Condition {
            id: "c1".into(),
            field: ConditionField::Contents,
            operator: ConditionOperator::Contains,
            value: ConditionValue {
                text: Some("INV-2026-042".into()),
                ..Default::default()
            },
            case_sensitive: false,
        }];
        let out1 = evaluate_rule_conditions(MatchMode::All, &cond_contains, &info, &settings);
        assert!(out1.matched);

        let cond_regex = vec![ConditionNode::Condition {
            id: "c2".into(),
            field: ConditionField::Contents,
            operator: ConditionOperator::MatchesRegex,
            value: ConditionValue {
                text: Some(r"INV-(\d+-\d+)".into()),
                ..Default::default()
            },
            case_sensitive: false,
        }];
        let out2 = evaluate_rule_conditions(MatchMode::All, &cond_regex, &info, &settings);
        assert!(out2.matched);
        assert_eq!(out2.captures.get(&1), Some(&"2026-042".to_string()));
    }

    #[test]
    fn extracts_docx_text_and_matches_contents() {
        let dir = tempdir().unwrap();
        let docx_path = dir.path().join("summary.docx");
        {
            let file = File::create(&docx_path).unwrap();
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();
            zip.start_file("word/document.xml", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8"?><w:document><w:body><w:p><w:r><w:t>Quarterly Revenue Report &amp; Forecast</w:t></w:r></w:p></w:body></w:document>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }

        let settings = AppSettings::default();
        let info = FileInfo::from_path(&docx_path, dir.path(), None).unwrap();
        let extracted = info.extracted_content(&settings);
        assert_eq!(extracted.source, "DOCX");
        assert!(extracted
            .text
            .as_deref()
            .unwrap()
            .contains("Quarterly Revenue Report & Forecast"));

        let cond = vec![ConditionNode::Condition {
            id: "c1".into(),
            field: ConditionField::Contents,
            operator: ConditionOperator::Contains,
            value: ConditionValue {
                text: Some("Revenue Report".into()),
                ..Default::default()
            },
            case_sensitive: false,
        }];
        let out = evaluate_rule_conditions(MatchMode::All, &cond, &info, &settings);
        assert!(out.matched);
    }

    #[cfg(windows)]
    #[test]
    fn windows_ocr_pipeline_runs_cleanly_on_pdf() {
        let dir = tempdir().unwrap();
        let pdf_path = dir.path().join("ocr_test.pdf");
        let pdf_bytes = build_minimal_pdf("INVOICE 987654 TOTAL 450");
        fs::write(&pdf_path, pdf_bytes).unwrap();

        match extract_pdf_text_windows_ocr(&pdf_path, 1) {
            Ok(txt) => {
                // If Windows OCR language packs are installed, text should contain Invoice/987654
                if !txt.trim().is_empty() {
                    let upper = txt.to_uppercase();
                    assert!(
                        upper.contains("INVOICE") || upper.contains("987654"),
                        "Unexpected OCR output: {}",
                        txt
                    );
                }
            }
            Err(err) => {
                // In CI (Windows Server runners) or headless environments, WinRT Desktop OCR/PDF
                // components or language packs may not be installed.
                if std::env::var_os("CI").is_none() {
                    assert!(
                        err.contains("language"),
                        "Unexpected Windows OCR pipeline error: {}",
                        err
                    );
                }
            }
        }
    }

    #[test]
    fn catch_unwind_works_and_lopdf_fallback_handles_corrupt_pdf() {
        // Ensures release profile (panic = "unwind") unwinds cleanly instead of aborting
        let panicked = std::panic::catch_unwind(|| -> String {
            panic!("simulated pdf parser panic");
        });
        assert!(panicked.is_err());

        // lopdf fallback extracts digital PDF text directly
        let pdf_bytes = build_minimal_pdf("Statement #2026-999 Confirmed");
        let lopdf_text = extract_pdf_text_lopdf(&pdf_bytes);
        assert!(lopdf_text.contains("2026-999"));

        // Corrupt PDF never aborts or panics; degrades cleanly to skipped_reason
        let dir = tempdir().unwrap();
        let bad_pdf = dir.path().join("corrupt.pdf");
        fs::write(&bad_pdf, b"%PDF-1.4\n1 0 obj\n<< /Broken /Stream >>\n%%EOF").unwrap();
        let mut settings = AppSettings::default();
        settings.enable_pdf_ocr = false;
        let info = FileInfo::from_path(&bad_pdf, dir.path(), None).unwrap();
        let extracted = info.extracted_content(&settings);
        assert!(extracted.text.is_none());
        assert!(extracted.skipped_reason.is_some());
    }
}
