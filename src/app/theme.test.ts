import { act, renderHook } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { useUiStore } from '@/store/ui-store';
import { applyTheme, useTheme } from './theme';

const root = document.documentElement;
const original = root.dataset.theme;
const saved = useUiStore.getState().theme;

afterEach(() => {
  useUiStore.getState().setTheme(saved);
  if (original === undefined) delete root.dataset.theme;
  else root.dataset.theme = original;
  vi.unstubAllGlobals();
});

it('applies the light default and any explicit preference before mounting a window', () => {
  vi.stubGlobal('matchMedia', () => ({ matches: true }));
  applyTheme(useUiStore.getInitialState().theme);
  expect(root.dataset.theme).toBe('light');
  applyTheme('dark');
  expect(root.dataset.theme).toBe('dark');
  applyTheme('light');
  expect(root.dataset.theme).toBe('light');
});

it('follows system changes only while System is selected', () => {
  const media = Object.assign(new EventTarget(), { matches: false });
  vi.stubGlobal('matchMedia', () => media);
  useUiStore.getState().setTheme('system');
  const { unmount } = renderHook(() => useTheme());
  try {
    expect(root.dataset.theme).toBe('light');
    media.matches = true;
    media.dispatchEvent(new Event('change'));
    expect(root.dataset.theme).toBe('dark');
    act(() => useUiStore.getState().setTheme('light'));
    media.dispatchEvent(new Event('change'));
    expect(root.dataset.theme).toBe('light');
  } finally {
    unmount();
  }
});
