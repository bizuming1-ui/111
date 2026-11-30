import { authHost } from "@/lib/rooms";
import { endLive } from "@/lib/hub";
import { db } from "@/db";
import { rooms } from "@/db/schema";
import { eq } from "drizzle-orm";

export const dynamic = "force-dynamic";

export async function POST(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const u = new URL(req.url);
  const r = await authHost(code, u.searchParams.get("token") ?? req.headers.get("x-host-token"));
  if (!r) return Response.json({ error: "无权限" }, { status: 403 });
  endLive(r);
  await db.update(rooms).set({ endedAt: new Date(), peakViewers: r.peak }).where(eq(rooms.code, code));
  return Response.json({ ok: true });
}
