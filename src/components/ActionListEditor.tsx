import { useState } from 'react';
import {
  Archive,
  ArrowDown,
  ArrowUp,
  Copy,
  FileEdit,
  FolderInput,
  FolderOpen,
  FolderTree,
  GripVertical,
  Plus,
  SkipForward,
  Terminal,
  Trash,
  Trash2,
} from 'lucide-react';
import type { Action, ConflictPolicy } from '../types';
import { api } from '../api';
import { useI18n } from '../i18n/I18nContext';
import { reorderList } from '../utils/dndTree';
import { createAction } from '../utils/ruleHelpers';
import { TokenInput } from './TokenInput';

interface ActionListEditorProps {
  actions: Action[];
  onChange: (actions: Action[]) => void;
}

const ACTION_MENU: { type: Action['type']; label: string; desc: string }[] = [
  { type: 'move', label: 'Move to Folder', desc: 'Relocate matched file to a target folder' },
  { type: 'sortIntoSubfolder', label: 'Sort into Subfolder', desc: 'Organize inside the watched folder using tokens' },
  { type: 'rename', label: 'Rename', desc: 'Rename file using clickable date/name/regex tokens' },
  { type: 'copy', label: 'Copy to Folder', desc: 'Duplicate file to another folder' },
  { type: 'archiveZip', label: 'Archive as ZIP', desc: 'Compress file or folder into a .zip archive' },
  { type: 'trash', label: 'Move to Recycle Bin', desc: 'Safely send to Windows Recycle Bin' },
  { type: 'runCommand', label: 'Run Command / Script', desc: 'Execute PowerShell, .bat, or .exe with {file}' },
  { type: 'continueMatching', label: 'Continue Matching Rules', desc: 'Allow rules below this one to also evaluate' },
  { type: 'deletePermanently', label: 'Delete Permanently', desc: 'Bypass Recycle Bin (requires confirmation)' },
];

export function ActionListEditor({ actions, onChange }: ActionListEditorProps) {
  const { t, lang } = useI18n();
  const [menuOpen, setMenuOpen] = useState(false);
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dropHint, setDropHint] = useState<{ idx: number; pos: 'before' | 'after' } | null>(null);

  const updateAt = (idx: number, next: Action) => {
    const copy = [...actions];
    copy[idx] = next;
    onChange(copy);
  };

  const removeAt = (idx: number) => {
    onChange(actions.filter((_, i) => i !== idx));
  };

  const moveAt = (from: number, to: number) => {
    if (to < 0 || to >= actions.length) return;
    const copy = [...actions];
    const [item] = copy.splice(from, 1);
    copy.splice(to, 0, item);
    onChange(copy);
  };

  return (
    <div>
      {actions.length === 0 ? (
        <div style={{ fontSize: 12, color: 'var(--text-muted)', padding: '8px 0' }}>
          {t('action.empty')}
        </div>
      ) : (
        actions.map((action, idx) => (
          <ActionCard
            key={action.id}
            action={action}
            index={idx}
            total={actions.length}
            isDragging={dragIndex === idx}
            dropPos={dropHint && dropHint.idx === idx && dragIndex !== idx ? dropHint.pos : null}
            onDragStart={() => setDragIndex(idx)}
            onDragEnd={() => {
              setDragIndex(null);
              setDropHint(null);
            }}
            onDragHover={(pos) => {
              if (!dropHint || dropHint.idx !== idx || dropHint.pos !== pos) {
                setDropHint({ idx, pos });
              }
            }}
            onDragLeave={() =>
              setDropHint((cur) => (cur?.idx === idx ? null : cur))
            }
            onDrop={(fromIdx, pos) => {
              if (fromIdx !== idx) {
                onChange(reorderList(actions, fromIdx, idx, pos));
              }
              setDragIndex(null);
              setDropHint(null);
            }}
            onChange={(next) => updateAt(idx, next)}
            onMoveUp={() => moveAt(idx, idx - 1)}
            onMoveDown={() => moveAt(idx, idx + 1)}
            onRemove={() => removeAt(idx)}
          />
        ))
      )}

      <div className="dropdown-menu-wrap" style={{ display: 'inline-block', marginTop: 4 }}>
        <button
          className="btn btn-primary btn-sm"
          onClick={() => setMenuOpen((v) => !v)}
        >
          <Plus size={13} />
          {t('action.addLabel').replace(/^\+\s*/, '')}
        </button>

        {menuOpen && (
          <div className="dropdown-menu" style={{ left: 0, right: 'auto', minWidth: 270 }}>
            {ACTION_MENU.map((item) => (
              <button
                key={item.type}
                className="dropdown-item"
                onClick={() => {
                  onChange([...actions, createAction(item.type)]);
                  setMenuOpen(false);
                }}
              >
                <span style={{ fontWeight: 600 }}>{t(`action.${item.type}`)}</span>
                <span className="dropdown-item-sub">
                  {lang === 'vi' ? t(`action.${item.type}`) : item.desc}
                </span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function ActionCard({
  action,
  index,
  total,
  isDragging,
  dropPos,
  onDragStart,
  onDragEnd,
  onDragHover,
  onDragLeave,
  onDrop,
  onChange,
  onMoveUp,
  onMoveDown,
  onRemove,
}: {
  action: Action;
  index: number;
  total: number;
  isDragging: boolean;
  dropPos: 'before' | 'after' | null;
  onDragStart: () => void;
  onDragEnd: () => void;
  onDragHover: (pos: 'before' | 'after') => void;
  onDragLeave: () => void;
  onDrop: (fromIdx: number, pos: 'before' | 'after') => void;
  onChange: (next: Action) => void;
  onMoveUp: () => void;
  onMoveDown: () => void;
  onRemove: () => void;
}) {
  const { t } = useI18n();
  const pickDest = async () => {
    const picked = await api.pickFolder('Select Destination Folder');
    if (picked && (action.type === 'move' || action.type === 'copy')) {
      onChange({ ...action, destination: picked });
    }
  };

  const dropClass =
    dropPos === 'before' ? 'drop-before' : dropPos === 'after' ? 'drop-after' : '';

  return (
    <div
      data-action-type={action.type}
      className={`action-card ${isDragging ? 'is-dragging' : ''} ${dropClass}`}
      onDragOver={(e) => {
        if (!e.dataTransfer.types.includes('application/x-filo-action')) return;
        e.preventDefault();
        const rect = e.currentTarget.getBoundingClientRect();
        const pos: 'before' | 'after' =
          e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
        onDragHover(pos);
      }}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
          onDragLeave();
        }
      }}
      onDrop={(e) => {
        if (!e.dataTransfer.types.includes('application/x-filo-action')) return;
        e.preventDefault();
        const rect = e.currentTarget.getBoundingClientRect();
        const pos: 'before' | 'after' =
          e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
        const raw = e.dataTransfer.getData('application/x-filo-action');
        const fromIdx = Number(raw);
        if (!Number.isNaN(fromIdx)) {
          onDrop(fromIdx, pos);
        }
      }}
    >
      <div className="action-card-header">
        <div className="action-type-badge">
          <span
            className="rule-drag-handle"
            draggable
            title={t('action.dragTitle')}
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = 'move';
              e.dataTransfer.setData('application/x-filo-action', String(index));
              onDragStart();
            }}
            onDragEnd={onDragEnd}
          >
            <GripVertical size={13} />
          </span>
          {actionIcon(action.type)}
          <span>{t(`action.${action.type}`)}</span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          <button
            className="icon-btn"
            disabled={index === 0}
            onClick={onMoveUp}
            title={t('rules.moveUp')}
          >
            <ArrowUp size={13} />
          </button>
          <button
            className="icon-btn"
            disabled={index === total - 1}
            onClick={onMoveDown}
            title={t('rules.moveDown')}
          >
            <ArrowDown size={13} />
          </button>
          <button className="icon-btn danger" onClick={onRemove} title={t('action.removeTitle')}>
            <Trash2 size={13} />
          </button>
        </div>
      </div>

      <div className="action-body">
        {(action.type === 'move' || action.type === 'copy') && (
          <>
            <div className="action-row">
              <input
                type="text"
                className="input input-sm"
                style={{ flex: 1 }}
                placeholder={t('action.placeholderFolder')}
                value={action.destination}
                onChange={(e) => onChange({ ...action, destination: e.target.value })}
              />
              <button className="btn btn-sm" onClick={pickDest}>
                <FolderOpen size={13} />
                {t('common.browse')}
              </button>
            </div>
            <ConflictSelect
              value={action.conflictPolicy}
              onChange={(conflictPolicy) => onChange({ ...action, conflictPolicy })}
            />
          </>
        )}

        {action.type === 'rename' && (
          <>
            <TokenInput
              value={action.pattern}
              placeholder="{date_created:YYYY-MM-DD} - {name}.{ext}"
              onChange={(pattern) => onChange({ ...action, pattern })}
            />
            <ConflictSelect
              value={action.conflictPolicy}
              onChange={(conflictPolicy) => onChange({ ...action, conflictPolicy })}
            />
          </>
        )}

        {action.type === 'sortIntoSubfolder' && (
          <>
            <TokenInput
              value={action.pattern}
              placeholder="{kind}/{date_modified:YYYY}/{date_modified:MM}"
              onChange={(pattern) => onChange({ ...action, pattern })}
            />
            <ConflictSelect
              value={action.conflictPolicy}
              onChange={(conflictPolicy) => onChange({ ...action, conflictPolicy })}
            />
          </>
        )}

        {action.type === 'archiveZip' && (
          <>
            <TokenInput
              value={action.destinationPattern}
              placeholder="Archives/{name}.zip"
              onChange={(destinationPattern) =>
                onChange({ ...action, destinationPattern })
              }
            />
            <div className="action-row" style={{ justifyContent: 'space-between' }}>
              <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
                <input
                  type="checkbox"
                  checked={action.deleteOriginal}
                  onChange={(e) =>
                    onChange({ ...action, deleteOriginal: e.target.checked })
                  }
                />
                <span>{t('action.deleteOriginals')}</span>
              </label>
              <ConflictSelect
                value={action.conflictPolicy}
                onChange={(conflictPolicy) => onChange({ ...action, conflictPolicy })}
              />
            </div>
          </>
        )}

        {action.type === 'trash' && (
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
            {t('action.trashConfirmTitle')}
          </div>
        )}

        {action.type === 'deletePermanently' && (
          <label
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 8,
              color: '#fda4af',
              cursor: 'pointer',
              fontSize: 12,
            }}
          >
            <input
              type="checkbox"
              checked={action.confirmed}
              onChange={(e) => onChange({ ...action, confirmed: e.target.checked })}
            />
            <span>{t('action.permDeleteLabel')}</span>
          </label>
        )}

        {action.type === 'runCommand' && (
          <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
            <div className="action-row">
              <input
                type="text"
                className="input input-sm mono"
                style={{ flex: 1 }}
                placeholder={t('action.placeholderCmd')}
                value={action.command}
                onChange={(e) => onChange({ ...action, command: e.target.value })}
              />
            </div>
            <input
              type="text"
              className="input input-sm mono"
              placeholder={t('action.placeholderArgs')}
              value={action.args}
              onChange={(e) => onChange({ ...action, args: e.target.value })}
            />
          </div>
        )}

        {action.type === 'continueMatching' && (
          <div style={{ fontSize: 12, color: 'var(--text-secondary)' }}>
            {t('action.continueDesc')}
          </div>
        )}
      </div>
    </div>
  );
}

function ConflictSelect({
  value,
  onChange,
}: {
  value: ConflictPolicy;
  onChange: (policy: ConflictPolicy) => void;
}) {
  const { t } = useI18n();
  return (
    <label
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        gap: 7,
        fontSize: 12,
        color: 'var(--text-secondary)',
      }}
    >
      <span>{t('action.conflictPolicy')}:</span>
      <select
        className="select select-sm"
        value={value}
        onChange={(e) => onChange(e.target.value as ConflictPolicy)}
      >
        <option value="autoRename">{t('action.conflictAutoRename')}</option>
        <option value="skip">{t('action.conflictSkip')}</option>
        <option value="overwrite">{t('action.conflictOverwrite')}</option>
      </select>
    </label>
  );
}

function actionIcon(type: Action['type']) {
  switch (type) {
    case 'move':
      return <FolderInput size={14} />;
    case 'copy':
      return <Copy size={14} />;
    case 'rename':
      return <FileEdit size={14} />;
    case 'sortIntoSubfolder':
      return <FolderTree size={14} />;
    case 'trash':
      return <Trash2 size={14} />;
    case 'deletePermanently':
      return <Trash size={14} />;
    case 'archiveZip':
      return <Archive size={14} />;
    case 'runCommand':
      return <Terminal size={14} />;
    case 'continueMatching':
      return <SkipForward size={14} />;
  }
}
