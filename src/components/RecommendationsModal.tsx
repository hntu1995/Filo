import { useCallback, useEffect, useState } from 'react';
import {
  Check,
  ChevronDown,
  ChevronRight,
  FolderOpen,
  FolderPlus,
  Loader2,
  Plus,
  RefreshCw,
  ScanSearch,
  Sparkles,
  X,
} from 'lucide-react';
import type {
  AiSettings,
  DirScanResult,
  Rule,
  RuleRecommendation,
  WatchedFolder,
} from '../types';
import { api } from '../api';
import { useI18n } from '../i18n/I18nContext';
import { basename, cloneRuleWithNewIds, formatBytes } from '../utils/ruleHelpers';

interface RecommendationsModalProps {
  initialFolder: WatchedFolder | null;
  watchedFolders: WatchedFolder[];
  aiSettings: AiSettings;
  onAddRulesToFolder: (folderPath: string, rules: Rule[]) => void;
  onWatchFolder: (folderPath: string) => void;
  onClose: () => void;
}

export function RecommendationsModal({
  initialFolder,
  watchedFolders,
  aiSettings,
  onAddRulesToFolder,
  onWatchFolder,
  onClose,
}: RecommendationsModalProps) {
  const { t, summarizeActionLocalized, kindLabel } = useI18n();

  const [targetPath, setTargetPath] = useState<string>(
    initialFolder?.path ?? watchedFolders[0]?.path ?? ''
  );
  const [recursive, setRecursive] = useState<boolean>(initialFolder?.recursive ?? false);
  const [maxDepth, setMaxDepth] = useState<number>(initialFolder?.maxDepth ?? 1);

  const [loading, setLoading] = useState(false);
  const [aiLoading, setAiLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [aiError, setAiError] = useState<string | null>(null);
  const [scanResult, setScanResult] = useState<DirScanResult | null>(null);
  const [aiRecs, setAiRecs] = useState<RuleRecommendation[]>([]);
  const [addedIds, setAddedIds] = useState<Set<string>>(new Set());
  const [expandedIds, setExpandedIds] = useState<Set<string>>(new Set());

  const matchedWatchedFolder = watchedFolders.find(
    (f) => f.path.toLowerCase() === targetPath.toLowerCase()
  );
  const aiConfigured = aiSettings.provider !== 'none';

  const runScan = useCallback(
    async (pathToScan: string, rec: boolean, depth: number) => {
      if (!pathToScan) return;
      setLoading(true);
      setError(null);
      setAiError(null);
      setAiRecs([]);
      setAddedIds(new Set());
      setExpandedIds(new Set());
      const existing =
        watchedFolders.find((f) => f.path.toLowerCase() === pathToScan.toLowerCase())?.rules ?? [];
      try {
        const res = await api.scanDirectoryRecommendations(pathToScan, rec, depth, existing);
        setScanResult(res);
      } catch (err) {
        setError(String(err));
        setScanResult(null);
      } finally {
        setLoading(false);
      }
    },
    [watchedFolders]
  );

  useEffect(() => {
    if (targetPath) {
      runScan(targetPath, recursive, maxDepth);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handlePickAnyFolder = async () => {
    const picked = await api.pickFolder(t('rec.pickFolderTitle'));
    if (!picked) return;
    const watched = watchedFolders.find((f) => f.path.toLowerCase() === picked.toLowerCase());
    const nextRec = watched?.recursive ?? false;
    const nextDepth = watched?.maxDepth ?? 1;
    setTargetPath(picked);
    setRecursive(nextRec);
    setMaxDepth(nextDepth);
    await runScan(picked, nextRec, nextDepth);
  };

  const handleAskAi = async () => {
    if (!scanResult || !targetPath) return;
    setAiLoading(true);
    setAiError(null);
    const existing = [
      ...(matchedWatchedFolder?.rules ?? []),
      ...scanResult.recommendations.map((r) => r.rule),
    ];
    try {
      const more = await api.recommendRulesWithAi(targetPath, scanResult.summary, existing);
      setAiRecs(more);
    } catch (err) {
      setAiError(String(err));
    } finally {
      setAiLoading(false);
    }
  };

  const allRecommendations = [
    ...(scanResult?.recommendations ?? []),
    ...aiRecs,
  ];

  const handleAddSingle = (rec: RuleRecommendation) => {
    if (!targetPath) return;
    const freshRule = cloneRuleWithNewIds(rec.rule);
    onAddRulesToFolder(targetPath, [freshRule]);
    setAddedIds((prev) => new Set(prev).add(rec.id));
  };

  const addableRecommendations = allRecommendations.filter(
    (r) => !r.alreadyCovered && !addedIds.has(r.id)
  );

  const handleAddAll = () => {
    if (!targetPath || addableRecommendations.length === 0) return;
    const freshRules = addableRecommendations.map((r) => cloneRuleWithNewIds(r.rule));
    onAddRulesToFolder(targetPath, freshRules);
    setAddedIds((prev) => {
      const next = new Set(prev);
      for (const r of addableRecommendations) next.add(r.id);
      return next;
    });
  };

  const toggleExpand = (id: string) => {
    setExpandedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal"
        style={{ width: 'min(820px, 94vw)', maxHeight: '88vh' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="modal-header">
          <div className="modal-title" style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ScanSearch size={18} />
            <span>{t('rec.title')}</span>
          </div>
          <button className="icon-btn" onClick={onClose} title={t('common.close')}>
            <X size={16} />
          </button>
        </div>

        <div className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          {/* Target Folder Bar */}
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: 10,
              flexWrap: 'wrap',
              padding: '10px 12px',
              borderRadius: 8,
              background: 'var(--bg-elevated)',
              border: '1px solid var(--border-subtle)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0, flex: 1 }}>
              <FolderOpen size={16} style={{ flexShrink: 0, color: 'var(--accent)' }} />
              <div style={{ minWidth: 0 }}>
                <div style={{ fontWeight: 600, fontSize: 13 }}>
                  {targetPath ? basename(targetPath) : t('rec.noFolderSelected')}
                </div>
                {targetPath && (
                  <div
                    style={{
                      fontSize: 11,
                      color: 'var(--text-muted)',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                    title={targetPath}
                  >
                    {targetPath}
                  </div>
                )}
              </div>
              {targetPath && !matchedWatchedFolder && (
                <button
                  className="btn btn-sm"
                  onClick={() => onWatchFolder(targetPath)}
                  title={t('rec.watchFolderTitle')}
                >
                  <FolderPlus size={13} />
                  {t('rec.watchFolder')}
                </button>
              )}
            </div>

            <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
              <button className="btn btn-sm" onClick={handlePickAnyFolder}>
                <FolderOpen size={13} />
                {t('rec.scanOther')}
              </button>
              {targetPath && (
                <button
                  className="btn btn-sm"
                  disabled={loading}
                  onClick={() => runScan(targetPath, recursive, maxDepth)}
                  title={t('rec.rescan')}
                >
                  <RefreshCw size={13} className={loading ? 'spin' : undefined} />
                  {t('rec.rescan')}
                </button>
              )}
            </div>
          </div>

          {/* Loading / Error */}
          {loading && (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 8,
                padding: '32px 16px',
                color: 'var(--text-secondary)',
              }}
            >
              <Loader2 size={18} className="spin" />
              <span>{t('rec.scanning')}</span>
            </div>
          )}

          {error && (
            <div
              style={{
                padding: '10px 12px',
                borderRadius: 8,
                background: 'rgba(239, 68, 68, 0.12)',
                border: '1px solid rgba(239, 68, 68, 0.35)',
                color: '#fca5a5',
                fontSize: 13,
              }}
            >
              {error}
            </div>
          )}

          {/* Scan Summary */}
          {!loading && scanResult && (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  flexWrap: 'wrap',
                  gap: 8,
                  fontSize: 12,
                  color: 'var(--text-secondary)',
                }}
              >
                <span className="badge">
                  {t('rec.filesCount', { count: scanResult.summary.totalFiles })}
                </span>
                <span className="badge">{formatBytes(scanResult.summary.totalBytes)}</span>
                {scanResult.summary.truncated && (
                  <span className="badge" style={{ color: 'var(--amber)' }}>
                    {t('rec.truncated')}
                  </span>
                )}
                {scanResult.summary.kindCounts.slice(0, 5).map((kc) => (
                  <span key={kc.kind} className="badge">
                    {kindLabel(kc.kind, kc.kind)}: {kc.count}
                  </span>
                ))}
              </div>

              {/* Recommendations List */}
              {allRecommendations.length === 0 ? (
                <div className="empty-state" style={{ padding: '28px 16px' }}>
                  <ScanSearch size={26} />
                  <div style={{ fontWeight: 600 }}>{t('rec.emptyTitle')}</div>
                  <div style={{ fontSize: 12 }}>{t('rec.emptyDesc')}</div>
                </div>
              ) : (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                  {allRecommendations.map((rec) => {
                    const isAdded = addedIds.has(rec.id);
                    const isExpanded = expandedIds.has(rec.id);
                    const actionPreview = rec.rule.actions
                      .map((a) => summarizeActionLocalized(a))
                      .join(' → ');

                    return (
                      <div
                        key={rec.id}
                        style={{
                          padding: '12px 14px',
                          borderRadius: 10,
                          background: 'var(--bg-elevated)',
                          border: '1px solid var(--border-subtle)',
                          display: 'flex',
                          flexDirection: 'column',
                          gap: 8,
                        }}
                      >
                        <div
                          style={{
                            display: 'flex',
                            alignItems: 'flex-start',
                            justifyContent: 'space-between',
                            gap: 10,
                          }}
                        >
                          <div style={{ minWidth: 0, flex: 1 }}>
                            <div
                              style={{
                                display: 'flex',
                                alignItems: 'center',
                                gap: 6,
                                flexWrap: 'wrap',
                              }}
                            >
                              <span style={{ fontWeight: 600, fontSize: 14 }}>{rec.title}</span>
                              <span className="badge">{rec.category}</span>
                              {rec.source === 'ai' && (
                                <span className="badge" style={{ color: 'var(--accent)' }}>
                                  AI
                                </span>
                              )}
                              <span className="badge">
                                {rec.matchedCount} · {formatBytes(rec.matchedBytes)}
                              </span>
                              {rec.alreadyCovered && (
                                <span className="badge" style={{ color: 'var(--emerald)' }}>
                                  {t('rec.alreadyCovered')}
                                </span>
                              )}
                            </div>
                            <div
                              style={{
                                fontSize: 12,
                                color: 'var(--text-secondary)',
                                marginTop: 4,
                              }}
                            >
                              {rec.reason}
                            </div>
                            <div
                              style={{
                                fontSize: 11,
                                color: 'var(--text-muted)',
                                marginTop: 4,
                              }}
                            >
                              {actionPreview}
                            </div>
                          </div>

                          <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexShrink: 0 }}>
                            {rec.sampleFiles.length > 0 && (
                              <button
                                className="btn btn-sm"
                                onClick={() => toggleExpand(rec.id)}
                              >
                                {isExpanded ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                                {t('rec.previewSamples')}
                              </button>
                            )}
                            <button
                              className={`btn btn-sm ${isAdded ? '' : 'btn-primary'}`}
                              disabled={isAdded}
                              onClick={() => handleAddSingle(rec)}
                            >
                              {isAdded ? <Check size={13} /> : <Plus size={13} />}
                              {isAdded ? t('rec.added') : t('rec.addRule')}
                            </button>
                          </div>
                        </div>

                        {isExpanded && rec.sampleFiles.length > 0 && (
                          <div
                            style={{
                              padding: '8px 10px',
                              borderRadius: 6,
                              background: 'var(--bg-surface)',
                              border: '1px solid var(--border-subtle)',
                              fontSize: 11,
                              color: 'var(--text-secondary)',
                              display: 'flex',
                              flexWrap: 'wrap',
                              gap: 6,
                            }}
                          >
                            {rec.sampleFiles.map((file) => (
                              <code
                                key={file}
                                style={{
                                  padding: '2px 6px',
                                  borderRadius: 4,
                                  background: 'var(--bg-elevated)',
                                }}
                              >
                                {file}
                              </code>
                            ))}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}

              {aiError && (
                <div
                  style={{
                    padding: '8px 12px',
                    borderRadius: 8,
                    background: 'rgba(239, 68, 68, 0.12)',
                    border: '1px solid rgba(239, 68, 68, 0.35)',
                    color: '#fca5a5',
                    fontSize: 12,
                  }}
                >
                  {aiError}
                </div>
              )}
            </>
          )}
        </div>

        <div
          className="modal-footer"
          style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}
        >
          <div>
            {aiConfigured && scanResult && (
              <button
                className="btn btn-teal btn-sm"
                disabled={aiLoading || loading}
                onClick={handleAskAi}
              >
                {aiLoading ? <Loader2 size={13} className="spin" /> : <Sparkles size={13} />}
                {aiLoading ? t('rec.aiThinking') : t('rec.askAi')}
              </button>
            )}
          </div>
          <div style={{ display: 'flex', gap: 8 }}>
            <button className="btn btn-sm" onClick={onClose}>
              {t('common.close')}
            </button>
            {addableRecommendations.length > 0 && (
              <button className="btn btn-primary btn-sm" onClick={handleAddAll}>
                <Plus size={13} />
                {t('rec.addAll', { count: addableRecommendations.length })}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
