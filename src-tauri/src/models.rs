use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub version: u32,
    pub folders: Vec<WatchedFolder>,
    pub settings: AppSettings,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: 1,
            folders: Vec::new(),
            settings: AppSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AiProvider {
    None,
    Gemini,
    OpenAiCompatible,
    Ollama,
}

impl Default for AiProvider {
    fn default() -> Self {
        AiProvider::None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    pub provider: AiProvider,
    pub api_key: String,
    pub base_url: String,
    pub model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: AiProvider::None,
            api_key: String::new(),
            base_url: String::new(),
            model: String::new(),
        }
    }
}

fn default_theme() -> String {
    "midnight".into()
}

fn default_accent() -> String {
    "indigo".into()
}

fn default_language() -> String {
    "en".into()
}

fn default_pdf_ocr_max_pages() -> u32 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub paused: bool,
    pub close_to_tray: bool,
    pub start_with_windows: bool,
    pub sweep_interval_secs: u64,
    pub stability_delay_ms: u64,
    pub max_content_scan_bytes: u64,
    pub ignored_extensions: Vec<String>,
    pub ignored_prefixes: Vec<String>,
    #[serde(default)]
    pub ai: AiSettings,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_true")]
    pub enable_pdf_ocr: bool,
    #[serde(default = "default_pdf_ocr_max_pages")]
    pub pdf_ocr_max_pages: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            paused: false,
            close_to_tray: true,
            start_with_windows: false,
            sweep_interval_secs: 180,
            stability_delay_ms: 1500,
            max_content_scan_bytes: 5 * 1024 * 1024,
            ignored_extensions: vec![
                "crdownload".into(),
                "part".into(),
                "tmp".into(),
                "download".into(),
                "opdownload".into(),
            ],
            ignored_prefixes: vec!["~$".into(), ".".into()],
            ai: AiSettings::default(),
            theme: default_theme(),
            accent: default_accent(),
            language: default_language(),
            enable_pdf_ocr: true,
            pdf_ocr_max_pages: default_pdf_ocr_max_pages(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedFolder {
    pub id: String,
    pub name: String,
    pub path: String,
    pub enabled: bool,
    pub recursive: bool,
    pub max_depth: u32,
    pub rules: Vec<Rule>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub color: Option<String>,
    pub match_mode: MatchMode,
    pub conditions: Vec<ConditionNode>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchMode {
    All,
    Any,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "nodeType", rename_all = "camelCase")]
pub enum ConditionNode {
    #[serde(rename_all = "camelCase")]
    Condition {
        #[serde(default)]
        id: String,
        field: ConditionField,
        operator: ConditionOperator,
        value: ConditionValue,
        #[serde(default)]
        case_sensitive: bool,
    },
    #[serde(rename_all = "camelCase")]
    Group {
        #[serde(default)]
        id: String,
        match_mode: MatchMode,
        children: Vec<ConditionNode>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConditionField {
    Name,
    FullName,
    Extension,
    Kind,
    Size,
    DateCreated,
    DateModified,
    DateAdded,
    Contents,
    SubfolderDepth,
    // Download source (Windows NTFS Zone.Identifier)
    SourceUrl,
    SourceDomain,
    // Photos & Images (EXIF & dimensions)
    DateTaken,
    Camera,
    ImageWidth,
    ImageHeight,
    ImageOrientation,
    // Documents & PDFs
    DocAuthor,
    DocTitle,
    DocSubject,
    PageCount,
    // Audio & Music
    AudioArtist,
    AudioAlbum,
    AudioTitle,
    AudioGenre,
    AudioYear,
    AudioBitrate,
    // Video & Shared Media
    VideoResolution,
    VideoCodec,
    VideoFps,
    MediaDuration,
    // Hash & Duplicates
    Sha256,
    IsDuplicate,
    // Windows & Filesystem
    ParentFolder,
    FullPath,
    DateAccessed,
    IsHidden,
    IsReadOnly,
    ArchiveContents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConditionOperator {
    Is,
    IsNot,
    Contains,
    DoesNotContain,
    StartsWith,
    EndsWith,
    MatchesRegex,
    Equals,
    GreaterThan,
    LessThan,
    Between,
    InLast,
    NotInLast,
    Before,
    After,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConditionValue {
    pub text: Option<String>,
    pub number: Option<f64>,
    pub number_max: Option<f64>,
    pub size_unit: Option<SizeUnit>,
    pub duration_amount: Option<u64>,
    pub duration_unit: Option<DurationUnit>,
    pub date: Option<String>,
    pub kind: Option<FileKind>,
    pub bool_val: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SizeUnit {
    Bytes,
    Kb,
    Mb,
    Gb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DurationUnit {
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    Document,
    Spreadsheet,
    Presentation,
    Image,
    Video,
    Audio,
    Archive,
    Installer,
    Code,
    Folder,
    Other,
}

impl FileKind {
    pub fn display_name(self) -> &'static str {
        match self {
            FileKind::Document => "Document",
            FileKind::Spreadsheet => "Spreadsheet",
            FileKind::Presentation => "Presentation",
            FileKind::Image => "Image",
            FileKind::Video => "Video",
            FileKind::Audio => "Audio",
            FileKind::Archive => "Archive",
            FileKind::Installer => "Installer",
            FileKind::Code => "Code",
            FileKind::Folder => "Folder",
            FileKind::Other => "Other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    AutoRename,
    Skip,
    Overwrite,
}

impl Default for ConflictPolicy {
    fn default() -> Self {
        ConflictPolicy::AutoRename
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    #[serde(rename_all = "camelCase")]
    Move {
        #[serde(default)]
        id: String,
        destination: String,
        #[serde(default)]
        conflict_policy: ConflictPolicy,
    },
    #[serde(rename_all = "camelCase")]
    Copy {
        #[serde(default)]
        id: String,
        destination: String,
        #[serde(default)]
        conflict_policy: ConflictPolicy,
    },
    #[serde(rename_all = "camelCase")]
    Rename {
        #[serde(default)]
        id: String,
        pattern: String,
        #[serde(default)]
        conflict_policy: ConflictPolicy,
    },
    #[serde(rename_all = "camelCase")]
    SortIntoSubfolder {
        #[serde(default)]
        id: String,
        pattern: String,
        #[serde(default)]
        conflict_policy: ConflictPolicy,
    },
    #[serde(rename_all = "camelCase")]
    Trash {
        #[serde(default)]
        id: String,
    },
    #[serde(rename_all = "camelCase")]
    DeletePermanently {
        #[serde(default)]
        id: String,
        #[serde(default)]
        confirmed: bool,
    },
    #[serde(rename_all = "camelCase")]
    ArchiveZip {
        #[serde(default)]
        id: String,
        destination_pattern: String,
        #[serde(default)]
        delete_original: bool,
        #[serde(default)]
        conflict_policy: ConflictPolicy,
    },
    #[serde(rename_all = "camelCase")]
    RunCommand {
        #[serde(default)]
        id: String,
        command: String,
        #[serde(default)]
        args: String,
        #[serde(default)]
        working_dir: String,
    },
    #[serde(rename_all = "camelCase")]
    ContinueMatching {
        #[serde(default)]
        id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionEvalResult {
    pub node_id: String,
    pub matched: bool,
    pub detail: String,
    pub children: Vec<ConditionEvalResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleEvalResult {
    pub rule_id: String,
    pub rule_name: String,
    pub matched: bool,
    pub condition_results: Vec<ConditionEvalResult>,
    pub planned_actions: Vec<PlannedAction>,
    pub stopped_after: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedAction {
    pub action_type: String,
    pub description: String,
    pub source_path: String,
    pub target_path: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilePreviewResult {
    pub source_path: String,
    pub file_name: String,
    pub kind: FileKind,
    pub size_bytes: u64,
    pub matched: bool,
    pub matched_rule_names: Vec<String>,
    pub final_target_path: Option<String>,
    pub rule_results: Vec<RuleEvalResult>,
    pub ignored_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    pub id: String,
    pub timestamp: String,
    pub folder_id: String,
    pub folder_name: String,
    pub rule_id: String,
    pub rule_name: String,
    pub action_type: String,
    pub source_path: String,
    pub target_path: Option<String>,
    pub status: String,
    pub message: String,
    pub can_undo: bool,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub folder_id: String,
    pub folder_name: String,
    pub files_scanned: usize,
    pub files_matched: usize,
    pub actions_executed: usize,
    pub errors: usize,
    pub entries: Vec<ActivityEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub paused: bool,
    pub watched_folder_count: usize,
    pub active_folder_count: usize,
    pub pending_events: usize,
    pub last_sweep_at: Option<String>,
    pub last_activity_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTemplate {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub rule: Rule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedFolder {
    pub name: String,
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleFileAnalysis {
    pub path: String,
    pub file_name: String,
    pub stem: String,
    pub extension: String,
    pub kind: FileKind,
    pub size_bytes: u64,
    pub created_at: String,
    pub modified_at: String,
    pub text_preview: Option<String>,
    #[serde(default)]
    pub metadata_hints: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleFilesSummary {
    pub files: Vec<SampleFileAnalysis>,
    pub shared_extensions: Vec<String>,
    pub shared_kind: Option<FileKind>,
    pub common_tokens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleMatchDetail {
    pub file_name: String,
    pub path: String,
    pub matched: bool,
    pub target_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedRuleVerification {
    pub rule_id: String,
    pub sample_matches: usize,
    pub sample_total: usize,
    pub sample_results: Vec<SampleMatchDetail>,
    pub folder_matches: usize,
    pub folder_scanned: usize,
    pub folder_examples: Vec<SampleMatchDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedRulesResult {
    pub rules: Vec<Rule>,
    pub engine_used: String,
    pub explanation: String,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub verifications: Vec<GeneratedRuleVerification>,
    #[serde(default)]
    pub sample_summary: Option<SampleFilesSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiModelOption {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KindCount {
    pub kind: FileKind,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCount {
    pub extension: String,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DomainCount {
    pub domain: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCount {
    pub token: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirScanSummary {
    pub folder_path: String,
    pub total_files: usize,
    pub total_dirs: usize,
    pub total_bytes: u64,
    pub truncated: bool,
    pub kind_counts: Vec<KindCount>,
    pub top_extensions: Vec<ExtensionCount>,
    pub top_domains: Vec<DomainCount>,
    pub recurring_tokens: Vec<TokenCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleRecommendation {
    pub id: String,
    pub title: String,
    pub reason: String,
    pub category: String,
    pub source: String,
    pub matched_count: usize,
    pub matched_bytes: u64,
    pub sample_files: Vec<String>,
    pub already_covered: bool,
    pub rule: Rule,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirScanResult {
    pub summary: DirScanSummary,
    pub recommendations: Vec<RuleRecommendation>,
}
