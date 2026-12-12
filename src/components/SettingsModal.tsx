import { useCallback, useEffect, useState } from 'react';
import { Check, Download, RefreshCw, Upload, X } from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type {
  AccentColor,
  AiModelOption,
  AiProvider,
  AiSettings,
  AppLanguage,
  AppSettings,
  ThemePreset,
} from '../types';
import { api } from '../api';
import { ACCENT_COLORS, THEME_PRESETS } from '../utils/themes';

interface SettingsModalProps {
  settings: AppSettings;
  onSave: (settings: AppSettings) => void;
  onExportJson: () => Promise<string>;
  onImportJson: (json: string) => Promise<void>;
  onClose: () => void;
}

export function SettingsModal({
  settings,
  onSave,
  onExportJson,
  onImportJson,
  onClose,
}: SettingsModalProps) {
  const { t, themeLabel, accentLabel } = useI18n();
  const [draft, setDraft] = useState<AppSettings>({
    ...settings,
    ai: settings.ai ?? { provider: 'none', apiKey: '', baseUrl: '', model: '' },
    theme: settings.theme ?? 'midnight',
    accent: settings.accent ?? 'indigo',
    language: settings.language ?? 'en',
    enablePdfOcr: settings.enablePdfOcr ?? true,
    pdfOcrMaxPages: settings.pdfOcrMaxPages ?? 3,
  });
  const [ignoredExtText, setIgnoredExtText] = useState(
    settings.ignoredExtensions.join(', ')
  );
  const [importText, setImportText] = useState('');
  const [showImport, setShowImport] = useState(false);
  const [availableModels, setAvailableModels] = useState<AiModelOption[]>([]);
  const [loadingModels, setLoadingModels] = useState(false);
  const [modelsError, setModelsError] = useState<string | null>(null);

  const loadModels = useCallback(async (aiDraft: AiSettings) => {
    if (aiDraft.provider === 'none') {
      setAvailableModels([]);
      setModelsError(null);
      return;
    }
    if (
      (aiDraft.provider === 'gemini' || aiDraft.provider === 'openAiCompatible') &&
      !aiDraft.apiKey.trim()
    ) {
      setAvailableModels([]);
      setModelsError(null);
      return;
    }
    setLoadingModels(true);
    setModelsError(null);
    try {
      const list = await api.listAiModels(aiDraft);
      setAvailableModels(list);
      if (list.length > 0) {
        setDraft((prev) => {
          const cur = prev.ai.model.trim();
          const shouldAutoPick =
            !cur ||
            cur === 'gemini-2.5-flash' ||
            (prev.ai.provider === aiDraft.provider && !list.some((m) => m.id === cur));
          if (!shouldAutoPick) return prev;
          return { ...prev, ai: { ...prev.ai, model: list[0].id } };
        });
      }
    } catch (err) {
      setAvailableModels([]);
      setModelsError(String(err));
    } finally {
      setLoadingModels(false);
    }
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      loadModels(draft.ai);
    }, 450);
    return () => window.clearTimeout(timer);
    // Intentionally omit draft.ai.model to avoid refetching when selecting a model
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft.ai.provider, draft.ai.apiKey, draft.ai.baseUrl, loadModels]);

  const handleSave = () => {
    const parsedExts = ignoredExtText
      .split(',')
      .map((s) => s.trim().replace(/^\./, '').toLowerCase())
      .filter(Boolean);
    onSave({ ...draft, ignoredExtensions: parsedExts });
    onClose();
  };

  const handleDownloadExport = async () => {
    const json = await onExportJson();
    const blob = new Blob([json], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'filo-rules-backup.json';
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div className="overlay" onClick={onClose}>
      <div className="modal" style={{ width: 'min(620px, 92vw)' }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <strong style={{ fontSize: 15 }}>{t('settings.title')}</strong>
          <button className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <div className="form-field">
            <span className="form-label">{t('settings.languageSection')}</span>
            <div style={{ display: 'flex', gap: 8 }}>
              <button
                type="button"
                className={`btn btn-sm ${(draft.language ?? 'en') === 'en' ? 'btn-primary' : ''}`}
                onClick={() => setDraft({ ...draft, language: 'en' as AppLanguage })}
              >
                English
              </button>
              <button
                type="button"
                className={`btn btn-sm ${(draft.language ?? 'en') === 'vi' ? 'btn-primary' : ''}`}
                onClick={() => setDraft({ ...draft, language: 'vi' as AppLanguage })}
              >
                Tiếng Việt
              </button>
            </div>
          </div>

          <div className="form-grid">
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={draft.closeToTray}
                onChange={(e) => setDraft({ ...draft, closeToTray: e.target.checked })}
              />
              <span>{t('settings.minimizeToTray')}</span>
            </label>

            <label style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={draft.startWithWindows}
                onChange={(e) =>
                  setDraft({ ...draft, startWithWindows: e.target.checked })
                }
              />
              <span>{t('settings.startWithWindows')}</span>
            </label>
          </div>

          <div className="form-grid">
            <div className="form-field">
              <span className="form-label">{t('settings.sweepInterval')}</span>
              <input
                type="number"
                min={15}
                className="input"
                value={draft.sweepIntervalSecs}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    sweepIntervalSecs: Math.max(15, Number(e.target.value) || 60),
                  })
                }
              />
            </div>

            <div className="form-field">
              <span className="form-label">{t('settings.stabilityDelay')}</span>
              <input
                type="number"
                min={300}
                step={100}
                className="input"
                value={draft.stabilityDelayMs}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    stabilityDelayMs: Math.max(300, Number(e.target.value) || 1500),
                  })
                }
              />
            </div>
          </div>

          <div className="form-field">
            <span className="form-label">{t('settings.ignoredExt')}</span>
            <input
              type="text"
              className="input mono"
              value={ignoredExtText}
              onChange={(e) => setIgnoredExtText(e.target.value)}
            />
          </div>

          <div
            style={{
              borderTop: '1px solid var(--border)',
              paddingTop: 12,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <span className="form-label">{t('settings.pdfOcrSection')}</span>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={draft.enablePdfOcr ?? true}
                onChange={(e) =>
                  setDraft({ ...draft, enablePdfOcr: e.target.checked })
                }
              />
              <span>{t('settings.pdfOcrEnable')}</span>
            </label>
            <div className="form-grid">
              <div className="form-field">
                <span className="form-label">{t('settings.pdfOcrMaxPages')}</span>
                <input
                  type="number"
                  min={1}
                  max={20}
                  className="input"
                  disabled={!(draft.enablePdfOcr ?? true)}
                  value={draft.pdfOcrMaxPages ?? 3}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      pdfOcrMaxPages: Math.min(20, Math.max(1, Number(e.target.value) || 3)),
                    })
                  }
                />
              </div>
              <div className="form-field">
                <span className="form-label">{t('settings.maxScanMb')}</span>
                <input
                  type="number"
                  min={1}
                  max={200}
                  className="input"
                  value={Math.max(1, Math.round(draft.maxContentScanBytes / (1024 * 1024)))}
                  onChange={(e) => {
                    const mb = Math.min(200, Math.max(1, Number(e.target.value) || 5));
                    setDraft({ ...draft, maxContentScanBytes: mb * 1024 * 1024 });
                  }}
                />
              </div>
            </div>
            <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
              {t('settings.pdfOcrHint')}
            </div>
          </div>

          <div
            style={{
              borderTop: '1px solid var(--border)',
              paddingTop: 12,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div className="form-field">
              <span className="form-label">{t('settings.appearance')}</span>
            </div>
            <div className="form-grid">
              <div className="form-field">
                <span className="form-label">{t('topbar.theme')}</span>
                <div className="theme-grid">
                  {THEME_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      className={`theme-tile ${
                        (draft.theme ?? 'midnight') === preset.id ? 'active' : ''
                      }`}
                      onClick={() =>
                        setDraft({ ...draft, theme: preset.id as ThemePreset })
                      }
                    >
                      <span
                        className="theme-preview-chip"
                        style={{
                          background: `linear-gradient(135deg, ${preset.canvas} 50%, ${preset.card} 50%)`,
                        }}
                      />
                      <span>{themeLabel(preset.id, preset.label)}</span>
                    </button>
                  ))}
                </div>
              </div>
              <div className="form-field">
                <span className="form-label">{t('topbar.accentColor')}</span>
                <div className="swatch-row" style={{ paddingTop: 4 }}>
                  {ACCENT_COLORS.map((color) => {
                    const active = (draft.accent ?? 'indigo') === color.id;
                    return (
                      <button
                        key={color.id}
                        type="button"
                        className={`swatch-dot ${active ? 'active' : ''}`}
                        style={{ backgroundColor: color.hex }}
                        title={accentLabel(color.id, color.label)}
                        onClick={() =>
                          setDraft({ ...draft, accent: color.id as AccentColor })
                        }
                      >
                        {active && <Check size={12} color="#ffffff" strokeWidth={3} />}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>
          </div>

          <div
            style={{
              borderTop: '1px solid var(--border)',
              paddingTop: 12,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <span className="form-label">{t('settings.aiSection')}</span>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              {t('settings.aiDesc')}
            </div>
            <div className="form-grid">
              <div className="form-field">
                <span className="form-label">{t('settings.provider')}</span>
                <select
                  className="select"
                  value={draft.ai.provider}
                  onChange={(e) => {
                    const provider = e.target.value as AiProvider;
                    const defaultModel =
                      provider === 'gemini'
                        ? 'gemini-3.5-flash-lite'
                        : provider === 'openAiCompatible'
                          ? 'gpt-4o-mini'
                          : provider === 'ollama'
                            ? 'llama3.2'
                            : '';
                    const defaultBase =
                      provider === 'openAiCompatible'
                        ? 'https://api.openai.com/v1'
                        : provider === 'ollama'
                          ? 'http://localhost:11434'
                          : '';
                    const knownDefaultModels = new Set([
                      '',
                      'gemini-2.5-flash',
                      'gemini-3.5-flash-lite',
                      'gpt-4o-mini',
                      'llama3.2',
                    ]);
                    const knownDefaultBases = new Set([
                      '',
                      'https://api.openai.com/v1',
                      'http://localhost:11434',
                    ]);
                    setDraft({
                      ...draft,
                      ai: {
                        ...draft.ai,
                        provider,
                        model: knownDefaultModels.has(draft.ai.model)
                          ? defaultModel
                          : draft.ai.model,
                        baseUrl: knownDefaultBases.has(draft.ai.baseUrl)
                          ? defaultBase
                          : draft.ai.baseUrl,
                      },
                    });
                  }}
                >
                  <option value="none">{t('settings.providerNone')}</option>
                  <option value="gemini">{t('settings.providerGemini')}</option>
                  <option value="openAiCompatible">{t('settings.providerOpenAi')}</option>
                  <option value="ollama">{t('settings.providerOllama')}</option>
                </select>
              </div>

              {draft.ai.provider !== 'none' && (
                <div className="form-field">
                  <span className="form-label">
                    {t('settings.model')}{' '}
                    {loadingModels
                      ? t('settings.loading')
                      : availableModels.length > 0
                        ? t('settings.availableCount', { count: availableModels.length })
                        : ''}
                  </span>
                  <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                    {availableModels.length > 0 ? (
                      <select
                        className="select mono"
                        style={{ flex: 1, minWidth: 0 }}
                        value={draft.ai.model}
                        onChange={(e) =>
                          setDraft({ ...draft, ai: { ...draft.ai, model: e.target.value } })
                        }
                      >
                        {draft.ai.model &&
                          !availableModels.some((m) => m.id === draft.ai.model) && (
                            <option value={draft.ai.model}>{draft.ai.model}</option>
                          )}
                        {availableModels.map((m) => (
                          <option key={m.id} value={m.id}>
                            {m.displayName !== m.id ? `${m.displayName} (${m.id})` : m.id}
                          </option>
                        ))}
                      </select>
                    ) : (
                      <input
                        type="text"
                        className="input mono"
                        style={{ flex: 1, minWidth: 0 }}
                        placeholder={
                          draft.ai.provider === 'gemini'
                            ? 'gemini-3.5-flash-lite'
                            : draft.ai.provider === 'ollama'
                              ? 'llama3.2'
                              : 'gpt-4o-mini'
                        }
                        value={draft.ai.model}
                        onChange={(e) =>
                          setDraft({ ...draft, ai: { ...draft.ai, model: e.target.value } })
                        }
                      />
                    )}
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={loadingModels}
                      onClick={() => loadModels(draft.ai)}
                      title={t('settings.loadModelsTitle')}
                    >
                      <RefreshCw size={13} />
                    </button>
                  </div>
                  {modelsError && (
                    <span style={{ fontSize: 11.5, color: '#fda4af' }}>{modelsError}</span>
                  )}
                  {draft.ai.provider === 'gemini' && (
                    <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                      {t('settings.geminiHint')}
                    </span>
                  )}
                </div>
              )}
            </div>

            {(draft.ai.provider === 'gemini' || draft.ai.provider === 'openAiCompatible') && (
              <div className="form-field">
                <span className="form-label">{t('settings.apiKey')}</span>
                <input
                  type="password"
                  className="input mono"
                  placeholder={t('settings.apiKeyPlaceholder')}
                  value={draft.ai.apiKey}
                  onChange={(e) =>
                    setDraft({ ...draft, ai: { ...draft.ai, apiKey: e.target.value } })
                  }
                />
              </div>
            )}

            {(draft.ai.provider === 'openAiCompatible' || draft.ai.provider === 'ollama') && (
              <div className="form-field">
                <span className="form-label">{t('settings.baseUrl')}</span>
                <input
                  type="text"
                  className="input mono"
                  placeholder={
                    draft.ai.provider === 'ollama'
                      ? 'http://localhost:11434'
                      : 'https://api.openai.com/v1'
                  }
                  value={draft.ai.baseUrl}
                  onChange={(e) =>
                    setDraft({ ...draft, ai: { ...draft.ai, baseUrl: e.target.value } })
                  }
                />
              </div>
            )}
          </div>

          <div
            style={{
              borderTop: '1px solid var(--border)',
              paddingTop: 12,
              display: 'flex',
              flexDirection: 'column',
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
              <span className="form-label">{t('settings.backupSection')}</span>
              <div style={{ display: 'flex', gap: 8 }}>
                <button className="btn btn-sm" onClick={handleDownloadExport}>
                  <Download size={13} />
                  {t('settings.exportJson')}
                </button>
                <button className="btn btn-sm" onClick={() => setShowImport((v) => !v)}>
                  <Upload size={13} />
                  {t('settings.importJson')}
                </button>
              </div>
            </div>

            {showImport && (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <textarea
                  rows={5}
                  className="input mono"
                  placeholder={t('settings.importPlaceholder')}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                />
                <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                  <button
                    className="btn btn-primary btn-sm"
                    disabled={!importText.trim()}
                    onClick={async () => {
                      await onImportJson(importText);
                      onClose();
                    }}
                  >
                    {t('settings.applyImport')}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>

        <div className="modal-footer">
          <button className="btn" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button className="btn btn-primary" onClick={handleSave}>
            {t('settings.save')}
          </button>
        </div>
      </div>
    </div>
  );
}
