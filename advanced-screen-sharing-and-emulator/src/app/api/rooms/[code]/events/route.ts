import { authHost, loadLive } from "@/lib/rooms";
import { attachHost, attachViewer, detachHost, detachViewer, stats } from "@/lib/hub";
import { sseResponse } from "@/lib/sse";
import { db } from "@/db";
import { rooms } from "@/db/schema";
import { eq, sql } from "drizzle-orm";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

export async function GET(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const u = new URL(req.url);
  const role = u.searchParams.get("role");
  if (role === "host") {
    const r = await authHost(code, u.searchParams.get("token"));
    if (!r) return Response.json({ error: "无权限" }, { status: 403 });
    return sseResponse(req, (send) => {
      const peer = { id: "host", send };
      send({ event: "hello", data: { ...stats(r), title: r.title } });
      attachHost(r, peer);
      return () => detachHost(r, peer);
    });
  }
  const id = (u.searchParams.get("id") ?? "").replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 40);
  if (!id) return Response.json({ error: "缺少 id" }, { status: 400 });
  const r = await loadLive(code);
  if (!r) return Response.json({ error: "房间不存在或已结束" }, { status: 404 });
  return sseResponse(req, (send) => {
    const peer = { id, send };
    send({ event: "hello", data: { ...stats(r), title: r.title } });
    const fresh = attachViewer(r, peer);
    if (fresh) {
      void db
        .update(rooms)
        .set({ totalViewers: sql`${rooms.totalViewers} + 1`, peakViewers: sql`GREATEST(${rooms.peakViewers}, ${r.peak})` })
        .where(eq(rooms.code, code))
        .catch(() => {});
    }
    return () => detachViewer(r, peer);
  });
}
