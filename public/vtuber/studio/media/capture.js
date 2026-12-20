class Capture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buffer = new Float32Array(4096);
    this.used = 0;
    this.port.onmessage = ({ data }) => {
      this.recording = data;
      if (!data) {
        this.flush();
        this.port.postMessage({ finish: true });
      }
    };
  }

  flush() {
    if (!this.used) return;
    const pcm = this.buffer.slice(0, this.used);
    this.port.postMessage({ pcm }, [pcm.buffer]);
    this.used = 0;
  }

  process([[input]]) {
    if (this.recording && input) {
      this.buffer.set(input, this.used);
      this.used += input.length;
      if (this.used === this.buffer.length) this.flush();
    }
    return this.recording !== false;
  }
}
registerProcessor('take-capture', Capture);
