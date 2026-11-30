/**
 * 实时中心（进程内），全部基于普通 HTTP 长轮询 —— 穿过任何 CDN / 隧道 / 反向代理都不会被缓冲：
 * - 信令与统计：每个参与者一个邮箱（mailbox），GET /events 长轮询取事件，POST /signal 上行
 * - 兼容模式：主持人 / 代理 POST JPEG 帧；观看者 GET /frame?after=seq 长轮询取最新帧
 *   （/stream 的 MJPEG 仍保留，供 <img> 嵌入与 Rust 探针使用）
 */

export type HubEvent = { event: string; data: unknown };
type Stored = HubEvent & { seq: number };

export interface Peer {
  id: string;
  sid: string;
  seq: number;
  queue: Stored[];
  wake: (() => void) | null;
  lastSeen: number;
}

export interface LiveRoom {
  code: string;
  mode: string;
  title: string;
  tokenHash: string;
  host: Peer | null;
  viewers: Map<string, Peer>;
  /** 正在长轮询取帧的观看者 id → 最近一次时间 */
  relayPollers: Map<string, number>;
  /** MJPEG 订阅者 */
  frameSubs: Set<(jpeg: Uint8Array) => void>;
  frameWaiters: Set<() => void>;
  frame: Uint8Array | null;
  frameSeq: number;
  lastFrameAt: number;
  lastBeatAt: number;
  peak: number;
  framesIn: number;
  bytesIn: number;
  ended: boolean;
}

const POLL_WAIT = 20_000;
const PEER_TTL = 30_000;
const RELAY_TTL = 12_000;

const g = globalThis as typeof globalThis & { __shareHub?: Map<string, LiveRoom> };
const rooms: Map<string, LiveRoom> = g.__shareHub ?? (g.__shareHub = new Map());

export const getLive = (code: string) => rooms.get(code);

export function ensureLive(meta: { code: string; mode: string; title: string; tokenHash: string }): LiveRoom {
  let r = rooms.get(meta.code);
  if (!r) {
    r = {
      ...meta,
      host: null,
      viewers: new Map(),
      relayPollers: new Map(),
      frameSubs: new Set(),
      frameWaiters: new Set(),
      frame: null,
      frameSeq: 0,
      lastFrameAt: 0,
      lastBeatAt: 0,
      peak: 0,
      framesIn: 0,
      bytesIn: 0,
      ended: false,
    };
    rooms.set(meta.code, r);
  }
  return r;
}

/* ------------------------------- 邮箱 / 长轮询 ------------------------------ */

function newPeer(id: string, sid = ""): Peer {
  // 序号以毫秒时间起步：服务重启后新邮箱的序号一定大于客户端记住的 after
  return { id, sid, seq: Date.now(), queue: [], wake: null, lastSeen: Date.now() };
}

function send(p: Peer, e: HubEvent) {
  p.queue.push({ ...e, seq: ++p.seq });
  if (p.queue.length > 300) p.queue.splice(0, p.queue.length - 300);
  p.wake?.();
}

/** 取 after 之后的事件；没有则挂起至多 20 秒。客户端带回 last 即确认。 */
export async function poll(p: Peer, after: number, signal: AbortSignal): Promise<{ events: Stored[]; last: number }> {
  p.lastSeen = Date.now();
  p.queue = p.queue.filter((e) => e.seq > after);
  if (p.queue.length === 0 && !signal.aborted) {
    await new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(t);
        signal.removeEventListener("abort", done);
        if (p.wake === done) p.wake = null;
        resolve();
      };
      const t = setTimeout(done, POLL_WAIT);
      p.wake?.();
      p.wake = done;
      signal.addEventListener("abort", done);
    });
  }
  p.lastSeen = Date.now();
  const events = p.queue.slice();
  return { events, last: events.length ? events[events.length - 1].seq : Math.max(after, 0) };
}

/* --------------------------------- 状态 ---------------------------------- */

export function hostOnline(r: LiveRoom): boolean {
  if (r.ended) return false;
  if (r.mode === "agent") return Date.now() - Math.max(r.lastFrameAt, r.lastBeatAt) < 6000;
  return r.host !== null;
}

export function relayCount(r: LiveRoom): number {
  const now = Date.now();
  let n = r.frameSubs.size;
  for (const t of r.relayPollers.values()) if (now - t < RELAY_TTL) n++;
  return n;
}

export function stats(r: LiveRoom) {
  return { viewers: r.viewers.size, relay: relayCount(r), hostOnline: hostOnline(r), mode: r.mode, framesIn: r.framesIn, bytesIn: r.bytesIn };
}

export function broadcastViewers(r: LiveRoom, e: HubEvent) {
  for (const v of r.viewers.values()) send(v, e);
}

export function pushStats(r: LiveRoom) {
  const s = stats(r);
  if (r.host) send(r.host, { event: "stats", data: s });
  broadcastViewers(r, { event: "stats", data: s });
}

/* ------------------------------ 主持人 / 观看者 ----------------------------- */

/** 取得（必要时创建）主持人邮箱；另一个标签页接管时，旧的会收到 replaced */
export function hostPeer(r: LiveRoom, sid: string): Peer {
  if (r.host && r.host.sid === sid) return r.host;
  if (r.host) send(r.host, { event: "replaced", data: {} });
  const p = newPeer("host", sid);
  r.host = p;
  send(p, { event: "hello", data: { ...stats(r), title: r.title } });
  broadcastViewers(r, { event: "host-online", data: {} });
  for (const v of r.viewers.keys()) send(p, { event: "viewer-join", data: { viewerId: v } });
  pushStats(r);
  return p;
}

export function viewerPeer(r: LiveRoom, id: string): { peer: Peer; fresh: boolean } {
  const old = r.viewers.get(id);
  if (old) return { peer: old, fresh: false };
  const p = newPeer(id);
  r.viewers.set(id, p);
  if (r.viewers.size > r.peak) r.peak = r.viewers.size;
  send(p, { event: "hello", data: { ...stats(r), title: r.title } });
  if (r.host) send(r.host, { event: "viewer-join", data: { viewerId: id } });
  pushStats(r);
  return { peer: p, fresh: true };
}

export function dropViewer(r: LiveRoom, id: string) {
  if (!r.viewers.delete(id)) return;
  r.relayPollers.delete(id);
  if (r.host) send(r.host, { event: "viewer-leave", data: { viewerId: id } });
  pushStats(r);
}

export function dropHost(r: LiveRoom, p: Peer) {
  if (r.host !== p) return;
  r.host = null;
  broadcastViewers(r, { event: "host-offline", data: {} });
  pushStats(r);
}

export const signalToViewer = (r: LiveRoom, id: string, data: unknown) => {
  const v = r.viewers.get(id);
  if (v) send(v, { event: "signal", data: { data } });
  return !!v;
};

export const signalToHost = (r: LiveRoom, from: string, data: unknown) => {
  if (r.host) send(r.host, { event: "signal", data: { from, data } });
  return !!r.host;
};

/* ---------------------------------- 帧 ---------------------------------- */

export function pushFrame(r: LiveRoom, jpeg: Uint8Array) {
  r.frame = jpeg;
  r.frameSeq++;
  r.framesIn++;
  r.bytesIn += jpeg.byteLength;
  r.lastFrameAt = Date.now();
  for (const sub of r.frameSubs) sub(jpeg);
  for (const w of [...r.frameWaiters]) w();
}

/** 观看者取帧：有比 after 新的帧立即返回，否则挂起至多 20 秒（null = 暂无新帧） */
export async function waitFrame(r: LiveRoom, viewerId: string, after: number, signal: AbortSignal) {
  const fresh = !r.relayPollers.has(viewerId);
  r.relayPollers.set(viewerId, Date.now());
  if (fresh) pushStats(r);
  if (!(r.frame && r.frameSeq > after) && !r.ended && !signal.aborted) {
    await new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(t);
        r.frameWaiters.delete(done);
        signal.removeEventListener("abort", done);
        resolve();
      };
      const t = setTimeout(done, POLL_WAIT);
      r.frameWaiters.add(done);
      signal.addEventListener("abort", done);
    });
  }
  r.relayPollers.set(viewerId, Date.now());
  return r.frame && r.frameSeq > after ? { jpeg: r.frame, seq: r.frameSeq } : null;
}

export function endLive(r: LiveRoom) {
  r.ended = true;
  broadcastViewers(r, { event: "ended", data: {} });
  if (r.host) send(r.host, { event: "ended", data: {} });
  for (const w of [...r.frameWaiters]) w();
}

/** 清理：掉线的邮箱、过期的取帧记录、长时间无人的房间 */
const gg = globalThis as typeof globalThis & { __hubSweep?: ReturnType<typeof setInterval> };
if (!gg.__hubSweep) {
  gg.__hubSweep = setInterval(() => {
    const now = Date.now();
    for (const [code, r] of rooms) {
      let changed = false;
      for (const [id, v] of r.viewers) {
        if (now - v.lastSeen > PEER_TTL) {
          dropViewer(r, id);
          changed = true;
        }
      }
      if (r.host && now - r.host.lastSeen > PEER_TTL) dropHost(r, r.host);
      for (const [id, t] of r.relayPollers) {
        if (now - t > RELAY_TTL) {
          r.relayPollers.delete(id);
          changed = true;
        }
      }
      if (changed) pushStats(r);
      const idle = !r.host && r.viewers.size === 0 && r.frameSubs.size === 0;
      if (idle && (r.ended || now - Math.max(r.lastFrameAt, r.lastBeatAt) > 30 * 60_000)) rooms.delete(code);
    }
  }, 5000);
  gg.__hubSweep.unref?.();
}
