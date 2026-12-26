import { useEffect, useState } from 'react';
import { desktop } from '@/lib/ipc';

// The native side selects a fixed line from the stored session state.
// No observation, URL, prompt, transcript or operator text crosses this API.
export function useStatusSpeech(
  enabled: boolean,
  id: string | undefined,
  phase: string | undefined,
) {
  const [failure, setFailure] = useState('');
  useEffect(() => {
    setFailure('');
    if (
      !enabled ||
      !id ||
      !phase ||
      phase === 'working' ||
      phase === 'stopped' ||
      !document.hasFocus() ||
      document.hidden
    )
      return;
    let cancelled = false;
    let context: AudioContext | undefined;
    function stop() {
      cancelled = true;
      const audio = context;
      context = undefined;
      if (audio && audio.state !== 'closed') void audio.close().catch(() => {});
    }
    const available = () =>
      !cancelled && document.hasFocus() && !document.hidden;
    async function speak() {
      try {
        const bytes = await desktop<ArrayBuffer>('pilot_status_audio', {
          id,
          phase,
        });
        if (!available() || !bytes.byteLength) return;
        const audio = (context = new AudioContext());
        await audio.resume();
        if (!available()) return stop();
        const decoded = await audio.decodeAudioData(bytes);
        if (!available()) return stop();
        const clip = audio.createBufferSource();
        clip.buffer = decoded;
        clip.connect(audio.destination);
        clip.onended = stop;
        clip.start();
      } catch {
        if (available())
          setFailure(
            'Spoken updates are unavailable. The current step is shown here.',
          );
        stop();
      }
    }
    window.addEventListener('blur', stop);
    document.addEventListener('visibilitychange', stop);
    void speak();
    return () => {
      window.removeEventListener('blur', stop);
      document.removeEventListener('visibilitychange', stop);
      stop();
    };
  }, [enabled, id, phase]);
  return failure;
}
