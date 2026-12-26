import worklet from '../calls/pcm.js?no-inline&url';
import { desktop as invoke } from '@/lib/ipc';

export async function dictate(signal: AbortSignal) {
  if (signal.aborted) return '';
  if (!navigator.mediaDevices?.getUserMedia)
    throw Error('Microphone unavailable. Type your request.');
  const mic = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1 },
  });
  let ctx: AudioContext | undefined;
  try {
    if (signal.aborted) return '';
    const context = (ctx = new AudioContext());
    await context.audioWorklet.addModule(worklet);
    if (signal.aborted) return '';
    const node = new AudioWorkletNode(context, 'local-pcm', {
      processorOptions: { channels: 1 },
    });
    const silence = context.createGain();
    silence.gain.value = 0;
    context
      .createMediaStreamSource(mic)
      .connect(node)
      .connect(silence)
      .connect(context.destination);
    const pcm: number[] = [];
    await new Promise<void>(resolve => {
      const done = () => {
        clearTimeout(timer);
        signal.removeEventListener('abort', release);
        resolve();
      };
      const timer = setTimeout(done, 30000);
      const release = () => {
        if (signal.reason === 'cancel') return done();
        node.port.postMessage('finish');
        setTimeout(done, 200);
      };
      signal.addEventListener('abort', release, { once: true });
      node.port.onmessage = ({ data }: { data: number[] | 'done' }) => {
        if (data === 'done') done();
        else if (pcm.length < 480000) pcm.push(...data);
      };
      if (signal.aborted) release();
    });
    if (signal.reason === 'cancel') return '';
    return pcm.length
      ? invoke<string>('pilot_dictate', { pcm: pcm.slice(0, 480000) })
      : '';
  } finally {
    mic.getTracks().forEach(track => track.stop());
    if (ctx) void ctx.close();
  }
}
