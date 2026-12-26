import { useLayoutEffect } from 'react';
import { useUiStore, type Theme } from '@/store/ui-store';

function systemTheme() {
  return window.matchMedia?.('(prefers-color-scheme: dark)');
}

export function applyTheme(theme: Theme, media = systemTheme()) {
  document.documentElement.dataset.theme =
    theme === 'dark' || (theme === 'system' && media?.matches)
      ? 'dark'
      : 'light';
}

export function useTheme() {
  const theme = useUiStore(state => state.theme);
  useLayoutEffect(() => {
    const media = systemTheme();
    const apply = () => applyTheme(theme, media);
    apply();
    if (theme !== 'system') return;
    media?.addEventListener?.('change', apply);
    return () => media?.removeEventListener?.('change', apply);
  }, [theme]);
}
