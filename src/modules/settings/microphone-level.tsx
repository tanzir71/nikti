import { useEffect, useRef, useState } from 'react';
import { Mic, Square } from 'lucide-react';
import { Button } from '@/ui';

type State =
  | 'idle'
  | 'requesting'
  | 'listening'
  | 'detected'
  | 'silent'
  | 'denied';
const messages: Record<State, string> = {
  idle: 'Speak for up to ten seconds. Only the input level is measured. No audio is saved.',
  requesting: 'Waiting for microphone permission…',
  listening: 'Speak into your microphone.',
  detected: 'Input detected. The microphone is off.',
  silent: 'No input detected. Check your microphone and input level.',
  denied:
    'Microphone unavailable. Check system permissions and your input device.',
};
export function MicrophoneLevel({ disabled }: { disabled: boolean }) {
  const [state, setState] = useState<State>('idle');
  const [level, setLevel] = useState(0);
  const cancel = useRef<(() => void) | null>(null);
  useEffect(
    () => () => {
      cancel.current?.();
    },
    [],
  );
  const active = state === 'requesting' || state === 'listening';
  async function start() {
    if (disabled || cancel.current) return;
    let stream: MediaStream | undefined;
    let context: AudioContext | undefined;
    let interval: number | undefined;
    let deadline: number | undefined;
    let heard = false;
    const stop = () => {
      window.clearTimeout(deadline);
      window.clearInterval(interval);
      stream?.getTracks().forEach(track => track.stop());
      if (context && context.state !== 'closed') void context.close();
      document.removeEventListener('visibilitychange', visibility);
      window.removeEventListener('pagehide', stop);
      cancel.current = null;
    };
    function finish(next: State) {
      if (cancel.current !== stop) return;
      stop();
      setLevel(0);
      setState(next);
    }
    function visibility() {
      if (document.hidden) finish('idle');
    }
    cancel.current = stop;
    window.addEventListener('pagehide', stop, { once: true });
    document.addEventListener('visibilitychange', visibility);
    setState('requesting');
    try {
      const granted = await navigator.mediaDevices.getUserMedia({
        audio: true,
        video: false,
      });
      if (cancel.current !== stop) {
        granted.getTracks().forEach(track => track.stop());
        return;
      }
      stream = granted;
      context = new AudioContext();
      const input = context.createMediaStreamSource(stream);
      const analyser = context.createAnalyser();
      analyser.fftSize = 1024;
      input.connect(analyser);
      const data = new Float32Array(analyser.fftSize);
      deadline = window.setTimeout(
        () => finish(heard ? 'detected' : 'silent'),
        10000,
      );
      await context.resume();
      if (cancel.current !== stop) return;
      setState('listening');
      interval = window.setInterval(() => {
        analyser.getFloatTimeDomainData(data);
        const rms = Math.sqrt(
          data.reduce((sum, v) => sum + v * v, 0) / data.length,
        );
        if (rms > 0.01) heard = true;
        setLevel(Math.min(1, Math.sqrt(rms) * 2));
      }, 80);
    } catch {
      finish('denied');
    }
  }
  return (
    <section className="device-card">
      <h2>
        <Mic />
        Microphone
      </h2>
      <p role="status">{messages[state]}</p>
      <meter
        className="microphone-meter"
        aria-label="Input level"
        min={0}
        max={1}
        value={level}
      />
      <footer>
        <Button
          disabled={disabled && !active}
          onClick={() => {
            if (active) {
              cancel.current?.();
              setLevel(0);
              setState('idle');
            } else void start();
          }}
        >
          {active ? (
            <>
              <Square />
              Stop
            </>
          ) : (
            <>
              <Mic />
              Test microphone
            </>
          )}
        </Button>
      </footer>
    </section>
  );
}
