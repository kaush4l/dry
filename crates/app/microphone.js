// The microphone's sound, as it is: handed to the page in pieces of about 1/20 of a second (src/web/microphone.rs).
// A browser runs this beside the page, so nothing is lost while the page draws.
class Microphone extends AudioWorkletProcessor {
  constructor() {
    super();
    this.piece = new Float32Array(2048);
    this.at = 0;
  }
  process([input]) {
    const heard = input[0];
    if (!heard) return true;
    if (this.at + heard.length > this.piece.length) {
      this.port.postMessage(this.piece.slice(0, this.at));
      this.at = 0;
    }
    this.piece.set(heard, this.at);
    this.at += heard.length;
    return true;
  }
}
registerProcessor("dry-microphone", Microphone);
