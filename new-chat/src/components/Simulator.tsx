import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { iceServers, publicBase, type Settings } from "../lib/config";
import { PairLink, parseJoin, type LabAction, type WireEvent } from "../lib/peer";
import { MemoryRelay, NtfyRelay, type Relay } from "../lib/relay";
import { usePeer } from "../lib/usePeer";
import { Phone } from "./Phone";
import { Center, Dot, PairScreen } from "./PairScreen";

type Who = "A" | "B" | "C" | "服务器";
type SimEvent = WireEvent & { who: Who };
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
let tapId = 0;

export function Simulator({ settings }: { settings: Settings }) {
  const mem = useRef(new MemoryRelay()).current;
  const [relayMode, setRelayMode] = useState<"memory" | "ntfy">("memory");
  const [rtcMode, setRtcMode] = useState<"loopback" | "real">("loopback");
  const [latency, setLatency] = useState(150);
  const [online, setOnline] = useState(true);
  const [a, setA] = useState<PairLink | null>(null);
  const [b, setB] = useState<PairLink | null>(null);
  const [c, setC] = useState<PairLink | null>(null);
  const [scanning, setScanning] = useState(false);
  const [events, setEvents] = useState<SimEvent[]>([]);
  const relayRef = useRef<Relay>(mem);
  const t0 = useRef(performance.now());
  const peers = useRef<{ a: PairLink | null; b: PairLink | null; c: PairLink | null }>({ a: null, b: null, c: null });
  peers.current = { a, b, c };

  const base = useMemo(() => publicBase(settings), [settings]);
  const sa = usePeer(a);
  const sb = usePeer(b);
  const sc = usePeer(c);
  const bothSecure = sa?.phase === "secure" && sb?.phase === "secure";

  useEffect(() => {
    mem.latency = latency;
  }, [mem, latency]);
  useEffect(() => {
    mem.online = online;
  }, [mem, online]);
  useEffect(() => {
    mem.onTap = (e) => push({ id: -++tapId, t: e.t, side: "server", dir: "rx", ch: "relay", title: "中继收到 1 条消息", detail: `topic ${e.topic} · 只能看到密文`, hex: e.msg.slice(0, 44), level: "info", who: "服务器" });
    return () => {
      mem.onTap = undefined;
    };
  }, [mem]);

  const push = useCallback((e: SimEvent) => setEvents((prev) => (prev.length > 600 ? [...prev.slice(-450), e] : [...prev, e])), []);

  const make = useCallback(
    (role: "host" | "guest", who: Who, label: string) =>
      new PairLink(role, {
        relay: relayRef.current,
        ice: rtcMode === "real" ? iceServers(settings) : [],
        baseUrl: base.url,
        relayUrl: relayMode === "ntfy" ? settings.relayUrl : undefined,
        label,
        rtc: rtcMode,
        onWire: (e) => push({ ...e, who }),
        connectTimeoutMs: relayMode === "ntfy" || rtcMode === "real" ? 45_000 : 20_000,
      }),
    [base.url, push, relayMode, rtcMode, settings],
  );

  const stopAll = useCallback(() => {
    const p = peers.current;
    [p.a, p.b, p.c].forEach((x) => x?.close(false));
  }, []);
  useEffect(() => stopAll, [stopAll]);

  const startA = useCallback(async () => {
    stopAll();
    relayRef.current = relayMode === "memory" ? mem : new NtfyRelay(settings.relayUrl);
    t0.current = performance.now();
    setEvents([]);
    setB(null);
    setC(null);
    setScanning(false);
    const p = make("host", "A", "iPhone A（模拟）");
    setA(p);
    await p.startHost();
    return p;
  }, [make, mem, relayMode, settings.relayUrl, stopAll]);

  const scanB = useCallback(
    async (host?: PairLink | null) => {
      const h = host ?? peers.current.a;
      const url = h?.getSnapshot().joinUrl;
      if (!url) return;
      peers.current.b?.close(false);
      setScanning(true);
      await sleep(1100); // the camera "recognises" the QR
      setScanning(false);
      const join = parseJoin(url);
      if (!join) return;
      const p = make("guest", "B", "iPhone B（模拟）");
      setB(p);
      void p.startGuest(join);
    },
    [make],
  );

  const demo = async () => {
    const p = await startA();
    if (p.getSnapshot().joinUrl) await scanB(p);
  };

  const attackC = (kind: "second" | "wrongkey") => {
    const url = peers.current.a?.getSnapshot().joinUrl;
    const join = url ? parseJoin(url) : null;
    if (!join) return;
    peers.current.c?.close(false);
    const p = make("guest", "C", kind === "second" ? "设备 C（第二个扫码者）" : "攻击者 C（没有密钥）");
    setC(p);
    void p.startGuest(kind === "wrongkey" ? { ...join, secret: "Zm9yZ2VkLWJ5LWF0dGFja2Vy".slice(0, 22) } : join);
  };

  const lab = (kind: LabAction, text: string) => {
    if (!a) return;
    a.lab.next = kind;
    void a.sendChat(`🧪 ${text}`);
  };

  const waiting = sa?.phase === "waiting";
  const claimed = !!sb && sb.phase !== "failed";

  return (
    <div className="grid gap-6 xl:grid-cols-[640px_1fr]">
      <div className="flex flex-wrap justify-center gap-6">
        <Phone title="📱 手机 A · 显示二维码" badge={sa && <PhaseTag phase={sa.phase} />}>
          <PairScreen
            peer={a}
            onRestart={() => void startA()}
            restartLabel="重新生成二维码"
            testFile
            idle={
              <Center>
                <div className="text-4xl">🔗</div>
                <h3 className="text-lg font-semibold text-white">PairLink</h3>
                <p className="text-xs leading-relaxed text-slate-400">生成一次性二维码，让另一台手机扫码后建立端到端加密的点对点连接。</p>
                <button className="rounded-full bg-emerald-500 px-5 py-2 text-sm font-semibold text-slate-950 active:bg-emerald-400" onClick={() => void startA()}>
                  生成二维码
                </button>
              </Center>
            }
          />
        </Phone>
        <Phone title="📱 手机 B · 相机扫码" badge={sb && <PhaseTag phase={sb.phase} />}>
          <PairScreen
            peer={b}
            onRestart={() => void scanB()}
            restartLabel="再扫一次"
            testFile
            hint="B 正在经中继交换加密的 SDP / ICE，然后切换到点对点数据通道。"
            idle={<Camera scanning={scanning} ready={!!waiting} onScan={() => void scanB()} />}
          />
        </Phone>
      </div>

      <div className="min-w-0 space-y-5">
        <Panel title="① 流程控制">
          <div className="flex flex-wrap gap-2">
            <Btn primary onClick={() => void demo()}>
              ▶ 一键演示（A 出码 → B 扫码）
            </Btn>
            <Btn onClick={() => void startA()}>A 生成二维码</Btn>
            <Btn disabled={!waiting || scanning} onClick={() => void scanB()}>
              B 扫码
            </Btn>
            <Btn
              onClick={() => {
                stopAll();
                setA(null);
                setB(null);
                setC(null);
                setEvents([]);
              }}
            >
              重置
            </Btn>
          </div>
          <div className="mt-4 grid gap-3 sm:grid-cols-2">
            <Seg
              label="信令中继"
              value={relayMode}
              onChange={(v) => setRelayMode(v)}
              options={[
                ["memory", "内存模拟"],
                ["ntfy", `真实 ${new URL(settings.relayUrl).host}`],
              ]}
              note={relayMode === "ntfy" ? "两台虚拟手机通过真实互联网中继通信，等同真机路径。" : "进程内邮箱，可调延迟，可看到“服务器视角”。"}
            />
            <Seg
              label="数据通道"
              value={rtcMode}
              onChange={(v) => setRtcMode(v)}
              options={[
                ["loopback", "内存回环"],
                ["real", "真实 WebRTC"],
              ]}
              note={rtcMode === "real" ? "同页两个 RTCPeerConnection；若浏览器屏蔽回环请切回内存回环。" : "只替换传输层，加密/成帧/SAS 全部真实。"}
            />
          </div>
          {relayMode === "memory" && (
            <div className="mt-3 flex flex-wrap items-center gap-4 text-xs text-slate-300">
              <label className="flex items-center gap-2">
                中继延迟 <input type="range" min={0} max={1500} step={50} value={latency} onChange={(e) => setLatency(+e.target.value)} className="accent-emerald-400" />
                <span className="w-14 font-mono text-slate-400">{latency} ms</span>
              </label>
              <label className="flex cursor-pointer items-center gap-2">
                <input type="checkbox" className="accent-emerald-400" checked={!online} onChange={(e) => setOnline(!e.target.checked)} />
                模拟中继宕机
              </label>
            </div>
          )}
          <p className="mt-3 text-[11px] leading-relaxed text-slate-500">
            二维码指向 <span className="font-mono text-slate-400">{base.url}</span>
            {base.source === "fallback" && "（当前页面是预览地址，手机打不开，所以二维码使用你的 GitHub Pages 地址）"}
          </p>
        </Panel>

        <Panel title="② 攻击实验室" subtitle="连接建立后，亲眼看协议如何拒绝攻击">
          <div className="grid gap-2 sm:grid-cols-3">
            <Lab disabled={!bothSecure} onClick={() => lab("bitflip", "比特翻转")} title="翻转 1 个比特" sub="传输噪声 → Rust 内核 ERR_CRC" />
            <Lab disabled={!bothSecure} onClick={() => lab("forge", "篡改密文")} title="篡改密文 + 重算 CRC" sub="CRC 合法 → AES-GCM 认证失败" />
            <Lab disabled={!bothSecure} onClick={() => lab("replay", "重放")} title="重放同一帧" sub="序号倒退 → 立即中止" />
            <Lab disabled={!claimed} onClick={() => attackC("second")} title="第二台设备抢码" sub="二维码一次性 → 被房主拒绝" />
            <Lab disabled={!waiting} onClick={() => attackC("wrongkey")} title="没有密钥的攻击者" sub="伪造信令 → 被丢弃，不影响真扫码者" />
            <Lab disabled={!bothSecure || relayMode !== "memory"} onClick={() => setOnline(false)} title="连接后切断中继" sub="已连接后不依赖服务器，聊天照常" />
          </div>
          {sc && (
            <div className="mt-3 flex items-start gap-2 rounded-xl bg-slate-950/60 p-3 text-xs">
              <Dot ok={sc.phase === "secure"} />
              <div>
                <b className="text-slate-200">设备 C：</b>
                <span className="text-slate-400"> {sc.phase}</span>
                {sc.error && <div className="mt-0.5 text-amber-300">{sc.error}</div>}
              </div>
            </div>
          )}
          {sa && sa.forged > 0 && <p className="mt-2 text-xs text-amber-300">A 已丢弃 {sa.forged} 条无法认证的信令（并保持等待真正的扫码者）。</p>}
        </Panel>

        <WireLog events={events} t0={t0.current} onClear={() => setEvents([])} />
      </div>
    </div>
  );
}

function Camera({ scanning, ready, onScan }: { scanning: boolean; ready: boolean; onScan: () => void }) {
  return (
    <div className="flex h-full min-h-[500px] flex-col items-center justify-between bg-gradient-to-b from-slate-900 to-black px-5 py-6 text-center">
      <p className="text-xs text-slate-400">相机</p>
      <div className="relative flex h-52 w-52 items-center justify-center">
        {["left-0 top-0 border-l-4 border-t-4", "right-0 top-0 border-r-4 border-t-4", "bottom-0 left-0 border-b-4 border-l-4", "bottom-0 right-0 border-b-4 border-r-4"].map((c) => (
          <span key={c} className={`absolute h-9 w-9 rounded-md border-yellow-300 ${c}`} />
        ))}
        {scanning ? (
          <>
            <div className="absolute inset-x-2 h-0.5 animate-[scan_1s_ease-in-out_infinite] bg-yellow-300 shadow-[0_0_12px] shadow-yellow-300" />
            <span className="text-xs text-yellow-200">识别到二维码…</span>
          </>
        ) : (
          <span className="text-xs text-slate-500">{ready ? "对准 A 的二维码" : "等待 A 生成二维码"}</span>
        )}
      </div>
      <button
        disabled={!ready || scanning}
        onClick={onScan}
        className="rounded-full bg-yellow-300 px-6 py-2.5 text-sm font-semibold text-slate-900 disabled:opacity-30 active:bg-yellow-200"
      >
        📷 扫描二维码
      </button>
    </div>
  );
}

const LEVEL: Record<WireEvent["level"], string> = { info: "text-slate-300", ok: "text-emerald-300", warn: "text-amber-300", bad: "text-rose-300" };
const WHO_CLS: Record<Who, string> = { A: "bg-emerald-500/20 text-emerald-300", B: "bg-sky-500/20 text-sky-300", C: "bg-rose-500/20 text-rose-300", 服务器: "bg-slate-600/40 text-slate-300" };

function WireLog({ events, t0, onClear }: { events: SimEvent[]; t0: number; onClear: () => void }) {
  const [f, setF] = useState({ relay: true, rtc: true, sec: true });
  const box = useRef<HTMLDivElement>(null);
  const shown = events.filter((e) => f[e.ch]);
  useEffect(() => {
    const el = box.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [shown.length]);
  return (
    <Panel
      title="③ 协议时间线"
      subtitle="每条信令、每个数据帧、每次安全决策"
      right={
        <div className="flex items-center gap-3 text-[11px] text-slate-400">
          {(
            [
              ["relay", "中继"],
              ["rtc", "数据通道"],
              ["sec", "安全事件"],
            ] as const
          ).map(([k, l]) => (
            <label key={k} className="flex cursor-pointer items-center gap-1">
              <input type="checkbox" className="accent-emerald-400" checked={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.checked })} />
              {l}
            </label>
          ))}
          <button className="rounded bg-slate-800 px-2 py-0.5 text-slate-300 hover:bg-slate-700" onClick={onClear}>
            清空
          </button>
        </div>
      }
    >
      <div ref={box} className="h-[380px] overflow-y-auto rounded-xl bg-slate-950 p-2 font-mono text-[11px] leading-relaxed">
        {shown.length === 0 && <p className="p-4 text-center text-slate-600">点「一键演示」开始，这里会实时显示全部协议细节。</p>}
        {shown.map((e) => (
          <div key={`${e.id}`} className="flex gap-2 border-b border-slate-900 py-1">
            <span className="w-14 shrink-0 text-right text-slate-600">+{Math.max(0, Math.round(e.t - t0))}ms</span>
            <span className={`h-fit w-12 shrink-0 rounded px-1 text-center ${WHO_CLS[e.who]}`}>{e.who}</span>
            <span className="w-3 shrink-0 text-slate-500">{e.dir === "tx" ? "→" : e.dir === "rx" ? "←" : "•"}</span>
            <div className="min-w-0 flex-1">
              <span className={LEVEL[e.level]}>{e.title}</span>
              {e.detail && <span className="text-slate-500"> — {e.detail}</span>}
              {e.hex && <div className="truncate text-slate-600">{e.hex}…</div>}
            </div>
          </div>
        ))}
      </div>
    </Panel>
  );
}

function PhaseTag({ phase }: { phase: string }) {
  const cls = phase === "secure" ? "bg-emerald-500/20 text-emerald-300" : phase === "failed" || phase === "expired" ? "bg-rose-500/20 text-rose-300" : "bg-slate-700 text-slate-300";
  return <span className={`rounded-full px-2 py-0.5 text-[10px] ${cls}`}>{phase}</span>;
}

export function Panel({ title, subtitle, right, children }: { title: string; subtitle?: string; right?: React.ReactNode; children: React.ReactNode }) {
  return (
    <section className="rounded-2xl border border-white/5 bg-slate-900/70 p-4 shadow-lg shadow-black/20">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-sm font-semibold text-white">{title}</h3>
          {subtitle && <p className="text-[11px] text-slate-500">{subtitle}</p>}
        </div>
        {right}
      </div>
      {children}
    </section>
  );
}

function Btn({ children, onClick, disabled, primary }: { children: React.ReactNode; onClick: () => void; disabled?: boolean; primary?: boolean }) {
  return (
    <button
      disabled={disabled}
      onClick={onClick}
      className={`rounded-xl px-3.5 py-2 text-xs font-semibold transition disabled:cursor-not-allowed disabled:opacity-30 ${
        primary ? "bg-emerald-500 text-slate-950 hover:bg-emerald-400" : "bg-slate-800 text-slate-200 hover:bg-slate-700"
      }`}
    >
      {children}
    </button>
  );
}

function Lab({ title, sub, onClick, disabled }: { title: string; sub: string; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      disabled={disabled}
      onClick={onClick}
      className="rounded-xl border border-white/5 bg-slate-800/60 p-3 text-left transition enabled:hover:border-amber-400/40 enabled:hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-30"
    >
      <div className="text-xs font-semibold text-slate-100">{title}</div>
      <div className="mt-0.5 text-[11px] leading-snug text-slate-400">{sub}</div>
    </button>
  );
}

function Seg<T extends string>({ label, value, onChange, options, note }: { label: string; value: T; onChange: (v: T) => void; options: [T, string][]; note: string }) {
  return (
    <div>
      <div className="mb-1 text-[11px] text-slate-400">{label}</div>
      <div className="flex rounded-xl bg-slate-950 p-0.5">
        {options.map(([v, l]) => (
          <button key={v} onClick={() => onChange(v)} className={`flex-1 rounded-[10px] px-2 py-1.5 text-xs transition ${value === v ? "bg-slate-700 text-white" : "text-slate-400 hover:text-slate-200"}`}>
            {l}
          </button>
        ))}
      </div>
      <p className="mt-1 text-[11px] leading-snug text-slate-500">{note}</p>
    </div>
  );
}
