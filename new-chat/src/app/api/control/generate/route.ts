import { chat, DeepSeekError, extractJson, resolveKey, trimHistory, type Msg } from "@/lib/control/deepseek";
import { generatePrompt } from "@/lib/control/prompt";
import { clientKey, jsonError, rateLimit } from "@/lib/control/util";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

/**
 * 「仅生成代码」模式：DeepSeek 把自然语言需求写成 PowerShell 7 脚本，
 * 用户在网页上点「复制 PowerShell 7 代码」后自行粘贴到本机运行（不需要连接代理）。
 */
export async function POST(req: Request) {
  if (!rateLimit(`gen:${clientKey(req)}`, 20, 60_000)) return jsonError("请求过于频繁", 429);
  const key = resolveKey(req);
  if (!key) return jsonError("请先填写 DeepSeek API Key", 401, { needKey: true });
  const b = (await req.json().catch(() => null)) as { prompt?: string; current?: string; history?: Msg[]; model?: string; thinking?: boolean } | null;
  const prompt = (b?.prompt ?? "").toString().trim().slice(0, 8000);
  if (!prompt) return jsonError("请描述需求", 400);
  const current = (b?.current ?? "").toString().slice(0, 30_000);
  const history = Array.isArray(b?.history) ? trimHistory(b!.history!, 8) : [];
  const user = current.trim() ? `当前脚本：\n${current}\n\n需求：${prompt}` : prompt;
  try {
    const r = await chat({ apiKey: key, model: b?.model, thinking: !!b?.thinking, json: true, messages: [{ role: "system", content: generatePrompt() }, ...history, { role: "user", content: user }], signal: req.signal });
    const j = extractJson(r.content);
    let script = typeof j?.script === "string" ? j.script : "";
    let say = typeof j?.say === "string" ? j.say : "";
    if (!script) {
      // 模型没按 JSON 回答：尽量从围栏代码块里捞脚本
      const m = r.content.match(/```(?:powershell|pwsh|ps1)?\s*\n([\s\S]*?)```/i);
      script = m ? m[1] : "";
      say = say || r.content.replace(/```[\s\S]*?```/g, "").trim().slice(0, 600);
    }
    if (!script.trim()) return jsonError("模型没有返回脚本，请换个说法再试", 502, { raw: r.content.slice(0, 1000) });
    return Response.json({ say, script: script.replace(/\r\n/g, "\n"), raw: r.content }, { headers: { "Cache-Control": "no-store" } });
  } catch (e) {
    if (e instanceof DeepSeekError) return jsonError(e.message, e.status === 401 ? 401 : 502);
    return jsonError("调用 DeepSeek 失败：" + (e instanceof Error ? e.message : "未知错误"), 502);
  }
}
