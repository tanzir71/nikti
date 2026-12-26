import { act, renderHook } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import { useSidebarLayout } from './use-sidebar-layout';

it('keeps the wide preference when the rail is expanded at minimum width', () => {
  const save = vi.fn();
  let sync = () => {};
  const media = {
    matches: true,
    addEventListener: (_type: string, listener: () => void) => {
      sync = listener;
    },
    removeEventListener: vi.fn(),
  };
  vi.stubGlobal('matchMedia', () => media);
  try {
    const { result, unmount } = renderHook(() => useSidebarLayout(true, save));
    expect(result.current.collapsed).toBe(true);
    act(() => result.current.onCollapse());
    expect(result.current.collapsed).toBe(false);
    expect(save).not.toHaveBeenCalled();
    media.matches = false;
    act(() => sync());
    expect(result.current.collapsed).toBe(true);
    act(() => result.current.onCollapse());
    expect(save).toHaveBeenCalledWith(false);
    unmount();
    expect(media.removeEventListener).toHaveBeenCalledWith('change', sync);
  } finally {
    vi.unstubAllGlobals();
  }
});
