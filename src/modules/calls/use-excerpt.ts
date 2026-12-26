import { useCallback, useEffect, useRef, useState } from 'react';
import { desktop as invoke } from '@/lib/ipc';

export function useExcerpt(
  id: string,
  fail: (reason: string) => void,
  opening?: { expected: string; index: number },
) {
  const current = useRef<AudioContext | null>(null);
  const [playing, setPlaying] = useState('');
  const [loading, setLoading] = useState('');

  const stop = useCallback(() => {
    const audio = current.current;
    current.current = null;
    if (audio && audio.state !== 'closed') void audio.close().catch(() => {});
    setPlaying('');
  }, []);

  useEffect(() => {
    window.addEventListener('blur', stop);
    return () => {
      window.removeEventListener('blur', stop);
      stop();
    };
  }, [id, stop]);

  async function play(turn: string) {
    if (loading || !document.hasFocus()) return;
    const repeat = playing === turn;
    stop();
    if (repeat) return;
    setLoading(turn);
    fail('');
    let audio: AudioContext | undefined;
    try {
      audio = new AudioContext();
      current.current = audio;
      await audio.resume();
      if (current.current !== audio) return;
      const wav = opening
        ? await invoke<ArrayBuffer>('call_opening_preview', { id, ...opening })
        : await invoke<ArrayBuffer>('call_excerpt', { id, turn });
      if (current.current !== audio) return;
      const buffer = await audio.decodeAudioData(wav);
      if (current.current !== audio) return;
      if (!document.hasFocus()) {
        stop();
        return;
      }
      const source = audio.createBufferSource();
      source.buffer = buffer;
      source.connect(audio.destination);
      source.onended = () => {
        if (current.current === audio) stop();
      };
      setPlaying(turn);
      source.start();
    } catch (error) {
      if (!audio || current.current === audio) {
        stop();
        fail(String(error));
      }
    } finally {
      setLoading('');
    }
  }
  return { loading, playing, play, stop };
}
