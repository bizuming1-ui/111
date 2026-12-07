"use client";

import { useEffect, useRef, useState } from "react";
import type { PairLink, PeerState, Transfer } from "@/lib/peer";
import { MAX_CHAT_CHARS, formatBytes } from "@/lib/protocol";
import { Card } from "./Shell";

const ROUTE_TEXT = {
  lan: { label: "局域网直连", cls: "bg-emerald-400/15 text-emerald-300" },
  p2p: { label: "NAT 穿透直连", cls: "bg-sky-400/15 text-sky-300" },
  relay: { label: "TURN 中继（内容仍端到端加密）", cls: "bg-amber-400/15 text-amber-300" },
} as const;

function TransferRow({ t }: { t: Transfer }) {
  const pct = t.size ? Math.min(100, Math.round((t.done / t.size) * 100)) : 100;
  const isImage = t.mime.startsWith("image/") && t.url;
  return (
    <li className="rounded-2xl bg-black/25 p-3">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <p className="truncate text-sm font-medium text-white">
            {t.dir === "out" ? "↑" : "↓"} {t.name}
          </p>
          <p className="text-xs text-slate-400">
            {formatBytes(t.size)} ·{" "}
            {t.status === "error" ? <span className="text-rose-300">{t.error}</span> : t.status === "done" ? <span className="text-emerald-300">已完成 · SHA-256 已校验</span> : `${pct}%`}
          </p>
        </div>
        {t.dir === "in" && t.status === "done" && t.url && (
          <a href={t.url} download={t.name} className="shrink-0 rounded-full bg-sky-400 px-3 py-1.5 text-xs font-semibold text-sky-950 active:scale-95">
            保存
          </a>
        )}
      </div>
      {t.status === "active" && (
        <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-white/10">
          <div className="h-full rounded-full bg-sky-400 transition-[width]" style={{ width: `${pct}%` }} />
        </div>
      )}
      {isImage && (
        // eslint-disable-next-line @next/next/no-img-element
        <img src={t.url} alt={t.name} className="mt-3 max-h-48 rounded-xl object-contain" />
      )}
    </li>
  );
}

export function Connected({ link, s }: { link: PairLink; s: PeerState }) {
  const [text, setText] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight, behavior: "smooth" });
  }, [s.chat.length]);

  const route = s.route ? ROUTE_TEXT[s.route.kind] : null;

  return (
    <>
      <Card>
        <div className="flex items-start justify-between gap-3">
          <div>
            <p className="flex items-center gap-2 text-sm font-semibold text-emerald-300">
              <span className="h-2 w-2 animate-pulse rounded-full bg-emerald-400" /> 已安全连接
            </p>
            <p className="mt-0.5 text-base font-medium text-white">{s.peerLabel}</p>
          </div>
          <button onClick={() => link.close()} className="rounded-full border border-white/15 px-3 py-1.5 text-xs text-slate-300 active:scale-95">
            断开
          </button>
        </div>
        <div className="mt-3 flex flex-wrap gap-2 text-xs">
          {route && <span className={`rounded-full px-2.5 py-1 ${route.cls}`}>{route.label}</span>}
          {s.rttMs !== null && <span className="rounded-full bg-white/10 px-2.5 py-1 text-slate-200">延迟 {s.rttMs} ms</span>}
          {s.engine && (
            <span className="rounded-full bg-violet-400/15 px-2.5 py-1 text-violet-300">协议内核 · {s.engine === "rust-wasm" ? "Rust/WASM" : "TypeScript"}</span>
          )}
        </div>
        {s.sas && (
          <div className="mt-4 rounded-2xl bg-black/30 p-4 text-center">
            <p className="text-xs text-slate-400">安全码 · 请与对方手机核对完全一致</p>
            <p className="mt-1 font-mono text-3xl font-semibold tracking-widest text-white">{s.sas.code}</p>
            <p className="mt-1 text-2xl tracking-[0.4em]">{s.sas.icons.join("")}</p>
          </div>
        )}
      </Card>

      <Card className="flex flex-col gap-3">
        <div ref={listRef} className="flex max-h-72 min-h-24 flex-col gap-2 overflow-y-auto pr-1">
          {s.chat.length === 0 && <p className="m-auto py-6 text-sm text-slate-500">发送一条消息试试 👋</p>}
          {s.chat.map((m) => (
            <div key={m.id} className={`max-w-[85%] whitespace-pre-wrap break-words rounded-2xl px-3.5 py-2 text-[15px] ${m.mine ? "self-end bg-sky-500 text-white" : "self-start bg-white/10 text-slate-100"}`}>
              {m.text}
            </div>
          ))}
        </div>
        <form
          className="flex items-center gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            void link.sendChat(text);
            setText("");
          }}
        >
          <button type="button" onClick={() => fileRef.current?.click()} aria-label="发送文件" className="grid h-11 w-11 shrink-0 place-items-center rounded-full bg-white/10 text-xl active:scale-95">
            📎
          </button>
          <input
            value={text}
            onChange={(e) => setText(e.target.value)}
            maxLength={MAX_CHAT_CHARS}
            placeholder="输入消息…"
            enterKeyHint="send"
            className="h-11 min-w-0 flex-1 rounded-full border border-white/10 bg-black/30 px-4 text-base text-white outline-none placeholder:text-slate-500 focus:border-sky-400"
          />
          <button type="submit" disabled={!text.trim()} className="h-11 shrink-0 rounded-full bg-sky-400 px-4 text-sm font-semibold text-sky-950 disabled:opacity-40 active:scale-95">
            发送
          </button>
          <input
            ref={fileRef}
            type="file"
            multiple
            className="hidden"
            onChange={async (e) => {
              const files = Array.from(e.target.files ?? []);
              e.target.value = "";
              for (const f of files) await link.sendFile(f);
            }}
          />
        </form>
      </Card>

      {s.transfers.length > 0 && (
        <Card>
          <p className="mb-2 text-sm font-medium text-slate-200">文件传输</p>
          <ul className="space-y-2">
            {s.transfers.map((t) => (
              <TransferRow key={t.key} t={t} />
            ))}
          </ul>
        </Card>
      )}

      <p className="px-2 text-center text-[11px] leading-relaxed text-slate-500">
        消息与文件经 AES-256-GCM 加密后通过 WebRTC 直接在两台手机之间传输，不经过服务器。关闭此页面连接即结束。
      </p>
    </>
  );
}
