import { ApiError, api, describeError, type SignalRow } from "./api";
import { loadCore, type Core } from "./core";
import {
  aesOpen,
  aesSeal,
  concat,
  deriveAppKey,
  deriveSignalKeys,
  fromB64url,
  fromUtf8,
  genEcdh,
  helloMac,
  openJson,
  randomBytes,
  sealJson,
  toB64url,
  toHex,
  utf8,
  verifyHelloMac,
  type Ecdh,
  type SignalKeys,
} from "./crypto";
import { CHUNK_SIZE, MAX_CHAT_CHARS, MAX_FILE_BYTES, SAS_ICONS, T, deviceLabel, formatSasCode } from "./protocol";

export type Role = "host" | "guest";
export type Phase =
  | "idle"
  | "creating"
  | "waiting" // host: QR on screen
  | "claimed" // QR scanned
  | "connecting" // exchanging encrypted SDP/ICE, WebRTC negotiating
  | "handshake" // data channel open, ECDH + key confirmation
  | "secure"
  | "failed"
  | "closed"
  | "expired";

export interface ChatItem {
  id: number;
  mine: boolean;
  text: string;
  at: number;
}

export interface Transfer {
  key: string;
  dir: "in" | "out";
  name: string;
  size: number;
  mime: string;
  done: number;
  status: "active" | "done" | "error";
  verified?: boolean;
  url?: string;
  error?: string;
}

export interface RouteInfo {
  kind: "lan" | "p2p" | "relay";
  local: string;
  remote: string;
  protocol: string;
}

export interface PeerState {
  role: Role;
  phase: Phase;
  error: string | null;
  peerLabel: string | null;
  joinUrl: string | null;
  expiresAt: number | null;
  engine: string | null;
  sas: { code: string; icons: string[] } | null;
  chat: ChatItem[];
  transfers: Transfer[];
  rttMs: number | null;
  route: RouteInfo | null;
  relayAvailable: boolean;
}

type Stat = Record<string, string | number | boolean | undefined>;
const ROLE_BYTE: Record<Role, number> = { host: 1, guest: 2 };
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const u32 = (n: number) => Uint8Array.of((n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255);
const CONNECT_TIMEOUT_MS = 40_000;

interface Incoming {
  meta: { id: number; name: string; size: number; mime: string; chunks: number };
  parts: Uint8Array[];
  received: number;
  sha: ReturnType<Core["sha256Stream"]>;
  lastEmit: number;
}

export class PairLink {
  private state: PeerState;
  private listeners = new Set<() => void>();

  private core!: Core;
  private iceServers: RTCIceServer[] = [];
  private sessionId = "";
  private token = "";
  private secret: Uint8Array = new Uint8Array(0);
  private keys!: SignalKeys;
  private ecdh!: Ecdh;
  private appKey: CryptoKey | null = null;
  private peerPub: Uint8Array | null = null;

  private pc: RTCPeerConnection | null = null;
  private dc: RTCDataChannel | null = null;
  private remoteSet = false;
  private pendingIce: RTCIceCandidateInit[] = [];

  private cursor = 0;
  private polling = false;
  private stopped = false;
  private abort = new AbortController();
  private sigQueue: Promise<void> = Promise.resolve();
  private sendQ: Promise<void> = Promise.resolve();
  private rxQ: Promise<void> = Promise.resolve();
  private txSeq = 0;
  private rxSeq = 0;

  private timers: ReturnType<typeof setTimeout>[] = [];
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private wakeLock: { release(): Promise<void> } | null = null;

  private chatId = 0;
  private fileId = 0;
  private incoming = new Map<number, Incoming>();

  constructor(public readonly role: Role) {
    this.state = {
      role,
      phase: "idle",
      error: null,
      peerLabel: null,
      joinUrl: null,
      expiresAt: null,
      engine: null,
      sas: null,
      chat: [],
      transfers: [],
      rttMs: null,
      route: null,
      relayAvailable: false,
    };
  }

  // ───────────── external-store plumbing (useSyncExternalStore) ─────────────
  subscribe = (fn: () => void) => {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  };
  getSnapshot = () => this.state;

  private patch(p: Partial<PeerState>) {
    this.state = { ...this.state, ...p };
    this.listeners.forEach((l) => l());
  }

  private get peerRole(): Role {
    return this.role === "host" ? "guest" : "host";
  }
  private get terminal() {
    return ["failed", "closed", "expired"].includes(this.state.phase);
  }

  // ───────────────────────────── lifecycle ─────────────────────────────
  async startHost() {
    try {
      this.patch({ phase: "creating" });
      const [core, ice] = await Promise.all([loadCore(), api.ice()]);
      this.core = core;
      this.iceServers = ice.iceServers;
      this.patch({ engine: core.engine, relayAvailable: ice.relay });
      this.secret = randomBytes(16);
      [this.keys, this.ecdh] = await Promise.all([deriveSignalKeys(this.secret), genEcdh()]);
      const sess = await api.createSession();
      if (this.stopped) return;
      this.sessionId = sess.id;
      this.token = sess.hostToken;
      const expiresAt = Date.parse(sess.expiresAt);
      // the secret lives only in the URL fragment: browsers never send it to the server
      this.patch({ phase: "waiting", joinUrl: `${location.origin}/j/${sess.id}#${toB64url(this.secret)}`, expiresAt });
      this.later(() => {
        if (this.state.phase === "waiting") this.finish("expired", "二维码已过期，请刷新。");
      }, expiresAt - Date.now() + 500);
      void this.requestWakeLock();
      void this.pollLoop();
    } catch (e) {
      this.finish("failed", describeError(e));
    }
  }

  async startGuest(id: string, secretB64: string) {
    try {
      this.patch({ phase: "creating" });
      let secret: Uint8Array;
      try {
        secret = fromB64url(secretB64);
      } catch {
        secret = new Uint8Array(0);
      }
      if (secret.length !== 16) throw new Error("二维码不完整：缺少配对密钥。请直接用相机重新扫描对方屏幕上的二维码。");
      const [core, ice] = await Promise.all([loadCore(), api.ice()]);
      this.core = core;
      this.iceServers = ice.iceServers;
      this.secret = secret;
      this.patch({ engine: core.engine, relayAvailable: ice.relay });
      [this.keys, this.ecdh] = await Promise.all([deriveSignalKeys(secret), genEcdh()]);
      const claim = await api.claim(id, deviceLabel());
      if (this.stopped) return;
      this.sessionId = id;
      this.token = claim.guestToken;
      this.patch({ phase: "connecting" });
      this.createPc();
      this.armWatchdog();
      void this.requestWakeLock();
      void this.pollLoop();
    } catch (e) {
      this.finish("failed", describeError(e));
    }
  }

  /** Ends everything. `notify` tells the peer (best effort). */
  close(notify = true) {
    if (this.stopped) return;
    if (notify && this.appKey && this.dc?.readyState === "open") {
      void this.sendFrame(T.BYE, new Uint8Array(0), true).catch(() => {});
    }
    if (notify && this.sessionId && this.token) {
      void api.postSignal(this.sessionId, this.token, "bye", "", true).catch(() => {});
    }
    this.stopped = true;
    this.polling = false;
    this.abort.abort();
    this.timers.forEach(clearTimeout);
    if (this.pingTimer) clearInterval(this.pingTimer);
    this.wakeLock?.release().catch(() => {});
    // give the BYE frame a moment to flush before tearing the connection down
    const pc = this.pc;
    setTimeout(() => pc?.close(), notify ? 250 : 0);
    if (!this.terminal) this.patch({ phase: "closed" });
  }

  private finish(phase: "failed" | "expired" | "closed", error: string | null) {
    if (this.terminal) return;
    this.patch({ phase, error });
    this.close(phase !== "expired");
    this.patch({ phase, error }); // close() must not downgrade the reason
  }

  private later(fn: () => void, ms: number) {
    this.timers.push(setTimeout(fn, Math.max(0, ms)));
  }

  private armWatchdog() {
    this.later(() => {
      if (!["secure", "closed", "failed", "expired"].includes(this.state.phase)) {
        this.finish("failed", "连接超时。请确认两台手机网络通畅（同一 Wi-Fi 最稳定）；在严格的蜂窝/企业网络下需要配置 TURN 中继。");
      }
    }, CONNECT_TIMEOUT_MS);
  }

  private async requestWakeLock() {
    try {
      const nav = navigator as Navigator & { wakeLock?: { request(t: "screen"): Promise<{ release(): Promise<void> }> } };
      this.wakeLock = (await nav.wakeLock?.request("screen")) ?? null;
    } catch {
      /* optional */
    }
  }

  // ───────────────────────────── signaling ─────────────────────────────
  private aadFor(sender: Role, kind: string) {
    return `${this.sessionId}|${sender}|${kind}`;
  }

  private sendSignal(kind: "offer" | "answer" | "ice", obj: unknown) {
    this.sigQueue = this.sigQueue.then(async () => {
      if (this.stopped) return;
      try {
        const payload = await sealJson(this.keys.sig, obj, this.aadFor(this.role, kind));
        await api.postSignal(this.sessionId, this.token, kind, payload);
      } catch (e) {
        if (kind !== "ice" && !(e instanceof ApiError && e.status === 409 && this.state.phase === "secure")) {
          this.finish("failed", describeError(e));
        }
      }
    });
  }

  private async pollLoop() {
    if (this.polling) return;
    this.polling = true;
    let st: string | undefined;
    let errors = 0;
    while (this.polling && !this.stopped) {
      try {
        const r = await api.signals(this.sessionId, this.token, this.cursor, st, 8000, this.abort.signal);
        errors = 0;
        st = r.status;
        if (r.guestLabel && this.role === "host" && !this.state.peerLabel) this.patch({ peerLabel: r.guestLabel });
        for (const sig of r.signals) {
          this.cursor = Math.max(this.cursor, sig.id);
          await this.handleSignal(sig);
        }
        this.onStatus(r.status);
      } catch (e) {
        if (this.stopped || !this.polling) break;
        if (e instanceof ApiError && [403, 404].includes(e.status)) {
          if (this.state.phase !== "secure") this.finish("failed", describeError(e));
          break;
        }
        if (++errors > 6) {
          if (this.state.phase !== "secure") this.finish("failed", "与信令服务器失去联系，请检查网络。");
          break;
        }
        await sleep(Math.min(500 * errors, 3000));
      }
    }
    this.polling = false;
  }

  private onStatus(status: string) {
    if (this.terminal || this.state.phase === "secure") return;
    if (status === "claimed" && this.role === "host" && !this.pc) void this.startOffer();
    else if (status === "expired" && this.state.phase !== "handshake") this.finish("expired", "配对已过期，请重新开始。");
    else if (status === "closed") this.finish("failed", "对方已取消连接。");
  }

  private async handleSignal(sig: SignalRow) {
    if (this.terminal) return;
    if (sig.kind === "bye") {
      if (this.state.phase !== "secure") this.finish("failed", "对方已取消连接。");
      return;
    }
    let data: RTCSessionDescriptionInit & RTCIceCandidateInit;
    try {
      data = await openJson(this.keys.sig, sig.payload, this.aadFor(sig.sender, sig.kind));
    } catch {
      // wrong key or tampered ciphertext: somebody without the QR secret injected data
      this.finish("failed", "信令校验失败：消息无法用二维码密钥解密，已中止以保证安全。");
      return;
    }
    const pc = this.pc;
    if (!pc) return;
    try {
      if (sig.kind === "offer" && this.role === "guest") {
        await pc.setRemoteDescription({ type: "offer", sdp: data.sdp });
        await this.flushIce();
        const answer = await pc.createAnswer();
        await pc.setLocalDescription(answer);
        this.sendSignal("answer", { type: answer.type, sdp: answer.sdp });
      } else if (sig.kind === "answer" && this.role === "host") {
        await pc.setRemoteDescription({ type: "answer", sdp: data.sdp });
        await this.flushIce();
      } else if (sig.kind === "ice") {
        const cand: RTCIceCandidateInit = { candidate: data.candidate, sdpMid: data.sdpMid, sdpMLineIndex: data.sdpMLineIndex, usernameFragment: data.usernameFragment };
        if (this.remoteSet) await pc.addIceCandidate(cand).catch(() => {});
        else this.pendingIce.push(cand);
      }
    } catch (e) {
      this.finish("failed", `WebRTC 协商失败：${e instanceof Error ? e.message : String(e)}`);
    }
  }

  private async flushIce() {
    this.remoteSet = true;
    const q = this.pendingIce.splice(0);
    for (const c of q) await this.pc?.addIceCandidate(c).catch(() => {});
  }

  // ───────────────────────────── WebRTC ─────────────────────────────
  private createPc() {
    const pc = new RTCPeerConnection({ iceServers: this.iceServers });
    pc.onicecandidate = (e) => {
      if (e.candidate) this.sendSignal("ice", e.candidate.toJSON());
    };
    pc.onconnectionstatechange = () => {
      if (pc.connectionState === "failed" && this.state.phase !== "secure") {
        this.finish("failed", "点对点连接失败：两台手机之间无法直连。请连接同一 Wi-Fi 后重试，或在服务器配置 TURN 中继。");
      }
    };
    if (this.role === "guest") pc.ondatachannel = (e) => this.attachChannel(e.channel);
    this.pc = pc;
    return pc;
  }

  private async startOffer() {
    if (this.pc) return;
    this.patch({ phase: "claimed" });
    try {
      const pc = this.createPc();
      this.attachChannel(pc.createDataChannel("pairlink", { ordered: true }));
      this.armWatchdog();
      this.patch({ phase: "connecting" });
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);
      this.sendSignal("offer", { type: offer.type, sdp: offer.sdp });
    } catch (e) {
      this.finish("failed", `创建连接失败：${e instanceof Error ? e.message : String(e)}`);
    }
  }

  private attachChannel(dc: RTCDataChannel) {
    dc.binaryType = "arraybuffer";
    dc.bufferedAmountLowThreshold = 256 * 1024;
    this.dc = dc;
    const opened = () => {
      if (this.terminal || this.state.phase === "handshake" || this.state.phase === "secure") return;
      this.patch({ phase: "handshake" });
      void this.sendHello();
    };
    dc.onopen = opened;
    dc.onmessage = (e) => {
      const buf = new Uint8Array(e.data as ArrayBuffer);
      this.rxQ = this.rxQ.then(() => this.onFrame(buf)).catch((err) => this.finish("failed", err instanceof Error ? err.message : String(err)));
    };
    dc.onclose = () => {
      if (this.state.phase === "secure") this.finish("closed", "对方已断开连接。");
      else if (!this.terminal) this.finish("failed", "数据通道在握手完成前被关闭。");
    };
    if (dc.readyState === "open") opened();
  }

  // ───────────────────────────── secure channel ─────────────────────────────
  private aad(senderRole: Role, type: number, seq: number) {
    return concat(Uint8Array.of(ROLE_BYTE[senderRole], type), u32(seq));
  }

  private sendFrame(type: number, payload: Uint8Array, encrypt: boolean): Promise<void> {
    const job = this.sendQ.then(async () => {
      const dc = this.dc;
      if (!dc || dc.readyState !== "open") throw new Error("通道已关闭");
      const seq = this.txSeq++;
      let body = payload;
      if (encrypt) {
        if (!this.appKey) throw new Error("尚未完成密钥握手");
        body = await aesSeal(this.appKey, payload, this.aad(this.role, type, seq));
      }
      const frame = this.core.encodeFrame(type, 0, seq, body);
      while (dc.bufferedAmount > 1024 * 1024 && dc.readyState === "open") {
        await new Promise<void>((res) => {
          const t = setTimeout(res, 250);
          dc.onbufferedamountlow = () => {
            clearTimeout(t);
            res();
          };
        });
      }
      dc.send(frame as Uint8Array<ArrayBuffer>);
    });
    this.sendQ = job.catch(() => {});
    return job;
  }

  private async sendHello() {
    try {
      const mac = await helloMac(this.keys.auth, ROLE_BYTE[this.role], this.ecdh.pub);
      await this.sendFrame(T.HELLO, concat(this.ecdh.pub, mac, utf8(deviceLabel())), false);
    } catch (e) {
      this.finish("failed", `握手失败：${e instanceof Error ? e.message : String(e)}`);
    }
  }

  private async onHello(payload: Uint8Array) {
    if (this.peerPub) throw new Error("重复的 HELLO");
    if (payload.length < 97 || payload.length > 97 + 160) throw new Error("HELLO 长度异常");
    const pub = payload.slice(0, 65);
    const mac = payload.slice(65, 97);
    const label = fromUtf8(payload.slice(97)).replace(/[\u0000-\u001f]/g, "").slice(0, 40) || "对方设备";
    // The peer must prove it knows the QR secret, i.e. it really scanned *this* QR.
    if (!(await verifyHelloMac(this.keys.auth, ROLE_BYTE[this.peerRole], pub, mac))) {
      throw new Error("密钥确认失败：对方没有持有二维码中的密钥，连接已被拒绝。");
    }
    this.peerPub = pub;
    const hostPub = this.role === "host" ? this.ecdh.pub : pub;
    const guestPub = this.role === "host" ? pub : this.ecdh.pub;
    this.appKey = await deriveAppKey(this.ecdh.priv, pub, this.secret, hostPub, guestPub);
    const sas = this.core.sas(hostPub, guestPub, this.secret);
    this.patch({
      phase: "secure",
      peerLabel: label,
      error: null,
      sas: { code: formatSasCode(sas.code), icons: sas.icons.map((i) => SAS_ICONS[i % 64]) },
    });
    // signaling is no longer needed: tell the server to wipe relayed material
    this.polling = false;
    this.abort.abort();
    void api.postSignal(this.sessionId, this.token, "connected", "").catch(() => {});
    this.startPing();
    this.later(() => void this.detectRoute(), 700);
  }

  private async onFrame(buf: Uint8Array) {
    const r = this.core.decodeFrame(buf);
    if (!r.ok) throw new Error(`收到损坏的数据帧（错误码 ${r.code}），已中止连接。`);
    const f = r.frame;
    if (f.seq !== this.rxSeq) throw new Error("数据帧序号异常（疑似重放或乱序），已中止连接。");
    this.rxSeq++;
    if (f.type === T.HELLO) return this.onHello(f.payload);
    if (!this.appKey) throw new Error("在密钥握手完成前收到数据");
    const plain = await aesOpen(this.appKey, f.payload, this.aad(this.peerRole, f.type, f.seq));
    switch (f.type) {
      case T.CHAT:
        this.patch({ chat: [...this.state.chat, { id: ++this.chatId, mine: false, text: fromUtf8(plain).slice(0, MAX_CHAT_CHARS), at: Date.now() }] });
        break;
      case T.PING:
        void this.sendFrame(T.PONG, plain, true).catch(() => {});
        break;
      case T.PONG: {
        if (plain.length === 8) {
          const sent = new DataView(plain.buffer, plain.byteOffset, 8).getFloat64(0);
          this.patch({ rttMs: Math.max(0, Math.round(performance.now() - sent)) });
        }
        break;
      }
      case T.FMETA:
        this.onFileMeta(JSON.parse(fromUtf8(plain)));
        break;
      case T.FCHUNK:
        this.onFileChunk(plain);
        break;
      case T.FEND:
        this.onFileEnd(JSON.parse(fromUtf8(plain)));
        break;
      case T.BYE:
        this.finish("closed", "对方已结束会话。");
        break;
    }
  }

  private startPing() {
    this.pingTimer = setInterval(() => {
      const b = new Uint8Array(8);
      new DataView(b.buffer).setFloat64(0, performance.now());
      void this.sendFrame(T.PING, b, true).catch(() => {});
    }, 2500);
    const b = new Uint8Array(8);
    new DataView(b.buffer).setFloat64(0, performance.now());
    void this.sendFrame(T.PING, b, true).catch(() => {});
  }

  private routeTries = 0;

  private async detectRoute() {
    const pc = this.pc;
    if (!pc || this.terminal) return;
    // retry a few times: the selected candidate pair can take a moment to surface in getStats()
    const retry = () => {
      if (++this.routeTries < 8) this.later(() => void this.detectRoute(), 1200);
    };
    try {
      const stats = await pc.getStats();
      const byId = new Map<string, Stat>();
      stats.forEach((s) => byId.set((s as Stat).id as string, s as Stat));
      let pair: Stat | undefined;
      byId.forEach((s) => {
        if (s.type === "transport" && s.selectedCandidatePairId) pair = byId.get(s.selectedCandidatePairId as string);
      });
      if (!pair) {
        byId.forEach((s) => {
          if (s.type === "candidate-pair" && (s.nominated || s.selected) && s.state === "succeeded") pair = s;
        });
      }
      const p = pair as Stat | undefined;
      if (!p) return retry();
      const l = byId.get(p.localCandidateId as string);
      const r = byId.get(p.remoteCandidateId as string);
      const lt = String(l?.candidateType ?? "?");
      const rt = String(r?.candidateType ?? "?");
      const kind: RouteInfo["kind"] = lt === "relay" || rt === "relay" ? "relay" : lt === "host" && rt === "host" ? "lan" : "p2p";
      this.patch({ route: { kind, local: lt, remote: rt, protocol: String(l?.protocol ?? "udp") } });
    } catch {
      retry(); // diagnostics only
    }
  }

  // ───────────────────────────── chat ─────────────────────────────
  async sendChat(text: string) {
    const t = text.trim().slice(0, MAX_CHAT_CHARS);
    if (!t || this.state.phase !== "secure") return;
    this.patch({ chat: [...this.state.chat, { id: ++this.chatId, mine: true, text: t, at: Date.now() }] });
    await this.sendFrame(T.CHAT, utf8(t), true).catch((e) => this.finish("failed", e instanceof Error ? e.message : String(e)));
  }

  // ───────────────────────────── files ─────────────────────────────
  private setTransfer(key: string, p: Partial<Transfer>) {
    this.patch({ transfers: this.state.transfers.map((t) => (t.key === key ? { ...t, ...p } : t)) });
  }

  async sendFile(file: File) {
    if (this.state.phase !== "secure") return;
    const id = ++this.fileId;
    const key = `out-${id}`;
    const mime = file.type || "application/octet-stream";
    const base: Transfer = { key, dir: "out", name: file.name, size: file.size, mime, done: 0, status: "active" };
    if (file.size > MAX_FILE_BYTES) {
      this.patch({ transfers: [...this.state.transfers, { ...base, status: "error", error: "文件超过 100 MB 上限" }] });
      return;
    }
    this.patch({ transfers: [...this.state.transfers, base] });
    try {
      const chunks = Math.max(1, Math.ceil(file.size / CHUNK_SIZE));
      await this.sendFrame(T.FMETA, utf8(JSON.stringify({ id, name: file.name, size: file.size, mime, chunks })), true);
      const sha = this.core.sha256Stream();
      let sent = 0;
      let lastEmit = 0;
      for (let i = 0; i < chunks; i++) {
        const buf = new Uint8Array(await file.slice(i * CHUNK_SIZE, (i + 1) * CHUNK_SIZE).arrayBuffer());
        sha.update(buf);
        await this.sendFrame(T.FCHUNK, concat(u32(id), buf), true);
        sent += buf.length;
        const now = performance.now();
        if (now - lastEmit > 120) {
          lastEmit = now;
          this.setTransfer(key, { done: sent });
        }
      }
      await this.sendFrame(T.FEND, utf8(JSON.stringify({ id, sha256: toHex(sha.digest()) })), true);
      this.setTransfer(key, { done: file.size, status: "done", verified: true });
    } catch (e) {
      this.setTransfer(key, { status: "error", error: e instanceof Error ? e.message : String(e) });
    }
  }

  private onFileMeta(meta: Incoming["meta"]) {
    const valid =
      Number.isInteger(meta.id) && Number.isFinite(meta.size) && meta.size >= 0 && meta.size <= MAX_FILE_BYTES && typeof meta.name === "string";
    const key = `in-${meta.id}`;
    const name = String(meta.name ?? "file").replace(/[\\/\u0000-\u001f]/g, "_").slice(0, 120) || "file";
    const mime = typeof meta.mime === "string" ? meta.mime.slice(0, 100) : "application/octet-stream";
    if (!valid || this.incoming.has(meta.id)) throw new Error("收到非法的文件元数据");
    this.incoming.set(meta.id, { meta: { ...meta, name, mime }, parts: [], received: 0, sha: this.core.sha256Stream(), lastEmit: 0 });
    this.patch({ transfers: [...this.state.transfers, { key, dir: "in", name, size: meta.size, mime, done: 0, status: "active" }] });
  }

  private onFileChunk(plain: Uint8Array) {
    if (plain.length < 4) throw new Error("文件分块过短");
    const id = new DataView(plain.buffer, plain.byteOffset, 4).getUint32(0);
    const inc = this.incoming.get(id);
    if (!inc) throw new Error("收到未知文件的分块");
    const data = plain.slice(4);
    if (inc.received + data.length > inc.meta.size) throw new Error("文件分块超出声明大小");
    inc.parts.push(data);
    inc.sha.update(data);
    inc.received += data.length;
    const now = performance.now();
    if (now - inc.lastEmit > 120) {
      inc.lastEmit = now;
      this.setTransfer(`in-${id}`, { done: inc.received });
    }
  }

  private onFileEnd(end: { id: number; sha256: string }) {
    const inc = this.incoming.get(end.id);
    if (!inc) throw new Error("收到未知文件的结束帧");
    this.incoming.delete(end.id);
    const key = `in-${end.id}`;
    const ok = inc.received === inc.meta.size && toHex(inc.sha.digest()) === end.sha256;
    if (!ok) {
      this.setTransfer(key, { status: "error", error: "SHA-256 校验失败，文件已丢弃" });
      return;
    }
    const url = URL.createObjectURL(new Blob(inc.parts as unknown as BlobPart[], { type: inc.meta.mime }));
    this.setTransfer(key, { done: inc.received, status: "done", verified: true, url });
  }
}
