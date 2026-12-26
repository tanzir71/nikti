import worklet from './pcm.js?no-inline&url';
import { desktop as invoke } from '@/lib/ipc';

export type Capture = {
  pause: (paused: boolean) => Promise<void>;
  stop: () => Promise<void>;
  begin: () => Promise<void>;
};
export async function prepare(
  id: string,
  mic: boolean,
  windowOnly: boolean,
  onLevel: (v: number) => void,
  onUpdate: () => void,
  onError: (reason: string) => void,
): Promise<Capture> {
  if (!navigator.mediaDevices?.getDisplayMedia)
    throw Error('This device cannot share system audio. Use typed notes.');
  const streams: MediaStream[] = [];
  let audio: AudioContext | undefined;
  let closing = false;
  const release = () => {
    closing = true;
    for (const stream of streams)
      for (const track of stream.getTracks()) track.stop();
    if (audio && audio.state !== 'closed') void audio.close();
  };
  try {
    const screen = await navigator.mediaDevices.getDisplayMedia({
      video: { displaySurface: windowOnly ? 'window' : 'monitor' },
      audio: true,
    });
    streams.push(screen);
    if (!screen.getAudioTracks().length)
      throw Error('Share audio in the system picker, or use typed notes.');
    if (
      windowOnly &&
      screen.getVideoTracks()[0]?.getSettings().displaySurface !== 'window'
    )
      throw Error('Choose one application window, with audio enabled.');
    if (mic)
      streams.push(
        await navigator.mediaDevices.getUserMedia({
          audio: { echoCancellation: true, channelCount: 1 },
        }),
      );
    const ctx = (audio = new AudioContext());
    await ctx.suspend();
    await ctx.audioWorklet.addModule(worklet);
    const node = new AudioWorkletNode(ctx, 'local-pcm', {
      numberOfInputs: streams.length,
      numberOfOutputs: 1,
      processorOptions: { channels: streams.length },
    });
    const silence = ctx.createGain();
    silence.gain.value = 0;
    node.connect(silence).connect(ctx.destination);
    streams.forEach((stream, index) => {
      ctx
        .createMediaStreamSource(new MediaStream(stream.getAudioTracks()))
        .connect(node, 0, index);
      for (const track of stream.getTracks())
        track.onended = () => {
          if (!closing)
            onError('Audio sharing stopped. Stop and save the session.');
        };
    });
    let tasks = Promise.resolve();
    let outstanding = 0;
    let flushed = () => {};
    const finished = new Promise<void>(resolve => {
      flushed = resolve;
    });
    node.port.onmessage = ({ data }: { data: number[] | 'done' }) => {
      if (data === 'done') {
        flushed();
        return;
      }
      onLevel(
        Math.sqrt(data.reduce((v, s) => v + s * s, 0) / data.length) / 32768,
      );
      outstanding++;
      if (outstanding > 32) {
        void ctx.suspend();
        onError('Transcription is falling behind. Capture is paused.');
      }
      tasks = tasks
        .then(async () => {
          const count = await invoke<number>('call_audio', { id, pcm: data });
          if (count) onUpdate();
        })
        .catch(e => {
          void ctx.suspend();
          onError(String(e));
        })
        .finally(() => {
          outstanding--;
        });
    };
    return {
      pause: paused => (paused ? ctx.suspend() : ctx.resume()),
      begin: () => ctx.resume(),
      stop: async () => {
        closing = true;
        try {
          node.port.postMessage('finish');
          await Promise.race([
            finished,
            new Promise<void>(resolve => setTimeout(resolve, 500)),
          ]);
          await tasks;
        } finally {
          release();
        }
      },
    };
  } catch (e) {
    release();
    throw e;
  }
}

// Only a meter and count cross IPC. Each read drains one bounded PCM batch
// into the existing Rust recorder and also acts as a UI heartbeat.
export function windowsPlayback(
  id: string,
  onLevel: (value: number) => void,
  onUpdate: () => void,
  onError: (reason: string) => void,
): Capture {
  let mode: 'idle' | 'running' | 'paused' | 'ended' = 'idle';
  let timer: number | undefined;
  let outstanding: Promise<void> = Promise.resolve();
  const step = async (action: 'read' | 'pause' | 'resume') => {
    const [turns, level] = await invoke<[number, number]>('call_capture_step', {
      id,
      action,
    });
    if (turns) onUpdate();
    if (action !== 'resume') onLevel(level);
  };
  function schedule() {
    if (mode !== 'running') return;
    timer = window.setTimeout(() => {
      outstanding = step('read')
        .then(schedule)
        .catch(reason => {
          if (mode === 'ended') return;
          mode = 'ended';
          onError(String(reason));
        });
    }, 150);
  }
  async function resume() {
    if (mode === 'ended')
      throw Error(
        'Capture stopped. Save this session before starting another.',
      );
    if (mode === 'running') return;
    mode = 'running';
    try {
      await step('resume');
      schedule();
    } catch (error) {
      mode = 'paused';
      throw error;
    }
  }
  return {
    begin: resume,
    async pause(paused) {
      if (!paused) return resume();
      if (mode !== 'running') return;
      mode = 'paused';
      window.clearTimeout(timer);
      await outstanding;
      await step('pause');
    },
    async stop() {
      // call_end handles the final packet and closes the device in the same
      // critical section as flushing the transcriber and sealing the WAV.
      mode = 'ended';
      window.clearTimeout(timer);
      await outstanding;
    },
  };
}
