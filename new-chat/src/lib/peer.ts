import { loadCore, hex, type Core } from "../core";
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
import { CHUNK_SIZE, CORE_ERRORS, FRAME_NAMES, MAX_CHAT_CHARS, MAX_FILE_BYTES, SAS_ICONS, T, deviceLabel, formatSasCode } from "./protocol";
import { LoopbackPc } from "./rtc";
import { DEFAULT_RELAY, type Relay, type RelayState } from "./relay";

export type Role = "host" | "guest";
export type Phase = "idle" | "creating" | "waiting" | "claimed" | "connecting" | "handshake" | "secure" | "failed" | "closed" | "expired";
export type LabAction = "bitflip" | "forge" | "replay";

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
  relay: RelayState | "idle";
  /** signaling messages that failed AES-GCM authentication and were ignored */
  forged: number;
}

/** One line in the protocol timeline (simulator "wire log"). */
export interface WireEvent {
  id: number;
  t: number;
  side: Role | "server";
  dir: "tx" | "rx" | "sys";
  ch: "relay" | "rtc" | "sec";
  title: string;
  detail?: string;
  hex?: string;
  level: "info" | "ok" | "warn" | "bad";
}

export interface PairOptions {
  relay: Relay;
  ice: RTCIceServer[];
  /** public https URL of this app (what the QR points at) */
  baseUrl: string;
  /** announced inside the invite when it is not the default relay */
  relayUrl?: string;
  label?: string;
  rtc?: "real" | "loopback";
  onWire?: (e: WireEvent) => void;
  qrTtlMs?: number;
  connectTimeoutMs?: number;
}

/** Signaling payloads (all travel AES-GCM sealed; `g` is the guest's one-shot instance id). */
type Sig =
  | { k: "claim"; g: string; l: string }
  | { k: "offer" | "answer"; g: string; sdp: string }
  | { k: "ice"; g: string; c: RTCIceCandidateInit[] }
  | { k: "reject"; g: string }
  | { k: "bye"; g: string };

export interface JoinInfo {
  id: string;
  secret: string;
  relayUrl?: string;
}

export function buildJoinUrl(base: string, id: string, secretB64: string, relayUrl?: string) {
  const r = relayUrl && relayUrl !== DEFAULT_RELAY ? `&r=${encodeURIComponent(relayUrl)}` : "";
  return `${base}#j=${id}.${secretB64}${r}`;
}

/** Accepts a full URL or just its fragment. */
export function parseJoin(input: string): JoinInfo | null {
  const i = input.indexOf("#");
  const frag = i >= 0 ? input.slice(i + 1) : input;
  const p = new URLSearchParams(frag);
  const j = p.get("j");
  if (!j) return null;
  const m = /^([A-Za-z0-9_-]{16})\.([A-Za-z0-9_-]{22})$/.exec(j);
  if (!m) return null;
  return { id: m[1], secret: m[2], relayUrl: p.get("r") || undefined };
}

type Stat = Record<string, string | number | boolean | undefined>;
const ROLE_BYTE: Record<Role, number> = { host: 1, guest: 2 };
const u32 = (n: number) => Uint8Array.of((n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255);
const HEADER = 14;
let wireId = 0;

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
  private o: PairOptions;

  private core!: Core;
  private id = "";
  private gid = "";
  private secret: Uint8Array = new Uint8Array(0);
  private keys!: SignalKeys;
  private ecdh!: Ecdh;
  private appKey: CryptoKey | null = null;
  private peerPub: Uint8Array | null = null;

  private unsub: (() => void) | null = null;
  private seen = new Set<string>();
  private pc: RTCPeerConnection | null = null;
  private dc: RTCDataChannel | null = null;
  private remoteSet = false;
  private gotOffer = false;
  private pendingIce: RTCIceCandidateInit[] = [];
  private iceBuf: RTCIceCandidateInit[] = [];
  private iceTimer: ReturnType<typeof setTimeout> | null = null;

  private stopped = false;
  private sigTx: Promise<void> = Promise.resolve();
  private sigRx: Promise<void> = Promise.resolve();
  private sendQ: Promise<void> = Promise.resolve();
  private rxQ: Promise<void> = Promise.resolve();
  private txSeq = 0;
  private rxSeq = 0;

  /** Simulator hook: corrupt / forge / replay the next CHAT frame we send. */
  lab: { next: LabAction | null } = { next: null };

  private timers: ReturnType<typeof setTimeout>[] = [];
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private wakeLock: { release(): Promise<void> } | null = null;
  private chatId = 0;
  private fileId = 0;
  private incoming = new Map<number, Incoming>();
  private routeTries = 0;

  constructor(
    public readonly role: Role,
    opts: PairOptions,
  ) {
    this.o = opts;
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
      relay: "idle",
      forged: 0,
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
    if (p.phase && p.phase !== this.state.phase) {
      const level = p.phase === "secure" ? "ok" : p.phase === "failed" || p.phase === "expired" ? "bad" : "info";
      this.emit("sys", "sec", `阶段 → ${p.phase}`, p.error ?? undefined, level);
    }
    this.state = { ...this.state, ...p };
    this.listeners.forEach((l) => l());
  }

  private emit(dir: WireEvent["dir"], ch: WireEvent["ch"], title: string, detail?: string, level: WireEvent["level"] = "info", hexStr?: string) {
    this.o.onWire?.({ id: ++wireId, t: performance.now(), side: this.role, dir, ch, title, detail, hex: hexStr, level });
  }

  private get peerRole(): Role {
    return this.role === "host" ? "guest" : "host";
  }
  private get terminal() {
    return ["failed", "closed", "expired"].includes(this.state.phase);
  }
  private get topic() {
    return `pl2-${this.id}`;
  }

  // ───────────────────────────── lifecycle ─────────────────────────────
  async startHost() {
    try {
      this.patch({ phase: "creating" });
      this.core = await loadCore();
      this.patch({ engine: this.core.engine });
      this.secret = randomBytes(16);
      [this.keys, this.ecdh] = await Promise.all([deriveSignalKeys(this.secret), genEcdh()]);
      this.id = toB64url(randomBytes(12));
      const ttl = this.o.qrTtlMs ?? 5 * 60_000;
      const expiresAt = Date.now() + ttl;
      // the secret lives only in the URL fragment: browsers never send it to any server (not GitHub, not the relay)
      const joinUrl = buildJoinUrl(this.o.baseUrl, this.id, toB64url(this.secret), this.o.relayUrl);
      this.listen();
      this.patch({ phase: "waiting", joinUrl, expiresAt });
      this.emit("sys", "sec", "生成一次性邀请", `topic=${this.topic}  密钥 k 仅存在于二维码片段(#)中，128 位`, "ok");
      this.later(() => {
        if (this.state.phase === "waiting") this.finish("expired", "二维码已过期，请刷新。");
      }, ttl);
      void this.requestWakeLock();
    } catch (e) {
      this.finish("failed", errText(e));
    }
  }

  async startGuest(join: JoinInfo) {
    try {
      this.patch({ phase: "creating" });
      let secret: Uint8Array;
      try {
        secret = fromB64url(join.secret);
      } catch {
        secret = new Uint8Array(0);
      }
      if (secret.length !== 16) throw new Error("二维码不完整：缺少配对密钥。请直接用相机重新扫描对方屏幕上的二维码。");
      this.core = await loadCore();
      this.secret = secret;
      this.patch({ engine: this.core.engine });
      [this.keys, this.ecdh] = await Promise.all([deriveSignalKeys(secret), genEcdh()]);
      this.id = join.id;
      this.gid = toB64url(randomBytes(6));
      this.listen();
      this.patch({ phase: "connecting" });
      this.createPc();
      this.armWatchdog();
      void this.requestWakeLock();
      // claim (re-sent a few times: cheap insurance against a host that subscribed late or a lost message)
      const claim = () => {
        if (!this.gotOffer && !this.terminal) this.send({ k: "claim", g: this.gid, l: this.o.label ?? deviceLabel() });
      };
      claim();
      [3500, 8000, 14000].forEach((ms) => this.later(claim, ms));
    } catch (e) {
      this.finish("failed", errText(e));
    }
  }

  /** Ends everything. `notify` tells the peer (best effort). */
  close(notify = true) {
    if (this.stopped) return;
    if (notify && this.appKey && this.dc?.readyState === "open") void this.sendFrame(T.BYE, new Uint8Array(0), true).catch(() => {});
    else if (notify && this.id && this.gid && this.state.phase !== "secure") this.send({ k: "bye", g: this.gid });
    const pc = this.pc;
    const unsub = this.unsub;
    // give BYE a moment to flush before tearing everything down
    setTimeout(
      () => {
        this.stopped = true;
        unsub?.();
        pc?.close();
      },
      notify ? 300 : 0,
    );
    this.timers.forEach(clearTimeout);
    if (this.iceTimer) clearTimeout(this.iceTimer);
    if (this.pingTimer) clearInterval(this.pingTimer);
    this.wakeLock?.release().catch(() => {});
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
    const ms = this.o.connectTimeoutMs ?? 45_000;
    this.later(() => {
      if (!["secure", "closed", "failed", "expired"].includes(this.state.phase)) {
        this.finish(
          "failed",
          this.gotOffer || this.role === "host"
            ? "点对点连接超时：两台手机之间无法直连。请连接同一 Wi-Fi（并关闭路由器的 AP 隔离），或在设置里配置 TURN 中继。"
            : "没有收到对方响应：二维码可能已被另一台设备用掉、已过期、对方已关闭页面，或信令中继在你的网络下不可达（可到「诊断」页检测）。请让对方重新生成二维码。",
        );
      }
    }, ms);
  }

  private async requestWakeLock() {
    try {
      const nav = navigator as Navigator & { wakeLock?: { request(t: "screen"): Promise<{ release(): Promise<void> }> } };
      this.wakeLock = (await nav.wakeLock?.request("screen")) ?? null;
    } catch {
      /* optional */
    }
  }

  // ───────────────────────────── signaling over the dumb relay ─────────────────────────────
  private listen() {
    this.unsub = this.o.relay.subscribe(
      this.topic,
      (m) => {
        if (this.seen.has(m)) return; // EventSource reconnects replay history
        this.seen.add(m);
        this.sigRx = this.sigRx.then(() => this.handleSignal(m)).catch(() => {});
      },
      (s, info) => {
        this.patch({ relay: s });
        this.emit("sys", "relay", `中继 ${this.o.relay.name}：${s}`, info, s === "error" ? "warn" : "info");
      },
    );
  }

  private send(sig: Sig) {
    this.sigTx = this.sigTx.then(async () => {
      if (this.stopped && sig.k !== "bye") return;
      try {
        const sealed = await sealJson(this.keys.sig, sig, `${this.id}|${this.role}`);
        const msg = `${this.role === "host" ? "h" : "g"}.${sealed}`;
        this.emit("tx", "relay", `发送 ${sig.k}`, `${msg.length} 字符密文 · 中继只能看到随机字节`, "info", msg.slice(0, 44));
        await this.o.relay.publish(this.topic, msg);
      } catch (e) {
        if (sig.k === "ice" || sig.k === "bye" || sig.k === "reject") return;
        this.finish("failed", errText(e));
      }
    });
  }

  private async handleSignal(m: string) {
    if (this.terminal || this.stopped || m[1] !== ".") return;
    const sender: Role | null = m[0] === "h" ? "host" : m[0] === "g" ? "guest" : null;
    if (!sender || sender === this.role) return;
    let sig: Sig;
    try {
      sig = await openJson<Sig>(this.keys.sig, m.slice(2), `${this.id}|${sender}`);
    } catch {
      // Not made with the QR secret: forged, corrupted or from a different invite. Ignore it, never trust it.
      this.patch({ forged: this.state.forged + 1 });
      this.emit("rx", "relay", "丢弃一条无法认证的信令", "AES-GCM 校验失败 → 不是持有二维码密钥的一方发的", "warn", m.slice(0, 44));
      return;
    }
    this.emit("rx", "relay", `收到 ${sig.k}`, undefined, "info");
    if (this.role === "host") return this.hostOnSignal(sig);
    return this.guestOnSignal(sig);
  }

  /** The host is the single authority that decides who owns the QR (replaces the old Postgres atomic UPDATE). */
  private async hostOnSignal(sig: Sig) {
    if (sig.k === "claim") {
      if (this.gid && this.gid !== sig.g) {
        this.emit("sys", "sec", "拒绝第二台设备认领", `设备 ${sig.g} 晚到了，二维码是一次性的`, "warn");
        this.send({ k: "reject", g: sig.g });
        return;
      }
      if (this.gid || this.state.phase !== "waiting") return;
      this.gid = sig.g;
      this.patch({ peerLabel: String(sig.l).replace(/[\u0000-\u001f]/g, "").slice(0, 40), phase: "claimed" });
      this.emit("sys", "sec", "二维码已被认领", `guest=${sig.g}`, "ok");
      return this.startOffer();
    }
    if (sig.g !== this.gid) return;
    if (sig.k === "answer") return this.applyDescription("answer", sig.sdp);
    if (sig.k === "ice") return this.addRemoteIce(sig.c);
    if (sig.k === "bye" && this.state.phase !== "secure") this.finish("failed", "对方已取消连接。");
  }

  private async guestOnSignal(sig: Sig) {
    if (sig.g !== this.gid) return;
    if (sig.k === "reject") return this.finish("failed", "这个二维码已经被另一台设备扫描过了（二维码只能使用一次）。请让对方刷新二维码。");
    if (sig.k === "offer") {
      if (this.gotOffer) return;
      this.gotOffer = true;
      await this.applyDescription("offer", sig.sdp);
      const pc = this.pc;
      if (!pc) return;
      const answer = await pc.createAnswer();
      await pc.setLocalDescription(answer);
      this.send({ k: "answer", g: this.gid, sdp: answer.sdp ?? "" });
      return;
    }
    if (sig.k === "ice") return this.addRemoteIce(sig.c);
    if (sig.k === "bye" && this.state.phase !== "secure") this.finish("failed", "对方已取消连接。");
  }

  private async applyDescription(type: "offer" | "answer", sdp: string) {
    try {
      await this.pc?.setRemoteDescription({ type, sdp });
      this.remoteSet = true;
      const q = this.pendingIce.splice(0);
      for (const c of q) await this.pc?.addIceCandidate(c).catch(() => {});
    } catch (e) {
      this.finish("failed", `WebRTC 协商失败：${errText(e)}`);
    }
  }

  private async addRemoteIce(list: RTCIceCandidateInit[]) {
    for (const c of list) {
      if (this.remoteSet) await this.pc?.addIceCandidate(c).catch(() => {});
      else this.pendingIce.push(c);
    }
  }

  /** ICE candidates are batched (one relay message per ~250 ms) — public relays rate-limit per IP. */
  private queueIce(c: RTCIceCandidateInit | null) {
    if (c) this.iceBuf.push(c);
    const flush = () => {
      this.iceTimer = null;
      const list = this.iceBuf.splice(0);
      if (list.length) this.send({ k: "ice", g: this.gid, c: list });
    };
    if (!c) {
      if (this.iceTimer) clearTimeout(this.iceTimer);
      flush();
    } else if (!this.iceTimer) this.iceTimer = setTimeout(flush, 250);
  }

  // ───────────────────────────── WebRTC ─────────────────────────────
  private createPc() {
    const pc = (this.o.rtc === "loopback" ? new LoopbackPc() : new RTCPeerConnection({ iceServers: this.o.ice })) as unknown as RTCPeerConnection;
    pc.onicecandidate = (e) => this.queueIce(e.candidate ? e.candidate.toJSON() : null);
    pc.onconnectionstatechange = () => {
      if (pc.connectionState === "failed" && this.state.phase !== "secure") {
        this.finish("failed", "点对点连接失败：两台手机之间无法直连。请连接同一 Wi-Fi 后重试，或在设置里配置 TURN 中继。");
      }
    };
    if (this.role === "guest") pc.ondatachannel = (e) => this.attachChannel(e.channel);
    this.pc = pc;
    return pc;
  }

  private async startOffer() {
    if (this.pc) return;
    try {
      const pc = this.createPc();
      this.attachChannel(pc.createDataChannel("pairlink", { ordered: true }));
      this.armWatchdog();
      this.patch({ phase: "connecting" });
      const offer = await pc.createOffer();
      await pc.setLocalDescription(offer);
      this.send({ k: "offer", g: this.gid, sdp: offer.sdp ?? "" });
    } catch (e) {
      this.finish("failed", `创建连接失败：${errText(e)}`);
    }
  }

  private attachChannel(dc: RTCDataChannel) {
    dc.binaryType = "arraybuffer";
    dc.bufferedAmountLowThreshold = 256 * 1024;
    this.dc = dc;
    const opened = () => {
      if (this.terminal || this.state.phase === "handshake" || this.state.phase === "secure") return;
      this.patch({ phase: "handshake" });
      this.emit("sys", "rtc", "WebRTC 数据通道已打开", "不再依赖中继；下面是通道内的握手", "ok");
      void this.sendHello();
    };
    dc.onopen = opened;
    dc.onmessage = (e) => {
      const buf = new Uint8Array(e.data as ArrayBuffer);
      this.rxQ = this.rxQ.then(() => this.onFrame(buf)).catch((err) => this.finish("failed", errText(err)));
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
      let frame = this.core.encodeFrame(type, 0, seq, body);
      let replay = false;
      const act = this.lab.next;
      if (act && type === T.CHAT) {
        this.lab.next = null;
        if (act === "bitflip") {
          frame = frame.slice();
          frame[HEADER + 3] ^= 1; // random line noise: CRC-32 catches it
          this.emit("sys", "sec", "🧪 实验：翻转 1 个比特", "模拟传输损坏", "warn");
        } else if (act === "forge") {
          const b = body.slice();
          b[b.length - 1] ^= 1; // attacker flips a bit and *recomputes the CRC*: only AES-GCM can catch this
          frame = this.core.encodeFrame(type, 0, seq, b);
          this.emit("sys", "sec", "🧪 实验：篡改密文并重算 CRC", "CRC 合法，考验 AES-GCM 认证", "warn");
        } else replay = true;
      }
      this.emit("tx", "rtc", `${FRAME_NAMES[type] ?? type} #${seq}`, `${frame.length} B · ${encrypt ? "AES-GCM" : "明文"} · crc ${toHex(frame.slice(-4))}`, "info", hex(frame.slice(0, 26)));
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
      if (replay) {
        this.emit("sys", "sec", "🧪 实验：重放刚发送的帧", `序号 #${seq} 再发一次`, "warn");
        dc.send(frame as Uint8Array<ArrayBuffer>);
      }
    });
    this.sendQ = job.catch(() => {});
    return job;
  }

  private async sendHello() {
    try {
      const mac = await helloMac(this.keys.auth, ROLE_BYTE[this.role], this.ecdh.pub);
      await this.sendFrame(T.HELLO, concat(this.ecdh.pub, mac, utf8(this.o.label ?? deviceLabel())), false);
    } catch (e) {
      this.finish("failed", `握手失败：${errText(e)}`);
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
    this.emit("sys", "sec", "HELLO 密钥确认通过", "HMAC(k, 角色‖公钥) 校验成功：对方确实扫了这个二维码", "ok");
    this.peerPub = pub;
    const hostPub = this.role === "host" ? this.ecdh.pub : pub;
    const guestPub = this.role === "host" ? pub : this.ecdh.pub;
    this.appKey = await deriveAppKey(this.ecdh.priv, pub, this.secret, hostPub, guestPub);
    const sas = this.core.sas(hostPub, guestPub, this.secret);
    const code = formatSasCode(sas.code);
    this.patch({ phase: "secure", peerLabel: label, error: null, sas: { code, icons: sas.icons.map((i) => SAS_ICONS[i % 64]) } });
    this.emit("sys", "sec", `安全码 ${code}`, "由 Rust/WASM 内核计算，两端必须一致", "ok");
    this.unsub?.(); // signaling is finished
    this.unsub = null;
    this.startPing();
    this.later(() => void this.detectRoute(), 700);
  }

  private async onFrame(buf: Uint8Array) {
    const r = this.core.decodeFrame(buf);
    if (!r.ok) {
      const name = CORE_ERRORS[r.code] ?? String(r.code);
      this.emit("rx", "rtc", "✗ 帧被内核拒绝", name, "bad", hex(buf.slice(0, 26)));
      throw new Error(`收到损坏的数据帧（${name}），已中止连接。`);
    }
    const f = r.frame;
    this.emit("rx", "rtc", `${FRAME_NAMES[f.type] ?? f.type} #${f.seq}`, `${buf.length} B · crc ok`, "info", hex(buf.slice(0, 26)));
    if (f.seq !== this.rxSeq) {
      this.emit("rx", "rtc", "✗ 序号异常", `期望 #${this.rxSeq}，收到 #${f.seq}`, "bad");
      throw new Error("数据帧序号异常（疑似重放或乱序），已中止连接。");
    }
    this.rxSeq++;
    if (f.type === T.HELLO) return this.onHello(f.payload);
    if (!this.appKey) throw new Error("在密钥握手完成前收到数据");
    let plain: Uint8Array;
    try {
      plain = await aesOpen(this.appKey, f.payload, this.aad(this.peerRole, f.type, f.seq));
    } catch {
      this.emit("rx", "rtc", "✗ AES-GCM 认证失败", "密文被篡改（即使 CRC 合法）", "bad");
      throw new Error("AES-GCM 认证失败：数据被伪造或篡改，已中止连接。");
    }
    switch (f.type) {
      case T.CHAT:
        this.patch({ chat: [...this.state.chat, { id: ++this.chatId, mine: false, text: fromUtf8(plain).slice(0, MAX_CHAT_CHARS), at: Date.now() }] });
        break;
      case T.PING:
        void this.sendFrame(T.PONG, plain, true).catch(() => {});
        break;
      case T.PONG:
        if (plain.length === 8) {
          const sent = new DataView(plain.buffer, plain.byteOffset, 8).getFloat64(0);
          this.patch({ rttMs: Math.max(0, Math.round(performance.now() - sent)) });
        }
        break;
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
    const ping = () => {
      const b = new Uint8Array(8);
      new DataView(b.buffer).setFloat64(0, performance.now());
      void this.sendFrame(T.PING, b, true).catch(() => {});
    };
    this.pingTimer = setInterval(ping, 3000);
    ping();
  }

  private async detectRoute() {
    const pc = this.pc;
    if (!pc || this.terminal) return;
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
      if (!pair) byId.forEach((s) => s.type === "candidate-pair" && (s.nominated || s.selected) && s.state === "succeeded" && (pair = s));
      const p = pair as Stat | undefined;
      if (!p) return retry();
      const l = byId.get(p.localCandidateId as string);
      const r = byId.get(p.remoteCandidateId as string);
      const lt = String(l?.candidateType ?? "?");
      const rt = String(r?.candidateType ?? "?");
      const kind: RouteInfo["kind"] = lt === "relay" || rt === "relay" ? "relay" : lt === "host" && rt === "host" ? "lan" : "p2p";
      this.patch({ route: { kind, local: lt, remote: rt, protocol: String(l?.protocol ?? "udp") } });
    } catch {
      retry();
    }
  }

  // ───────────────────────────── chat ─────────────────────────────
  async sendChat(text: string) {
    const t = text.trim().slice(0, MAX_CHAT_CHARS);
    if (!t || this.state.phase !== "secure") return;
    this.patch({ chat: [...this.state.chat, { id: ++this.chatId, mine: true, text: t, at: Date.now() }] });
    await this.sendFrame(T.CHAT, utf8(t), true).catch((e) => this.finish("failed", errText(e)));
  }

  // ───────────────────────────── files (SHA-256 streamed through the Rust core) ─────────────────────────────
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
      this.setTransfer(key, { status: "error", error: errText(e) });
    }
  }

  private onFileMeta(meta: Incoming["meta"]) {
    const valid = Number.isInteger(meta.id) && Number.isFinite(meta.size) && meta.size >= 0 && meta.size <= MAX_FILE_BYTES && typeof meta.name === "string";
    const name = String(meta.name ?? "file").replace(/[\\/\u0000-\u001f]/g, "_").slice(0, 120) || "file";
    const mime = typeof meta.mime === "string" ? meta.mime.slice(0, 100) : "application/octet-stream";
    if (!valid || this.incoming.has(meta.id)) throw new Error("收到非法的文件元数据");
    this.incoming.set(meta.id, { meta: { ...meta, name, mime }, parts: [], received: 0, sha: this.core.sha256Stream(), lastEmit: 0 });
    this.patch({ transfers: [...this.state.transfers, { key: `in-${meta.id}`, dir: "in", name, size: meta.size, mime, done: 0, status: "active" }] });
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
    if (!ok) return this.setTransfer(key, { status: "error", error: "SHA-256 校验失败，文件已丢弃" });
    const url = URL.createObjectURL(new Blob(inc.parts as unknown as BlobPart[], { type: inc.meta.mime }));
    this.setTransfer(key, { done: inc.received, status: "done", verified: true, url });
  }
}

function errText(e: unknown) {
  return e instanceof Error ? e.message : String(e);
}
