import { useEffect, useRef, useState } from 'react';
import {
  CheckCircle2,
  FileSearch,
  FlaskConical,
  Sparkles,
  X,
  XCircle,
} from 'lucide-react';
import type { FilePreviewResult, Rule, WatchedFolder } from '../types';
import { api } from '../api';
import { useI18n } from '../i18n/I18nContext';
import { moveConditionNode } from '../utils/dndTree';
import { basename, formatBytes } from '../utils/ruleHelpers';
import { ACCENT_COLORS } from '../utils/themes';
import { ActionListEditor } from './ActionListEditor';
import { ConditionGroupEditor } from './ConditionGroupEditor';

interface RuleEditorProps {
  folder: WatchedFolder | null;
  rule: Rule | null;
  onChangeRule: (updated: Rule) => void;
}

export function RuleEditor({ folder, rule, onChangeRule }: RuleEditorProps) {
  const { t, accentLabel, kindLabel } = useI18n();
  const [sampleFiles, setSampleFiles] = useState<string[]>([]);
  const [testFilePath, setTestFilePath] = useState<string>('');
  const [testResult, setTestResult] = useState<FilePreviewResult | null>(null);
  const [testError, setTestError] = useState<string | null>(null);
  const editorScrollRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    setTestResult(null);
    setTestError(null);
    if (!folder) {
      setSampleFiles([]);
      setTestFilePath('');
      return;
    }
    api
      .listFolderSampleFiles(folder.path, 25)
      .then((list) => {
        setSampleFiles(list);
        if (list.length > 0 && !testFilePath.startsWith(folder.path)) {
          setTestFilePath(list[0]);
        }
      })
      .catch(() => setSampleFiles([]));
  }, [folder?.id, folder?.path]);

  useEffect(() => {
    setTestResult(null);
    setTestError(null);
    if (editorScrollRef.current) {
      editorScrollRef.current.scrollTop = 0;
    }
  }, [rule?.id]);

  useEffect(() => {
    if (!folder || !rule || !testFilePath) {
      setTestResult(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      api
        .testRuleOnFile(folder.path, testFilePath, rule)
        .then((res) => {
          if (!cancelled) {
            setTestResult(res);
            setTestError(null);
          }
        })
        .catch((err) => {
          if (!cancelled) {
            setTestResult(null);
            setTestError(String(err));
          }
        });
    }, 180);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [folder?.path, testFilePath, rule]);

  if (!folder || !rule) {
    return (
      <main className="pane pane-editor">
        <div className="empty-state">
          <Sparkles size={32} />
          <div style={{ fontSize: 15, fontWeight: 600, color: 'var(--text-secondary)' }}>
            {t('editor.empty')}
          </div>
        </div>
      </main>
    );
  }

  const ruleEval = testResult?.ruleResults[0];

  const handleBrowseTestFile = async () => {
    const picked = await api.pickFile('Select a file to test this rule against');
    if (picked) {
      setTestFilePath(picked);
    }
  };

  return (
    <main className="pane pane-editor">
      <div className="pane-header">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, flex: 1, minWidth: 0 }}>
          <input
            type="text"
            className="input"
            style={{ fontWeight: 600, fontSize: 14, flex: '1 1 260px', maxWidth: 460 }}
            value={rule.name}
            placeholder={t('editor.ruleNamePlaceholder')}
            onChange={(e) => onChangeRule({ ...rule, name: e.target.value })}
          />
          <label
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: 7,
              color: 'var(--text-secondary)',
              fontSize: 12.5,
            }}
          >
            <span className="switch">
              <input
                type="checkbox"
                checked={rule.enabled}
                onChange={(e) => onChangeRule({ ...rule, enabled: e.target.checked })}
              />
              <span className="switch-slider" />
            </span>
            {rule.enabled ? t('editor.enabled') : t('editor.disabled')}
          </label>
          <div
            className="swatch-row"
            title={t('editor.colorTagTitle')}
            style={{ marginLeft: 4, gap: 5 }}
          >
            <button
              type="button"
              className={`swatch-dot swatch-dot-sm swatch-dot-none ${
                !rule.color ? 'active' : ''
              }`}
              title={t('editor.noColorTag')}
              onClick={() => onChangeRule({ ...rule, color: null })}
            >
              ×
            </button>
            {ACCENT_COLORS.map((c) => (
              <button
                key={c.id}
                type="button"
                className={`swatch-dot swatch-dot-sm ${rule.color === c.id ? 'active' : ''}`}
                style={{ backgroundColor: c.hex }}
                title={t('editor.tagPrefix', { label: accentLabel(c.id, c.label) })}
                onClick={() =>
                  onChangeRule({ ...rule, color: rule.color === c.id ? null : c.id })
                }
              />
            ))}
          </div>
        </div>
        <span className="badge">{folder.name}</span>
      </div>

      <div className="editor-scroll" ref={editorScrollRef}>
        <div className="editor-section">
          <div className="section-header">
            <span className="section-title">
              <span className="logic-tag logic-tag-if">{t('editor.ifBadge')}</span>
              {t('editor.ifTitle')}
            </span>
            {testResult && ruleEval && (
              <span className={`badge ${ruleEval.matched ? 'badge-green' : 'badge-red'}`}>
                {ruleEval.matched ? <CheckCircle2 size={12} /> : <XCircle size={12} />}
                {ruleEval.matched ? t('editor.matchedTestFile') : t('editor.notMatchedTestFile')}
              </span>
            )}
          </div>

          <ConditionGroupEditor
            matchMode={rule.matchMode}
            nodes={rule.conditions}
            evalResults={ruleEval?.conditionResults}
            onChangeMatchMode={(matchMode) => onChangeRule({ ...rule, matchMode })}
            onChangeNodes={(conditions) => onChangeRule({ ...rule, conditions })}
            onMoveConditionNode={(sourceId, targetId, position) =>
              onChangeRule({
                ...rule,
                conditions: moveConditionNode(
                  rule.conditions,
                  sourceId,
                  targetId,
                  position
                ),
              })
            }
          />
        </div>

        <div className="editor-section">
          <div className="section-header">
            <span className="section-title">
              <span className="logic-tag logic-tag-then">{t('editor.thenBadge')}</span>
              {t('editor.thenTitle')}
            </span>
            <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
              {t('editor.thenSubtitle')}
            </span>
          </div>

          <ActionListEditor
            actions={rule.actions}
            onChange={(actions) => onChangeRule({ ...rule, actions })}
          />
        </div>
      </div>

      <div className="tester-bar">
        <div className="tester-header">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <FlaskConical size={15} color="#5eead4" />
            <strong style={{ fontSize: 12.5 }}>{t('editor.testerTitle')}</strong>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 7, flex: 1, justifyContent: 'flex-end' }}>
            {sampleFiles.length > 0 && (
              <select
                className="select select-sm"
                style={{ maxWidth: 280 }}
                value={sampleFiles.includes(testFilePath) ? testFilePath : ''}
                onChange={(e) => setTestFilePath(e.target.value)}
              >
                <option value="">{t('editor.chooseSample')}</option>
                {sampleFiles.map((fp) => (
                  <option key={fp} value={fp}>
                    {basename(fp)}
                  </option>
                ))}
              </select>
            )}

            <button className="btn btn-sm" onClick={handleBrowseTestFile}>
              <FileSearch size={13} />
              {t('editor.pickFile')}
            </button>

            {testFilePath && (
              <button
                className="icon-btn"
                title="Clear test file"
                onClick={() => {
                  setTestFilePath('');
                  setTestResult(null);
                }}
              >
                <X size={13} />
              </button>
            )}
          </div>
        </div>

        {testError && (
          <div style={{ marginTop: 8, fontSize: 12, color: '#fda4af' }}>{testError}</div>
        )}

        {testResult && (
          <div className="tester-result">
            <div style={{ display: 'flex', flexDirection: 'column', gap: 2, minWidth: 0 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                <span className={`badge ${testResult.matched ? 'badge-green' : 'badge-red'}`}>
                  {testResult.matched ? t('preview.badgeMatch') : t('preview.badgeSkip')}
                </span>
                <strong className="mono" style={{ fontSize: 12 }}>
                  {testResult.fileName}
                </strong>
                <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                  ({kindLabel(testResult.kind, testResult.kind)} · {formatBytes(testResult.sizeBytes)})
                </span>
              </div>
              {testResult.ignoredReason && (
                <div style={{ fontSize: 11.5, color: '#fcd34d' }}>
                  Ignored: {testResult.ignoredReason}
                </div>
              )}
              {testResult.finalTargetPath && (
                <div style={{ fontSize: 11.5, color: '#5eead4' }} className="mono">
                  → {testResult.finalTargetPath}
                </div>
              )}
            </div>

            {ruleEval && ruleEval.plannedActions.length > 0 && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
                {ruleEval.plannedActions.map((pa, idx) => (
                  <span key={idx} className="badge badge-accent">
                    {pa.description}
                  </span>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </main>
  );
}
