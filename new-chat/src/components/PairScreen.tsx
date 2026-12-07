import { useRef, useState, type ReactNode } from "react";
import { formatBytes } from "../lib/protocol";
import type { PairLink, Phase, Transfer } from "../lib/peer";
import { copyText, useNow, usePeer } from "../lib/usePeer";
import { QrView } from "./QrView";

const STEPS = ["扫码认领", "加密协商", "建立通道", "密钥确认"];

function stepIndex(phase: Phase): number {
  switch (phase) {
    case "waiting":
      return 0;
    case "claimed":
    case "creating":
      return 1;
    case "connecting":
      return 1;
    case "handshake":
      return 3;
    case "secure":
      return 4;
    default:
      return 0;
  }
}

export function Steps({ phase }: { phase: Phase }) {
  const idx = stepIndex(phase);
  return (
    <ol className="space-y-2">
      {STEPS.map((s, i) => {
        const done = i < idx;
        const active = i === idx;
        return (
          <li key={s} className="flex items-center gap-3 text-sm">
            <span
              className={`flex h-6 w-6 items-center justify-center rounded-full text-xs font-bold ${
                done ? "bg-emerald-500 text-slate-950" : active ? "animate-pulse bg-sky-400 text-slate-950" : "bg-slate-800 text-slate-500"
              }`}
            >
              {done ? "✓" : i + 1}
            </span>
            <span className={done ? "text-emerald-300" : active ? "text-sky-200" : "text-slate-500"}>{s}</span>
          </li>
        );
      })}
    </ol>
  );
}

const ROUTE_TEXT = { lan: "局域网直连", p2p: "点对点（NAT 穿透）", relay: "TURN 中继（内容仍端到端加密）" } as const;

export function PairScreen({
  peer,
  idle,
  onRestart,
  restartLabel = "重新开始",
  testFile = false,
  hint,
}: {
  peer: PairLink | null;
  idle: ReactNode;
  onRestart?: () => void;
  restartLabel?: string;
  testFile?: boolean;
  hint?: string;
}) {
  const s = usePeer(peer);
  const now = useNow();
  const [copied, setCopied] = useState(false);
  if (!s || !peer) return <>{idle}</>;

  if (s.phase === "creating")
    return (
      <Center>
        <Spinner />
        <p className="text-sm text-slate-300">正在生成密钥…</p>
      </Center>
    );

  if (s.phase === "waiting" && s.joinUrl) {
    const left = Math.max(0, Math.round(((s.expiresAt ?? now) - now) / 1000));
    return (
      <div className="flex flex-col items-center gap-3 px-5 py-4 text-center">
        <h3 className="text-base font-semibold text-white">让对方扫一扫</h3>
        <QrView text={s.joinUrl} size={216} />
        <p className="text-xs text-slate-400">
          用 iPhone 相机对准二维码，点开链接即可连接
          <br />
          剩余有效 <b className="text-emerald-300">{Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}</b> · 只能被 1 台设备使用
        </p>
        <button
          className="rounded-full bg-slate-800 px-4 py-1.5 text-xs text-slate-200 active:bg-slate-700"
          onClick={async () => {
            setCopied(await copyText(s.joinUrl!));
            setTimeout(() => setCopied(false), 1500);
          }}
        >
          {copied ? "已复制 ✓" : "复制邀请链接"}
        </button>
        <p className="flex items-center gap-1.5 text-[11px] text-slate-500">
          <Dot ok={s.relay === "open"} /> 信令中继 {s.relay === "open" ? "在线" : s.relay}
          {s.forged > 0 && <span className="text-amber-400"> · 已拦截 {s.forged} 条伪造信令</span>}
        </p>
      </div>
    );
  }

  if (["claimed", "connecting", "handshake"].includes(s.phase))
    return (
      <div className="px-6 py-8">
        <h3 className="mb-1 text-base font-semibold text-white">正在建立安全连接</h3>
        <p className="mb-5 text-xs text-slate-400">{s.peerLabel ? `对方：${s.peerLabel}` : "等待对方响应…"}</p>
        <Steps phase={s.phase} />
        {hint && <p className="mt-6 rounded-xl bg-slate-900 p-3 text-xs leading-relaxed text-slate-400">{hint}</p>}
      </div>
    );

  if (s.phase === "secure") return <Connected peer={peer} testFile={testFile} />;

  // failed / closed / expired
  const bad = s.phase === "failed" || s.phase === "expired";
  return (
    <Center>
      <div className={`flex h-14 w-14 items-center justify-center rounded-full text-2xl ${bad ? "bg-rose-500/15 text-rose-400" : "bg-slate-800 text-slate-300"}`}>{bad ? "✕" : "👋"}</div>
      <h3 className="text-base font-semibold text-white">{s.phase === "closed" ? "连接已结束" : s.phase === "expired" ? "二维码已过期" : "连接失败"}</h3>
      <p className="text-xs leading-relaxed text-slate-400">{s.error}</p>
      {onRestart && (
        <button className="mt-2 rounded-full bg-emerald-500 px-5 py-2 text-sm font-semibold text-slate-950 active:bg-emerald-400" onClick={onRestart}>
          {restartLabel}
        </button>
      )}
    </Center>
  );
}

function Connected({ peer, testFile }: { peer: PairLink; testFile: boolean }) {
  const s = usePeer(peer)!;
  const [text, setText] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const send = () => {
    void peer.sendChat(text);
    setText("");
  };
  return (
    <div className="flex flex-col gap-3 px-4 py-3">
      <div className="rounded-2xl bg-emerald-500/10 p-3 ring-1 ring-emerald-500/30">
        <div className="flex items-center gap-2 text-sm font-semibold text-emerald-300">
          <Dot ok /> 端到端加密已连接
        </div>
        <div className="mt-1 text-[11px] text-slate-400">
          {s.peerLabel} · {s.route ? (s.route.protocol === "loopback" ? "内存回环（仿真）" : ROUTE_TEXT[s.route.kind]) : "检测路径中…"}
          {s.rttMs !== null && ` · ${s.rttMs} ms`}
        </div>
      </div>

      {s.sas && (
        <div className="rounded-2xl bg-slate-900 p-3 text-center">
          <div className="text-[11px] text-slate-400">安全码（两台手机必须完全一致）</div>
          <div className="my-1 font-mono text-2xl font-bold tracking-widest text-white">{s.sas.code}</div>
          <div className="text-2xl tracking-[0.3em]">{s.sas.icons.join("")}</div>
          <div className="mt-1 text-[10px] text-slate-500">Rust/WASM 内核计算 · 不一致 = 有中间人</div>
        </div>
      )}

      <div className="rounded-2xl bg-slate-900 p-3">
        <div className="mb-2 max-h-36 min-h-12 space-y-1.5 overflow-y-auto">
          {s.chat.length === 0 && <p className="text-center text-xs text-slate-600">发一条消息试试</p>}
          {s.chat.map((c) => (
            <div key={c.id} className={`flex ${c.mine ? "justify-end" : "justify-start"}`}>
              <span className={`max-w-[85%] break-words rounded-2xl px-3 py-1.5 text-sm ${c.mine ? "bg-emerald-500 text-slate-950" : "bg-slate-700 text-slate-100"}`}>{c.text}</span>
            </div>
          ))}
        </div>
        <div className="flex gap-2">
          <input
            className="min-w-0 flex-1 rounded-full bg-slate-800 px-3 py-1.5 text-sm text-white outline-none placeholder:text-slate-500 focus:ring-1 focus:ring-emerald-400"
            placeholder="输入消息…"
            value={text}
            maxLength={1000}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && send()}
          />
          <button className="rounded-full bg-emerald-500 px-3 text-sm font-semibold text-slate-950 active:bg-emerald-400" onClick={send}>
            发送
          </button>
        </div>
      </div>

      <div className="rounded-2xl bg-slate-900 p-3">
        <div className="flex gap-2">
          <input ref={file} type="file" className="hidden" onChange={(e) => [...(e.target.files ?? [])].forEach((f) => void peer.sendFile(f))} />
          <button className="flex-1 rounded-xl bg-slate-800 py-1.5 text-xs text-slate-200 active:bg-slate-700" onClick={() => file.current?.click()}>
            📎 发送文件
          </button>
          {testFile && (
            <button
              className="flex-1 rounded-xl bg-slate-800 py-1.5 text-xs text-slate-200 active:bg-slate-700"
              onClick={() => {
                const bytes = new Uint8Array(256 * 1024);
                for (let o = 0; o < bytes.length; o += 65536) crypto.getRandomValues(bytes.subarray(o, o + 65536)); // 64 KB per call limit
                void peer.sendFile(new File([bytes], `测试-${Date.now() % 10000}.bin`));
              }}
            >
              🧪 256 KB 测试文件
            </button>
          )}
        </div>
        <div className="mt-2 space-y-1.5">
          {s.transfers.map((t) => (
            <TransferRow key={t.key} t={t} />
          ))}
        </div>
      </div>

      <button className="rounded-full border border-rose-500/40 py-1.5 text-xs text-rose-300 active:bg-rose-500/10" onClick={() => peer.close()}>
        结束连接
      </button>
    </div>
  );
}

function TransferRow({ t }: { t: Transfer }) {
  const pct = t.size ? Math.round((t.done / t.size) * 100) : 100;
  return (
    <div className="rounded-lg bg-slate-800/70 p-2 text-[11px]">
      <div className="flex justify-between gap-2 text-slate-200">
        <span className="truncate">
          {t.dir === "in" ? "⬇" : "⬆"} {t.name}
        </span>
        <span className="shrink-0 text-slate-400">{formatBytes(t.size)}</span>
      </div>
      <div className="mt-1 h-1 overflow-hidden rounded bg-slate-700">
        <div className={`h-full ${t.status === "error" ? "bg-rose-500" : "bg-emerald-400"}`} style={{ width: `${pct}%` }} />
      </div>
      <div className="mt-1 text-slate-400">
        {t.status === "active" && `${pct}%`}
        {t.status === "done" && (
          <span className="text-emerald-300">
            ✓ SHA-256 已校验
            {t.url && (
              <a className="ml-2 text-sky-300 underline" href={t.url} download={t.name}>
                保存
              </a>
            )}
          </span>
        )}
        {t.status === "error" && <span className="text-rose-300">{t.error}</span>}
      </div>
    </div>
  );
}

export function Center({ children }: { children: ReactNode }) {
  return <div className="flex h-full min-h-[420px] flex-col items-center justify-center gap-3 px-7 text-center">{children}</div>;
}
export function Spinner() {
  return <div className="h-8 w-8 animate-spin rounded-full border-2 border-slate-700 border-t-emerald-400" />;
}
export function Dot({ ok }: { ok: boolean }) {
  return <span className={`inline-block h-2 w-2 rounded-full ${ok ? "bg-emerald-400 shadow-[0_0_8px] shadow-emerald-400" : "bg-slate-500"}`} />;
}
