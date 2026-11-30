import { authHost, loadLive } from "@/lib/rooms";
import { dropViewer, signalToHost, signalToViewer } from "@/lib/hub";

export const dynamic = "force-dynamic";

type Body = { role?: string; token?: string; from?: string; to?: string; data?: unknown; leave?: boolean };

/** 信令上行：主持人 → 指定观看者；观看者 → 主持人（leave=true 表示离开，sendBeacon 也走这里） */
export async function POST(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const body = (await req.json().catch(() => null)) as Body | null;
  if (!body) return Response.json({ error: "bad request" }, { status: 400 });
  if (body.role === "host") {
    const r = await authHost(code, body.token ?? null);
    if (!r) return Response.json({ error: "无权限" }, { status: 403 });
    return Response.json({ ok: signalToViewer(r, String(body.to ?? ""), body.data) });
  }
  const r = await loadLive(code);
  if (!r) return Response.json({ error: "房间不存在" }, { status: 404 });
  const from = String(body.from ?? "").replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 40);
  if (body.leave) {
    dropViewer(r, from);
    return Response.json({ ok: true });
  }
  return Response.json({ ok: signalToHost(r, from, body.data) });
}
