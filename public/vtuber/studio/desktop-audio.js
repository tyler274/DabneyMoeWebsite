// AudioWorkletGlobalScope cannot access the window's WASM instance. Transfer
// one 20 ms block at a time and recycle the buffer only after native ACK.
class StudioTap extends AudioWorkletProcessor {
  constructor() {
    super();
    this.packet = new ArrayBuffer(4 + 960 * 4);
    this.samples = new Float32Array(this.packet, 4);
    this.used = 0;
    this.port.onmessage = ({ data }) => { this.free = data; };
    this.free = new ArrayBuffer(this.packet.byteLength);
  }
  process([[channel]]) {
    if (!channel) return true;
    for (let i = 0; i < channel.length; ++i) {
      this.samples[this.used++] = channel[i];
      if (this.used !== this.samples.length) continue;
      if (this.free) {
        this.port.postMessage(this.packet, [this.packet]);
        this.packet = this.free;
        this.free = null;
        this.samples = new Float32Array(this.packet, 4);
      }
      this.used = 0;
    }
    return true;
  }
}
registerProcessor('studio-tap', StudioTap);
