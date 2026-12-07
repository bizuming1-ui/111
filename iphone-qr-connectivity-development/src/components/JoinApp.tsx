"use client";

import { useEffect, useState } from "react";
import { PairLink } from "@/lib/peer";
import { Connected } from "./Connected";
import { Card, Shell } from "./Shell";
import { Steps } from "./Steps";
import { useLinkState } from "./useLink";

export default function JoinApp({ id }: { id: string }) {
  const [link, setLink] = useState<PairLink | null>(null);
  const s = useLinkState(link);

  useEffect(() => {
    const l = new PairLink("guest");
    setLink(l);
    // the pairing secret is in the URL fragment; read it, then scrub it from the address bar
    const secret = location.hash.replace(/^#/, "");
    history.replaceState(null, "", location.pathname);
    const t = setTimeout(() => void l.startGuest(id, secret), 0);
    return () => {
      clearTimeout(t);
      l.close(false);
    };
  }, [id]);

  return (
    <Shell>
      {(s.phase === "idle" || s.phase === "creating") && (
        <Card className="grid place-items-center gap-3 py-16 text-slate-300">
          <div className="h-8 w-8 animate-spin rounded-full border-2 border-sky-400 border-t-transparent" />
          <p className="text-sm">正在加入配对…</p>
        </Card>
      )}

      {["claimed", "connecting", "handshake"].includes(s.phase) && <Steps phase={s.phase === "claimed" ? "connecting" : s.phase} peer={s.peerLabel} />}

      {s.phase === "secure" && link && <Connected link={link} s={s} />}

      {["failed", "expired", "closed"].includes(s.phase) && (
        <Card className="text-center">
          <p className="text-3xl">{s.phase === "closed" ? "👋" : "⚠️"}</p>
          <p className="mt-3 text-sm text-slate-200">{s.error ?? "连接已结束。"}</p>
          <a href="/" className="mt-5 block w-full rounded-2xl bg-sky-400 py-3 text-sm font-semibold text-sky-950 active:scale-95">
            创建我自己的二维码
          </a>
        </Card>
      )}
    </Shell>
  );
}
