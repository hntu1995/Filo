import { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Check,
  Eye,
  FolderKanban,
  Languages,
  Palette,
  Pause,
  Play,
  Settings,
  Wand2,
  Zap,
} from 'lucide-react';
import { useI18n } from '../i18n/I18nContext';
import type { AccentColor, AppLanguage, EngineStatus, ThemePreset } from '../types';
import { ACCENT_COLORS, THEME_PRESETS } from '../utils/themes';

interface TopBarProps {
  status: EngineStatus | null;
  paused: boolean;
  hasSelectedFolder: boolean;
  activityCount: number;
  saveState: 'saved' | 'saving' | 'error';
  theme: ThemePreset;
  accent: AccentColor;
  language: AppLanguage;
  onChangeTheme: (theme: ThemePreset) => void;
  onChangeAccent: (accent: AccentColor) => void;
  onChangeLanguage: (language: AppLanguage) => void;
  onTogglePause: () => void;
  onRunAllNow: () => void;
  onOpenGenerator: () => void;
  onOpenPreview: () => void;
  onOpenActivity: () => void;
  onOpenSettings: () => void;
}

export function TopBar({
  status,
  paused,
  hasSelectedFolder,
  activityCount,
  saveState,
  theme,
  accent,
  language,
  onChangeTheme,
  onChangeAccent,
  onChangeLanguage,
  onTogglePause,
  onRunAllNow,
  onOpenGenerator,
  onOpenPreview,
  onOpenActivity,
  onOpenSettings,
}: TopBarProps) {
  const { t, themeLabel, accentLabel } = useI18n();
  const [showPalette, setShowPalette] = useState(false);
  const paletteWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!showPalette) return;
    const handleOutside = (e: MouseEvent) => {
      if (paletteWrapRef.current && !paletteWrapRef.current.contains(e.target as Node)) {
        setShowPalette(false);
      }
    };
    window.addEventListener('mousedown', handleOutside);
    return () => window.removeEventListener('mousedown', handleOutside);
  }, [showPalette]);

  return (
    <header className="topbar">
      <div className="brand">
        <div className="brand-mark">
          <FolderKanban size={17} />
        </div>
        <div>
          <div className="brand-title">Filo</div>
          <div className="brand-sub">{t('topbar.subtitle')}</div>
        </div>
      </div>

      <div className="topbar-center">
        <div className={`status-pill ${paused ? 'paused' : 'watching'}`}>
          <span className="status-dot" />
          {paused
            ? t('topbar.watchingPaused')
            : t('topbar.watchingFolders', {
                count: status?.activeFolderCount ?? 0,
                plural: (status?.activeFolderCount ?? 0) === 1 ? '' : 's',
              })}
        </div>
        <button
          className="btn btn-sm"
          onClick={onTogglePause}
          title={paused ? t('topbar.resumeTitle') : t('topbar.pauseTitle')}
        >
          {paused ? <Play size={13} /> : <Pause size={13} />}
          {paused ? t('topbar.resume') : t('topbar.pause')}
        </button>
        <span style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
          {saveState === 'saving'
            ? t('topbar.saving')
            : saveState === 'error'
              ? t('topbar.saveError')
              : t('topbar.saved')}
        </span>
      </div>

      <div className="topbar-actions">
        <button
          className="btn btn-sm"
          onClick={onOpenGenerator}
          disabled={!hasSelectedFolder}
          title={t('topbar.describeRuleTitle')}
        >
          <Wand2 size={14} />
          {t('topbar.describeRule')}
        </button>
        <button
          className="btn btn-teal btn-sm"
          onClick={onOpenPreview}
          disabled={!hasSelectedFolder}
          title={t('topbar.dryRunTitle')}
        >
          <Eye size={14} />
          {t('topbar.dryRun')}
        </button>
        <button
          className="btn btn-primary btn-sm"
          onClick={onRunAllNow}
          title={t('topbar.runAllTitle')}
        >
          <Zap size={14} />
          {t('topbar.runAll')}
        </button>
        <button className="btn btn-sm" onClick={onOpenActivity}>
          <Activity size={14} />
          {t('topbar.activity')}
          {activityCount > 0 && <span className="badge badge-accent">{activityCount}</span>}
        </button>
        <button
          className="btn btn-sm"
          onClick={() => onChangeLanguage(language === 'en' ? 'vi' : 'en')}
          title={t('topbar.langTooltip')}
          style={{ padding: '4px 8px', gap: 5 }}
        >
          <Languages size={14} />
          <span>{language === 'vi' ? 'VI' : 'EN'}</span>
        </button>
        <div ref={paletteWrapRef}>
          <button
            className={`icon-btn ${showPalette ? 'active' : ''}`}
            onClick={() => setShowPalette((v) => !v)}
            title={t('topbar.paletteTitle')}
          >
            <Palette size={17} />
          </button>
          {showPalette && (
            <div className="theme-popover" role="dialog" aria-label={t('topbar.appearance')}>
              <div>
                <div className="theme-popover-title">{t('topbar.theme')}</div>
                <div className="theme-grid">
                  {THEME_PRESETS.map((preset) => (
                    <button
                      key={preset.id}
                      type="button"
                      className={`theme-tile ${theme === preset.id ? 'active' : ''}`}
                      onClick={() => onChangeTheme(preset.id)}
                    >
                      <span
                        className="theme-preview-chip"
                        style={{
                          background: `linear-gradient(135deg, ${preset.canvas} 50%, ${preset.card} 50%)`,
                        }}
                      />
                      <span>{themeLabel(preset.id, preset.label)}</span>
                    </button>
                  ))}
                </div>
              </div>
              <div>
                <div className="theme-popover-title">{t('topbar.accentColor')}</div>
                <div className="swatch-row">
                  {ACCENT_COLORS.map((color) => (
                    <button
                      key={color.id}
                      type="button"
                      className={`swatch-dot ${accent === color.id ? 'active' : ''}`}
                      style={{ backgroundColor: color.hex }}
                      title={accentLabel(color.id, color.label)}
                      onClick={() => onChangeAccent(color.id)}
                    >
                      {accent === color.id && <Check size={12} color="#ffffff" strokeWidth={3} />}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}
        </div>
        <button className="icon-btn" onClick={onOpenSettings} title={t('topbar.settingsTitle')}>
          <Settings size={17} />
        </button>
      </div>
    </header>
  );
}
