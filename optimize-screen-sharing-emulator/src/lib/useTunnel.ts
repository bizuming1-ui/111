"use client";

import { useCallback, useEffect, useState } from "react";
import { isPrivateHost } from "./hosts";

export interface TunnelView {
  status: "off" | "starting" | "ready" | "error";
  provider: string | null;
  url: string | null;
  base: string | null;
  verified: boolean;
  error: string | null;
  logs?: string[];
}

/** 轮询公网隧道状态，并算出「任何人都能打开」的 origin（base）。 */
export function useTunnel() {
  const [t, setT] = useState<TunnelView | null>(null);
  const [pageIsPublic, setPageIsPublic] = useState(false);

  const load = useCallback(async () => {
    setPageIsPublic(!isPrivateHost(location.host));
    try {
      const r = await fetch("/api/tunnel", { cache: "no-store" });
      if (r.ok) setT((await r.json()) as TunnelView);
    } catch {
      /* 下次重试 */
    }
  }, []);

  useEffect(() => {
    void load();
    const id = window.setInterval(load, t?.base ? 15000 : 2500);
    return () => window.clearInterval(id);
  }, [load, t?.base]);

  const base = t?.base ?? (pageIsPublic ? location.origin : null);
  const restart = async () => {
    setT((x) => (x ? { ...x, status: "starting", base: null, url: null } : x));
    await fetch("/api/tunnel", { method: "POST" }).catch(() => {});
    void load();
  };
  return { tunnel: t, base, restart };
}
