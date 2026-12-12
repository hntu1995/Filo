import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import type {
  ActivityEntry,
  AiModelOption,
  AiSettings,
  AppConfig,
  AppSettings,
  EngineStatus,
  FilePreviewResult,
  GeneratedRulesResult,
  Rule,
  RuleTemplate,
  RunSummary,
  SampleFilesSummary,
  SuggestedFolder,
  WatchedFolder,
} from './types';

export const api = {
  getConfig: () => invoke<AppConfig>('get_config'),
  saveConfig: (config: AppConfig) => invoke<AppConfig>('save_config', { config }),
  updateSettings: (settings: AppSettings) =>
    invoke<AppConfig>('update_settings', { settings }),
  setPaused: (paused: boolean) => invoke<EngineStatus>('set_paused', { paused }),
  getEngineStatus: () => invoke<EngineStatus>('get_engine_status'),
  getTemplates: () => invoke<RuleTemplate[]>('get_templates'),
  getDefaultFolders: () => invoke<SuggestedFolder[]>('get_default_folders'),
  exportRulesJson: () => invoke<string>('export_rules_json'),
  importRulesJson: (json: string) => invoke<AppConfig>('import_rules_json', { json }),
  previewFolder: (folder: WatchedFolder, limit?: number) =>
    invoke<FilePreviewResult[]>('preview_folder', { folder, limit }),
  testRuleOnFile: (folderPath: string, filePath: string, rule: Rule) =>
    invoke<FilePreviewResult>('test_rule_on_file', { folderPath, filePath, rule }),
  listFolderSampleFiles: (folderPath: string, limit?: number) =>
    invoke<string[]>('list_folder_sample_files', { folderPath, limit }),
  runFolderNow: (folderId: string) => invoke<RunSummary>('run_folder_now', { folderId }),
  runAllNow: () => invoke<RunSummary[]>('run_all_now'),
  getActivity: (limit?: number) => invoke<ActivityEntry[]>('get_activity', { limit }),
  undoActivity: (id: string) => invoke<ActivityEntry>('undo_activity', { id }),
  clearActivity: () => invoke<void>('clear_activity'),
  revealInExplorer: (path: string) => invoke<void>('reveal_in_explorer', { path }),
  generateRulesFromText: (
    prompt: string,
    folderName: string | null,
    folderPath: string | null,
    mode: 'auto' | 'offline' | 'ai',
    sampleFiles?: string[]
  ) =>
    invoke<GeneratedRulesResult>('generate_rules_from_text', {
      prompt,
      folderName,
      folderPath,
      sampleFiles: sampleFiles ?? [],
      mode,
    }),
  analyzeSampleFiles: (folderPath: string, filePaths: string[]) =>
    invoke<SampleFilesSummary>('analyze_sample_files', { folderPath, filePaths }),
  listAiModels: (ai: AiSettings) => invoke<AiModelOption[]>('list_ai_models', { ai }),

  pickFolder: async (title = 'Select Folder'): Promise<string | null> => {
    const selected = await open({ directory: true, multiple: false, title });
    return typeof selected === 'string' ? selected : null;
  },

  pickFile: async (title = 'Select File to Test'): Promise<string | null> => {
    const selected = await open({ directory: false, multiple: false, title });
    return typeof selected === 'string' ? selected : null;
  },

  pickFiles: async (title = 'Select Example Files'): Promise<string[]> => {
    const selected = await open({ directory: false, multiple: true, title });
    if (Array.isArray(selected)) return selected;
    return typeof selected === 'string' ? [selected] : [];
  },

  onActivity: (cb: (entry: ActivityEntry) => void): Promise<UnlistenFn> =>
    listen<ActivityEntry>('filo://activity', (ev) => cb(ev.payload)),

  onStatus: (cb: (status: EngineStatus) => void): Promise<UnlistenFn> =>
    listen<EngineStatus>('filo://status', (ev) => cb(ev.payload)),
};
