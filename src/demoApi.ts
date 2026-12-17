import type {
  ActivityEntry,
  AiModelOption,
  AiSettings,
  AppConfig,
  AppSettings,
  ConditionEvalResult,
  ConditionNode,
  DirScanResult,
  DirScanSummary,
  EngineStatus,
  FilePreviewResult,
  GeneratedRulesResult,
  Rule,
  RuleRecommendation,
  RuleTemplate,
  RunSummary,
  SampleFilesSummary,
  SuggestedFolder,
  WatchedFolder,
} from './types';

let demoConfig: AppConfig = {
  version: 1,
  settings: {
    paused: false,
    closeToTray: true,
    startWithWindows: false,
    sweepIntervalSecs: 180,
    stabilityDelayMs: 1500,
    maxContentScanBytes: 5 * 1024 * 1024,
    ignoredExtensions: ['crdownload', 'part', 'tmp', 'download', 'opdownload'],
    ignoredPrefixes: ['~$', '.'],
    ai: { provider: 'none', apiKey: '', baseUrl: '', model: '' },
    theme: 'midnight',
    accent: 'indigo',
    language: 'en',
    enablePdfOcr: true,
    pdfOcrMaxPages: 3,
  },
  folders: [
    {
      id: 'folder-downloads',
      name: 'Downloads',
      path: 'C:\\Users\\Alex\\Downloads',
      enabled: true,
      recursive: false,
      maxDepth: 2,
      rules: [
        {
          id: 'rule-github',
          name: 'Sort GitHub Downloads',
          enabled: true,
          color: 'indigo',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'cond-domain',
              field: 'sourceDomain',
              operator: 'is',
              value: { text: 'github.com' },
              caseSensitive: false,
            },
            {
              nodeType: 'group',
              id: 'grp-type',
              matchMode: 'any',
              children: [
                {
                  nodeType: 'condition',
                  id: 'cond-ext-zip',
                  field: 'extension',
                  operator: 'is',
                  value: { text: 'zip' },
                  caseSensitive: false,
                },
                {
                  nodeType: 'condition',
                  id: 'cond-kind-code',
                  field: 'kind',
                  operator: 'is',
                  value: { kind: 'code' },
                  caseSensitive: false,
                },
              ],
            },
          ],
          actions: [
            {
              type: 'sortIntoSubfolder',
              id: 'act-sort-gh',
              pattern: 'Code\\{source_domain}\\{date_created:YYYY}',
              conflictPolicy: 'autoRename',
            },
          ],
        },
        {
          id: 'rule-photos',
          name: 'Archive EXIF Camera Photos',
          enabled: true,
          color: 'emerald',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'c-img',
              field: 'kind',
              operator: 'is',
              value: { kind: 'image' },
              caseSensitive: false,
            },
            {
              nodeType: 'condition',
              id: 'c-cam',
              field: 'camera',
              operator: 'contains',
              value: { text: 'iPhone' },
              caseSensitive: false,
            },
          ],
          actions: [
            {
              type: 'rename',
              id: 'a-ren-photo',
              pattern: '{date_taken:YYYY-MM-DD} - {name}.{ext}',
              conflictPolicy: 'autoRename',
            },
            {
              type: 'sortIntoSubfolder',
              id: 'a-sort-photo',
              pattern: 'Photos\\{date_taken:YYYY}\\{camera}',
              conflictPolicy: 'autoRename',
            },
          ],
        },
        {
          id: 'rule-dups',
          name: 'Quarantine SHA-256 Duplicates',
          enabled: true,
          color: 'amber',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'c-dup',
              field: 'isDuplicate',
              operator: 'is',
              value: { boolVal: true },
              caseSensitive: false,
            },
          ],
          actions: [
            {
              type: 'sortIntoSubfolder',
              id: 'a-dup',
              pattern: 'Duplicates\\{sha256_short}',
              conflictPolicy: 'autoRename',
            },
          ],
        },
        {
          id: 'rule-installers',
          name: 'Recycle Untouched Installers (14d)',
          enabled: true,
          color: 'rose',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'c-inst',
              field: 'kind',
              operator: 'is',
              value: { kind: 'installer' },
              caseSensitive: false,
            },
            {
              nodeType: 'condition',
              id: 'c-acc',
              field: 'dateAccessed',
              operator: 'notInLast',
              value: { durationAmount: 14, durationUnit: 'days' },
              caseSensitive: false,
            },
          ],
          actions: [{ type: 'trash', id: 'a-trash' }],
        },
      ],
    },
    {
      id: 'folder-desktop',
      name: 'Desktop',
      path: 'C:\\Users\\Alex\\Desktop',
      enabled: true,
      recursive: false,
      maxDepth: 1,
      rules: [
        {
          id: 'rule-screens',
          name: 'Date-Stamp Screenshots',
          enabled: true,
          color: 'violet',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'c-scr',
              field: 'name',
              operator: 'startsWith',
              value: { text: 'Screenshot' },
              caseSensitive: false,
            },
          ],
          actions: [
            {
              type: 'sortIntoSubfolder',
              id: 'a-scr',
              pattern: 'Screenshots\\{date_created:YYYY}',
              conflictPolicy: 'autoRename',
            },
          ],
        },
      ],
    },
    {
      id: 'folder-music',
      name: 'Music Inbox',
      path: 'C:\\Users\\Alex\\Music\\Inbox',
      enabled: true,
      recursive: true,
      maxDepth: 2,
      rules: [
        {
          id: 'rule-id3',
          name: 'Organize by Artist & Album',
          enabled: true,
          color: 'ocean',
          matchMode: 'all',
          conditions: [
            {
              nodeType: 'condition',
              id: 'c-aud',
              field: 'kind',
              operator: 'is',
              value: { kind: 'audio' },
              caseSensitive: false,
            },
          ],
          actions: [
            {
              type: 'sortIntoSubfolder',
              id: 'a-aud',
              pattern: '{artist}\\{album}\\{track} - {title}.{ext}',
              conflictPolicy: 'autoRename',
            },
          ],
        },
      ],
    },
  ],
};

const DEMO_SAMPLE_FILES = [
  'C:\\Users\\Alex\\Downloads\\filo-v1.0.0-source.zip',
  'C:\\Users\\Alex\\Downloads\\Invoice_2026_03.pdf',
  'C:\\Users\\Alex\\Downloads\\Invoice_2026_04.pdf',
  'C:\\Users\\Alex\\Downloads\\IMG_4821_iPhone16Pro.jpg',
  'C:\\Users\\Alex\\Downloads\\Quarterly_Budget (1).xlsx',
  'C:\\Users\\Alex\\Downloads\\NodeSetup_v22.msi',
];

let demoActivity: ActivityEntry[] = [
  {
    id: 'act-1',
    timestamp: new Date(Date.now() - 120_000).toISOString(),
    folderId: 'folder-downloads',
    folderName: 'Downloads',
    ruleId: 'rule-github',
    ruleName: 'Sort GitHub Downloads',
    actionType: 'sortIntoSubfolder',
    sourcePath: 'C:\\Users\\Alex\\Downloads\\rust-analyzer-x64.zip',
    targetPath: 'C:\\Users\\Alex\\Downloads\\Code\\github.com\\2026\\rust-analyzer-x64.zip',
    status: 'success',
    message: 'Moved to Code\\github.com\\2026\\rust-analyzer-x64.zip',
    canUndo: true,
    undone: false,
  },
  {
    id: 'act-2',
    timestamp: new Date(Date.now() - 480_000).toISOString(),
    folderId: 'folder-downloads',
    folderName: 'Downloads',
    ruleId: 'rule-photos',
    ruleName: 'Archive EXIF Camera Photos',
    actionType: 'sortIntoSubfolder',
    sourcePath: 'C:\\Users\\Alex\\Downloads\\IMG_4809.jpg',
    targetPath: 'C:\\Users\\Alex\\Downloads\\Photos\\2026\\Apple iPhone 16 Pro\\2026-12-11 - IMG_4809.jpg',
    status: 'success',
    message: 'Renamed and moved into Photos\\2026\\Apple iPhone 16 Pro',
    canUndo: true,
    undone: false,
  },
  {
    id: 'act-3',
    timestamp: new Date(Date.now() - 900_000).toISOString(),
    folderId: 'folder-downloads',
    folderName: 'Downloads',
    ruleId: 'rule-dups',
    ruleName: 'Quarantine SHA-256 Duplicates',
    actionType: 'sortIntoSubfolder',
    sourcePath: 'C:\\Users\\Alex\\Downloads\\Contract_Signed (1).pdf',
    targetPath: 'C:\\Users\\Alex\\Downloads\\Duplicates\\9f86d081\\Contract_Signed (1).pdf',
    status: 'success',
    message: 'Quarantined duplicate copy (original preserved)',
    canUndo: true,
    undone: false,
  },
];

function evalNodesPass(nodes: ConditionNode[]): ConditionEvalResult[] {
  return nodes.map((n) =>
    n.nodeType === 'group'
      ? {
          nodeId: n.id,
          matched: true,
          detail: 'Matched in Live Tester',
          children: evalNodesPass(n.children),
        }
      : {
          nodeId: n.id,
          matched: true,
          detail: `Matched ${n.field}`,
          children: [],
        }
  );
}

export const demoApi = {
  getConfig: async (): Promise<AppConfig> => structuredClone(demoConfig),
  saveConfig: async (config: AppConfig): Promise<AppConfig> => {
    demoConfig = structuredClone(config);
    return structuredClone(demoConfig);
  },
  updateSettings: async (settings: AppSettings): Promise<AppConfig> => {
    demoConfig = { ...demoConfig, settings: structuredClone(settings) };
    return structuredClone(demoConfig);
  },
  setPaused: async (paused: boolean): Promise<EngineStatus> => {
    demoConfig.settings.paused = paused;
    return demoApi.getEngineStatus();
  },
  getEngineStatus: async (): Promise<EngineStatus> => ({
    paused: demoConfig.settings.paused,
    watchedFolderCount: demoConfig.folders.length,
    activeFolderCount: demoConfig.folders.filter((f) => f.enabled).length,
    pendingEvents: 0,
    lastSweepAt: new Date().toISOString(),
    lastActivityAt: demoActivity[0]?.timestamp ?? null,
  }),
  getTemplates: async (): Promise<RuleTemplate[]> => [
    {
      id: 'tpl-images',
      title: 'Sort Images by Year & Month',
      description: 'Organizes photos into Images/YYYY/MM based on modified date.',
      category: 'Media',
      rule: demoConfig.folders[0].rules[1],
    },
  ],
  getDefaultFolders: async (): Promise<SuggestedFolder[]> => [
    { name: 'Documents', path: 'C:\\Users\\Alex\\Documents', exists: true },
    { name: 'Pictures', path: 'C:\\Users\\Alex\\Pictures', exists: true },
  ],
  exportRulesJson: async (): Promise<string> => JSON.stringify(demoConfig, null, 2),
  importRulesJson: async (json: string): Promise<AppConfig> => {
    demoConfig = JSON.parse(json) as AppConfig;
    return structuredClone(demoConfig);
  },
  previewFolder: async (folder: WatchedFolder): Promise<FilePreviewResult[]> => [
    {
      sourcePath: `${folder.path}\\filo-v1.0.0-source.zip`,
      fileName: 'filo-v1.0.0-source.zip',
      kind: 'archive',
      sizeBytes: 3_980_420,
      matched: true,
      matchedRuleNames: ['Sort GitHub Downloads'],
      finalTargetPath: `${folder.path}\\Code\\github.com\\2026\\filo-v1.0.0-source.zip`,
      ruleResults: [],
      ignoredReason: null,
    },
    {
      sourcePath: `${folder.path}\\IMG_4821_iPhone16Pro.jpg`,
      fileName: 'IMG_4821_iPhone16Pro.jpg',
      kind: 'image',
      sizeBytes: 4_621_100,
      matched: true,
      matchedRuleNames: ['Archive EXIF Camera Photos'],
      finalTargetPath: `${folder.path}\\Photos\\2026\\Apple iPhone 16 Pro\\2026-12-12 - IMG_4821_iPhone16Pro.jpg`,
      ruleResults: [],
      ignoredReason: null,
    },
    {
      sourcePath: `${folder.path}\\Quarterly_Budget (1).xlsx`,
      fileName: 'Quarterly_Budget (1).xlsx',
      kind: 'spreadsheet',
      sizeBytes: 184_320,
      matched: true,
      matchedRuleNames: ['Quarantine SHA-256 Duplicates'],
      finalTargetPath: `${folder.path}\\Duplicates\\9f86d081\\Quarterly_Budget (1).xlsx`,
      ruleResults: [],
      ignoredReason: null,
    },
    {
      sourcePath: `${folder.path}\\NodeSetup_v22.msi`,
      fileName: 'NodeSetup_v22.msi',
      kind: 'installer',
      sizeBytes: 28_450_000,
      matched: true,
      matchedRuleNames: ['Recycle Untouched Installers (14d)'],
      finalTargetPath: null,
      ruleResults: [],
      ignoredReason: null,
    },
    {
      sourcePath: `${folder.path}\\Unfinished_Download.crdownload`,
      fileName: 'Unfinished_Download.crdownload',
      kind: 'other',
      sizeBytes: 12_800_000,
      matched: false,
      matchedRuleNames: [],
      finalTargetPath: null,
      ruleResults: [],
      ignoredReason: "Ignored temporary extension '.crdownload'",
    },
    {
      sourcePath: `${folder.path}\\Meeting_Notes.txt`,
      fileName: 'Meeting_Notes.txt',
      kind: 'document',
      sizeBytes: 4_210,
      matched: false,
      matchedRuleNames: [],
      finalTargetPath: null,
      ruleResults: [],
      ignoredReason: null,
    },
  ],
  testRuleOnFile: async (
    folderPath: string,
    filePath: string,
    rule: Rule
  ): Promise<FilePreviewResult> => {
    const fileName = filePath.split(/[/\\]/).pop() || filePath;
    return {
      sourcePath: filePath,
      fileName,
      kind: fileName.endsWith('.zip') ? 'archive' : fileName.endsWith('.jpg') ? 'image' : 'document',
      sizeBytes: 3_980_420,
      matched: true,
      matchedRuleNames: [rule.name],
      finalTargetPath: `${folderPath}\\Code\\github.com\\2026\\${fileName}`,
      ruleResults: [
        {
          ruleId: rule.id,
          ruleName: rule.name,
          matched: true,
          conditionResults: evalNodesPass(rule.conditions),
          plannedActions: [
            {
              actionType: rule.actions[0]?.type ?? 'sortIntoSubfolder',
              description: `Sort → Code\\github.com\\2026\\${fileName}`,
              sourcePath: filePath,
              targetPath: `${folderPath}\\Code\\github.com\\2026\\${fileName}`,
              warning: null,
            },
          ],
          stoppedAfter: true,
        },
      ],
      ignoredReason: null,
    };
  },
  listFolderSampleFiles: async (): Promise<string[]> => DEMO_SAMPLE_FILES,
  runFolderNow: async (folderId: string): Promise<RunSummary> => {
    const folder = demoConfig.folders.find((f) => f.id === folderId);
    return {
      folderId,
      folderName: folder?.name ?? 'Downloads',
      filesScanned: 12,
      filesMatched: 4,
      actionsExecuted: 4,
      errors: 0,
      entries: [],
    };
  },
  runAllNow: async (): Promise<RunSummary[]> =>
    Promise.all(demoConfig.folders.map((f) => demoApi.runFolderNow(f.id))),
  getActivity: async (): Promise<ActivityEntry[]> => [...demoActivity],
  undoActivity: async (id: string): Promise<ActivityEntry> => {
    const item = demoActivity.find((a) => a.id === id) ?? demoActivity[0];
    item.undone = true;
    item.status = 'undone';
    return item;
  },
  clearActivity: async (): Promise<void> => {
    demoActivity = [];
  },
  revealInExplorer: async (): Promise<void> => {},
  generateRulesFromText: async (
    _prompt: string,
    folderName: string | null,
    folderPath: string | null,
    _mode: 'auto' | 'offline' | 'ai',
    sampleFiles?: string[]
  ): Promise<GeneratedRulesResult> => {
    const root = folderPath || 'C:\\Users\\Alex\\Downloads';
    const picked = sampleFiles && sampleFiles.length > 0 ? sampleFiles : DEMO_SAMPLE_FILES.slice(1, 3);
    const rule: Rule = {
      id: 'gen-rule-invoices',
      name: 'Sort PDF Invoices (7d+)',
      enabled: true,
      color: 'indigo',
      matchMode: 'all',
      conditions: [
        {
          nodeType: 'condition',
          id: 'gen-c1',
          field: 'extension',
          operator: 'is',
          value: { text: 'pdf' },
          caseSensitive: false,
        },
        {
          nodeType: 'condition',
          id: 'gen-c2',
          field: 'name',
          operator: 'contains',
          value: { text: 'Invoice' },
          caseSensitive: false,
        },
        {
          nodeType: 'condition',
          id: 'gen-c3',
          field: 'dateAdded',
          operator: 'notInLast',
          value: { durationAmount: 7, durationUnit: 'days' },
          caseSensitive: false,
        },
      ],
      actions: [
        {
          type: 'sortIntoSubfolder',
          id: 'gen-a1',
          pattern: 'Documents\\Invoices\\{date_created:YYYY}',
          conflictPolicy: 'autoRename',
        },
      ],
    };

    return {
      rules: [rule],
      engineUsed: 'offline',
      explanation: `Generated rule from prompt + ${picked.length} analyzed sample file(s) in ${folderName ?? 'Downloads'}.`,
      warnings: [],
      verifications: [
        {
          ruleId: rule.id,
          sampleMatches: picked.length,
          sampleTotal: picked.length,
          sampleResults: picked.map((p) => {
            const name = p.split(/[/\\]/).pop() || p;
            return {
              fileName: name,
              path: p,
              matched: true,
              targetPath: `${root}\\Documents\\Invoices\\2026\\${name}`,
            };
          }),
          folderMatches: 4,
          folderScanned: 12,
          folderExamples: [
            {
              fileName: 'Invoice_2026_03.pdf',
              path: `${root}\\Invoice_2026_03.pdf`,
              matched: true,
              targetPath: `${root}\\Documents\\Invoices\\2026\\Invoice_2026_03.pdf`,
            },
          ],
        },
      ],
      sampleSummary: null,
    };
  },
  analyzeSampleFiles: async (
    _folderPath: string,
    filePaths: string[]
  ): Promise<SampleFilesSummary> => ({
    files: filePaths.map((fp) => {
      const fileName = fp.split(/[/\\]/).pop() || fp;
      const dot = fileName.lastIndexOf('.');
      const stem = dot > 0 ? fileName.slice(0, dot) : fileName;
      const extension = dot > 0 ? fileName.slice(dot + 1).toLowerCase() : '';
      return {
        path: fp,
        fileName,
        stem,
        extension,
        kind: extension === 'pdf' ? 'document' : extension === 'jpg' ? 'image' : 'archive',
        sizeBytes: 412_800,
        createdAt: new Date().toISOString(),
        modifiedAt: new Date().toISOString(),
        textPreview: null,
        metadataHints:
          extension === 'pdf' ? ['Author: Acme Billing', '3 pages'] : ['source: github.com'],
      };
    }),
    sharedExtensions: ['pdf'],
    sharedKind: 'document',
    commonTokens: ['invoice', '2026'],
  }),
  listAiModels: async (_ai: AiSettings): Promise<AiModelOption[]> => [],
  scanDirectoryRecommendations: async (
    folderPath: string,
    existingRules: Rule[]
  ): Promise<DirScanResult> => {
    const hasArchiveRule = existingRules.some((r) =>
      r.conditions.some((c) => c.nodeType === 'condition' && c.field === 'kind' && c.value.kind === 'archive')
    );
    return {
      summary: {
        folderPath,
        totalFiles: 28,
        totalDirs: 3,
        totalBytes: 486_500_000,
        truncated: false,
        kindCounts: [
          { kind: 'document', count: 10, bytes: 24_000_000 },
          { kind: 'image', count: 8, bytes: 32_000_000 },
          { kind: 'installer', count: 5, bytes: 310_000_000 },
          { kind: 'archive', count: 5, bytes: 120_500_000 },
        ],
        topExtensions: [
          { extension: 'pdf', count: 8, bytes: 21_000_000 },
          { extension: 'png', count: 8, bytes: 32_000_000 },
          { extension: 'exe', count: 5, bytes: 310_000_000 },
          { extension: 'zip', count: 5, bytes: 120_500_000 },
        ],
        topDomains: [{ domain: 'github.com', count: 4 }],
        recurringTokens: [{ token: 'invoice', count: 5 }],
      },
      recommendations: [
        {
          id: 'demo-rec-installers',
          title: 'Recycle Old Installers (7+ Days)',
          reason: 'Found 5 installers not opened in the last 7 days (295.6 MB)',
          category: 'Cleanup',
          source: 'heuristic',
          matchedCount: 5,
          matchedBytes: 310_000_000,
          sampleFiles: ['setup-v2.exe', 'node-installer.msi', 'chrome_setup.exe'],
          alreadyCovered: false,
          rule: {
            id: 'rec-rule-1',
            name: 'Recycle Old Installers (7+ Days)',
            enabled: true,
            color: 'rose',
            matchMode: 'all',
            conditions: [
              { nodeType: 'condition', id: 'c1', field: 'kind', operator: 'is', value: { kind: 'installer' }, caseSensitive: false },
              { nodeType: 'condition', id: 'c2', field: 'dateAccessed', operator: 'notInLast', value: { durationAmount: 7, durationUnit: 'days' }, caseSensitive: false },
            ],
            actions: [{ type: 'trash', id: 'a1' }],
          },
        },
        {
          id: 'demo-rec-archives',
          title: 'Group Archives',
          reason: 'Found 5 compressed archives (114.9 MB)',
          category: 'Archives',
          source: 'heuristic',
          matchedCount: 5,
          matchedBytes: 120_500_000,
          sampleFiles: ['release-bundle.zip', 'assets-pack.zip'],
          alreadyCovered: hasArchiveRule,
          rule: {
            id: 'rec-rule-2',
            name: 'Group Archives',
            enabled: true,
            color: 'violet',
            matchMode: 'all',
            conditions: [
              { nodeType: 'condition', id: 'c3', field: 'kind', operator: 'is', value: { kind: 'archive' }, caseSensitive: false },
            ],
            actions: [{ type: 'sortIntoSubfolder', id: 'a2', pattern: 'Archives', conflictPolicy: 'autoRename' }],
          },
        },
      ],
    };
  },
  recommendRulesWithAi: async (
    _folderPath: string,
    _summary: DirScanSummary,
    _existingRules: Rule[]
  ): Promise<RuleRecommendation[]> => [],
  pickFolder: async (): Promise<string | null> => null,
  pickFile: async (): Promise<string | null> => DEMO_SAMPLE_FILES[0],
  pickFiles: async (): Promise<string[]> => [],
  onActivity: async (): Promise<() => void> => () => {},
  onStatus: async (): Promise<() => void> => () => {},
};
