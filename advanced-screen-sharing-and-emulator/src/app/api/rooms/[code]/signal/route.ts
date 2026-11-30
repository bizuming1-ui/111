import { authHost, loadLive } from "@/lib/rooms";

export const dynamic = "force-dynamic";

export async function POST(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const body = (await req.json().catch(() => null)) as { role?: string; token?: string; from?: string; to?: string; data?: unknown } | null;
  if (!body) return Response.json({ error: "bad request" }, { status: 400 });
  if (body.role === "host") {
    const r = await authHost(code, body.token ?? null);
    if (!r) return Response.json({ error: "无权限" }, { status: 403 });
    const v = r.viewers.get(String(body.to ?? ""));
    v?.send({ event: "signal", data: { data: body.data } });
    return Response.json({ ok: !!v });
  }
  const r = await loadLive(code);
  if (!r) return Response.json({ error: "房间不存在" }, { status: 404 });
  r.host?.send({ event: "signal", data: { from: String(body.from ?? ""), data: body.data } });
  return Response.json({ ok: !!r.host });
}
