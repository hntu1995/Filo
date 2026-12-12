import { useState } from 'react';
import { FolderOpen, RotateCcw, Trash2, X } from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type { ActivityEntry } from '../types';

interface ActivityDrawerProps {
  entries: ActivityEntry[];
  onClose: () => void;
  onUndo: (id: string) => void;
  onClear: () => void;
  onReveal: (path: string) => void;
}

export function ActivityDrawer({
  entries,
  onClose,
  onUndo,
  onClear,
  onReveal,
}: ActivityDrawerProps) {
  const { t } = useI18n();
  const [filter, setFilter] = useState<'all' | 'success' | 'undone' | 'error'>('all');

  const filtered = entries.filter((e) => {
    if (filter === 'all') return true;
    return e.status === filter;
  });

  return (
    <div className="overlay" style={{ justifyContent: 'flex-end' }} onClick={onClose}>
      <aside className="drawer" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <div style={{ fontWeight: 700, fontSize: 15 }}>{t('activity.title')}</div>
            <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
              {t('activity.subtitle')}
            </div>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <button
              className="btn btn-sm"
              onClick={onClear}
              disabled={entries.length === 0}
              title={t('activity.clearTitle')}
            >
              <Trash2 size={13} />
              {t('activity.clear')}
            </button>
            <button className="icon-btn" onClick={onClose}>
              <X size={16} />
            </button>
          </div>
        </div>

        <div
          style={{
            padding: '10px 16px',
            borderBottom: '1px solid var(--border)',
            display: 'flex',
            gap: 6,
          }}
        >
          {(['all', 'success', 'undone', 'error'] as const).map((tab) => (
            <button
              key={tab}
              className={`btn btn-sm ${filter === tab ? 'btn-primary' : ''}`}
              onClick={() => setFilter(tab)}
            >
              {tab === 'all'
                ? t('activity.tabAll', { count: entries.length })
                : tab === 'success'
                  ? t('activity.tabSuccess')
                  : tab === 'undone'
                    ? t('activity.tabUndone')
                    : t('activity.tabError')}
            </button>
          ))}
        </div>

        <div className="modal-body" style={{ padding: 14 }}>
          {filtered.length === 0 ? (
            <div className="empty-state">
              <div>{t('activity.empty')}</div>
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 9 }}>
              {filtered.map((item) => (
                <div
                  key={item.id}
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
                    <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                      <span
                        className={`badge ${
                          item.status === 'success'
                            ? 'badge-green'
                            : item.status === 'error'
                              ? 'badge-red'
                              : item.status === 'undone'
                                ? 'badge-amber'
                                : ''
                        }`}
                      >
                        {item.status.toUpperCase()}
                      </span>
                      <span className="badge badge-accent">{item.actionType}</span>
                      <strong style={{ fontSize: 12 }}>{item.ruleName}</strong>
                    </div>
                    <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                      {new Date(item.timestamp).toLocaleTimeString()}
                    </span>
                  </div>

                  <div style={{ fontSize: 12, marginTop: 6, color: 'var(--text-secondary)' }}>
                    {item.message}
                  </div>

                  <div
                    className="mono"
                    style={{
                      fontSize: 11,
                      color: 'var(--text-muted)',
                      marginTop: 4,
                      wordBreak: 'break-all',
                    }}
                  >
                    {item.sourcePath}
                    {item.targetPath ? ` → ${item.targetPath}` : ''}
                  </div>

                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'flex-end',
                      gap: 6,
                      marginTop: 8,
                    }}
                  >
                    {(item.targetPath || item.sourcePath) && (
                      <button
                        className="btn btn-sm"
                        onClick={() => onReveal(item.targetPath || item.sourcePath)}
                      >
                        <FolderOpen size={12} />
                        {t('activity.reveal')}
                      </button>
                    )}
                    {item.canUndo && !item.undone && (
                      <button
                        className="btn btn-sm btn-teal"
                        onClick={() => onUndo(item.id)}
                      >
                        <RotateCcw size={12} />
                        {t('activity.undo')}
                      </button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}
