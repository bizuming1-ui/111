"use client";

import { useState } from "react";
import { useTunnel } from "@/lib/useTunnel";

/** 公网地址状态条：绿色 = 任何人都能通过该域名打开分享网址 */
export default function TunnelBadge({ compact = false }: { compact?: boolean }) {
  const { tunnel, base, restart } = useTunnel();
  const [copied, setCopied] = useState(false);
  const ready = !!base;
  const copy = async () => {
    if (!base) return;
    try {
      await navigator.clipboard.writeText(base);
    } catch {
      /* ignore */
    }
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  return (
    <div className={`rounded-xl border p-3 text-sm ${ready ? "border-emerald-400/30 bg-emerald-400/10" : "border-amber-400/30 bg-amber-400/10"}`}>
      <div className="flex items-center gap-2">
        <i className={`h-2.5 w-2.5 shrink-0 rounded-full ${ready ? "bg-emerald-400" : "animate-pulse bg-amber-400"}`} />
        <span className="font-medium">
          {ready ? "公网通道已就绪：任何人都能打开分享网址" : tunnel?.status === "error" ? "公网通道建立失败，正在重试…" : "正在建立公网通道…（通常 5–20 秒）"}
        </span>
      </div>
      {ready && !compact && (
        <div className="mt-2 flex flex-wrap items-center gap-2">
          <code className="break-all rounded bg-black/30 px-2 py-1 text-xs text-emerald-200">{base}</code>
          <button onClick={copy} className="rounded-lg border border-white/20 px-2 py-1 text-xs hover:bg-white/10">{copied ? "已复制 ✓" : "复制"}</button>
          {tunnel?.provider && tunnel.provider !== "env" && <button onClick={restart} className="rounded-lg border border-white/20 px-2 py-1 text-xs hover:bg-white/10">换一个地址</button>}
        </div>
      )}
      {tunnel?.error && <p className="mt-2 text-xs text-amber-200">{tunnel.error}</p>}
    </div>
  );
}
