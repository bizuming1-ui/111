import { useEffect, useState, useSyncExternalStore } from "react";
import type { PairLink, PeerState } from "./peer";

const noSub = () => () => {};
const noSnap = () => null;

export function usePeer(p: PairLink | null): PeerState | null {
  return useSyncExternalStore(p ? p.subscribe : noSub, p ? p.getSnapshot : noSnap);
}

export function useNow(intervalMs = 500) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(t);
  }, [intervalMs]);
  return now;
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const ta = document.createElement("textarea");
    ta.value = text;
    ta.style.position = "fixed";
    ta.style.opacity = "0";
    document.body.appendChild(ta);
    ta.select();
    let ok = false;
    try {
      ok = document.execCommand("copy");
    } catch {
      /* ignore */
    }
    ta.remove();
    return ok;
  }
}
