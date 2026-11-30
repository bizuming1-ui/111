import { authHost, findRoom, loadLive } from "@/lib/rooms";
import { hostPeer, poll, viewerPeer } from "@/lib/hub";
import { db } from "@/db";
import { rooms } from "@/db/schema";
import { eq, sql } from "drizzle-orm";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

const NO_STORE = { "Cache-Control": "no-store" };

/**
 * 事件长轮询：GET /events?role=host|viewer&after=<上次 last>
 * 返回 { events: [{seq,event,data}], last }，无事件时最多挂起 20 秒后返回空数组。
 */
export async function GET(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const u = new URL(req.url);
  const after = Number(u.searchParams.get("after")) || 0;
  const role = u.searchParams.get("role");

  if (role === "host") {
    const r = await authHost(code, u.searchParams.get("token"));
    if (!r) return Response.json({ error: "无权限" }, { status: 403, headers: NO_STORE });
    const sid = (u.searchParams.get("sid") ?? "").replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 40) || "default";
    const res = await poll(hostPeer(r, sid), after, req.signal);
    return Response.json(res, { headers: NO_STORE });
  }

  const id = (u.searchParams.get("id") ?? "").replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 40);
  if (!id) return Response.json({ error: "缺少 id" }, { status: 400, headers: NO_STORE });
  const r = await loadLive(code);
  if (!r) {
    const row = await findRoom(code);
    return Response.json({ error: row?.endedAt ? "已结束" : "房间不存在", ended: !!row?.endedAt }, { status: row?.endedAt ? 410 : 404, headers: NO_STORE });
  }
  const { peer, fresh } = viewerPeer(r, id);
  if (fresh) {
    void db
      .update(rooms)
      .set({ totalViewers: sql`${rooms.totalViewers} + 1`, peakViewers: sql`GREATEST(${rooms.peakViewers}, ${r.peak})` })
      .where(eq(rooms.code, code))
      .catch(() => {});
  }
  const res = await poll(peer, after, req.signal);
  return Response.json(res, { headers: NO_STORE });
}
