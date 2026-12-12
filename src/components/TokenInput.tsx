import { useRef, useState } from 'react';
import { useI18n } from '../i18n/I18nContext';
import { METADATA_TOKEN_PILLS, previewTokenString, TOKEN_PILLS } from '../utils/ruleHelpers';

interface TokenInputProps {
  value: string;
  placeholder?: string;
  onChange: (next: string) => void;
}

export function TokenInput({ value, placeholder, onChange }: TokenInputProps) {
  const { t, tokenLabel, tokenHint } = useI18n();
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [dropActive, setDropActive] = useState(false);
  const [showMoreTokens, setShowMoreTokens] = useState(false);

  const insertToken = (token: string, atPos?: number) => {
    const el = inputRef.current;
    if (!el) {
      onChange(value + token);
      return;
    }
    const start = atPos ?? el.selectionStart ?? value.length;
    const end = atPos !== undefined ? atPos : (el.selectionEnd ?? value.length);
    const next = value.slice(0, start) + token + value.slice(end);
    onChange(next);
    requestAnimationFrame(() => {
      el.focus();
      const pos = start + token.length;
      el.setSelectionRange(pos, pos);
    });
  };

  return (
    <div className="token-editor">
      <input
        ref={inputRef}
        type="text"
        className={`input input-sm mono ${dropActive ? 'token-drop-active' : ''}`}
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onDragOver={(e) => {
          if (!e.dataTransfer.types.includes('application/x-filo-token')) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = 'copy';
          if (!dropActive) setDropActive(true);
        }}
        onDragLeave={() => setDropActive(false)}
        onDrop={(e) => {
          if (!e.dataTransfer.types.includes('application/x-filo-token')) return;
          e.preventDefault();
          setDropActive(false);
          const token = e.dataTransfer.getData('application/x-filo-token');
          if (token) {
            insertToken(token);
          }
        }}
      />

      <div className="token-palette">
        {TOKEN_PILLS.map((pill) => (
          <button
            key={pill.token}
            type="button"
            draggable
            className="token-pill-btn"
            title={`${pill.token} — ${tokenHint(pill.token, pill.hint)} ${t('token.dragHintSuffix')}`}
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = 'copy';
              e.dataTransfer.setData('application/x-filo-token', pill.token);
              e.dataTransfer.setData('text/plain', pill.token);
            }}
            onClick={() => insertToken(pill.token)}
          >
            + {tokenLabel(pill.token, pill.label)}
          </button>
        ))}
        <button
          type="button"
          className="token-pill-btn"
          style={{
            background: 'transparent',
            borderStyle: 'dashed',
            color: 'var(--text-secondary)',
          }}
          onClick={() => setShowMoreTokens((v) => !v)}
        >
          {showMoreTokens
            ? t('token.hideMetadata')
            : t('token.showMoreMetadata', { count: METADATA_TOKEN_PILLS.length })}
        </button>
      </div>

      {showMoreTokens && (
        <div className="token-palette">
          {METADATA_TOKEN_PILLS.map((pill) => (
            <button
              key={pill.token}
              type="button"
              draggable
              className="token-pill-btn"
              title={`${pill.token} — ${tokenHint(pill.token, pill.hint)} ${t('token.dragHintSuffix')}`}
              onDragStart={(e) => {
                e.dataTransfer.effectAllowed = 'copy';
                e.dataTransfer.setData('application/x-filo-token', pill.token);
                e.dataTransfer.setData('text/plain', pill.token);
              }}
              onClick={() => insertToken(pill.token)}
            >
              + {tokenLabel(pill.token, pill.label)}
            </button>
          ))}
        </div>
      )}

      {value.trim() && (
        <div className="token-preview-box">
          <span>{t('token.samplePreview')}</span>
          <span className="token-preview-value">{previewTokenString(value)}</span>
        </div>
      )}
    </div>
  );
}
