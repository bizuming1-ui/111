import { loadLive } from "@/lib/rooms";
import { pushStats } from "@/lib/hub";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/** MJPEG 流：<img src="/api/rooms/xxx/stream"> 即可观看 */
export async function GET(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const r = await loadLive(code);
  if (!r) return new Response("not found", { status: 404 });
  const enc = new TextEncoder();
  let off = () => {};
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      let closed = false;
      const write = (jpeg: Uint8Array) => {
        if (closed || (controller.desiredSize ?? 1) <= 0) return; // 消费者慢则丢帧，保证低延迟
        const head = enc.encode(`--frame\r\nContent-Type: image/jpeg\r\nContent-Length: ${jpeg.byteLength}\r\n\r\n`);
        const out = new Uint8Array(head.byteLength + jpeg.byteLength + 2);
        out.set(head, 0);
        out.set(jpeg, head.byteLength);
        out.set([13, 10], head.byteLength + jpeg.byteLength);
        try {
          controller.enqueue(out);
        } catch {
          closed = true;
        }
      };
      off = () => {
        if (closed) return;
        closed = true;
        r.frameSubs.delete(write);
        pushStats(r);
        try {
          controller.close();
        } catch {
          /* ignore */
        }
      };
      r.frameSubs.add(write);
      pushStats(r);
      if (r.frame) write(r.frame);
      req.signal.addEventListener("abort", off);
    },
    cancel() {
      off();
    },
  });
  return new Response(stream, {
    headers: {
      "Content-Type": "multipart/x-mixed-replace; boundary=frame",
      "Cache-Control": "no-store, no-transform",
      "X-Accel-Buffering": "no",
      Connection: "keep-alive",
    },
  });
}
