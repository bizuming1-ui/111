import { authHost } from "@/lib/rooms";
import { pushFrame, stats } from "@/lib/hub";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

const MAX = 6 * 1024 * 1024;

/** 兼容模式：主持人 / 原生代理推送 JPEG 帧；空 body 视为心跳 */
export async function POST(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const u = new URL(req.url);
  const r = await authHost(code, u.searchParams.get("token") ?? req.headers.get("x-host-token"));
  if (!r) return Response.json({ error: "无权限" }, { status: 403 });
  const buf = new Uint8Array(await req.arrayBuffer());
  if (buf.byteLength > MAX) return Response.json({ error: "帧过大" }, { status: 413 });
  if (buf.byteLength === 0) r.lastBeatAt = Date.now();
  else if (buf[0] === 0xff && buf[1] === 0xd8) pushFrame(r, buf);
  else return Response.json({ error: "仅支持 JPEG" }, { status: 415 });
  return Response.json(stats(r));
}
