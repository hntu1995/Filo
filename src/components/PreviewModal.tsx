import { useCallback, useEffect, useRef, useState } from 'react';
import { CheckCircle2, Play, RefreshCw, X } from 'lucide-react';
import type { FilePreviewResult, WatchedFolder } from '../types';
import { api } from '../api';
import { useI18n } from '../i18n/I18nContext';
import { formatBytes } from '../utils/ruleHelpers';

interface PreviewModalProps {
  folder: WatchedFolder;
  onClose: () => void;
  onRunNow: (folderId: string) => void;
}

export function PreviewModal({ folder, onClose, onRunNow }: PreviewModalProps) {
  const { t, kindLabel } = useI18n();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [results, setResults] = useState<FilePreviewResult[]>([]);
  const [onlyMatched, setOnlyMatched] = useState(true);

  const folderRef = useRef(folder);
  folderRef.current = folder;

  const runPreview = useCallback(() => {
    setLoading(true);
    api
      .previewFolder(folderRef.current, 250)
      .then((res) => {
        setResults(res);
        setError(null);
      })
      .catch((err) => setError(String(err)))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    runPreview();
  }, [folder.id, runPreview]);

  const matchedCount = results.filter((r) => r.matched).length;
  const shown = onlyMatched ? results.filter((r) => r.matched) : results;

  return (
    <div className="overlay" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <div style={{ fontWeight: 700, fontSize: 15 }}>
              {t('preview.title', { folder: folder.name })}
            </div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              {t('preview.subtitle')}
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button
              className="btn btn-sm"
              onClick={runPreview}
              disabled={loading}
              title={t('common.refresh')}
            >
              <RefreshCw size={13} />
              {t('common.refresh')}
            </button>
            <button className="icon-btn" onClick={onClose}>
              <X size={16} />
            </button>
          </div>
        </div>

        <div className="modal-body">
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginBottom: 12,
              gap: 10,
            }}
          >
            <div style={{ display: 'flex', gap: 8 }}>
              <span className="badge">{t('preview.scanned', { count: results.length })}</span>
              <span className="badge badge-green">{t('preview.matched', { count: matchedCount })}</span>
              <span className="badge">
                {t('preview.unmatched', { count: results.length - matchedCount })}
              </span>
            </div>

            <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
              <input
                type="checkbox"
                checked={onlyMatched}
                onChange={(e) => setOnlyMatched(e.target.checked)}
              />
              <span>{t('preview.onlyMatched')}</span>
            </label>
          </div>

          {loading ? (
            <div style={{ padding: 28, textAlign: 'center', color: 'var(--text-muted)' }}>
              {t('preview.scanning')}
            </div>
          ) : error ? (
            <div style={{ color: '#fda4af', padding: 12 }}>{error}</div>
          ) : shown.length === 0 ? (
            <div style={{ padding: 28, textAlign: 'center', color: 'var(--text-muted)' }}>
              {t('preview.empty')}
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {shown.map((item) => (
                <div
                  key={item.sourcePath}
                  style={{
                    padding: '10px 12px',
                    borderRadius: 'var(--radius-md)',
                    border: '1px solid var(--border)',
                    background: 'var(--bg-card)',
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: 8,
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 7, minWidth: 0 }}>
                      <span
                        className={`badge ${
                          item.matched
                            ? 'badge-green'
                            : item.ignoredReason
                              ? 'badge-amber'
                              : ''
                        }`}
                      >
                        {item.matched
                          ? t('preview.badgeMatch')
                          : item.ignoredReason
                            ? t('preview.badgeIgnored')
                            : t('preview.badgeSkip')}
                      </span>
                      <strong className="mono" style={{ fontSize: 12.5 }}>
                        {item.fileName}
                      </strong>
                    </div>
                    <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                      {kindLabel(item.kind, item.kind)} · {formatBytes(item.sizeBytes)}
                    </span>
                  </div>

                  {item.matchedRuleNames.length > 0 && (
                    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5, marginTop: 6 }}>
                      {item.matchedRuleNames.map((rn) => (
                        <span key={rn} className="badge badge-accent">
                          <CheckCircle2 size={11} />
                          {rn}
                        </span>
                      ))}
                    </div>
                  )}

                  {item.finalTargetPath && (
                    <div
                      className="mono"
                      style={{ fontSize: 11.5, color: '#5eead4', marginTop: 6, wordBreak: 'break-all' }}
                    >
                      → {item.finalTargetPath}
                    </div>
                  )}

                  {item.ignoredReason && (
                    <div style={{ fontSize: 11.5, color: '#fcd34d', marginTop: 5 }}>
                      {item.ignoredReason}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="modal-footer">
          <button className="btn" onClick={onClose}>
            {t('common.close')}
          </button>
          <button
            className="btn btn-primary"
            disabled={matchedCount === 0}
            onClick={() => {
              onRunNow(folder.id);
              onClose();
            }}
          >
            <Play size={13} />
            {t('preview.runNow')} ({matchedCount})
          </button>
        </div>
      </div>
    </div>
  );
}
