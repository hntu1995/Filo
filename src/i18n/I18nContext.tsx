import { createContext, useContext, type ReactNode } from 'react';
import type {
  AccentColor,
  Action,
  AppLanguage,
  ConditionField,
  ConditionOperator,
  FileKind,
  ThemePreset,
} from '../types';
import { basename } from '../utils/ruleHelpers';
import {
  ACCENT_LABELS_VI,
  FIELD_GROUP_LABELS_VI,
  FIELD_LABELS_VI,
  KIND_LABELS_VI,
  OPERATOR_LABELS_VI,
  ORIENTATION_LABELS_VI,
  THEME_LABELS_VI,
  TOKEN_LABELS_VI,
  TRANSLATIONS,
  VIDEO_RES_LABELS_VI,
} from './translations';

interface I18nContextValue {
  lang: AppLanguage;
  t: (key: string, vars?: Record<string, string | number>) => string;
  fieldLabel: (field: ConditionField, fallback: string) => string;
  groupLabel: (group: string) => string;
  operatorLabel: (op: ConditionOperator, fallback: string) => string;
  kindLabel: (kind: FileKind, fallback: string) => string;
  orientationLabel: (value: string, fallback: string) => string;
  resolutionLabel: (value: string, fallback: string) => string;
  tokenLabel: (token: string, fallback: string) => string;
  tokenHint: (token: string, fallback: string) => string;
  themeLabel: (theme: ThemePreset, fallback: string) => string;
  accentLabel: (accent: AccentColor, fallback: string) => string;
  summarizeActionLocalized: (action: Action) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

export function translateKey(
  language: AppLanguage,
  key: string,
  vars?: Record<string, string | number>
): string {
  const dict = TRANSLATIONS[language] ?? TRANSLATIONS.en;
  let text = dict[key] ?? TRANSLATIONS.en[key] ?? key;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      text = text.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v));
    }
  }
  return text;
}

export function I18nProvider({
  language,
  children,
}: {
  language: AppLanguage;
  children: ReactNode;
}) {
  const t = (key: string, vars?: Record<string, string | number>): string =>
    translateKey(language, key, vars);

  const value: I18nContextValue = {
    lang: language,
    t,
    fieldLabel: (field, fallback) =>
      language === 'vi' ? FIELD_LABELS_VI[field] ?? fallback : fallback,
    groupLabel: (group) =>
      language === 'vi' ? FIELD_GROUP_LABELS_VI[group] ?? group : group,
    operatorLabel: (op, fallback) =>
      language === 'vi' ? OPERATOR_LABELS_VI[op] ?? fallback : fallback,
    kindLabel: (kind, fallback) =>
      language === 'vi' ? KIND_LABELS_VI[kind] ?? fallback : fallback,
    orientationLabel: (val, fallback) =>
      language === 'vi' ? ORIENTATION_LABELS_VI[val] ?? fallback : fallback,
    resolutionLabel: (val, fallback) =>
      language === 'vi' ? VIDEO_RES_LABELS_VI[val] ?? fallback : fallback,
    tokenLabel: (token, fallback) =>
      language === 'vi' ? TOKEN_LABELS_VI[token]?.label ?? fallback : fallback,
    tokenHint: (token, fallback) =>
      language === 'vi' ? TOKEN_LABELS_VI[token]?.hint ?? fallback : fallback,
    themeLabel: (theme, fallback) =>
      language === 'vi' ? THEME_LABELS_VI[theme] ?? fallback : fallback,
    accentLabel: (accent, fallback) =>
      language === 'vi' ? ACCENT_LABELS_VI[accent] ?? fallback : fallback,
    summarizeActionLocalized: (action) => {
      if (language !== 'vi') {
        switch (action.type) {
          case 'move':
            return action.destination ? `Move → ${basename(action.destination)}` : 'Move';
          case 'copy':
            return action.destination ? `Copy → ${basename(action.destination)}` : 'Copy';
          case 'rename':
            return `Rename (${action.pattern || '…'})`;
          case 'sortIntoSubfolder':
            return `Sort → ${action.pattern || '…'}`;
          case 'trash':
            return 'Recycle Bin';
          case 'deletePermanently':
            return 'Delete Permanently';
          case 'archiveZip':
            return `ZIP → ${action.destinationPattern || 'archive.zip'}`;
          case 'runCommand':
            return `Run ${action.command || 'command'}`;
          case 'continueMatching':
            return 'Continue matching';
        }
      }
      switch (action.type) {
        case 'move':
          return action.destination ? `Di chuyển → ${basename(action.destination)}` : 'Di chuyển';
        case 'copy':
          return action.destination ? `Sao chép → ${basename(action.destination)}` : 'Sao chép';
        case 'rename':
          return `Đổi tên (${action.pattern || '…'})`;
        case 'sortIntoSubfolder':
          return `Phân loại → ${action.pattern || '…'}`;
        case 'trash':
          return 'Thùng rác';
        case 'deletePermanently':
          return 'Xóa vĩnh viễn';
        case 'archiveZip':
          return `ZIP → ${action.destinationPattern || 'archive.zip'}`;
        case 'runCommand':
          return `Chạy ${action.command || 'lệnh'}`;
        case 'continueMatching':
          return 'Tiếp tục xét';
      }
    },
  };

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error('useI18n must be used inside I18nProvider');
  }
  return ctx;
}
