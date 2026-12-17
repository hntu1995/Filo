import { useState } from 'react';
import {
  ArrowDown,
  ArrowUp,
  Copy,
  GripVertical,
  Layers,
  Plus,
  ScanSearch,
  Sparkles,
  Trash2,
  Wand2,
} from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type { Rule, RuleTemplate, WatchedFolder } from '../types';
import { reorderList } from '../utils/dndTree';
import { countLeafConditions } from '../utils/ruleHelpers';

interface RuleListProps {
  folder: WatchedFolder | null;
  selectedRuleId: string | null;
  templates: RuleTemplate[];
  onSelectRule: (ruleId: string) => void;
  onUpdateFolder: (updated: WatchedFolder) => void;
  onAddBlankRule: () => void;
  onOpenGenerator: () => void;
  onOpenRecommendations: () => void;
  onAddTemplateRule: (template: RuleTemplate) => void;
  onDuplicateRule: (ruleId: string) => void;
  onDeleteRule: (ruleId: string) => void;
  onReorderRule: (fromIdx: number, toIdx: number) => void;
  onToggleRuleEnabled: (ruleId: string) => void;
}

export function RuleList({
  folder,
  selectedRuleId,
  templates,
  onSelectRule,
  onUpdateFolder,
  onAddBlankRule,
  onOpenGenerator,
  onOpenRecommendations,
  onAddTemplateRule,
  onDuplicateRule,
  onDeleteRule,
  onReorderRule,
  onToggleRuleEnabled,
}: RuleListProps) {
  const { t, summarizeActionLocalized } = useI18n();
  const [showTemplates, setShowTemplates] = useState(false);
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dropHint, setDropHint] = useState<{ idx: number; pos: 'before' | 'after' } | null>(null);

  if (!folder) {
    return (
      <section className="pane pane-rules">
        <div className="pane-header">
          <span className="pane-title">{t('rules.title')}</span>
        </div>
        <div className="empty-state">
          <Layers size={28} />
          <div>{t('rules.emptySelectFolder')}</div>
        </div>
      </section>
    );
  }

  return (
    <section className="pane pane-rules">
      <div className="pane-header">
        <span className="pane-title">{t('rules.title')} ({folder.rules.length})</span>
        <div style={{ display: 'flex', gap: 5 }}>
          <button
            className="btn btn-sm"
            onClick={onOpenRecommendations}
            title={t('rules.scanRecommendTitle')}
          >
            <ScanSearch size={13} />
            {t('rules.scanRecommend')}
          </button>
          <button
            className="btn btn-teal btn-sm"
            onClick={onOpenGenerator}
            title={t('rules.describeTitle')}
          >
            <Wand2 size={13} />
            {t('rules.describe')}
          </button>
          <div className="dropdown-menu-wrap">
            <button
              className="btn btn-sm"
              onClick={() => setShowTemplates((v) => !v)}
              title={t('rules.templatesTitle')}
            >
              <Sparkles size={13} />
              {t('rules.templates')}
            </button>
            {showTemplates && (
              <div className="dropdown-menu">
                {templates.map((tpl) => (
                  <button
                    key={tpl.id}
                    className="dropdown-item"
                    onClick={() => {
                      onAddTemplateRule(tpl);
                      setShowTemplates(false);
                    }}
                  >
                    <span style={{ fontWeight: 600 }}>{tpl.title}</span>
                    <span className="dropdown-item-sub">{tpl.description}</span>
                  </button>
                ))}
              </div>
            )}
          </div>
          <button className="btn btn-primary btn-sm" onClick={onAddBlankRule}>
            <Plus size={13} />
            {t('rules.new')}
          </button>
        </div>
      </div>

      <div className="folder-options-bar">
        <label style={{ display: 'flex', alignItems: 'center', gap: 6, cursor: 'pointer' }}>
          <input
            type="checkbox"
            checked={folder.recursive}
            onChange={(e) =>
              onUpdateFolder({ ...folder, recursive: e.target.checked })
            }
          />
          <span>{t('rules.includeSubfolders')}</span>
        </label>
        {folder.recursive && (
          <label style={{ display: 'flex', alignItems: 'center', gap: 6, color: 'var(--text-secondary)' }}>
            <span>{t('rules.maxDepth')}</span>
            <input
              type="number"
              min={1}
              max={10}
              className="input input-sm"
              style={{ width: 52 }}
              value={folder.maxDepth}
              onChange={(e) =>
                onUpdateFolder({
                  ...folder,
                  maxDepth: Math.max(1, Number(e.target.value) || 1),
                })
              }
            />
          </label>
        )}
      </div>

      <div className="pane-body">
        {folder.rules.length === 0 ? (
          <div className="empty-state" style={{ height: 'auto', paddingTop: 32 }}>
            <Sparkles size={26} />
            <div style={{ fontWeight: 600, color: 'var(--text-secondary)' }}>
              {t('rules.noRulesTitle', { folder: folder.name })}
            </div>
            <div style={{ fontSize: 12 }}>
              {t('rules.noRulesDesc')}
            </div>
            <button className="btn btn-teal btn-sm" onClick={onOpenGenerator}>
              <Wand2 size={13} />
              {t('rules.describeBtn')}
            </button>
          </div>
        ) : (
          folder.rules.map((rule: Rule, idx: number) => {
            const active = rule.id === selectedRuleId;
            const condCount = countLeafConditions(rule.conditions);
            const isDragging = dragIndex === idx;
            const dropClass =
              dropHint && dropHint.idx === idx && dragIndex !== idx
                ? dropHint.pos === 'before'
                  ? 'drop-before'
                  : 'drop-after'
                : '';
            return (
              <div
                key={rule.id}
                onDragOver={(e) => {
                  if (!e.dataTransfer.types.includes('application/x-filo-rule')) return;
                  e.preventDefault();
                  const rect = e.currentTarget.getBoundingClientRect();
                  const pos: 'before' | 'after' =
                    e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
                  if (!dropHint || dropHint.idx !== idx || dropHint.pos !== pos) {
                    setDropHint({ idx, pos });
                  }
                }}
                onDragLeave={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                    setDropHint((cur) => (cur?.idx === idx ? null : cur));
                  }
                }}
                onDrop={(e) => {
                  if (!e.dataTransfer.types.includes('application/x-filo-rule')) return;
                  e.preventDefault();
                  const rect = e.currentTarget.getBoundingClientRect();
                  const pos: 'before' | 'after' =
                    e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
                  let fromIdx = dragIndex;
                  try {
                    const raw = e.dataTransfer.getData('application/x-filo-rule');
                    if (raw) {
                      const parsed = JSON.parse(raw) as {
                        fromFolderId?: string;
                        fromIdx?: number;
                      };
                      if (parsed.fromFolderId === folder.id && typeof parsed.fromIdx === 'number') {
                        fromIdx = parsed.fromIdx;
                      }
                    }
                  } catch {
                    // ignore malformed drag payload
                  }
                  if (fromIdx !== null && fromIdx !== idx) {
                    onUpdateFolder({
                      ...folder,
                      rules: reorderList(folder.rules, fromIdx, idx, pos),
                    });
                  }
                  setDragIndex(null);
                  setDropHint(null);
                }}
                data-rule-color={rule.color ?? ''}
                className={`rule-card ${active ? 'active' : ''} ${
                  rule.enabled ? '' : 'disabled'
                } ${isDragging ? 'is-dragging' : ''} ${dropClass}`}
                onClick={() => onSelectRule(rule.id)}
              >
                <div className="rule-card-top">
                  <div className="rule-card-title">
                    <span
                      className="rule-drag-handle"
                      draggable
                      title={t('rules.dragTitle')}
                      onClick={(e) => e.stopPropagation()}
                      onDragStart={(e) => {
                        e.dataTransfer.effectAllowed = 'copyMove';
                        e.dataTransfer.setData(
                          'application/x-filo-rule',
                          JSON.stringify({
                            ruleId: rule.id,
                            fromFolderId: folder.id,
                            fromIdx: idx,
                          })
                        );
                        setDragIndex(idx);
                      }}
                      onDragEnd={() => {
                        setDragIndex(null);
                        setDropHint(null);
                      }}
                    >
                      <GripVertical size={13} />
                    </span>
                    <span className="badge" style={{ fontSize: 10, padding: '1px 6px' }}>
                      #{idx + 1}
                    </span>
                    <span title={rule.name}>{rule.name || t('rules.untitled')}</span>
                  </div>
                  <label
                    className="switch"
                    onClick={(e) => e.stopPropagation()}
                    title={rule.enabled ? t('rules.disableRule') : t('rules.enableRule')}
                  >
                    <input
                      type="checkbox"
                      checked={rule.enabled}
                      onChange={() => onToggleRuleEnabled(rule.id)}
                    />
                    <span className="switch-slider" />
                  </label>
                </div>

                <div className="rule-card-meta">
                  <span className="badge badge-accent">
                    {rule.matchMode === 'all'
                      ? t('rules.matchAll')
                      : rule.matchMode === 'any'
                        ? t('rules.matchAny')
                        : t('rules.matchNone')}{' '}
                    · {t('rules.condCount', { count: condCount, plural: condCount === 1 ? '' : 's' })}
                  </span>
                  {rule.actions.slice(0, 2).map((act) => (
                    <span key={act.id} className="badge">
                      {summarizeActionLocalized(act)}
                    </span>
                  ))}
                  {rule.actions.length > 2 && (
                    <span className="badge">
                      {t('rules.moreActions', { count: rule.actions.length - 2 })}
                    </span>
                  )}
                </div>

                <div
                  style={{
                    display: 'flex',
                    justifyContent: 'flex-end',
                    gap: 2,
                    marginTop: 6,
                  }}
                >
                  <button
                    className="icon-btn"
                    disabled={idx === 0}
                    title={t('rules.moveUp')}
                    onClick={(e) => {
                      e.stopPropagation();
                      onReorderRule(idx, idx - 1);
                    }}
                  >
                    <ArrowUp size={13} />
                  </button>
                  <button
                    className="icon-btn"
                    disabled={idx === folder.rules.length - 1}
                    title={t('rules.moveDown')}
                    onClick={(e) => {
                      e.stopPropagation();
                      onReorderRule(idx, idx + 1);
                    }}
                  >
                    <ArrowDown size={13} />
                  </button>
                  <button
                    className="icon-btn"
                    title={t('rules.duplicate')}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDuplicateRule(rule.id);
                    }}
                  >
                    <Copy size={13} />
                  </button>
                  <button
                    className="icon-btn danger"
                    title={t('rules.delete')}
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteRule(rule.id);
                    }}
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </section>
  );
}
