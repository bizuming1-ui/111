import type { HubEvent } from "./hub";

export function sseResponse(req: Request, setup: (send: (e: HubEvent) => void) => () => void): Response {
  const enc = new TextEncoder();
  let done = false;
  let cleanup: () => void = () => {};
  let timer: ReturnType<typeof setInterval> | undefined;
  const finish = () => {
    if (done) return;
    done = true;
    if (timer) clearInterval(timer);
    cleanup();
  };
  const stream = new ReadableStream({
    start(controller) {
      const raw = (s: string) => {
        try {
          controller.enqueue(enc.encode(s));
        } catch {
          finish();
        }
      };
      raw(": connected\n\n");
      cleanup = setup((e) => raw(`event: ${e.event}\ndata: ${JSON.stringify(e.data)}\n\n`));
      timer = setInterval(() => raw(": ping\n\n"), 15000);
      req.signal.addEventListener("abort", () => {
        finish();
        try {
          controller.close();
        } catch {
          /* 已关闭 */
        }
      });
    },
    cancel: finish,
  });
  return new Response(stream, {
    headers: {
      "Content-Type": "text/event-stream; charset=utf-8",
      "Cache-Control": "no-cache, no-transform",
      Connection: "keep-alive",
      "X-Accel-Buffering": "no",
    },
  });
}
