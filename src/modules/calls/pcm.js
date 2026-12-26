// One render quantum at a time. Never pass screen pixels to application code.
class Capture extends AudioWorkletProcessor {
  constructor({ processorOptions: { channels } }) {
    super();
    this.channels = channels;
    this.samples = [];
    this.count = 0;
    this.finished = false;
    this.buckets = Array(channels).fill(0);
    this.phase = 0;
    this.port.onmessage = ({ data }) => {
      if (data === 'finish' && !this.finished) {
        this.finished = true;
        if (this.samples.length) this.port.postMessage(this.samples);
        this.port.postMessage('done');
      }
    };
  }
  process(inputs) {
    if (this.finished) return false;
    // The system track can be idle while the microphone still has samples.
    const length = Math.max(...inputs.map(group => group?.[0]?.length ?? 0));
    for (let i = 0; i < length; i++) {
      for (let c = 0; c < this.channels; c++) {
        const group = inputs[c];
        if (group?.length)
          for (const track of group) this.buckets[c] += track[i] / group.length;
      }
      this.count++;
      this.phase += 16000;
      if (this.phase >= sampleRate) {
        this.phase -= sampleRate;
        for (let c = 0; c < this.channels; c++) {
          this.samples.push(
            Math.round(
              Math.max(-1, Math.min(1, this.buckets[c] / this.count)) * 32767,
            ),
          );
          this.buckets[c] = 0;
        }
        this.count = 0;
      }
      if (this.samples.length >= 4096 * this.channels) {
        this.port.postMessage(this.samples);
        this.samples = [];
      }
    }
    return true;
  }
}
registerProcessor('local-pcm', Capture);
