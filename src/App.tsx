import { useCallback, useEffect, useRef, useState } from 'react';
import type {
  AccentColor,
  ActivityEntry,
  AppConfig,
  AppLanguage,
  AppSettings,
  EngineStatus,
  Rule,
  RuleTemplate,
  SuggestedFolder,
  ThemePreset,
  WatchedFolder,
} from './types';
import { api } from './api';
import { I18nProvider, translateKey } from './i18n/I18nContext';
import { basename, cloneRuleWithNewIds, createBlankRule, uid } from './utils/ruleHelpers';
import { ActivityDrawer } from './components/ActivityDrawer';
import { FolderSidebar } from './components/FolderSidebar';
import { PreviewModal } from './components/PreviewModal';
import { RecommendationsModal } from './components/RecommendationsModal';
import { RuleEditor } from './components/RuleEditor';
import { RuleGeneratorModal } from './components/RuleGeneratorModal';
import { RuleList } from './components/RuleList';
import { SettingsModal } from './components/SettingsModal';
import { TopBar } from './components/TopBar';

export function App() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [templates, setTemplates] = useState<RuleTemplate[]>([]);
  const [suggestedFolders, setSuggestedFolders] = useState<SuggestedFolder[]>([]);
  const [activity, setActivity] = useState<ActivityEntry[]>([]);

  const [selectedFolderId, setSelectedFolderId] = useState<string | null>(null);
  const [selectedRuleId, setSelectedRuleId] = useState<string | null>(null);

  const [previewFolderId, setPreviewFolderId] = useState<string | null>(null);
  const [showGenerator, setShowGenerator] = useState(false);
  const [showRecommendations, setShowRecommendations] = useState(false);
  const [showActivity, setShowActivity] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [saveState, setSaveState] = useState<'saved' | 'saving' | 'error'>('saved');
  const [toast, setToast] = useState<string | null>(null);

  const saveTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const notify = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 3600);
  }, []);

  useEffect(() => {
    Promise.all([
      api.getConfig(),
      api.getEngineStatus(),
      api.getTemplates(),
      api.getDefaultFolders(),
      api.getActivity(200),
    ])
      .then(([cfg, st, tpls, defaults, act]) => {
        setConfig(cfg);
        setStatus(st);
        setTemplates(tpls);
        setSuggestedFolders(defaults);
        setActivity(act);
        if (cfg.folders.length > 0) {
          setSelectedFolderId(cfg.folders[0].id);
          if (cfg.folders[0].rules.length > 0) {
            setSelectedRuleId(cfg.folders[0].rules[0].id);
          }
        }
      })
      .catch((err) => notify(`Failed to load Filo config: ${err}`));

    let unlistenAct: (() => void) | undefined;
    let unlistenStatus: (() => void) | undefined;

    api.onActivity((entry) => {
      setActivity((prev) => [entry, ...prev.filter((p) => p.id !== entry.id)].slice(0, 200));
    }).then((fn) => {
      unlistenAct = fn;
    });

    api.onStatus((st) => {
      setStatus(st);
    }).then((fn) => {
      unlistenStatus = fn;
    });

    return () => {
      if (unlistenAct) unlistenAct();
      if (unlistenStatus) unlistenStatus();
    };
  }, [notify]);

  useEffect(() => {
    const theme = config?.settings.theme ?? 'midnight';
    const accent = config?.settings.accent ?? 'indigo';
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.accent = accent;
  }, [config?.settings.theme, config?.settings.accent]);

  const lang: AppLanguage = config?.settings.language ?? 'en';

  const persistConfig = useCallback(
    (next: AppConfig, immediate = false) => {
      setConfig(next);
      setSaveState('saving');
      if (saveTimerRef.current) window.clearTimeout(saveTimerRef.current);

      const commit = () => {
        api
          .saveConfig(next)
          .then(() => setSaveState('saved'))
          .catch((err) => {
            setSaveState('error');
            notify(
              translateKey(next.settings.language ?? 'en', 'toast.saveFailed', {
                err: String(err),
              })
            );
          });
      };

      if (immediate) {
        commit();
      } else {
        saveTimerRef.current = window.setTimeout(commit, 320);
      }
    },
    [notify]
  );

  if (!config) {
    return (
      <div className="app-shell">
        <div className="empty-state">{translateKey(lang, 'app.loading')}</div>
      </div>
    );
  }

  const selectedFolder =
    config.folders.find((f) => f.id === selectedFolderId) ?? null;
  const selectedRule =
    selectedFolder?.rules.find((r) => r.id === selectedRuleId) ?? null;
  const previewFolder =
    config.folders.find((f) => f.id === previewFolderId) ?? null;

  const updateFolder = (updated: WatchedFolder, immediate = false) => {
    persistConfig(
      {
        ...config,
        folders: config.folders.map((f) => (f.id === updated.id ? updated : f)),
      },
      immediate
    );
  };

  const addFolderByPath = (path: string, name?: string) => {
    const existing = config.folders.find(
      (f) => f.path.toLowerCase() === path.toLowerCase()
    );
    if (existing) {
      setSelectedFolderId(existing.id);
      setSelectedRuleId(existing.rules[0]?.id ?? null);
      notify(`"${existing.name}" is already watched`);
      return;
    }

    const folder: WatchedFolder = {
      id: uid(),
      name: name || basename(path),
      path,
      enabled: true,
      recursive: false,
      maxDepth: 2,
      rules: [],
    };
    persistConfig({ ...config, folders: [...config.folders, folder] }, true);
    setSelectedFolderId(folder.id);
    setSelectedRuleId(null);
    notify(translateKey(lang, 'toast.folderAdded', { name: folder.name }));
  };

  const handleAddFolderPicker = async () => {
    const picked = await api.pickFolder('Choose Folder to Watch');
    if (picked) {
      addFolderByPath(picked);
    }
  };

  const handleRemoveFolder = (id: string) => {
    const nextFolders = config.folders.filter((f) => f.id !== id);
    persistConfig({ ...config, folders: nextFolders }, true);
    if (selectedFolderId === id) {
      const fallback = nextFolders[0] ?? null;
      setSelectedFolderId(fallback?.id ?? null);
      setSelectedRuleId(fallback?.rules[0]?.id ?? null);
    }
  };

  const handleAddBlankRule = () => {
    if (!selectedFolder) return;
    const rule = createBlankRule(`Rule ${selectedFolder.rules.length + 1}`);
    updateFolder({ ...selectedFolder, rules: [...selectedFolder.rules, rule] }, true);
    setSelectedRuleId(rule.id);
  };

  const handleAddTemplateRule = (tpl: RuleTemplate) => {
    if (!selectedFolder) return;
    const rule = cloneRuleWithNewIds(tpl.rule, tpl.rule.name);
    updateFolder({ ...selectedFolder, rules: [...selectedFolder.rules, rule] }, true);
    setSelectedRuleId(rule.id);
    notify(translateKey(lang, 'toast.addedRule', { name: tpl.title }));
  };

  const handleDuplicateRule = (ruleId: string) => {
    if (!selectedFolder) return;
    const target = selectedFolder.rules.find((r) => r.id === ruleId);
    if (!target) return;
    const cloned = cloneRuleWithNewIds(target);
    const idx = selectedFolder.rules.findIndex((r) => r.id === ruleId);
    const nextRules = [...selectedFolder.rules];
    nextRules.splice(idx + 1, 0, cloned);
    updateFolder({ ...selectedFolder, rules: nextRules }, true);
    setSelectedRuleId(cloned.id);
  };

  const handleDeleteRule = (ruleId: string) => {
    if (!selectedFolder) return;
    const nextRules = selectedFolder.rules.filter((r) => r.id !== ruleId);
    updateFolder({ ...selectedFolder, rules: nextRules }, true);
    if (selectedRuleId === ruleId) {
      setSelectedRuleId(nextRules[0]?.id ?? null);
    }
  };

  const handleReorderRule = (fromIdx: number, toIdx: number) => {
    if (!selectedFolder || toIdx < 0 || toIdx >= selectedFolder.rules.length) return;
    const nextRules = [...selectedFolder.rules];
    const [moved] = nextRules.splice(fromIdx, 1);
    nextRules.splice(toIdx, 0, moved);
    updateFolder({ ...selectedFolder, rules: nextRules }, true);
  };

  const handleCopyRuleToFolder = (
    fromFolderId: string,
    ruleId: string,
    targetFolderId: string
  ) => {
    if (fromFolderId === targetFolderId) return;
    const srcFolder = config.folders.find((f) => f.id === fromFolderId);
    const targetFolder = config.folders.find((f) => f.id === targetFolderId);
    const srcRule = srcFolder?.rules.find((r) => r.id === ruleId);
    if (!srcFolder || !targetFolder || !srcRule) return;

    const cloned = cloneRuleWithNewIds(srcRule, srcRule.name);
    updateFolder({ ...targetFolder, rules: [...targetFolder.rules, cloned] }, true);
    notify(
      translateKey(lang, 'toast.copiedRule', {
        name: srcRule.name,
        folder: targetFolder.name,
      })
    );
  };

  const handleChangeRule = (updatedRule: Rule) => {
    if (!selectedFolder) return;
    updateFolder({
      ...selectedFolder,
      rules: selectedFolder.rules.map((r) =>
        r.id === updatedRule.id ? updatedRule : r
      ),
    });
  };

  const handleAcceptGeneratedRules = (generated: Rule[]) => {
    if (!selectedFolder || generated.length === 0) return;
    updateFolder(
      { ...selectedFolder, rules: [...selectedFolder.rules, ...generated] },
      true
    );
    setSelectedRuleId(generated[0].id);
    notify(translateKey(lang, 'toast.addedGenRules', { count: generated.length }));
  };

  const handleTogglePause = async () => {
    try {
      const nextPaused = !config.settings.paused;
      const st = await api.setPaused(nextPaused);
      setStatus(st);
      setConfig({ ...config, settings: { ...config.settings, paused: nextPaused } });
    } catch (err) {
      notify(`Failed to toggle pause: ${err}`);
    }
  };

  const handleRunFolderNow = async (folderId: string) => {
    try {
      const summary = await api.runFolderNow(folderId);
      notify(
        translateKey(lang, 'toast.folderRunSummary', {
          folder: summary.folderName,
          matched: summary.filesMatched,
          actions: summary.actionsExecuted,
        })
      );
      const act = await api.getActivity(200);
      setActivity(act);
    } catch (err) {
      notify(translateKey(lang, 'toast.folderRunFailed', { err: String(err) }));
    }
  };

  const handleRunAllNow = async () => {
    try {
      const summaries = await api.runAllNow();
      const matched = summaries.reduce((acc, s) => acc + s.filesMatched, 0);
      const actions = summaries.reduce((acc, s) => acc + s.actionsExecuted, 0);
      notify(
        translateKey(lang, 'toast.runAllSummary', {
          count: summaries.length,
          matched,
          actions,
        })
      );
      const act = await api.getActivity(200);
      setActivity(act);
    } catch (err) {
      notify(translateKey(lang, 'toast.runAllFailed', { err: String(err) }));
    }
  };

  const handleUndo = async (id: string) => {
    try {
      await api.undoActivity(id);
      const act = await api.getActivity(200);
      setActivity(act);
      notify(translateKey(lang, 'toast.actionReverted'));
    } catch (err) {
      notify(translateKey(lang, 'toast.undoFailed', { err: String(err) }));
    }
  };

  const handleSaveSettings = async (nextSettings: AppSettings) => {
    try {
      const updated = await api.updateSettings(nextSettings);
      setConfig(updated);
      notify(translateKey(nextSettings.language ?? lang, 'toast.settingsSaved'));
    } catch (err) {
      notify(translateKey(lang, 'toast.settingsSaveFailed', { err: String(err) }));
    }
  };

  const handleChangeTheme = (theme: ThemePreset) => {
    if (!config) return;
    persistConfig(
      { ...config, settings: { ...config.settings, theme } },
      true
    );
  };

  const handleChangeAccent = (accent: AccentColor) => {
    if (!config) return;
    persistConfig(
      { ...config, settings: { ...config.settings, accent } },
      true
    );
  };

  const handleChangeLanguage = (language: AppLanguage) => {
    if (!config) return;
    persistConfig(
      { ...config, settings: { ...config.settings, language } },
      true
    );
  };

  return (
    <I18nProvider language={lang}>
      <div className="app-shell">
        <TopBar
          status={status}
          paused={config.settings.paused}
          hasSelectedFolder={Boolean(selectedFolder)}
          activityCount={activity.length}
          saveState={saveState}
          theme={config.settings.theme ?? 'midnight'}
          accent={config.settings.accent ?? 'indigo'}
          language={lang}
          onChangeTheme={handleChangeTheme}
          onChangeAccent={handleChangeAccent}
          onChangeLanguage={handleChangeLanguage}
          onTogglePause={handleTogglePause}
        onRunAllNow={handleRunAllNow}
        onOpenGenerator={() => selectedFolder && setShowGenerator(true)}
        onOpenPreview={() => selectedFolder && setPreviewFolderId(selectedFolder.id)}
        onOpenActivity={() => setShowActivity(true)}
        onOpenSettings={() => setShowSettings(true)}
      />

      <div className="workspace">
        <FolderSidebar
          folders={config.folders}
          selectedFolderId={selectedFolderId}
          suggestedFolders={suggestedFolders}
          onSelectFolder={(id) => {
            setSelectedFolderId(id);
            const f = config.folders.find((item) => item.id === id);
            setSelectedRuleId(f?.rules[0]?.id ?? null);
          }}
          onAddFolderPicker={handleAddFolderPicker}
          onAddSuggestedFolder={(s) => addFolderByPath(s.path, s.name)}
          onToggleFolderEnabled={(id) => {
            const f = config.folders.find((item) => item.id === id);
            if (f) updateFolder({ ...f, enabled: !f.enabled }, true);
          }}
          onRunFolderNow={handleRunFolderNow}
          onPreviewFolder={(id) => setPreviewFolderId(id)}
          onRevealFolder={(path) => api.revealInExplorer(path)}
          onRemoveFolder={handleRemoveFolder}
          onCopyRuleToFolder={handleCopyRuleToFolder}
        />

        <RuleList
          folder={selectedFolder}
          selectedRuleId={selectedRuleId}
          templates={templates}
          onSelectRule={setSelectedRuleId}
          onUpdateFolder={(updated) => updateFolder(updated, true)}
          onAddBlankRule={handleAddBlankRule}
          onOpenGenerator={() => setShowGenerator(true)}
          onOpenRecommendations={() => setShowRecommendations(true)}
          onAddTemplateRule={handleAddTemplateRule}
          onDuplicateRule={handleDuplicateRule}
          onDeleteRule={handleDeleteRule}
          onReorderRule={handleReorderRule}
          onToggleRuleEnabled={(ruleId) => {
            if (!selectedFolder) return;
            updateFolder(
              {
                ...selectedFolder,
                rules: selectedFolder.rules.map((r) =>
                  r.id === ruleId ? { ...r, enabled: !r.enabled } : r
                ),
              },
              true
            );
          }}
        />

        <RuleEditor
          folder={selectedFolder}
          rule={selectedRule}
          onChangeRule={handleChangeRule}
        />
      </div>

      {showGenerator && selectedFolder && (
        <RuleGeneratorModal
          folder={selectedFolder}
          aiSettings={config.settings.ai ?? { provider: 'none', apiKey: '', baseUrl: '', model: '' }}
          onAcceptRules={handleAcceptGeneratedRules}
          onOpenSettings={() => setShowSettings(true)}
          onClose={() => setShowGenerator(false)}
        />
      )}

      {showRecommendations && (
        <RecommendationsModal
          initialFolder={selectedFolder}
          watchedFolders={config.folders}
          aiSettings={config.settings.ai ?? { provider: 'none', apiKey: '', baseUrl: '', model: '' }}
          onWatchFolder={(folderPath) => {
            const exists = config.folders.some(
              (f) => f.path.toLowerCase() === folderPath.toLowerCase()
            );
            if (!exists) {
              addFolderByPath(folderPath, basename(folderPath));
            }
          }}
          onAddRulesToFolder={(folderPath, newRules) => {
            if (!config || newRules.length === 0) return;
            const existing = config.folders.find(
              (f) => f.path.toLowerCase() === folderPath.toLowerCase()
            );
            if (existing) {
              const updated: WatchedFolder = {
                ...existing,
                rules: [...existing.rules, ...newRules],
              };
              updateFolder(updated, true);
              setSelectedFolderId(existing.id);
              setSelectedRuleId(newRules[0].id);
            } else {
              const created: WatchedFolder = {
                id: uid(),
                name: basename(folderPath),
                path: folderPath,
                enabled: true,
                recursive: false,
                maxDepth: 1,
                rules: newRules,
              };
              const next: AppConfig = {
                ...config,
                folders: [...config.folders, created],
              };
              persistConfig(next, true);
              setSelectedFolderId(created.id);
              setSelectedRuleId(newRules[0].id);
            }
            notify(translateKey(lang, 'rec.addedToast', { count: newRules.length }));
          }}
          onClose={() => setShowRecommendations(false)}
        />
      )}

      {previewFolder && (
        <PreviewModal
          folder={previewFolder}
          onClose={() => setPreviewFolderId(null)}
          onRunNow={handleRunFolderNow}
        />
      )}

      {showActivity && (
        <ActivityDrawer
          entries={activity}
          onClose={() => setShowActivity(false)}
          onUndo={handleUndo}
          onClear={async () => {
            await api.clearActivity();
            setActivity([]);
          }}
          onReveal={(path) => api.revealInExplorer(path)}
        />
      )}

      {showSettings && (
        <SettingsModal
          settings={config.settings}
          onSave={handleSaveSettings}
          onExportJson={api.exportRulesJson}
          onImportJson={async (json) => {
            const imported = await api.importRulesJson(json);
            setConfig(imported);
            setSelectedFolderId(imported.folders[0]?.id ?? null);
            setSelectedRuleId(imported.folders[0]?.rules[0]?.id ?? null);
            notify(translateKey(imported.settings.language ?? lang, 'toast.imported'));
          }}
          onClose={() => setShowSettings(false)}
        />
      )}

        {toast && <div className="toast">{toast}</div>}
      </div>
    </I18nProvider>
  );
}

export default App;
