export type MatchMode = 'all' | 'any' | 'none';

export type ConditionField =
  | 'name'
  | 'fullName'
  | 'extension'
  | 'kind'
  | 'size'
  | 'dateCreated'
  | 'dateModified'
  | 'dateAdded'
  | 'dateAccessed'
  | 'contents'
  | 'subfolderDepth'
  | 'sourceUrl'
  | 'sourceDomain'
  | 'dateTaken'
  | 'camera'
  | 'imageWidth'
  | 'imageHeight'
  | 'imageOrientation'
  | 'docAuthor'
  | 'docTitle'
  | 'docSubject'
  | 'pageCount'
  | 'audioArtist'
  | 'audioAlbum'
  | 'audioTitle'
  | 'audioGenre'
  | 'audioYear'
  | 'audioBitrate'
  | 'videoResolution'
  | 'videoCodec'
  | 'videoFps'
  | 'mediaDuration'
  | 'sha256'
  | 'isDuplicate'
  | 'parentFolder'
  | 'fullPath'
  | 'isHidden'
  | 'isReadOnly'
  | 'archiveContents';

export type ConditionOperator =
  | 'is'
  | 'isNot'
  | 'contains'
  | 'doesNotContain'
  | 'startsWith'
  | 'endsWith'
  | 'matchesRegex'
  | 'equals'
  | 'greaterThan'
  | 'lessThan'
  | 'between'
  | 'inLast'
  | 'notInLast'
  | 'before'
  | 'after';

export type SizeUnit = 'bytes' | 'kb' | 'mb' | 'gb';
export type DurationUnit = 'minutes' | 'hours' | 'days' | 'weeks' | 'months';

export type FileKind =
  | 'document'
  | 'spreadsheet'
  | 'presentation'
  | 'image'
  | 'video'
  | 'audio'
  | 'archive'
  | 'installer'
  | 'code'
  | 'folder'
  | 'other';

export type ConflictPolicy = 'autoRename' | 'skip' | 'overwrite';

export interface ConditionValue {
  text?: string;
  number?: number;
  numberMax?: number;
  sizeUnit?: SizeUnit;
  durationAmount?: number;
  durationUnit?: DurationUnit;
  date?: string;
  kind?: FileKind;
  boolVal?: boolean;
}

export interface ConditionLeaf {
  nodeType: 'condition';
  id: string;
  field: ConditionField;
  operator: ConditionOperator;
  value: ConditionValue;
  caseSensitive: boolean;
}

export interface ConditionGroup {
  nodeType: 'group';
  id: string;
  matchMode: MatchMode;
  children: ConditionNode[];
}

export type ConditionNode = ConditionLeaf | ConditionGroup;

export type Action =
  | {
      type: 'move';
      id: string;
      destination: string;
      conflictPolicy: ConflictPolicy;
    }
  | {
      type: 'copy';
      id: string;
      destination: string;
      conflictPolicy: ConflictPolicy;
    }
  | {
      type: 'rename';
      id: string;
      pattern: string;
      conflictPolicy: ConflictPolicy;
    }
  | {
      type: 'sortIntoSubfolder';
      id: string;
      pattern: string;
      conflictPolicy: ConflictPolicy;
    }
  | {
      type: 'trash';
      id: string;
    }
  | {
      type: 'deletePermanently';
      id: string;
      confirmed: boolean;
    }
  | {
      type: 'archiveZip';
      id: string;
      destinationPattern: string;
      deleteOriginal: boolean;
      conflictPolicy: ConflictPolicy;
    }
  | {
      type: 'runCommand';
      id: string;
      command: string;
      args: string;
      workingDir: string;
    }
  | {
      type: 'continueMatching';
      id: string;
    };

export type AppLanguage = 'en' | 'vi';

export type ThemePreset = 'midnight' | 'daylight' | 'nordic' | 'sunset';

export type AccentColor =
  | 'indigo'
  | 'ocean'
  | 'emerald'
  | 'amber'
  | 'rose'
  | 'violet';

export interface Rule {
  id: string;
  name: string;
  enabled: boolean;
  color?: AccentColor | null;
  matchMode: MatchMode;
  conditions: ConditionNode[];
  actions: Action[];
}

export interface WatchedFolder {
  id: string;
  name: string;
  path: string;
  enabled: boolean;
  recursive: boolean;
  maxDepth: number;
  rules: Rule[];
}

export type AiProvider = 'none' | 'gemini' | 'openAiCompatible' | 'ollama';

export interface AiSettings {
  provider: AiProvider;
  apiKey: string;
  baseUrl: string;
  model: string;
}

export interface AppSettings {
  paused: boolean;
  closeToTray: boolean;
  startWithWindows: boolean;
  sweepIntervalSecs: number;
  stabilityDelayMs: number;
  maxContentScanBytes: number;
  ignoredExtensions: string[];
  ignoredPrefixes: string[];
  ai: AiSettings;
  theme?: ThemePreset;
  accent?: AccentColor;
  language?: AppLanguage;
  enablePdfOcr?: boolean;
  pdfOcrMaxPages?: number;
}

export interface AppConfig {
  version: number;
  folders: WatchedFolder[];
  settings: AppSettings;
}

export interface ConditionEvalResult {
  nodeId: string;
  matched: boolean;
  detail: string;
  children: ConditionEvalResult[];
}

export interface PlannedAction {
  actionType: string;
  description: string;
  sourcePath: string;
  targetPath: string | null;
  warning: string | null;
}

export interface RuleEvalResult {
  ruleId: string;
  ruleName: string;
  matched: boolean;
  conditionResults: ConditionEvalResult[];
  plannedActions: PlannedAction[];
  stoppedAfter: boolean;
}

export interface FilePreviewResult {
  sourcePath: string;
  fileName: string;
  kind: FileKind;
  sizeBytes: number;
  matched: boolean;
  matchedRuleNames: string[];
  finalTargetPath: string | null;
  ruleResults: RuleEvalResult[];
  ignoredReason: string | null;
}

export interface ActivityEntry {
  id: string;
  timestamp: string;
  folderId: string;
  folderName: string;
  ruleId: string;
  ruleName: string;
  actionType: string;
  sourcePath: string;
  targetPath: string | null;
  status: 'success' | 'skipped' | 'error' | 'undone';
  message: string;
  canUndo: boolean;
  undone: boolean;
}

export interface RunSummary {
  folderId: string;
  folderName: string;
  filesScanned: number;
  filesMatched: number;
  actionsExecuted: number;
  errors: number;
  entries: ActivityEntry[];
}

export interface EngineStatus {
  paused: boolean;
  watchedFolderCount: number;
  activeFolderCount: number;
  pendingEvents: number;
  lastSweepAt: string | null;
  lastActivityAt: string | null;
}

export interface RuleTemplate {
  id: string;
  title: string;
  description: string;
  category: string;
  rule: Rule;
}

export interface SuggestedFolder {
  name: string;
  path: string;
  exists: boolean;
}

export interface SampleFileAnalysis {
  path: string;
  fileName: string;
  stem: string;
  extension: string;
  kind: FileKind;
  sizeBytes: number;
  createdAt: string;
  modifiedAt: string;
  textPreview: string | null;
  metadataHints?: string[];
}

export interface SampleFilesSummary {
  files: SampleFileAnalysis[];
  sharedExtensions: string[];
  sharedKind: FileKind | null;
  commonTokens: string[];
}

export interface SampleMatchDetail {
  fileName: string;
  path: string;
  matched: boolean;
  targetPath: string | null;
}

export interface GeneratedRuleVerification {
  ruleId: string;
  sampleMatches: number;
  sampleTotal: number;
  sampleResults: SampleMatchDetail[];
  folderMatches: number;
  folderScanned: number;
  folderExamples: SampleMatchDetail[];
}

export interface GeneratedRulesResult {
  rules: Rule[];
  engineUsed: string;
  explanation: string;
  warnings: string[];
  verifications: GeneratedRuleVerification[];
  sampleSummary: SampleFilesSummary | null;
}

export interface AiModelOption {
  id: string;
  displayName: string;
}

export interface KindCount {
  kind: FileKind;
  count: number;
  bytes: number;
}

export interface ExtensionCount {
  extension: string;
  count: number;
  bytes: number;
}

export interface DomainCount {
  domain: string;
  count: number;
}

export interface TokenCount {
  token: string;
  count: number;
}

export interface DirScanSummary {
  folderPath: string;
  totalFiles: number;
  totalDirs: number;
  totalBytes: number;
  truncated: boolean;
  kindCounts: KindCount[];
  topExtensions: ExtensionCount[];
  topDomains: DomainCount[];
  recurringTokens: TokenCount[];
}

export interface RuleRecommendation {
  id: string;
  title: string;
  reason: string;
  category: string;
  source: 'heuristic' | 'ai';
  matchedCount: number;
  matchedBytes: number;
  sampleFiles: string[];
  alreadyCovered: boolean;
  rule: Rule;
}

export interface DirScanResult {
  summary: DirScanSummary;
  recommendations: RuleRecommendation[];
}
