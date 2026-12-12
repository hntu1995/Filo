import { useState } from 'react';
import {
  Eye,
  FolderOpen,
  FolderPlus,
  Play,
  Trash2,
} from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type { SuggestedFolder, WatchedFolder } from '../types';

interface FolderSidebarProps {
  folders: WatchedFolder[];
  selectedFolderId: string | null;
  suggestedFolders: SuggestedFolder[];
  onSelectFolder: (id: string) => void;
  onAddFolderPicker: () => void;
  onAddSuggestedFolder: (folder: SuggestedFolder) => void;
  onToggleFolderEnabled: (id: string) => void;
  onRunFolderNow: (id: string) => void;
  onPreviewFolder: (id: string) => void;
  onRevealFolder: (path: string) => void;
  onRemoveFolder: (id: string) => void;
  onCopyRuleToFolder: (fromFolderId: string, ruleId: string, targetFolderId: string) => void;
}

export function FolderSidebar({
  folders,
  selectedFolderId,
  suggestedFolders,
  onSelectFolder,
  onAddFolderPicker,
  onAddSuggestedFolder,
  onToggleFolderEnabled,
  onRunFolderNow,
  onPreviewFolder,
  onRevealFolder,
  onRemoveFolder,
  onCopyRuleToFolder,
}: FolderSidebarProps) {
  const { t } = useI18n();
  const [dropFolderId, setDropFolderId] = useState<string | null>(null);
  const existingPaths = new Set(folders.map((f) => f.path.toLowerCase()));
  const unaddedSuggestions = suggestedFolders.filter(
    (s) => s.exists && !existingPaths.has(s.path.toLowerCase())
  );

  return (
    <aside className="pane pane-sidebar">
      <div className="pane-header">
        <span className="pane-title">{t('sidebar.watchedFolders')}</span>
        <button className="btn btn-primary btn-sm" onClick={onAddFolderPicker}>
          <FolderPlus size={13} />
          {t('sidebar.add')}
        </button>
      </div>

      <div className="pane-body">
        {folders.length === 0 ? (
          <div className="empty-state" style={{ height: 'auto', paddingTop: 28 }}>
            <FolderOpen size={28} />
            <div style={{ fontWeight: 600, color: 'var(--text-secondary)' }}>
              {t('sidebar.emptyTitle')}
            </div>
            <div style={{ fontSize: 12 }}>
              {t('sidebar.emptyDesc')}
            </div>
          </div>
        ) : (
          folders.map((folder) => {
            const active = folder.id === selectedFolderId;
            const enabledRuleCount = folder.rules.filter((r) => r.enabled).length;
            const isDropTarget = dropFolderId === folder.id;
            return (
              <div
                key={folder.id}
                className={`folder-card ${active ? 'active' : ''} ${
                  isDropTarget ? 'folder-drop-target' : ''
                }`}
                onClick={() => onSelectFolder(folder.id)}
                onDragOver={(e) => {
                  if (!e.dataTransfer.types.includes('application/x-filo-rule')) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = 'copy';
                  if (dropFolderId !== folder.id) {
                    setDropFolderId(folder.id);
                  }
                }}
                onDragLeave={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                    setDropFolderId((cur) => (cur === folder.id ? null : cur));
                  }
                }}
                onDrop={(e) => {
                  if (!e.dataTransfer.types.includes('application/x-filo-rule')) return;
                  e.preventDefault();
                  setDropFolderId(null);
                  try {
                    const raw = e.dataTransfer.getData('application/x-filo-rule');
                    const parsed = JSON.parse(raw) as {
                      fromFolderId?: string;
                      ruleId?: string;
                    };
                    if (
                      parsed.fromFolderId &&
                      parsed.ruleId &&
                      parsed.fromFolderId !== folder.id
                    ) {
                      onCopyRuleToFolder(parsed.fromFolderId, parsed.ruleId, folder.id);
                    }
                  } catch {
                    // ignore malformed drag payload
                  }
                }}
              >
                <div className="folder-card-top">
                  <div className="folder-name-wrap">
                    <span
                      style={{
                        width: 8,
                        height: 8,
                        borderRadius: '50%',
                        flexShrink: 0,
                        background: folder.enabled ? 'var(--green)' : 'var(--text-muted)',
                      }}
                    />
                    <span className="folder-name" title={folder.name}>
                      {folder.name}
                    </span>
                  </div>
                  <label
                    className="switch"
                    onClick={(e) => e.stopPropagation()}
                    title={folder.enabled ? t('sidebar.pauseFolder') : t('sidebar.enableFolder')}
                  >
                    <input
                      type="checkbox"
                      checked={folder.enabled}
                      onChange={() => onToggleFolderEnabled(folder.id)}
                    />
                    <span className="switch-slider" />
                  </label>
                </div>

                <div className="folder-path" title={folder.path}>
                  {folder.path}
                </div>

                <div className="folder-actions-row">
                  <span className="badge">
                    {t('sidebar.ruleCount', {
                      enabled: enabledRuleCount,
                      total: folder.rules.length,
                      plural: folder.rules.length === 1 ? '' : 's',
                    })}
                  </span>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
                    <button
                      className="icon-btn"
                      title={t('sidebar.previewTitle')}
                      onClick={(e) => {
                        e.stopPropagation();
                        onPreviewFolder(folder.id);
                      }}
                    >
                      <Eye size={13} />
                    </button>
                    <button
                      className="icon-btn"
                      title={t('sidebar.runNowTitle')}
                      onClick={(e) => {
                        e.stopPropagation();
                        onRunFolderNow(folder.id);
                      }}
                    >
                      <Play size={13} />
                    </button>
                    <button
                      className="icon-btn"
                      title={t('sidebar.revealTitle')}
                      onClick={(e) => {
                        e.stopPropagation();
                        onRevealFolder(folder.path);
                      }}
                    >
                      <FolderOpen size={13} />
                    </button>
                    <button
                      className="icon-btn danger"
                      title={t('sidebar.removeTitle')}
                      onClick={(e) => {
                        e.stopPropagation();
                        onRemoveFolder(folder.id);
                      }}
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}

        {unaddedSuggestions.length > 0 && (
          <div className="quick-add-box">
            <div style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--text-secondary)' }}>
              {t('sidebar.quickAddTitle')}
            </div>
            <div className="quick-add-chips">
              {unaddedSuggestions.map((s) => (
                <button
                  key={s.path}
                  className="btn btn-sm"
                  onClick={() => onAddSuggestedFolder(s)}
                >
                  + {s.name}
                </button>
              ))}
            </div>
          </div>
        )}
      </div>
    </aside>
  );
}
