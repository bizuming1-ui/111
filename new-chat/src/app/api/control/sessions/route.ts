import { createSession } from "@/lib/control/hub";
import { buildCopyables, cleanBase } from "@/lib/control/bootstrap";
import { clientKey, jsonError, rateLimit } from "@/lib/control/util";
import { originOf, publicBase } from "@/lib/origin";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/** 创建 AI 控制会话：返回网页控制令牌 + 可粘贴到本机 PowerShell 7 的代理代码 */
export async function POST(req: Request) {
  if (!rateLimit(`sess:${clientKey(req)}`, 10, 60_000)) return jsonError("创建会话过于频繁", 429);
  const body = (await req.json().catch(() => ({}))) as { title?: string; base?: string };
  const title = (body.title ?? "").toString().trim().slice(0, 60) || "AI 控制的电脑";
  const base = cleanBase(body.base) ?? publicBase(req) ?? originOf(req);
  const { code, ctlToken, agentToken } = await createSession(title);
  return Response.json({ code, ctlToken, base, public: !!publicBase(req), ...buildCopyables(base, code, agentToken) }, { headers: { "Cache-Control": "no-store" } });
}
