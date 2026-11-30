/**
 * 实时信令中心（进程内）。
 * - WebRTC 信令：SSE 下行 + POST 上行
 * - 兼容模式：主持人/代理推 JPEG 帧，服务端以 multipart/x-mixed-replace (MJPEG) 扇出给所有观看者
 */

export type HubEvent = { event: string; data: unknown };
type Send = (e: HubEvent) => void;

interface Peer {
  id: string;
  send: Send;
}

export interface LiveRoom {
  code: string;
  mode: string;
  title: string;
  tokenHash: string;
  host: Peer | null;
  viewers: Map<string, Peer>;
  frameSubs: Set<(jpeg: Uint8Array) => void>;
  frame: Uint8Array | null;
  frameSeq: number;
  lastFrameAt: number;
  lastBeatAt: number;
  peak: number;
  framesIn: number;
  bytesIn: number;
  ended: boolean;
}

const g = globalThis as typeof globalThis & { __shareHub?: Map<string, LiveRoom> };
const rooms: Map<string, LiveRoom> = g.__shareHub ?? (g.__shareHub = new Map());

export function getLive(code: string): LiveRoom | undefined {
  return rooms.get(code);
}

export function ensureLive(meta: { code: string; mode: string; title: string; tokenHash: string }): LiveRoom {
  let r = rooms.get(meta.code);
  if (!r) {
    r = {
      ...meta,
      host: null,
      viewers: new Map(),
      frameSubs: new Set(),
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

export function hostOnline(r: LiveRoom): boolean {
  if (r.ended) return false;
  if (r.mode === "agent") return Date.now() - Math.max(r.lastFrameAt, r.lastBeatAt) < 6000;
  return r.host !== null;
}

export function stats(r: LiveRoom) {
  return { viewers: r.viewers.size, relay: r.frameSubs.size, hostOnline: hostOnline(r), mode: r.mode, framesIn: r.framesIn, bytesIn: r.bytesIn };
}

export function broadcastViewers(r: LiveRoom, e: HubEvent) {
  for (const v of r.viewers.values()) v.send(e);
}

export function pushStats(r: LiveRoom) {
  const s = stats(r);
  r.host?.send({ event: "stats", data: s });
  broadcastViewers(r, { event: "stats", data: s });
}

export function attachHost(r: LiveRoom, peer: Peer) {
  r.host?.send({ event: "replaced", data: {} });
  r.host = peer;
  broadcastViewers(r, { event: "host-online", data: {} });
  for (const v of r.viewers.keys()) peer.send({ event: "viewer-join", data: { viewerId: v } });
  pushStats(r);
}

export function detachHost(r: LiveRoom, peer: Peer) {
  if (r.host === peer) {
    r.host = null;
    broadcastViewers(r, { event: "host-offline", data: {} });
    pushStats(r);
  }
}

export function attachViewer(r: LiveRoom, peer: Peer): boolean {
  const old = r.viewers.get(peer.id);
  if (old) old.send({ event: "replaced", data: {} });
  r.viewers.set(peer.id, peer);
  if (r.viewers.size > r.peak) r.peak = r.viewers.size;
  r.host?.send({ event: "viewer-join", data: { viewerId: peer.id } });
  pushStats(r);
  return !old;
}

export function detachViewer(r: LiveRoom, peer: Peer) {
  if (r.viewers.get(peer.id) === peer) {
    r.viewers.delete(peer.id);
    r.host?.send({ event: "viewer-leave", data: { viewerId: peer.id } });
    pushStats(r);
  }
}

export function pushFrame(r: LiveRoom, jpeg: Uint8Array) {
  r.frame = jpeg;
  r.frameSeq++;
  r.framesIn++;
  r.bytesIn += jpeg.byteLength;
  r.lastFrameAt = Date.now();
  for (const sub of r.frameSubs) sub(jpeg);
}

export function endLive(r: LiveRoom) {
  r.ended = true;
  broadcastViewers(r, { event: "ended", data: {} });
  r.host?.send({ event: "ended", data: {} });
}

/** 定期清理已结束且无人连接的房间，避免内存增长 */
const gg = globalThis as typeof globalThis & { __hubSweep?: ReturnType<typeof setInterval> };
if (!gg.__hubSweep) {
  gg.__hubSweep = setInterval(() => {
    const now = Date.now();
    for (const [code, r] of rooms) {
      const idle = !r.host && r.viewers.size === 0 && r.frameSubs.size === 0;
      if (idle && (r.ended || now - Math.max(r.lastFrameAt, r.lastBeatAt) > 30 * 60_000)) rooms.delete(code);
    }
  }, 60_000);
  gg.__hubSweep.unref?.();
}
