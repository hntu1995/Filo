use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::engine::metadata::{
    compute_sha256, extract_archive_entries, extract_audio_metadata, extract_document_metadata,
    extract_image_metadata, extract_video_metadata, extract_zone_metadata, AudioMetadata,
    DocumentMetadata, ImageMetadata, MetadataCache, VideoMetadata, ZoneMetadata,
};
use crate::engine::text_extract::{extract_file_content, ExtractedContent};
use crate::models::{AppSettings, FileKind};

#[derive(Debug, Clone)]
pub struct FileInfo {
    pub path: PathBuf,
    pub folder_root: PathBuf,
    pub name: String,
    pub full_name: String,
    pub extension: String,
    pub kind: FileKind,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    pub accessed_at: DateTime<Utc>,
    pub added_at: DateTime<Utc>,
    pub subfolder_depth: u32,
    pub parent_name: String,
    pub is_hidden: bool,
    pub is_read_only: bool,
    pub is_duplicate: Option<bool>,
    pub meta_cache: Arc<MetadataCache>,
}

impl FileInfo {
    pub fn from_path(
        path: &Path,
        folder_root: &Path,
        added_at_override: Option<DateTime<Utc>>,
    ) -> Result<Self, String> {
        let meta = fs::metadata(path)
            .map_err(|e| format!("Failed to read metadata for '{}': {}", path.display(), e))?;

        let is_dir = meta.is_dir();
        let full_name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();

        let (name, extension) = if is_dir {
            (full_name.clone(), String::new())
        } else {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| full_name.clone());
            let ext = path
                .extension()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (stem, ext)
        };

        let kind = classify_kind(is_dir, &extension);
        let size_bytes = if is_dir { 0 } else { meta.len() };

        let modified_at = meta
            .modified()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        let created_at = meta
            .created()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or(modified_at);
        let accessed_at = meta
            .accessed()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or(modified_at);
        let added_at = added_at_override.unwrap_or(created_at);

        let subfolder_depth = compute_subfolder_depth(path, folder_root);
        let parent_name = path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_read_only = meta.permissions().readonly();
        #[cfg(windows)]
        let is_hidden = {
            use std::os::windows::fs::MetadataExt;
            (meta.file_attributes() & 0x2) != 0
        };
        #[cfg(not(windows))]
        let is_hidden = full_name.starts_with('.');

        Ok(Self {
            path: path.to_path_buf(),
            folder_root: folder_root.to_path_buf(),
            name,
            full_name,
            extension,
            kind,
            size_bytes,
            is_dir,
            created_at,
            modified_at,
            accessed_at,
            added_at,
            subfolder_depth,
            parent_name,
            is_hidden,
            is_read_only,
            is_duplicate: None,
            meta_cache: Arc::new(MetadataCache::default()),
        })
    }

    pub fn with_updated_path(&self, new_path: PathBuf) -> Self {
        let full_name = new_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.full_name.clone());
        let (name, extension) = if self.is_dir {
            (full_name.clone(), String::new())
        } else {
            let stem = new_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| full_name.clone());
            let ext = new_path
                .extension()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (stem, ext)
        };
        let kind = classify_kind(self.is_dir, &extension);
        let subfolder_depth = compute_subfolder_depth(&new_path, &self.folder_root);
        let parent_name = new_path
            .parent()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();

        Self {
            path: new_path,
            folder_root: self.folder_root.clone(),
            name,
            full_name,
            extension,
            kind,
            size_bytes: self.size_bytes,
            is_dir: self.is_dir,
            created_at: self.created_at,
            modified_at: self.modified_at,
            accessed_at: self.accessed_at,
            added_at: self.added_at,
            subfolder_depth,
            parent_name,
            is_hidden: self.is_hidden,
            is_read_only: self.is_read_only,
            is_duplicate: self.is_duplicate,
            meta_cache: Arc::clone(&self.meta_cache),
        }
    }

    pub fn zone_meta(&self) -> &ZoneMetadata {
        self.meta_cache
            .zone
            .get_or_init(|| extract_zone_metadata(&self.path))
    }

    pub fn image_meta(&self) -> &ImageMetadata {
        self.meta_cache.image.get_or_init(|| {
            if self.is_dir {
                ImageMetadata::default()
            } else {
                extract_image_metadata(&self.path)
            }
        })
    }

    pub fn doc_meta(&self) -> &DocumentMetadata {
        self.meta_cache.doc.get_or_init(|| {
            if self.is_dir {
                DocumentMetadata::default()
            } else {
                extract_document_metadata(&self.path, &self.extension)
            }
        })
    }

    pub fn audio_meta(&self) -> &AudioMetadata {
        self.meta_cache.audio.get_or_init(|| {
            if self.is_dir {
                AudioMetadata::default()
            } else {
                extract_audio_metadata(&self.path)
            }
        })
    }

    pub fn video_meta(&self) -> &VideoMetadata {
        self.meta_cache.video.get_or_init(|| {
            if self.is_dir {
                VideoMetadata::default()
            } else {
                extract_video_metadata(&self.path, &self.extension)
            }
        })
    }

    pub fn sha256(&self) -> Option<&str> {
        self.meta_cache
            .sha256
            .get_or_init(|| {
                if self.is_dir {
                    None
                } else {
                    compute_sha256(&self.path)
                }
            })
            .as_deref()
    }

    pub fn archive_entries(&self) -> Option<&str> {
        self.meta_cache
            .archive_entries
            .get_or_init(|| {
                if self.is_dir {
                    None
                } else {
                    extract_archive_entries(&self.path, &self.extension)
                }
            })
            .as_deref()
    }

    pub fn extracted_content(&self, settings: &AppSettings) -> &ExtractedContent {
        self.meta_cache.extracted_text.get_or_init(|| {
            if self.is_dir {
                ExtractedContent {
                    text: None,
                    source: "folder",
                    skipped_reason: Some("Cannot read contents of a folder".to_string()),
                }
            } else {
                extract_file_content(
                    &self.path,
                    &self.extension,
                    self.size_bytes,
                    self.modified_at,
                    settings,
                )
            }
        })
    }
}

pub fn compute_subfolder_depth(path: &Path, folder_root: &Path) -> u32 {
    if let Ok(rel) = path.strip_prefix(folder_root) {
        let count = rel.components().count();
        count.saturating_sub(1) as u32
    } else {
        0
    }
}

pub fn classify_kind(is_dir: bool, ext: &str) -> FileKind {
    if is_dir {
        return FileKind::Folder;
    }
    match ext {
        "pdf" | "doc" | "docx" | "txt" | "md" | "markdown" | "rtf" | "odt" | "pages" | "epub" => {
            FileKind::Document
        }
        "xls" | "xlsx" | "csv" | "tsv" | "ods" | "numbers" => FileKind::Spreadsheet,
        "ppt" | "pptx" | "odp" | "key" => FileKind::Presentation,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tiff" | "tif" | "svg" | "heic"
        | "ico" | "raw" | "cr2" | "nef" | "arw" | "avif" => FileKind::Image,
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "flv" | "webm" | "m4v" => FileKind::Video,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => FileKind::Audio,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" | "iso" => FileKind::Archive,
        "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" | "ps1" => FileKind::Installer,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "h" | "hpp"
        | "cs" | "json" | "yaml" | "yml" | "toml" | "xml" | "html" | "css" | "scss" | "sql"
        | "sh" => FileKind::Code,
        _ => FileKind::Other,
    }
}

pub fn is_ignored_file(path: &Path, settings: &AppSettings) -> Option<String> {
    let file_name = path.file_name()?.to_string_lossy();
    for prefix in &settings.ignored_prefixes {
        if !prefix.is_empty() && file_name.starts_with(prefix) {
            return Some(format!("Ignored prefix '{}'", prefix));
        }
    }
    if let Some(ext) = path.extension().map(|e| e.to_string_lossy().to_lowercase()) {
        for ignored_ext in &settings.ignored_extensions {
            let cleaned = ignored_ext.trim().trim_start_matches('.').to_lowercase();
            if !cleaned.is_empty() && ext == cleaned {
                return Some(format!("Ignored temporary extension '.{}'", ext));
            }
        }
    }
    None
}
