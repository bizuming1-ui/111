"use client";

export type PollEvent = { seq: number; event: string; data: any };

/**
 * 长轮询客户端：循环 GET url(after)，把事件逐个交给 onEvent。
 * 网络抖动自动退避重试；403 / 404 / 410 视为致命并回调 onFatal。返回停止函数。
 */
export function startPoll(url: (after: number) => string, onEvent: (e: PollEvent) => void, onFatal: (status: number) => void): () => void {
  const ac = new AbortController();
  let stopped = false;
  void (async () => {
    let after = 0;
    let fails = 0;
    while (!stopped) {
      try {
        const res = await fetch(url(after), { signal: ac.signal, cache: "no-store" });
        if (res.status === 403 || res.status === 404 || res.status === 410) {
          onFatal(res.status);
          return;
        }
        if (!res.ok) throw new Error(String(res.status));
        const j = (await res.json()) as { events: PollEvent[]; last: number };
        fails = 0;
        if (j.events.length) {
          after = j.last;
          for (const e of j.events) if (!stopped) onEvent(e);
        }
      } catch {
        if (stopped) return;
        fails++;
        await new Promise((r) => setTimeout(r, Math.min(500 * 2 ** Math.min(fails, 4), 8000)));
      }
    }
  })();
  return () => {
    stopped = true;
    ac.abort();
  };
}
