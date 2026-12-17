import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { demoApi } from './demoApi';
import type {
  ActivityEntry,
  AiModelOption,
  AiSettings,
  AppConfig,
  AppSettings,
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

const isTauriRuntime = () =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const api = {
  getConfig: () =>
    isTauriRuntime() ? invoke<AppConfig>('get_config') : demoApi.getConfig(),
  saveConfig: (config: AppConfig) =>
    isTauriRuntime() ? invoke<AppConfig>('save_config', { config }) : demoApi.saveConfig(config),
  updateSettings: (settings: AppSettings) =>
    isTauriRuntime()
      ? invoke<AppConfig>('update_settings', { settings })
      : demoApi.updateSettings(settings),
  setPaused: (paused: boolean) =>
    isTauriRuntime() ? invoke<EngineStatus>('set_paused', { paused }) : demoApi.setPaused(paused),
  getEngineStatus: () =>
    isTauriRuntime() ? invoke<EngineStatus>('get_engine_status') : demoApi.getEngineStatus(),
  getTemplates: () =>
    isTauriRuntime() ? invoke<RuleTemplate[]>('get_templates') : demoApi.getTemplates(),
  getDefaultFolders: () =>
    isTauriRuntime() ? invoke<SuggestedFolder[]>('get_default_folders') : demoApi.getDefaultFolders(),
  exportRulesJson: () =>
    isTauriRuntime() ? invoke<string>('export_rules_json') : demoApi.exportRulesJson(),
  importRulesJson: (json: string) =>
    isTauriRuntime() ? invoke<AppConfig>('import_rules_json', { json }) : demoApi.importRulesJson(json),
  previewFolder: (folder: WatchedFolder, limit?: number) =>
    isTauriRuntime()
      ? invoke<FilePreviewResult[]>('preview_folder', { folder, limit })
      : demoApi.previewFolder(folder),
  testRuleOnFile: (folderPath: string, filePath: string, rule: Rule) =>
    isTauriRuntime()
      ? invoke<FilePreviewResult>('test_rule_on_file', { folderPath, filePath, rule })
      : demoApi.testRuleOnFile(folderPath, filePath, rule),
  listFolderSampleFiles: (folderPath: string, limit?: number) =>
    isTauriRuntime()
      ? invoke<string[]>('list_folder_sample_files', { folderPath, limit })
      : demoApi.listFolderSampleFiles(),
  runFolderNow: (folderId: string) =>
    isTauriRuntime() ? invoke<RunSummary>('run_folder_now', { folderId }) : demoApi.runFolderNow(folderId),
  runAllNow: () =>
    isTauriRuntime() ? invoke<RunSummary[]>('run_all_now') : demoApi.runAllNow(),
  getActivity: (limit?: number) =>
    isTauriRuntime() ? invoke<ActivityEntry[]>('get_activity', { limit }) : demoApi.getActivity(),
  undoActivity: (id: string) =>
    isTauriRuntime() ? invoke<ActivityEntry>('undo_activity', { id }) : demoApi.undoActivity(id),
  clearActivity: () =>
    isTauriRuntime() ? invoke<void>('clear_activity') : demoApi.clearActivity(),
  revealInExplorer: (path: string) =>
    isTauriRuntime() ? invoke<void>('reveal_in_explorer', { path }) : demoApi.revealInExplorer(),
  generateRulesFromText: (
    prompt: string,
    folderName: string | null,
    folderPath: string | null,
    mode: 'auto' | 'offline' | 'ai',
    sampleFiles?: string[]
  ) =>
    isTauriRuntime()
      ? invoke<GeneratedRulesResult>('generate_rules_from_text', {
          prompt,
          folderName,
          folderPath,
          sampleFiles: sampleFiles ?? [],
          mode,
        })
      : demoApi.generateRulesFromText(prompt, folderName, folderPath, mode, sampleFiles),
  analyzeSampleFiles: (folderPath: string, filePaths: string[]) =>
    isTauriRuntime()
      ? invoke<SampleFilesSummary>('analyze_sample_files', { folderPath, filePaths })
      : demoApi.analyzeSampleFiles(folderPath, filePaths),
  listAiModels: (ai: AiSettings) =>
    isTauriRuntime() ? invoke<AiModelOption[]>('list_ai_models', { ai }) : demoApi.listAiModels(ai),
  scanDirectoryRecommendations: (
    folderPath: string,
    recursive: boolean,
    maxDepth: number | undefined,
    existingRules: Rule[]
  ) =>
    isTauriRuntime()
      ? invoke<DirScanResult>('scan_directory_recommendations', {
          folderPath,
          recursive,
          maxDepth: maxDepth ?? null,
          existingRules,
        })
      : demoApi.scanDirectoryRecommendations(folderPath, existingRules),
  recommendRulesWithAi: (
    folderPath: string,
    summary: DirScanSummary,
    existingRules: Rule[]
  ) =>
    isTauriRuntime()
      ? invoke<RuleRecommendation[]>('recommend_rules_with_ai', {
          folderPath,
          summary,
          existingRules,
        })
      : demoApi.recommendRulesWithAi(folderPath, summary, existingRules),

  pickFolder: async (title = 'Select Folder'): Promise<string | null> => {
    if (!isTauriRuntime()) return demoApi.pickFolder();
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === 'string' ? selected : null;
  },

  pickFile: async (title = 'Select File to Test'): Promise<string | null> => {
    if (!isTauriRuntime()) return demoApi.pickFile();
    const selected = await open({ directory: false, multiple: false, title });
    return typeof selected === 'string' ? selected : null;
  },

  pickFiles: async (title = 'Select Example Files'): Promise<string[]> => {
    if (!isTauriRuntime()) return demoApi.pickFiles();
    const selected = await open({ directory: false, multiple: true, title });
    if (Array.isArray(selected)) return selected;
    return typeof selected === 'string' ? [selected] : [];
  },

  onActivity: (cb: (entry: ActivityEntry) => void): Promise<UnlistenFn> =>
    isTauriRuntime()
      ? listen<ActivityEntry>('filo://activity', (ev) => cb(ev.payload))
      : demoApi.onActivity(),

  onStatus: (cb: (status: EngineStatus) => void): Promise<UnlistenFn> =>
    isTauriRuntime()
      ? listen<EngineStatus>('filo://status', (ev) => cb(ev.payload))
      : demoApi.onStatus(),
};
