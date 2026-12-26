import { act, renderHook, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { desktop } from '@/lib/ipc';
import { useStatusSpeech } from './status-speech';

vi.mock('@/lib/ipc', () => ({ desktop: vi.fn() }));

describe('Pilot spoken updates', () => {
  const start = vi.fn();
  const close = vi.fn(async () => {});
  const create = vi.fn();

  beforeEach(() => {
    vi.spyOn(document, 'hasFocus').mockReturnValue(true);
    vi.spyOn(document, 'hidden', 'get').mockReturnValue(false);
    vi.stubGlobal(
      'AudioContext',
      class {
        constructor() {
          create();
        }
        resume = async () => {};
        decodeAudioData = async () => ({});
        createBufferSource = () => ({ start, connect: vi.fn() });
        close = close;
      },
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    vi.resetAllMocks();
  });

  it('does nothing without opt-in or a speakable phase', () => {
    renderHook(() => useStatusSpeech(false, 'session', 'read'));
    renderHook(() => useStatusSpeech(true, 'session', 'stopped'));
    renderHook(() => useStatusSpeech(true, undefined, undefined));
    expect(desktop).not.toHaveBeenCalled();
    expect(create).not.toHaveBeenCalled();
  });

  it('keeps delayed replies silent on loss of focus', async () => {
    let resolve!: (data: ArrayBuffer) => void;
    const pending = new Promise<ArrayBuffer>(done => {
      resolve = done;
    });
    vi.mocked(desktop).mockReturnValueOnce(pending);
    renderHook(() => useStatusSpeech(true, 'session', 'choose'));
    expect(desktop).toHaveBeenCalledWith('pilot_status_audio', {
      id: 'session',
      phase: 'choose',
    });
    window.dispatchEvent(new Event('blur'));
    await act(async () => {
      resolve(new ArrayBuffer(24));
      await pending;
    });
    expect(create).not.toHaveBeenCalled();
  });

  it('closes playback on mute', async () => {
    vi.mocked(desktop).mockResolvedValueOnce(new ArrayBuffer(24));
    const view = renderHook(
      enabled => useStatusSpeech(enabled, 'session', 'download'),
      { initialProps: true },
    );
    await waitFor(() => expect(start).toHaveBeenCalledOnce());
    view.rerender(false);
    expect(close).toHaveBeenCalledOnce();
  });
});
