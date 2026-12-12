import type {
  Action,
  ConditionField,
  ConditionGroup,
  ConditionLeaf,
  ConditionNode,
  ConditionOperator,
  FileKind,
  Rule,
} from '../types';

export function uid(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID();
  }
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 9)}`;
}

export const FIELD_OPTIONS: { value: ConditionField; label: string; group: string }[] = [
  { value: 'name', label: 'Name (without ext)', group: 'File' },
  { value: 'fullName', label: 'Full Name (with ext)', group: 'File' },
  { value: 'extension', label: 'Extension', group: 'File' },
  { value: 'kind', label: 'Kind', group: 'File' },
  { value: 'size', label: 'Size', group: 'Attributes & Location' },
  { value: 'parentFolder', label: 'Parent Folder Name', group: 'Attributes & Location' },
  { value: 'fullPath', label: 'Full File Path', group: 'Attributes & Location' },
  { value: 'subfolderDepth', label: 'Subfolder Depth', group: 'Attributes & Location' },
  { value: 'isHidden', label: 'Hidden File', group: 'Attributes & Location' },
  { value: 'isReadOnly', label: 'Read-Only File', group: 'Attributes & Location' },
  { value: 'dateAdded', label: 'Date Added to Folder', group: 'Dates' },
  { value: 'dateModified', label: 'Date Modified', group: 'Dates' },
  { value: 'dateCreated', label: 'Date Created', group: 'Dates' },
  { value: 'dateAccessed', label: 'Date Last Opened (Accessed)', group: 'Dates' },
  { value: 'sourceDomain', label: 'Download Domain', group: 'Download Source' },
  { value: 'sourceUrl', label: 'Download Source URL', group: 'Download Source' },
  { value: 'dateTaken', label: 'Date Taken (EXIF)', group: 'Photos & Images' },
  { value: 'camera', label: 'Camera Make / Model', group: 'Photos & Images' },
  { value: 'imageWidth', label: 'Width (px)', group: 'Photos & Images' },
  { value: 'imageHeight', label: 'Height (px)', group: 'Photos & Images' },
  { value: 'imageOrientation', label: 'Orientation', group: 'Photos & Images' },
  { value: 'docAuthor', label: 'Author', group: 'Documents & PDFs' },
  { value: 'docTitle', label: 'Document Title', group: 'Documents & PDFs' },
  { value: 'docSubject', label: 'Subject / Keywords', group: 'Documents & PDFs' },
  { value: 'pageCount', label: 'Page Count', group: 'Documents & PDFs' },
  { value: 'audioArtist', label: 'Artist', group: 'Audio & Music' },
  { value: 'audioAlbum', label: 'Album', group: 'Audio & Music' },
  { value: 'audioTitle', label: 'Track Title', group: 'Audio & Music' },
  { value: 'audioGenre', label: 'Genre', group: 'Audio & Music' },
  { value: 'audioYear', label: 'Release Year', group: 'Audio & Music' },
  { value: 'audioBitrate', label: 'Bitrate (kbps)', group: 'Audio & Music' },
  { value: 'videoResolution', label: 'Video Resolution Tier', group: 'Video & Media' },
  { value: 'videoCodec', label: 'Video Codec', group: 'Video & Media' },
  { value: 'videoFps', label: 'Frame Rate (FPS)', group: 'Video & Media' },
  { value: 'mediaDuration', label: 'Duration (seconds)', group: 'Video & Media' },
  { value: 'isDuplicate', label: 'Is Duplicate File', group: 'Duplicates & Hash' },
  { value: 'sha256', label: 'SHA-256 Hash', group: 'Duplicates & Hash' },
  { value: 'contents', label: 'Contents (text, PDF, Office)', group: 'Content & Archives' },
  { value: 'archiveContents', label: 'Archive Contents (ZIP)', group: 'Content & Archives' },
];

export const ORIENTATION_OPTIONS: { value: string; label: string }[] = [
  { value: 'landscape', label: 'Landscape (Wide)' },
  { value: 'portrait', label: 'Portrait (Tall)' },
  { value: 'square', label: 'Square' },
];

export const VIDEO_RESOLUTION_OPTIONS: { value: string; label: string }[] = [
  { value: '4K', label: '4K (2160p+)' },
  { value: '1440p', label: '1440p (QHD)' },
  { value: '1080p', label: '1080p (Full HD)' },
  { value: '720p', label: '720p (HD)' },
  { value: '480p', label: '480p' },
  { value: 'SD', label: 'SD (< 480p)' },
];

export const BOOLEAN_FIELDS = new Set<ConditionField>([
  'isDuplicate',
  'isHidden',
  'isReadOnly',
]);

export const DATE_FIELDS = new Set<ConditionField>([
  'dateAdded',
  'dateModified',
  'dateCreated',
  'dateAccessed',
  'dateTaken',
]);

export const NUMBER_FIELDS = new Set<ConditionField>([
  'size',
  'subfolderDepth',
  'imageWidth',
  'imageHeight',
  'pageCount',
  'audioYear',
  'audioBitrate',
  'videoFps',
  'mediaDuration',
]);

export const TEXT_CASE_FIELDS = new Set<ConditionField>([
  'name',
  'fullName',
  'extension',
  'contents',
  'sourceUrl',
  'sourceDomain',
  'camera',
  'docAuthor',
  'docTitle',
  'docSubject',
  'audioArtist',
  'audioAlbum',
  'audioTitle',
  'audioGenre',
  'videoCodec',
  'parentFolder',
  'fullPath',
  'archiveContents',
]);

export function numberUnitSuffix(field: ConditionField): string | null {
  switch (field) {
    case 'imageWidth':
    case 'imageHeight':
      return 'px';
    case 'pageCount':
      return 'pages';
    case 'audioBitrate':
      return 'kbps';
    case 'videoFps':
      return 'fps';
    case 'mediaDuration':
      return 'sec';
    default:
      return null;
  }
}

export const KIND_OPTIONS: { value: FileKind; label: string }[] = [
  { value: 'document', label: 'Document (PDF, DOC, TXT)' },
  { value: 'spreadsheet', label: 'Spreadsheet (XLSX, CSV)' },
  { value: 'presentation', label: 'Presentation (PPTX)' },
  { value: 'image', label: 'Image (PNG, JPG, SVG)' },
  { value: 'video', label: 'Video (MP4, MKV, MOV)' },
  { value: 'audio', label: 'Audio (MP3, WAV, FLAC)' },
  { value: 'archive', label: 'Archive (ZIP, RAR, 7Z)' },
  { value: 'installer', label: 'Installer / Script (EXE, MSI)' },
  { value: 'code', label: 'Code / Config' },
  { value: 'folder', label: 'Folder' },
  { value: 'other', label: 'Other' },
];

const TEXT_OPERATORS: { value: ConditionOperator; label: string }[] = [
  { value: 'is', label: 'is' },
  { value: 'isNot', label: 'is not' },
  { value: 'contains', label: 'contains' },
  { value: 'doesNotContain', label: 'does not contain' },
  { value: 'startsWith', label: 'starts with' },
  { value: 'endsWith', label: 'ends with' },
  { value: 'matchesRegex', label: 'matches regex' },
];

const KIND_OPERATORS: { value: ConditionOperator; label: string }[] = [
  { value: 'is', label: 'is' },
  { value: 'isNot', label: 'is not' },
];

const NUMBER_OPERATORS: { value: ConditionOperator; label: string }[] = [
  { value: 'greaterThan', label: 'is greater than' },
  { value: 'lessThan', label: 'is less than' },
  { value: 'equals', label: 'equals' },
  { value: 'between', label: 'is between' },
];

const DATE_OPERATORS: { value: ConditionOperator; label: string }[] = [
  { value: 'notInLast', label: 'is older than (not in last)' },
  { value: 'inLast', label: 'is in the last' },
  { value: 'before', label: 'is before date' },
  { value: 'after', label: 'is after date' },
  { value: 'is', label: 'is on date' },
];

export function getOperatorsForField(
  field: ConditionField
): { value: ConditionOperator; label: string }[] {
  if (field === 'kind' || BOOLEAN_FIELDS.has(field)) {
    return KIND_OPERATORS;
  }
  if (NUMBER_FIELDS.has(field)) {
    return NUMBER_OPERATORS;
  }
  if (DATE_FIELDS.has(field)) {
    return DATE_OPERATORS;
  }
  if (field === 'imageOrientation' || field === 'videoResolution') {
    return KIND_OPERATORS;
  }
  return TEXT_OPERATORS;
}

export function createConditionLeaf(field: ConditionField = 'extension'): ConditionLeaf {
  const ops = getOperatorsForField(field);
  const operator = ops[0].value;
  return {
    nodeType: 'condition',
    id: uid(),
    field,
    operator,
    caseSensitive: false,
    value: defaultValueForField(field),
  };
}

export function defaultValueForField(field: ConditionField) {
  if (BOOLEAN_FIELDS.has(field)) {
    return { boolVal: true };
  }
  if (DATE_FIELDS.has(field)) {
    return {
      durationAmount: 7,
      durationUnit: 'days' as const,
      date: new Date().toISOString().slice(0, 10),
    };
  }
  switch (field) {
    case 'kind':
      return { kind: 'image' as FileKind };
    case 'size':
      return { number: 10, sizeUnit: 'mb' as const };
    case 'subfolderDepth':
      return { number: 0 };
    case 'imageWidth':
    case 'imageHeight':
      return { number: 1920 };
    case 'imageOrientation':
      return { text: 'landscape' };
    case 'pageCount':
      return { number: 10 };
    case 'audioYear':
      return { number: new Date().getFullYear() };
    case 'audioBitrate':
      return { number: 320 };
    case 'videoResolution':
      return { text: '1080p' };
    case 'videoFps':
      return { number: 60 };
    case 'mediaDuration':
      return { number: 60 };
    case 'extension':
      return { text: 'pdf' };
    default:
      return { text: '' };
  }
}

export function createConditionGroup(): ConditionGroup {
  return {
    nodeType: 'group',
    id: uid(),
    matchMode: 'any',
    children: [createConditionLeaf('name')],
  };
}

export function createAction(type: Action['type']): Action {
  const id = uid();
  switch (type) {
    case 'move':
      return { type: 'move', id, destination: '', conflictPolicy: 'autoRename' };
    case 'copy':
      return { type: 'copy', id, destination: '', conflictPolicy: 'autoRename' };
    case 'rename':
      return {
        type: 'rename',
        id,
        pattern: '{date_created:YYYY-MM-DD} - {name}.{ext}',
        conflictPolicy: 'autoRename',
      };
    case 'sortIntoSubfolder':
      return {
        type: 'sortIntoSubfolder',
        id,
        pattern: '{kind}/{date_modified:YYYY}',
        conflictPolicy: 'autoRename',
      };
    case 'trash':
      return { type: 'trash', id };
    case 'deletePermanently':
      return { type: 'deletePermanently', id, confirmed: false };
    case 'archiveZip':
      return {
        type: 'archiveZip',
        id,
        destinationPattern: 'Archives/{name}.zip',
        deleteOriginal: false,
        conflictPolicy: 'autoRename',
      };
    case 'runCommand':
      return {
        type: 'runCommand',
        id,
        command: 'powershell.exe',
        args: '-NoProfile -Command "Write-Host {file}"',
        workingDir: '',
      };
    case 'continueMatching':
      return { type: 'continueMatching', id };
  }
}

export function createBlankRule(name = 'New Rule'): Rule {
  return {
    id: uid(),
    name,
    enabled: true,
    matchMode: 'all',
    conditions: [createConditionLeaf('kind')],
    actions: [createAction('sortIntoSubfolder')],
  };
}

export function cloneRuleWithNewIds(rule: Rule, newName?: string): Rule {
  const cloneNode = (node: ConditionNode): ConditionNode =>
    node.nodeType === 'condition'
      ? { ...node, id: uid(), value: { ...node.value } }
      : { ...node, id: uid(), children: node.children.map(cloneNode) };

  return {
    ...rule,
    id: uid(),
    name: newName ?? `${rule.name} (Copy)`,
    conditions: rule.conditions.map(cloneNode),
    actions: rule.actions.map((a) => ({ ...a, id: uid() })),
  };
}

export function summarizeAction(action: Action): string {
  switch (action.type) {
    case 'move':
      return action.destination ? `Move → ${basename(action.destination)}` : 'Move';
    case 'copy':
      return action.destination ? `Copy → ${basename(action.destination)}` : 'Copy';
    case 'rename':
      return `Rename (${action.pattern || '…'})`;
    case 'sortIntoSubfolder':
      return `Sort → ${action.pattern || '…'}`;
    case 'trash':
      return 'Recycle Bin';
    case 'deletePermanently':
      return 'Delete Permanently';
    case 'archiveZip':
      return `ZIP → ${action.destinationPattern || 'archive.zip'}`;
    case 'runCommand':
      return `Run ${action.command || 'command'}`;
    case 'continueMatching':
      return 'Continue matching';
  }
}

export function countLeafConditions(nodes: ConditionNode[]): number {
  return nodes.reduce((acc, n) => {
    if (n.nodeType === 'condition') return acc + 1;
    return acc + countLeafConditions(n.children);
  }, 0);
}

export function basename(fullPath: string): string {
  const parts = fullPath.replace(/\\/g, '/').split('/').filter(Boolean);
  return parts[parts.length - 1] || fullPath;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export const TOKEN_PILLS: { token: string; label: string; hint: string }[] = [
  { token: '{name}', label: 'Name', hint: 'File stem without extension' },
  { token: '{ext}', label: 'Ext', hint: 'File extension (lowercase)' },
  { token: '{fullname}', label: 'Full Name', hint: 'Name + extension' },
  { token: '{kind}', label: 'Kind', hint: 'Image, Document, Video, etc.' },
  { token: '{date_created:YYYY-MM-DD}', label: 'Created Date', hint: '2026-12-11' },
  { token: '{date_modified:YYYY}', label: 'Year', hint: '4-digit modified year' },
  { token: '{date_modified:MM}', label: 'Month', hint: '2-digit modified month' },
  { token: '{date_today:YYYY-MM-DD}', label: 'Today', hint: "Today's date" },
  { token: '{match:1}', label: 'Regex #1', hint: 'First regex capture group' },
  { token: '{counter}', label: 'Counter', hint: '001, 002...' },
];

export const METADATA_TOKEN_PILLS: { token: string; label: string; hint: string }[] = [
  { token: '{source_domain}', label: 'Source Domain', hint: 'Download website domain (Zone.Identifier)' },
  { token: '{date_taken:YYYY-MM-DD}', label: 'Date Taken', hint: 'EXIF photo capture date' },
  { token: '{camera}', label: 'Camera', hint: 'Camera make & model' },
  { token: '{width}', label: 'Width', hint: 'Image/video pixel width' },
  { token: '{height}', label: 'Height', hint: 'Image/video pixel height' },
  { token: '{orientation}', label: 'Orientation', hint: 'Landscape / Portrait / Square' },
  { token: '{doc_author}', label: 'Author', hint: 'PDF or Office author' },
  { token: '{doc_title}', label: 'Doc Title', hint: 'PDF or Office title' },
  { token: '{pages}', label: 'Pages', hint: 'Page count' },
  { token: '{artist}', label: 'Artist', hint: 'Audio track artist' },
  { token: '{album}', label: 'Album', hint: 'Audio album name' },
  { token: '{title}', label: 'Track Title', hint: 'Audio track title' },
  { token: '{track}', label: 'Track #', hint: 'Zero-padded track number (01)' },
  { token: '{genre}', label: 'Genre', hint: 'Audio genre' },
  { token: '{year}', label: 'Release Year', hint: 'Audio release year' },
  { token: '{resolution}', label: 'Resolution', hint: 'Video tier (4K, 1080p, 720p)' },
  { token: '{codec}', label: 'Codec', hint: 'Video codec (H.264, HEVC, VP9)' },
  { token: '{duration}', label: 'Duration', hint: 'Audio/video length in seconds' },
  { token: '{sha256_short}', label: 'SHA-256 (8)', hint: 'Short 8-char file hash' },
  { token: '{date_accessed:YYYY-MM-DD}', label: 'Last Opened', hint: 'Date file was last accessed' },
  { token: '{parent}', label: 'Parent Folder', hint: 'Immediate parent folder name' },
];

export function previewTokenString(pattern: string): string {
  const now = new Date();
  const yyyy = String(now.getFullYear());
  const mm = String(now.getMonth() + 1).padStart(2, '0');
  const dd = String(now.getDate()).padStart(2, '0');
  return pattern
    .replace(/\{name\}/gi, 'Quarterly_Report')
    .replace(/\{ext\}/gi, 'pdf')
    .replace(/\{fullname\}/gi, 'Quarterly_Report.pdf')
    .replace(/\{kind\}/gi, 'Document')
    .replace(/\{parent\}/gi, 'Downloads')
    .replace(/\{counter\}/gi, '001')
    .replace(/\{source_domain\}/gi, 'github.com')
    .replace(/\{source_url\}/gi, 'https://github.com/org/repo/release.zip')
    .replace(/\{camera\}/gi, 'Apple iPhone 16 Pro')
    .replace(/\{width\}/gi, '1920')
    .replace(/\{height\}/gi, '1080')
    .replace(/\{orientation\}/gi, 'Landscape')
    .replace(/\{doc_author\}|\{author\}/gi, 'Jane Doe')
    .replace(/\{doc_title\}/gi, 'Quarterly Report')
    .replace(/\{pages\}/gi, '24')
    .replace(/\{artist\}/gi, 'Daft Punk')
    .replace(/\{album\}/gi, 'Discovery')
    .replace(/\{title\}/gi, 'One More Time')
    .replace(/\{track\}/gi, '01')
    .replace(/\{genre\}/gi, 'Electronic')
    .replace(/\{year\}/gi, '2001')
    .replace(/\{bitrate\}/gi, '320kbps')
    .replace(/\{resolution\}/gi, '1080p')
    .replace(/\{codec\}/gi, 'H.264')
    .replace(/\{fps\}/gi, '60fps')
    .replace(/\{duration\}/gi, '185s')
    .replace(/\{sha256_short\}/gi, '9f86d081')
    .replace(/\{sha256\}/gi, '9f86d081884c7d659a2feaa0c55ad015')
    .replace(/\{match:(\d+)\}/gi, 'group$1')
    .replace(/\{(?:date_)?(?:created|modified|added|accessed|taken|today)(?::([^}]+))?\}/gi, (_m, fmt: string) => {
      if (!fmt) return `${yyyy}-${mm}-${dd}`;
      return fmt
        .replace(/YYYY/g, yyyy)
        .replace(/YY/g, yyyy.slice(2))
        .replace(/MM/g, mm)
        .replace(/DD/g, dd)
        .replace(/HH/g, '14')
        .replace(/mm/g, '30')
        .replace(/ss/g, '00');
    });
}
