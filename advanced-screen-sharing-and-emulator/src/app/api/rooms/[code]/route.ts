import { findRoom } from "@/lib/rooms";
import { getLive, stats } from "@/lib/hub";

export const dynamic = "force-dynamic";

export async function GET(_req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const row = await findRoom(code);
  if (!row) return Response.json({ error: "房间不存在" }, { status: 404 });
  const live = getLive(code);
  const s = live ? stats(live) : { viewers: 0, relay: 0, hostOnline: false, mode: row.mode, framesIn: 0, bytesIn: 0 };
  return Response.json({
    code: row.code, title: row.title, ended: !!row.endedAt, createdAt: row.createdAt,
    peakViewers: Math.max(row.peakViewers, live?.peak ?? 0), totalViewers: row.totalViewers, ...s,
  });
}
