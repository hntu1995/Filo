import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  CheckCircle2,
  Cpu,
  FileSearch,
  FolderOpen,
  Search,
  Settings,
  Sparkles,
  Wand2,
  X,
  XCircle,
} from 'lucide-react';
import type {
  AiSettings,
  ConditionNode,
  GeneratedRulesResult,
  GeneratedRuleVerification,
  Rule,
  SampleFilesSummary,
  WatchedFolder,
} from '../types';
import { api } from '../api';
import { useI18n } from '../i18n/I18nContext';
import { GENERAL_PROMPTS_VI, SAMPLE_PROMPTS_VI } from '../i18n/translations';
import { basename, formatBytes } from '../utils/ruleHelpers';

interface RuleGeneratorModalProps {
  folder: WatchedFolder;
  aiSettings: AiSettings;
  onAcceptRules: (rules: Rule[]) => void;
  onOpenSettings: () => void;
  onClose: () => void;
}

const GENERAL_PROMPTS: { label: string; prompt: string }[] = [
  {
    label: 'PDF invoices older than 7d',
    prompt: 'Move PDF invoices older than 7 days to Documents/Invoices',
  },
  {
    label: 'Recycle old installers',
    prompt: 'Trash .exe and .msi installers not modified in 14 days',
  },
  {
    label: 'Date-stamp screenshots',
    prompt: 'Rename screenshots with date prefix and sort into Screenshots by year',
  },
  {
    label: 'Sort photos by Year/Month',
    prompt: 'Sort images by year and month',
  },
];

const SAMPLE_PROMPTS: { label: string; prompt: string }[] = [
  {
    label: 'Move files like these to a subfolder',
    prompt: 'Move files like these into a clean subfolder',
  },
  {
    label: 'Sort like these by Year & Month',
    prompt: 'Organize files like these by year and month',
  },
  {
    label: 'Date prefix + sort by Year',
    prompt: 'Rename files like these with date prefix and sort by year',
  },
  {
    label: 'Recycle similar files after 14d',
    prompt: 'Move files like these older than 14 days to Recycle Bin',
  },
];

export function RuleGeneratorModal({
  folder,
  aiSettings,
  onAcceptRules,
  onOpenSettings,
  onClose,
}: RuleGeneratorModalProps) {
  const { t, lang, summarizeActionLocalized } = useI18n();
  const [step, setStep] = useState<1 | 2 | 3>(1);

  // Step 1: sample selection & analysis
  const [folderFiles, setFolderFiles] = useState<string[]>([]);
  const [fileSearch, setFileSearch] = useState('');
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [sampleSummary, setSampleSummary] = useState<SampleFilesSummary | null>(null);
  const [analyzingSamples, setAnalyzingSamples] = useState(false);

  // Step 2: prompt & engine
  const [prompt, setPrompt] = useState('');
  const [mode, setMode] = useState<'auto' | 'offline' | 'ai'>('auto');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Step 3: verification & confirmation
  const [result, setResult] = useState<GeneratedRulesResult | null>(null);
  const [selectedRuleIndices, setSelectedRuleIndices] = useState<Set<number>>(new Set());
  const [expandedVerifIdx, setExpandedVerifIdx] = useState<number | null>(0);

  const aiConfigured =
    aiSettings.provider === 'ollama' ||
    ((aiSettings.provider === 'gemini' || aiSettings.provider === 'openAiCompatible') &&
      aiSettings.apiKey.trim().length > 0);

  const aiLabel =
    aiSettings.provider === 'gemini'
      ? `Gemini (${aiSettings.model || 'gemini-3.5-flash-lite'})`
      : aiSettings.provider === 'openAiCompatible'
        ? `OpenAI (${aiSettings.model || 'gpt-4o-mini'})`
        : aiSettings.provider === 'ollama'
          ? `Ollama (${aiSettings.model || 'llama3.2'})`
          : 'AI (Not configured)';

  useEffect(() => {
    api
      .listFolderSampleFiles(folder.path, 80)
      .then((list) => setFolderFiles(list))
      .catch(() => setFolderFiles([]));
  }, [folder.path]);

  useEffect(() => {
    if (selectedPaths.length === 0) {
      setSampleSummary(null);
      setAnalyzingSamples(false);
      return;
    }
    let cancelled = false;
    setAnalyzingSamples(true);
    const timer = window.setTimeout(() => {
      api
        .analyzeSampleFiles(folder.path, selectedPaths)
        .then((summary) => {
          if (!cancelled) setSampleSummary(summary);
        })
        .catch(() => {
          if (!cancelled) setSampleSummary(null);
        })
        .finally(() => {
          if (!cancelled) setAnalyzingSamples(false);
        });
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [folder.path, selectedPaths]);

  const toggleSamplePath = (path: string) => {
    setSelectedPaths((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path]
    );
  };

  const handleBrowseFiles = async () => {
    const picked = await api.pickFiles('Select Example File(s) to Organize');
    if (picked.length > 0) {
      setSelectedPaths((prev) => {
        const set = new Set(prev);
        for (const p of picked) set.add(p);
        return Array.from(set);
      });
    }
  };

  const handleGenerate = async (overridePrompt?: string) => {
    const text = (overridePrompt ?? prompt).trim();
    if (!text) return;
    setLoading(true);
    setError(null);
    try {
      const res = await api.generateRulesFromText(
        text,
        folder.name,
        folder.path,
        mode,
        selectedPaths
      );
      setResult(res);
      setSelectedRuleIndices(new Set(res.rules.map((_, idx) => idx)));
      setExpandedVerifIdx(0);
      setStep(3);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  const toggleRuleIndex = (idx: number) => {
    setSelectedRuleIndices((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  };

  const selectedRules = result
    ? result.rules.filter((_, idx) => selectedRuleIndices.has(idx))
    : [];

  const filteredFolderFiles = folderFiles.filter((p) =>
    basename(p).toLowerCase().includes(fileSearch.trim().toLowerCase())
  );

  const promptChips =
    selectedPaths.length > 0
      ? lang === 'vi'
        ? SAMPLE_PROMPTS_VI
        : SAMPLE_PROMPTS
      : lang === 'vi'
        ? GENERAL_PROMPTS_VI
        : GENERAL_PROMPTS;

  return (
    <div className="overlay" onClick={onClose}>
      <div
        className="modal"
        style={{ width: 'min(820px, 94vw)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <div className="brand-mark" style={{ width: 28, height: 28 }}>
              <Wand2 size={15} />
            </div>
            <div>
              <div style={{ fontWeight: 700, fontSize: 15 }}>
                {t('gen.title', { folder: folder.name })}
              </div>
              <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                {t('gen.subtitle')}
              </div>
            </div>
          </div>
          <button className="icon-btn" onClick={onClose}>
            <X size={16} />
          </button>
        </div>

        {/* 3-Step Indicator */}
        <div className="wizard-stepper">
          <button
            type="button"
            className={`wizard-step ${step === 1 ? 'active' : 'done'}`}
            onClick={() => setStep(1)}
          >
            <span className="wizard-step-num">1</span>
            <span>{t('gen.step1').replace(/^\d+\.\s*/, '')}</span>
            {selectedPaths.length > 0 && (
              <span className="badge badge-accent">{selectedPaths.length}</span>
            )}
          </button>
          <span className="wizard-sep">→</span>
          <button
            type="button"
            className={`wizard-step ${step === 2 ? 'active' : step > 2 ? 'done' : ''}`}
            onClick={() => setStep(2)}
          >
            <span className="wizard-step-num">2</span>
            <span>{t('gen.step2').replace(/^\d+\.\s*/, '')}</span>
          </button>
          <span className="wizard-sep">→</span>
          <button
            type="button"
            className={`wizard-step ${step === 3 ? 'active' : ''}`}
            disabled={!result}
            onClick={() => result && setStep(3)}
          >
            <span className="wizard-step-num">3</span>
            <span>{t('gen.step3').replace(/^\d+\.\s*/, '')}</span>
          </button>
        </div>

        <div className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 13 }}>
          {step === 1 && (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  flexWrap: 'wrap',
                }}
              >
                <div style={{ position: 'relative', flex: '1 1 240px' }}>
                  <Search
                    size={13}
                    style={{
                      position: 'absolute',
                      left: 9,
                      top: '50%',
                      transform: 'translateY(-50%)',
                      color: 'var(--text-muted)',
                    }}
                  />
                  <input
                    type="text"
                    className="input input-sm"
                    style={{ width: '100%', paddingLeft: 28 }}
                    placeholder={t('gen.filterPlaceholder', { folder: folder.name })}
                    value={fileSearch}
                    onChange={(e) => setFileSearch(e.target.value)}
                  />
                </div>
                <button type="button" className="btn btn-sm" onClick={handleBrowseFiles}>
                  <FolderOpen size={13} />
                  {t('gen.browseOther')}
                </button>
              </div>

              <div className="sample-picker-list">
                {filteredFolderFiles.length === 0 ? (
                  <div style={{ padding: 18, textAlign: 'center', color: 'var(--text-muted)' }}>
                    {folderFiles.length === 0
                      ? t('gen.noTopLevel', { folder: folder.name })
                      : t('gen.noFilterMatch')}
                  </div>
                ) : (
                  filteredFolderFiles.map((fp) => {
                    const checked = selectedPaths.includes(fp);
                    return (
                      <label
                        key={fp}
                        className={`sample-picker-row ${checked ? 'selected' : ''}`}
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleSamplePath(fp)}
                        />
                        <FileSearch size={13} style={{ color: 'var(--text-muted)', flexShrink: 0 }} />
                        <span className="mono" style={{ fontSize: 12, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {basename(fp)}
                        </span>
                      </label>
                    );
                  })
                )}
              </div>

              {selectedPaths.length > 0 && (
                <div className="nl-preview-box">
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      marginBottom: 8,
                    }}
                  >
                    <strong style={{ fontSize: 12.5 }}>
                      {analyzingSamples
                        ? t('gen.analyzingSamples')
                        : t('gen.analyzedCount', {
                            count: sampleSummary?.files.length ?? selectedPaths.length,
                          })}
                    </strong>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => setSelectedPaths([])}
                    >
                      {t('gen.clearSelection')}
                    </button>
                  </div>

                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBottom: 8 }}>
                    {selectedPaths.map((p) => (
                      <span key={p} className="badge badge-accent">
                        <span className="mono">{basename(p)}</span>
                        <button
                          type="button"
                          onClick={() => toggleSamplePath(p)}
                          style={{
                            background: 'transparent',
                            border: 'none',
                            padding: 0,
                            display: 'inline-flex',
                            color: 'inherit',
                          }}
                        >
                          <X size={11} />
                        </button>
                      </span>
                    ))}
                  </div>

                  {sampleSummary && (
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, fontSize: 11.5 }}>
                      {sampleSummary.sharedExtensions.length > 0 && (
                        <span className="badge badge-green">
                          Ext: {sampleSummary.sharedExtensions.map((e) => `.${e}`).join(', ')}
                        </span>
                      )}
                      {sampleSummary.sharedKind && (
                        <span className="badge badge-green">
                          Kind: {sampleSummary.sharedKind}
                        </span>
                      )}
                      {sampleSummary.commonTokens.length > 0 && (
                        <span className="badge">
                          Keywords: {sampleSummary.commonTokens.join(', ')}
                        </span>
                      )}
                      {sampleSummary.files[0]?.sizeBytes !== undefined &&
                        sampleSummary.files.length === 1 && (
                          <span className="badge">
                            Size: {formatBytes(sampleSummary.files[0].sizeBytes)}
                          </span>
                        )}
                    </div>
                  )}
                </div>
              )}
            </>
          )}

          {step === 2 && (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '8px 10px',
                  borderRadius: 'var(--radius-sm)',
                  background: 'var(--bg-input)',
                  border: '1px solid var(--border)',
                  gap: 8,
                  flexWrap: 'wrap',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <span style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
                    Example files:
                  </span>
                  {selectedPaths.length === 0 ? (
                    <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                      None selected (prompt-only mode)
                    </span>
                  ) : (
                    selectedPaths.slice(0, 4).map((p) => (
                      <span key={p} className="badge badge-accent mono">
                        {basename(p)}
                      </span>
                    ))
                  )}
                  {selectedPaths.length > 4 && (
                    <span className="badge">+{selectedPaths.length - 4} more</span>
                  )}
                </div>
                <button type="button" className="btn btn-sm" onClick={() => setStep(1)}>
                  <ArrowLeft size={12} />
                  Change Files
                </button>
              </div>

              <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
                <textarea
                  rows={3}
                  className="input"
                  style={{ resize: 'vertical', lineHeight: 1.5 }}
                  placeholder={t('gen.promptPlaceholder')}
                  value={prompt}
                  onChange={(e) => setPrompt(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
                      e.preventDefault();
                      handleGenerate();
                    }
                  }}
                />

                <div className="nl-examples-row">
                  <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                    {t('gen.examplesLabel')}
                  </span>
                  {promptChips.map((ex) => (
                    <button
                      key={ex.label}
                      type="button"
                      className="token-pill-btn"
                      onClick={() => {
                        setPrompt(ex.prompt);
                        handleGenerate(ex.prompt);
                      }}
                    >
                      {ex.label}
                    </button>
                  ))}
                </div>
              </div>

              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 10,
                  flexWrap: 'wrap',
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === 'auto' ? 'btn-primary' : ''}`}
                    onClick={() => setMode('auto')}
                  >
                    {t('gen.modeAuto')}
                  </button>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === 'offline' ? 'btn-primary' : ''}`}
                    onClick={() => setMode('offline')}
                  >
                    <Cpu size={12} />
                    {t('gen.modeOffline')}
                  </button>
                  <button
                    type="button"
                    className={`btn btn-sm ${mode === 'ai' ? 'btn-primary' : ''}`}
                    onClick={() => setMode('ai')}
                    disabled={!aiConfigured}
                    title={aiLabel}
                  >
                    <Sparkles size={12} />
                    {t('gen.modeAiPrefix')} {aiLabel}
                  </button>
                  {!aiConfigured && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => {
                        onClose();
                        onOpenSettings();
                      }}
                    >
                      <Settings size={12} />
                      {t('gen.aiConfigBtn')}
                    </button>
                  )}
                </div>
              </div>

              {error && (
                <div
                  style={{
                    padding: '9px 12px',
                    borderRadius: 'var(--radius-sm)',
                    background: 'var(--red-soft)',
                    border: '1px solid rgba(244, 63, 94, 0.35)',
                    color: '#fda4af',
                    fontSize: 12.5,
                  }}
                >
                  {error}
                </div>
              )}
            </>
          )}

          {step === 3 && result && (
            <div className="nl-preview-box">
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  marginBottom: 8,
                  flexWrap: 'wrap',
                }}
              >
                <span style={{ fontSize: 13, fontWeight: 600 }}>
                  {t('gen.rulesSelected', {
                    selected: selectedRuleIndices.size,
                    total: result.rules.length,
                  })}
                </span>
                <span className="badge badge-accent">
                  {result.engineUsed === 'offline'
                    ? t('gen.engineOffline')
                    : t('gen.engineAi', { name: result.engineUsed })}
                </span>
              </div>

              <div style={{ fontSize: 12, color: 'var(--text-secondary)', marginBottom: 10 }}>
                {result.explanation}
              </div>

              {result.warnings.length > 0 && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 5, marginBottom: 10 }}>
                  {result.warnings.map((w, i) => (
                    <div key={i} className="nl-warning">
                      <AlertTriangle size={13} style={{ flexShrink: 0 }} />
                      <span>{w}</span>
                    </div>
                  ))}
                </div>
              )}

              <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                {result.rules.map((rule, idx) => {
                  const checked = selectedRuleIndices.has(idx);
                  const verif: GeneratedRuleVerification | undefined = result.verifications[idx];
                  const isExpanded = expandedVerifIdx === idx;
                  return (
                    <div
                      key={rule.id}
                      className={`nl-rule-card ${checked ? 'selected' : ''}`}
                      onClick={() => toggleRuleIndex(idx)}
                    >
                      <div
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'space-between',
                          gap: 8,
                          flexWrap: 'wrap',
                        }}
                      >
                        <label
                          style={{
                            display: 'flex',
                            alignItems: 'center',
                            gap: 8,
                            fontWeight: 600,
                            cursor: 'pointer',
                          }}
                          onClick={(e) => e.stopPropagation()}
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleRuleIndex(idx)}
                          />
                          <span>{rule.name}</span>
                        </label>

                        <div style={{ display: 'flex', gap: 5, flexWrap: 'wrap' }}>
                          {verif && verif.sampleTotal > 0 && (
                            <span
                              className={`badge ${
                                verif.sampleMatches === verif.sampleTotal
                                  ? 'badge-green'
                                  : 'badge-amber'
                              }`}
                            >
                              {verif.sampleMatches === verif.sampleTotal ? (
                                <CheckCircle2 size={11} />
                              ) : (
                                <AlertTriangle size={11} />
                              )}
                              {t('gen.sampleMatches', {
                                matched: verif.sampleMatches,
                                total: verif.sampleTotal,
                              })}
                            </span>
                          )}
                          {verif && (
                            <span className="badge">
                              {t('gen.folderMatches', {
                                matched: verif.folderMatches,
                                scanned: verif.folderScanned,
                              })}
                            </span>
                          )}
                          <span className="badge badge-accent">
                            {rule.matchMode === 'all'
                              ? t('rules.matchAll')
                              : rule.matchMode === 'any'
                                ? t('rules.matchAny')
                                : t('rules.matchNone')}
                          </span>
                        </div>
                      </div>

                      <div className="nl-pill-section">
                        <span className="nl-pill-label">{t('editor.ifBadge')}:</span>
                        {rule.conditions.length === 0 ? (
                          <span className="badge badge-amber">…</span>
                        ) : (
                          rule.conditions.map((c) => (
                            <span key={c.id} className="badge">
                              {describeConditionNode(c)}
                            </span>
                          ))
                        )}
                      </div>

                      <div className="nl-pill-section">
                        <span className="nl-pill-label">{t('editor.thenBadge')}:</span>
                        {rule.actions.length === 0 ? (
                          <span className="badge badge-amber">…</span>
                        ) : (
                          rule.actions.map((a) => (
                            <span key={a.id} className="badge badge-green">
                              {summarizeActionLocalized(a)}
                            </span>
                          ))
                        )}
                      </div>

                      {verif && (verif.sampleResults.length > 0 || verif.folderExamples.length > 0) && (
                        <div
                          style={{ marginTop: 8, borderTop: '1px solid var(--border)', paddingTop: 7 }}
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            type="button"
                            className="btn btn-ghost btn-sm"
                            style={{ padding: '2px 6px', fontSize: 11.5 }}
                            onClick={() => setExpandedVerifIdx(isExpanded ? null : idx)}
                          >
                            {isExpanded ? t('gen.showSamples') : t('gen.hideSamples')}
                          </button>

                          {isExpanded && (
                            <div style={{ display: 'flex', flexDirection: 'column', gap: 4, marginTop: 6 }}>
                              {verif.sampleResults.map((sr) => (
                                <div key={sr.path} className="verif-row">
                                  <span
                                    className={`badge ${sr.matched ? 'badge-green' : 'badge-red'}`}
                                    style={{ fontSize: 10 }}
                                  >
                                    {sr.matched ? <CheckCircle2 size={10} /> : <XCircle size={10} />}
                                    Sample
                                  </span>
                                  <span className="mono">{sr.fileName}</span>
                                  {sr.targetPath && (
                                    <span className="mono" style={{ color: '#5eead4' }}>
                                      → {sr.targetPath}
                                    </span>
                                  )}
                                </div>
                              ))}
                              {verif.folderExamples.map((fe) => (
                                <div key={fe.path} className="verif-row">
                                  <span className="badge" style={{ fontSize: 10 }}>
                                    Folder
                                  </span>
                                  <span className="mono">{fe.fileName}</span>
                                  {fe.targetPath && (
                                    <span className="mono" style={{ color: '#5eead4' }}>
                                      → {fe.targetPath}
                                    </span>
                                  )}
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>

        <div className="modal-footer">
          {step === 1 && (
            <>
              <button className="btn" onClick={onClose}>
                {t('common.cancel')}
              </button>
              <button className="btn" onClick={() => setStep(2)}>
                {t('gen.skipNoSamples')}
              </button>
              <button
                className="btn btn-primary"
                onClick={() => setStep(2)}
                disabled={selectedPaths.length === 0}
              >
                {t('gen.nextDescribe')}
              </button>
            </>
          )}

          {step === 2 && (
            <>
              <button className="btn" onClick={() => setStep(1)}>
                {t('gen.backSamples')}
              </button>
              <button
                className="btn btn-primary"
                disabled={!prompt.trim() || loading}
                onClick={() => handleGenerate()}
              >
                <Wand2 size={14} />
                {loading ? t('gen.generating') : t('gen.generateBtn')}
              </button>
            </>
          )}

          {step === 3 && (
            <>
              <button className="btn" onClick={() => setStep(2)}>
                {t('gen.backPrompt')}
              </button>
              <button
                className="btn btn-primary"
                disabled={selectedRules.length === 0}
                onClick={() => {
                  onAcceptRules(selectedRules);
                  onClose();
                }}
              >
                <Check size={14} />
                {t('gen.acceptRules', { count: selectedRules.length || 0 })}
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

function describeConditionNode(node: ConditionNode): string {
  if (node.nodeType === 'group') {
    return `${node.matchMode.toUpperCase()}(${node.children.map(describeConditionNode).join(', ')})`;
  }
  const v = node.value;
  const valStr =
    v.kind ??
    v.text ??
    (v.durationAmount !== undefined ? `${v.durationAmount} ${v.durationUnit ?? 'days'}` : undefined) ??
    (v.number !== undefined ? `${v.number}${v.sizeUnit ? ` ${v.sizeUnit.toUpperCase()}` : ''}` : undefined) ??
    v.date ??
    '';
  return `${node.field} ${node.operator} ${valStr}`.trim();
}
