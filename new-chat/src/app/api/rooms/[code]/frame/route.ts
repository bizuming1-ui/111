import { authHost, loadLive } from "@/lib/rooms";
import { pushFrame, stats, waitFrame } from "@/lib/hub";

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

/**
 * 观看者取帧（长轮询）：GET /frame?id=<viewerId>&after=<上一帧序号>
 * 200 = 新帧（x-seq 为序号）；204 = 20 秒内无新帧，客户端立即再次请求；410 = 已结束。
 */
export async function GET(req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const u = new URL(req.url);
  const r = await loadLive(code);
  if (!r) return new Response("gone", { status: 410, headers: { "Cache-Control": "no-store" } });
  const id = (u.searchParams.get("id") ?? "anon").replace(/[^a-zA-Z0-9_-]/g, "").slice(0, 40) || "anon";
  const f = await waitFrame(r, id, Number(u.searchParams.get("after")) || 0, req.signal);
  const base = { "Cache-Control": "no-store", "Access-Control-Expose-Headers": "x-seq" };
  if (!f) return new Response(null, { status: r.ended ? 410 : 204, headers: { ...base, "x-seq": String(r.frameSeq) } });
  return new Response(f.jpeg as unknown as BodyInit, { headers: { ...base, "Content-Type": "image/jpeg", "x-seq": String(f.seq) } });
}
