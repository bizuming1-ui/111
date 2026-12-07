// A tiny in-memory stand-in for RTCPeerConnection / RTCDataChannel.
// It lets the simulator run the *entire* PairLink protocol (encrypted relay signaling, HELLO + HMAC key
// confirmation, ECDH, AES-GCM, CRC frames, SAS) deterministically on any machine — even where the browser
// blocks WebRTC loopback (sandboxed iframes, no multicast for mDNS candidates, offline).
// Only the transport is faked; every byte still goes through the real Rust/WASM framing core.

const registry = new Map<string, LoopbackPc>();
let nextId = 1;

class LoopbackChannel {
  readyState: "connecting" | "open" | "closed" = "connecting";
  binaryType = "arraybuffer";
  bufferedAmount = 0;
  bufferedAmountLowThreshold = 0;
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onmessage: ((e: { data: ArrayBuffer }) => void) | null = null;
  onbufferedamountlow: (() => void) | null = null;
  peer?: LoopbackChannel;

  send(data: ArrayBufferView | ArrayBuffer) {
    const u = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    const copy = u.slice().buffer;
    const p = this.peer;
    setTimeout(() => p?.readyState === "open" && p.onmessage?.({ data: copy }), 6);
  }

  close() {
    if (this.readyState === "closed") return;
    this.readyState = "closed";
    this.onclose?.();
    const p = this.peer;
    setTimeout(() => {
      if (p && p.readyState !== "closed") {
        p.readyState = "closed";
        p.onclose?.();
      }
    }, 4);
  }
}

export class LoopbackPc {
  readonly id = `lb${nextId++}`;
  connectionState = "new";
  onicecandidate: ((e: { candidate: { toJSON(): RTCIceCandidateInit } | null }) => void) | null = null;
  ondatachannel: ((e: { channel: LoopbackChannel }) => void) | null = null;
  onconnectionstatechange: (() => void) | null = null;
  private chan?: LoopbackChannel;

  constructor() {
    registry.set(this.id, this);
  }
  createDataChannel() {
    return (this.chan = new LoopbackChannel());
  }
  async createOffer() {
    return { type: "offer" as const, sdp: `v=0\r\ns=pairlink-loopback ${this.id}\r\n` };
  }
  async createAnswer() {
    return { type: "answer" as const, sdp: `v=0\r\ns=pairlink-loopback ${this.id}\r\n` };
  }
  async setLocalDescription() {
    setTimeout(() => {
      this.onicecandidate?.({ candidate: { toJSON: () => ({ candidate: `candidate:1 1 udp 1 loopback.invalid 9 typ host ${this.id}`, sdpMid: "0", sdpMLineIndex: 0 }) } });
      this.onicecandidate?.({ candidate: null });
    }, 15);
  }
  async setRemoteDescription(d: { type: string; sdp?: string }) {
    const m = /pairlink-loopback (lb\d+)/.exec(d.sdp ?? "");
    if (!m) throw new Error("loopback: 无效的 SDP");
    if (d.type !== "answer") return;
    const guest = registry.get(m[1]);
    const hc = this.chan;
    if (!guest || !hc) throw new Error("loopback: 对端不存在");
    const gc = new LoopbackChannel();
    gc.peer = hc;
    hc.peer = gc;
    guest.ondatachannel?.({ channel: gc });
    setTimeout(() => {
      this.connectionState = guest.connectionState = "connected";
      hc.readyState = gc.readyState = "open";
      hc.onopen?.();
      gc.onopen?.();
    }, 30);
  }
  async addIceCandidate() {}
  async getStats() {
    const m = new Map<string, Record<string, unknown>>();
    m.set("t", { id: "t", type: "transport", selectedCandidatePairId: "p" });
    m.set("p", { id: "p", type: "candidate-pair", localCandidateId: "l", remoteCandidateId: "r", state: "succeeded", nominated: true });
    m.set("l", { id: "l", type: "local-candidate", candidateType: "host", protocol: "loopback" });
    m.set("r", { id: "r", type: "remote-candidate", candidateType: "host", protocol: "loopback" });
    return m;
  }
  close() {
    this.connectionState = "closed";
    this.chan?.close();
    registry.delete(this.id);
  }
}
