import { getLive } from "@/lib/hub";

export const dynamic = "force-dynamic";

export async function GET(_req: Request, ctx: { params: Promise<{ code: string }> }) {
  const { code } = await ctx.params;
  const f = getLive(code)?.frame;
  if (!f) return new Response("no frame", { status: 404 });
  return new Response(f.slice().buffer as ArrayBuffer, { headers: { "Content-Type": "image/jpeg", "Cache-Control": "no-store" } });
}
