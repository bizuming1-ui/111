"use client";

import { useEffect, useState } from "react";
import { PairLink } from "@/lib/peer";
import { Connected } from "./Connected";
import { QrCode } from "./QrCode";
import { Card, Shell } from "./Shell";
import { Steps } from "./Steps";
import { useLinkState } from "./useLink";

function Countdown({ expiresAt }: { expiresAt: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, []);
  const left = Math.max(0, Math.ceil((expiresAt - now) / 1000));
  return (
    <span className="tabular-nums">
      {Math.floor(left / 60)}:{String(left % 60).padStart(2, "0")}
    </span>
  );
}

export default function HostApp() {
  const [round, setRound] = useState(0);
  const [link, setLink] = useState<PairLink | null>(null);
  const [copied, setCopied] = useState(false);
  const s = useLinkState(link);

  useEffect(() => {
    const l = new PairLink("host");
    setLink(l);
    const t = setTimeout(() => void l.startHost(), 0);
    return () => {
      clearTimeout(t);
      l.close(false);
    };
  }, [round]);

  const restart = () => setRound((r) => r + 1);

  async function copy() {
    if (!s.joinUrl) return;
    try {
      await navigator.clipboard.writeText(s.joinUrl);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      window.prompt("复制这个一次性链接：", s.joinUrl);
    }
  }

  async function share() {
    if (!s.joinUrl) return;
    try {
      await navigator.share({ title: "PairLink 配对邀请", url: s.joinUrl });
    } catch {
      /* cancelled */
    }
  }

  return (
    <Shell>
      {(s.phase === "idle" || s.phase === "creating") && (
        <Card className="grid place-items-center gap-3 py-16 text-slate-300">
          <div className="h-8 w-8 animate-spin rounded-full border-2 border-sky-400 border-t-transparent" />
          <p className="text-sm">正在生成加密配对二维码…</p>
        </Card>
      )}

      {s.phase === "waiting" && s.joinUrl && s.expiresAt && (
        <>
          <Card>
            <p className="mb-4 text-center text-sm text-slate-300">
              请让另一台 iPhone 打开 <b className="text-white">相机</b>，对准下方二维码，点击弹出的网页链接
            </p>
            <QrCode value={s.joinUrl} />
            <p className="mt-4 flex items-center justify-center gap-2 text-xs text-slate-400">
              <span className="h-2 w-2 animate-pulse rounded-full bg-sky-400" />
              等待扫码 · 有效期 <Countdown expiresAt={s.expiresAt} /> · 仅限一台设备
            </p>
            <div className="mt-4 grid grid-cols-3 gap-2 text-sm">
              <button onClick={copy} className="rounded-2xl bg-white/10 py-2.5 active:scale-95">
                {copied ? "已复制 ✓" : "复制链接"}
              </button>
              <button onClick={share} className="rounded-2xl bg-white/10 py-2.5 active:scale-95">
                分享
              </button>
              <button onClick={restart} className="rounded-2xl bg-white/10 py-2.5 active:scale-95">
                刷新
              </button>
            </div>
          </Card>
          <Card className="text-xs leading-relaxed text-slate-400">
            <p className="mb-1 font-medium text-slate-200">为什么这样是安全的？</p>
            二维码中的密钥放在网址的 <code className="text-sky-300">#</code> 片段里，浏览器不会把它发给服务器；握手信令全部用它加密，服务器只能转发密文。扫码后二维码立即作废。连接建立后两台手机会显示相同的「安全码」，核对一致即可确认没有中间人。
          </Card>
        </>
      )}

      {["claimed", "connecting", "handshake"].includes(s.phase) && <Steps phase={s.phase} peer={s.peerLabel} />}

      {s.phase === "secure" && link && <Connected link={link} s={s} />}

      {["failed", "expired", "closed"].includes(s.phase) && (
        <Card className="text-center">
          <p className="text-3xl">{s.phase === "closed" ? "👋" : s.phase === "expired" ? "⏱️" : "⚠️"}</p>
          <p className="mt-3 text-sm text-slate-200">{s.error ?? (s.phase === "closed" ? "连接已结束。" : "出错了。")}</p>
          <button onClick={restart} className="mt-5 w-full rounded-2xl bg-sky-400 py-3 text-sm font-semibold text-sky-950 active:scale-95">
            重新生成二维码
          </button>
        </Card>
      )}
    </Shell>
  );
}
