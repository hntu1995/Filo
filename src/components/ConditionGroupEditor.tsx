import { useState } from 'react';
import {
  CheckCircle2,
  FolderTree,
  GripVertical,
  Plus,
  Trash2,
  XCircle,
} from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type {
  ConditionEvalResult,
  ConditionField,
  ConditionLeaf,
  ConditionNode,
  ConditionOperator,
  DurationUnit,
  FileKind,
  MatchMode,
  SizeUnit,
} from '../types';
import type { DropPosition } from '../utils/dndTree';
import {
  BOOLEAN_FIELDS,
  createConditionGroup,
  createConditionLeaf,
  DATE_FIELDS,
  defaultValueForField,
  FIELD_OPTIONS,
  getOperatorsForField,
  KIND_OPTIONS,
  NUMBER_FIELDS,
  numberUnitSuffix,
  ORIENTATION_OPTIONS,
  TEXT_CASE_FIELDS,
  VIDEO_RESOLUTION_OPTIONS,
} from '../utils/ruleHelpers';

const FIELD_GROUPS = Array.from(
  FIELD_OPTIONS.reduce((acc, item) => {
    const existing = acc.get(item.group) ?? [];
    existing.push(item);
    acc.set(item.group, existing);
    return acc;
  }, new Map<string, typeof FIELD_OPTIONS>())
);

interface ConditionGroupEditorProps {
  groupId?: string;
  matchMode: MatchMode;
  nodes: ConditionNode[];
  evalResults?: ConditionEvalResult[];
  nested?: boolean;
  onChangeMatchMode: (mode: MatchMode) => void;
  onChangeNodes: (nodes: ConditionNode[]) => void;
  onMoveConditionNode?: (
    sourceId: string,
    targetId: string,
    position: DropPosition
  ) => void;
  onRemoveSelf?: () => void;
}

export function ConditionGroupEditor({
  groupId = '__ROOT__',
  matchMode,
  nodes,
  evalResults,
  nested = false,
  onChangeMatchMode,
  onChangeNodes,
  onMoveConditionNode,
  onRemoveSelf,
}: ConditionGroupEditorProps) {
  const { t } = useI18n();
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [dropItemHint, setDropItemHint] = useState<{
    id: string;
    pos: 'before' | 'after';
  } | null>(null);
  const [dropInsideGroup, setDropInsideGroup] = useState(false);

  const evalMap = new Map<string, ConditionEvalResult>();
  if (evalResults) {
    for (const r of evalResults) {
      evalMap.set(r.nodeId, r);
    }
  }

  const updateNodeAt = (idx: number, updated: ConditionNode) => {
    const next = [...nodes];
    next[idx] = updated;
    onChangeNodes(next);
  };

  const removeNodeAt = (idx: number) => {
    onChangeNodes(nodes.filter((_, i) => i !== idx));
  };

  const handleGroupDropOver = (e: React.DragEvent) => {
    if (!e.dataTransfer.types.includes('application/x-filo-condition')) return;
    e.preventDefault();
    e.stopPropagation();
    e.dataTransfer.dropEffect = 'move';
    if (!dropInsideGroup) setDropInsideGroup(true);
  };

  const handleGroupDrop = (e: React.DragEvent) => {
    if (!e.dataTransfer.types.includes('application/x-filo-condition')) return;
    e.preventDefault();
    e.stopPropagation();
    setDropInsideGroup(false);
    setDropItemHint(null);
    const sourceId = e.dataTransfer.getData('application/x-filo-condition');
    if (sourceId && sourceId !== groupId && onMoveConditionNode) {
      onMoveConditionNode(sourceId, groupId, 'inside');
    }
  };

  return (
    <div
      className={`condition-group ${nested ? 'nested' : ''} ${
        dropInsideGroup ? 'group-drop-inside' : ''
      }`}
    >
      <div
        className="condition-group-bar"
        onDragOver={handleGroupDropOver}
        onDragLeave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
            setDropInsideGroup(false);
          }
        }}
        onDrop={handleGroupDrop}
      >
        <div className="condition-sentence">
          {nested && (
            <span
              className="rule-drag-handle"
              draggable
              title={t('cond.dragGroupTitle')}
              onDragStart={(e) => {
                e.stopPropagation();
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('application/x-filo-condition', groupId);
                setDraggingId(groupId);
              }}
              onDragEnd={() => {
                setDraggingId(null);
                setDropItemHint(null);
                setDropInsideGroup(false);
              }}
            >
              <GripVertical size={13} />
            </span>
          )}
          <span>{t('cond.ifPrefix')}</span>
          <select
            className="select select-sm"
            value={matchMode}
            onChange={(e) => onChangeMatchMode(e.target.value as MatchMode)}
          >
            <option value="all">{t('cond.modeAll')}</option>
            <option value="any">{t('cond.modeAny')}</option>
            <option value="none">{t('cond.modeNone')}</option>
          </select>
          <span>{t('cond.ofFollowing')}</span>
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <button
            className="btn btn-sm"
            onClick={() => onChangeNodes([...nodes, createConditionLeaf('extension')])}
          >
            <Plus size={12} />
            {t('cond.addCondition')}
          </button>
          <button
            className="btn btn-sm"
            onClick={() => onChangeNodes([...nodes, createConditionGroup()])}
            title={t('cond.addSubgroupTitle')}
          >
            <FolderTree size={12} />
            {t('cond.addSubgroup')}
          </button>
          {nested && onRemoveSelf && (
            <button
              className="icon-btn danger"
              onClick={onRemoveSelf}
              title={t('cond.removeGroupTitle')}
            >
              <Trash2 size={13} />
            </button>
          )}
        </div>
      </div>

      {nodes.length === 0 ? (
        <div
          style={{ fontSize: 12, color: 'var(--amber)', padding: '6px 2px' }}
          onDragOver={handleGroupDropOver}
          onDragLeave={() => setDropInsideGroup(false)}
          onDrop={handleGroupDrop}
        >
          {t('cond.emptyGroup')}
        </div>
      ) : (
        nodes.map((node, idx) => {
          const ev = evalMap.get(node.id);
          const joiner =
            matchMode === 'all'
              ? t('common.andJoin')
              : matchMode === 'any'
                ? t('common.or')
                : t('common.nor');
          const dropClass =
            dropItemHint && dropItemHint.id === node.id
              ? dropItemHint.pos === 'before'
                ? 'drop-before'
                : 'drop-after'
              : '';
          return (
            <div
              key={node.id}
              className={`${dropClass} ${draggingId === node.id ? 'is-dragging' : ''}`}
              onDragOver={(e) => {
                if (!e.dataTransfer.types.includes('application/x-filo-condition')) return;
                e.preventDefault();
                e.stopPropagation();
                const rect = e.currentTarget.getBoundingClientRect();
                const pos: 'before' | 'after' =
                  e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
                if (!dropItemHint || dropItemHint.id !== node.id || dropItemHint.pos !== pos) {
                  setDropItemHint({ id: node.id, pos });
                }
              }}
              onDragLeave={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
                  setDropItemHint((cur) => (cur?.id === node.id ? null : cur));
                }
              }}
              onDrop={(e) => {
                if (!e.dataTransfer.types.includes('application/x-filo-condition')) return;
                e.preventDefault();
                e.stopPropagation();
                const rect = e.currentTarget.getBoundingClientRect();
                const pos: 'before' | 'after' =
                  e.clientY - rect.top < rect.height / 2 ? 'before' : 'after';
                const sourceId = e.dataTransfer.getData('application/x-filo-condition');
                setDropItemHint(null);
                setDraggingId(null);
                if (sourceId && sourceId !== node.id && onMoveConditionNode) {
                  onMoveConditionNode(sourceId, node.id, pos);
                }
              }}
            >
              {idx > 0 && (
                <div className="condition-joiner">
                  <span>{joiner}</span>
                </div>
              )}
              {node.nodeType === 'group' ? (
                <ConditionGroupEditor
                  groupId={node.id}
                  matchMode={node.matchMode}
                  nodes={node.children}
                  evalResults={ev?.children}
                  nested
                  onChangeMatchMode={(mode) =>
                    updateNodeAt(idx, { ...node, matchMode: mode })
                  }
                  onChangeNodes={(children) =>
                    updateNodeAt(idx, { ...node, children })
                  }
                  onMoveConditionNode={onMoveConditionNode}
                  onRemoveSelf={() => removeNodeAt(idx)}
                />
              ) : (
                <ConditionRow
                  leaf={node}
                  evalResult={ev}
                  onDragStart={() => setDraggingId(node.id)}
                  onDragEnd={() => {
                    setDraggingId(null);
                    setDropItemHint(null);
                  }}
                  onChange={(updated) => updateNodeAt(idx, updated)}
                  onRemove={() => removeNodeAt(idx)}
                />
              )}
            </div>
          );
        })
      )}
    </div>
  );
}

interface ConditionRowProps {
  leaf: ConditionLeaf;
  evalResult?: ConditionEvalResult;
  onDragStart: () => void;
  onDragEnd: () => void;
  onChange: (updated: ConditionLeaf) => void;
  onRemove: () => void;
}

function ConditionRow({
  leaf,
  evalResult,
  onDragStart,
  onDragEnd,
  onChange,
  onRemove,
}: ConditionRowProps) {
  const { t, fieldLabel, groupLabel, operatorLabel } = useI18n();
  const operators = getOperatorsForField(leaf.field);

  const handleFieldChange = (field: ConditionField) => {
    const nextOps = getOperatorsForField(field);
    const keepOp = nextOps.some((o) => o.value === leaf.operator)
      ? leaf.operator
      : nextOps[0].value;
    onChange({
      ...leaf,
      field,
      operator: keepOp,
      value: defaultValueForField(field),
    });
  };

  const rowClass = evalResult
    ? evalResult.matched
      ? 'condition-row eval-pass'
      : 'condition-row eval-fail'
    : 'condition-row';

  return (
    <div className={rowClass}>
      <span
        className="rule-drag-handle"
        draggable
        title={t('cond.dragRowTitle')}
        onDragStart={(e) => {
          e.stopPropagation();
          e.dataTransfer.effectAllowed = 'move';
          e.dataTransfer.setData('application/x-filo-condition', leaf.id);
          onDragStart();
        }}
        onDragEnd={onDragEnd}
      >
        <GripVertical size={13} />
      </span>
      <select
        className="select select-sm"
        value={leaf.field}
        onChange={(e) => handleFieldChange(e.target.value as ConditionField)}
      >
        {FIELD_GROUPS.map(([group, opts]) => (
          <optgroup key={group} label={groupLabel(group)}>
            {opts.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {fieldLabel(opt.value, opt.label)}
              </option>
            ))}
          </optgroup>
        ))}
      </select>

      <select
        className="select select-sm"
        value={leaf.operator}
        onChange={(e) =>
          onChange({ ...leaf, operator: e.target.value as ConditionOperator })
        }
      >
        {operators.map((op) => (
          <option key={op.value} value={op.value}>
            {operatorLabel(op.value, op.label)}
          </option>
        ))}
      </select>

      <ValueControl leaf={leaf} onChange={onChange} />

      {TEXT_CASE_FIELDS.has(leaf.field) && (
        <label
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: 4,
            fontSize: 11.5,
            color: 'var(--text-muted)',
            cursor: 'pointer',
          }}
          title={t('cond.caseSensitiveTitle')}
        >
          <input
            type="checkbox"
            checked={leaf.caseSensitive}
            onChange={(e) => onChange({ ...leaf, caseSensitive: e.target.checked })}
          />
          Aa
        </label>
      )}

      {evalResult && (
        <span
          className={`badge ${evalResult.matched ? 'badge-green' : 'badge-red'}`}
          title={evalResult.detail}
          style={{ marginLeft: 'auto' }}
        >
          {evalResult.matched ? <CheckCircle2 size={11} /> : <XCircle size={11} />}
          {evalResult.matched ? t('cond.pass') : t('cond.fail')}
        </span>
      )}

      <button
        className="icon-btn danger"
        style={evalResult ? undefined : { marginLeft: 'auto' }}
        onClick={onRemove}
        title={t('cond.removeCondition')}
      >
        <Trash2 size={13} />
      </button>
    </div>
  );
}

function ValueControl({
  leaf,
  onChange,
}: {
  leaf: ConditionLeaf;
  onChange: (updated: ConditionLeaf) => void;
}) {
  const { t, kindLabel, orientationLabel, resolutionLabel } = useI18n();
  const { field, operator, value } = leaf;

  if (field === 'kind') {
    return (
      <select
        className="select select-sm"
        value={value.kind ?? 'image'}
        onChange={(e) =>
          onChange({ ...leaf, value: { ...value, kind: e.target.value as FileKind } })
        }
      >
        {KIND_OPTIONS.map((k) => (
          <option key={k.value} value={k.value}>
            {kindLabel(k.value, k.label)}
          </option>
        ))}
      </select>
    );
  }

  if (field === 'size') {
    return (
      <>
        <input
          type="number"
          min={0}
          step="any"
          className="input input-sm"
          style={{ width: 82 }}
          value={value.number ?? 0}
          onChange={(e) =>
            onChange({
              ...leaf,
              value: { ...value, number: Number(e.target.value) || 0 },
            })
          }
        />
        {operator === 'between' && (
          <>
            <span style={{ color: 'var(--text-muted)' }}>{t('common.and')}</span>
            <input
              type="number"
              min={0}
              step="any"
              className="input input-sm"
              style={{ width: 82 }}
              value={value.numberMax ?? 0}
              onChange={(e) =>
                onChange({
                  ...leaf,
                  value: { ...value, numberMax: Number(e.target.value) || 0 },
                })
              }
            />
          </>
        )}
        <select
          className="select select-sm"
          value={value.sizeUnit ?? 'mb'}
          onChange={(e) =>
            onChange({
              ...leaf,
              value: { ...value, sizeUnit: e.target.value as SizeUnit },
            })
          }
        >
          <option value="bytes">{t('cond.unitBytes')}</option>
          <option value="kb">{t('cond.unitKb')}</option>
          <option value="mb">{t('cond.unitMb')}</option>
          <option value="gb">{t('cond.unitGb')}</option>
        </select>
      </>
    );
  }

  if (BOOLEAN_FIELDS.has(field)) {
    return (
      <select
        className="select select-sm"
        value={(value.boolVal ?? true) ? 'true' : 'false'}
        onChange={(e) =>
          onChange({ ...leaf, value: { ...value, boolVal: e.target.value === 'true' } })
        }
      >
        <option value="true">{t('common.yesTrue')}</option>
        <option value="false">{t('common.noFalse')}</option>
      </select>
    );
  }

  if (field === 'imageOrientation') {
    return (
      <select
        className="select select-sm"
        value={value.text ?? 'landscape'}
        onChange={(e) =>
          onChange({ ...leaf, value: { ...value, text: e.target.value } })
        }
      >
        {ORIENTATION_OPTIONS.map((o) => (
          <option key={o.value} value={o.value}>
            {orientationLabel(o.value, o.label)}
          </option>
        ))}
      </select>
    );
  }

  if (field === 'videoResolution') {
    return (
      <select
        className="select select-sm"
        value={value.text ?? '1080p'}
        onChange={(e) =>
          onChange({ ...leaf, value: { ...value, text: e.target.value } })
        }
      >
        {VIDEO_RESOLUTION_OPTIONS.map((r) => (
          <option key={r.value} value={r.value}>
            {resolutionLabel(r.value, r.label)}
          </option>
        ))}
      </select>
    );
  }

  if (NUMBER_FIELDS.has(field)) {
    const suffix = numberUnitSuffix(field);
    const localizedSuffix =
      suffix === 'px'
        ? t('cond.suffixPx')
        : suffix === 'pages'
          ? t('cond.suffixPages')
          : suffix === 'kbps'
            ? t('cond.suffixKbps')
            : suffix === 'fps'
              ? t('cond.suffixFps')
              : suffix === 'sec'
                ? t('cond.suffixSec')
                : null;
    return (
      <>
        <input
          type="number"
          min={0}
          step="any"
          className="input input-sm"
          style={{ width: 82 }}
          value={value.number ?? 0}
          onChange={(e) =>
            onChange({
              ...leaf,
              value: { ...value, number: Math.max(0, Number(e.target.value) || 0) },
            })
          }
        />
        {operator === 'between' && (
          <>
            <span style={{ color: 'var(--text-muted)' }}>{t('common.and')}</span>
            <input
              type="number"
              min={0}
              step="any"
              className="input input-sm"
              style={{ width: 82 }}
              value={value.numberMax ?? 0}
              onChange={(e) =>
                onChange({
                  ...leaf,
                  value: { ...value, numberMax: Math.max(0, Number(e.target.value) || 0) },
                })
              }
            />
          </>
        )}
        {localizedSuffix && (
          <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>{localizedSuffix}</span>
        )}
      </>
    );
  }

  if (DATE_FIELDS.has(field)) {
    if (operator === 'inLast' || operator === 'notInLast') {
      return (
        <>
          <input
            type="number"
            min={1}
            className="input input-sm"
            style={{ width: 72 }}
            value={value.durationAmount ?? 7}
            onChange={(e) =>
              onChange({
                ...leaf,
                value: {
                  ...value,
                  durationAmount: Math.max(1, Number(e.target.value) || 1),
                },
              })
            }
          />
          <select
            className="select select-sm"
            value={value.durationUnit ?? 'days'}
            onChange={(e) =>
              onChange({
                ...leaf,
                value: { ...value, durationUnit: e.target.value as DurationUnit },
              })
            }
          >
            <option value="minutes">{t('cond.unitMinutes')}</option>
            <option value="hours">{t('cond.unitHours')}</option>
            <option value="days">{t('cond.unitDays')}</option>
            <option value="weeks">{t('cond.unitWeeks')}</option>
            <option value="months">{t('cond.unitMonths')}</option>
          </select>
        </>
      );
    }

    return (
      <input
        type="date"
        className="input input-sm"
        value={(value.date ?? '').slice(0, 10)}
        onChange={(e) =>
          onChange({ ...leaf, value: { ...value, date: e.target.value } })
        }
      />
    );
  }

  const placeholder =
    field === 'extension'
      ? 'e.g. pdf'
      : field === 'sourceDomain'
        ? 'e.g. github.com'
        : field === 'camera'
          ? 'e.g. iPhone 16'
          : field === 'videoCodec'
            ? 'e.g. H.264 / HEVC'
            : field === 'audioArtist'
              ? 'e.g. Daft Punk'
              : field === 'archiveContents'
                ? 'e.g. README.md'
                : operator === 'matchesRegex'
                  ? 'e.g. invoice_(\\d{4})'
                  : t('cond.placeholderText');

  return (
    <input
      type="text"
      className="input input-sm"
      style={{ minWidth: 165, flex: '1 1 160px' }}
      placeholder={placeholder}
      value={value.text ?? ''}
      onChange={(e) =>
        onChange({ ...leaf, value: { ...value, text: e.target.value } })
      }
    />
  );
}
