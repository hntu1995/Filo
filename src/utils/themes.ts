import type { AccentColor, ThemePreset } from '../types';

export interface ThemeMeta {
  id: ThemePreset;
  label: string;
  canvas: string;
  card: string;
}

export interface AccentMeta {
  id: AccentColor;
  label: string;
  hex: string;
}

export const THEME_PRESETS: ThemeMeta[] = [
  { id: 'midnight', label: 'Midnight', canvas: '#0b0f17', card: '#1a2334' },
  { id: 'daylight', label: 'Daylight', canvas: '#f4f6fb', card: '#ffffff' },
  { id: 'nordic', label: 'Nordic', canvas: '#12171d', card: '#222d38' },
  { id: 'sunset', label: 'Sunset', canvas: '#140f19', card: '#2b1f36' },
];

export const ACCENT_COLORS: AccentMeta[] = [
  { id: 'indigo', label: 'Indigo', hex: '#6366f1' },
  { id: 'ocean', label: 'Ocean', hex: '#0ea5e9' },
  { id: 'emerald', label: 'Emerald', hex: '#10b981' },
  { id: 'amber', label: 'Amber', hex: '#f59e0b' },
  { id: 'rose', label: 'Rose', hex: '#f43f5e' },
  { id: 'violet', label: 'Violet', hex: '#a855f7' },
];
