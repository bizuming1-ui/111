// Signaling transports. The protocol only needs a dumb, public "topic mailbox":
// every message is AES-GCM ciphertext made with a key that lives in the QR's URL fragment,
// so the mailbox operator (or anyone who guesses the topic) learns nothing and cannot forge anything.
//
//   MemoryRelay – in-page mailbox for the simulator (with latency + a wire tap showing what a server would see)
//   NtfyRelay   – real internet mailbox using ntfy.sh (HTTP POST + Server-Sent Events, CORS-enabled, no account)

export type RelayState = "connecting" | "open" | "error" | "closed";

export interface Relay {
  readonly name: string;
  publish(topic: string, msg: string): Promise<void>;
  /** Delivers history first (like ntfy `since=all`), then live messages. Returns an unsubscribe function. */
  subscribe(topic: string, onMsg: (m: string) => void, onState?: (s: RelayState, info?: string) => void): () => void;
}

export const DEFAULT_RELAY = "https://ntfy.sh";
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export interface TapEvent {
  t: number;
  topic: string;
  msg: string;
}

export class MemoryRelay implements Relay {
  readonly name = "内存模拟中继";
  latency = 120;
  online = true;
  onTap?: (e: TapEvent) => void;
  private topics = new Map<string, { hist: string[]; subs: Set<(m: string) => void> }>();

  private topic(t: string) {
    let x = this.topics.get(t);
    if (!x) this.topics.set(t, (x = { hist: [], subs: new Set() }));
    return x;
  }

  async publish(topic: string, msg: string) {
    if (!this.online) throw new Error("中继离线");
    await sleep(this.latency);
    const tp = this.topic(topic);
    tp.hist.push(msg);
    this.onTap?.({ t: performance.now(), topic, msg });
    tp.subs.forEach((s) => s(msg));
  }

  subscribe(topic: string, onMsg: (m: string) => void, onState?: (s: RelayState) => void) {
    const tp = this.topic(topic);
    let live = true;
    const cb = (m: string) => live && onMsg(m);
    onState?.("connecting");
    setTimeout(() => {
      if (!live) return;
      onState?.("open");
      tp.hist.slice().forEach(cb);
      tp.subs.add(cb);
    }, this.latency);
    return () => {
      live = false;
      tp.subs.delete(cb);
      onState?.("closed");
    };
  }
}

export class NtfyRelay implements Relay {
  readonly name: string;
  private base: string;
  constructor(base: string = DEFAULT_RELAY) {
    this.base = base.replace(/\/+$/, "");
    try {
      this.name = new URL(this.base).host;
    } catch {
      this.name = this.base;
    }
  }

  async publish(topic: string, msg: string) {
    let last: unknown;
    for (let i = 0; i < 4; i++) {
      try {
        // text/plain body → a "simple" CORS request (no preflight)
        const r = await fetch(`${this.base}/${topic}`, { method: "POST", body: msg });
        if (r.ok) return;
        last = new Error(`HTTP ${r.status}`);
        if (r.status === 429) await sleep(2500 * (i + 1));
        else if (r.status >= 400 && r.status < 500) break;
      } catch (e) {
        last = e;
      }
      await sleep(500 * (i + 1));
    }
    throw new Error(`无法连接信令中继 ${this.name}：${last instanceof Error ? last.message : String(last)}`);
  }

  subscribe(topic: string, onMsg: (m: string) => void, onState?: (s: RelayState, info?: string) => void) {
    onState?.("connecting");
    const es = new EventSource(`${this.base}/${topic}/sse?since=all`);
    es.onopen = () => onState?.("open");
    es.onerror = () => onState?.("error", "EventSource 断开，浏览器会自动重连");
    es.onmessage = (ev) => {
      try {
        const d = JSON.parse(ev.data) as { event?: string; message?: string };
        if (d.event === "message" && typeof d.message === "string") onMsg(d.message);
      } catch {
        /* ignore keepalive / foreign payloads */
      }
    };
    return () => {
      es.close();
      onState?.("closed");
    };
  }
}

/** One-shot round trip used by the diagnostics page: publish a random message and wait to read it back. */
export async function probeRelay(base: string, timeoutMs = 8000): Promise<{ ok: boolean; ms: number; error?: string }> {
  const relay = new NtfyRelay(base);
  const topic = `pl2-probe-${Math.random().toString(36).slice(2, 12)}`;
  const token = Math.random().toString(36).slice(2);
  const t0 = performance.now();
  return new Promise((resolve) => {
    let done = false;
    const finish = (ok: boolean, error?: string) => {
      if (done) return;
      done = true;
      unsub();
      resolve({ ok, ms: Math.round(performance.now() - t0), error });
    };
    const unsub = relay.subscribe(topic, (m) => m === token && finish(true), (s) => {
      if (s === "open") relay.publish(topic, token).catch((e) => finish(false, e instanceof Error ? e.message : String(e)));
    });
    setTimeout(() => finish(false, "超时：未能收到回环消息（网络被拦截？）"), timeoutMs);
  });
}
