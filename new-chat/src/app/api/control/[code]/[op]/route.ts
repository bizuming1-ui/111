import { agentHello, agentResult, approve, authAgent, authController, enqueue, loadSession, nextForAgent, stop, touchAgent, waitState, type ApprovalMode, type Session } from "@/lib/control/hub";
import { agentScript, buildCopyables, cleanBase } from "@/lib/control/bootstrap";
import { chat, DeepSeekError, parsePlan, resolveKey, sanitizeArgs, trimHistory, type Msg } from "@/lib/control/deepseek";
import { controlPrompt } from "@/lib/control/prompt";
import { ACTION_TYPES, type ActionInput, type ActionType } from "@/lib/control/risk";
import { jsonError, rateLimit } from "@/lib/control/util";
import { originOf, publicBase } from "@/lib/origin";

export const dynamic = "force-dynamic";
export const runtime = "nodejs";

type Ctx = { params: Promise<{ code: string; op: string }> };
const NS = { "Cache-Control": "no-store" };

/** 路由表：网页控制端用 x-control-token；本机代理用 x-agent-token（或 ?t=） */
const CONTROLLER_GET = new Set(["state", "script"]);
const CONTROLLER_POST = new Set(["plan", "exec", "approve", "stop"]);
const AGENT_GET = new Set(["next", "ping", "agent.ps1"]);
const AGENT_POST = new Set(["hello", "result"]);

async function guard(req: Request, ctx: Ctx, set: Set<string>, who: "ctl" | "agent") {
  const { code, op } = await ctx.params;
  if (!set.has(op)) return { err: jsonError("未知接口", 404) } as const;
  const s = await loadSession(code);
  if (!s) return { err: jsonError("会话不存在或已结束", 410) } as const;
  const u = new URL(req.url);
  const ok = who === "ctl" ? authController(s, req.headers.get("x-control-token") ?? u.searchParams.get("ct")) : authAgent(s, req.headers.get("x-agent-token") ?? u.searchParams.get("t"));
  if (!ok) return { err: jsonError("无权限", 403) } as const;
  return { s, op, u } as const;
}

export async function GET(req: Request, ctx: Ctx) {
  const { op } = await ctx.params;
  const who = AGENT_GET.has(op) ? "agent" : "ctl";
  const g = await guard(req, ctx, who === "agent" ? AGENT_GET : CONTROLLER_GET, who);
  if ("err" in g) return g.err;
  const { s, u } = g;
  switch (g.op) {
    case "state":
      return Response.json(await waitState(s, Number(u.searchParams.get("after")) || 0, req.signal), { headers: NS });
    case "script": {
      if (!s.agentToken) return jsonError("服务器已重启，请「新建会话」以获得新的代理代码", 410);
      const base = cleanBase(u.searchParams.get("base")) ?? publicBase(req) ?? originOf(req);
      return Response.json({ base, ...buildCopyables(base, s.code, s.agentToken) }, { headers: NS });
    }
    case "next":
      return Response.json(await nextForAgent(s, req.signal), { headers: NS });
    case "ping":
      touchAgent(s);
      return Response.json({ abort: s.abortSeq, end: s.ended }, { headers: NS });
    case "agent.ps1":
      return new Response(agentScript(), { headers: { ...NS, "Content-Type": "text/plain; charset=utf-8" } });
  }
  return jsonError("未知接口", 404);
}

export async function POST(req: Request, ctx: Ctx) {
  const { op } = await ctx.params;
  const who = AGENT_POST.has(op) ? "agent" : "ctl";
  const g = await guard(req, ctx, who === "agent" ? AGENT_POST : CONTROLLER_POST, who);
  if ("err" in g) return g.err;
  const { s } = g;
  const body = (await req.json().catch(() => ({}))) as Record<string, unknown>;
  switch (g.op) {
    case "plan":
      return plan(req, s, body);
    case "exec":
      return exec(s, body);
    case "approve": {
      const a = approve(s, Number(body.id), body.allow === true);
      return a ? Response.json({ ok: true, status: a.status }, { headers: NS }) : jsonError("该动作不在待审批状态", 409);
    }
    case "stop":
      stop(s, body.end === true);
      return Response.json({ ok: true }, { headers: NS });
    case "hello":
      agentHello(s, body);
      return Response.json({ ok: true, abort: s.abortSeq }, { headers: NS });
    case "result": {
      const ok = agentResult(s, Number(body.id), body.ok === true, String(body.output ?? ""), Number(body.ms) || 0);
      return Response.json({ ok }, { headers: NS });
    }
  }
  return jsonError("未知接口", 404);
}

async function plan(req: Request, s: Session, body: Record<string, unknown>) {
  if (!rateLimit(`plan:${s.code}`, 60, 60_000)) return jsonError("规划请求过于频繁", 429);
  const key = resolveKey(req);
  if (!key) return jsonError("请先填写 DeepSeek API Key", 401, { needKey: true });
  const history = Array.isArray(body.messages) ? trimHistory(body.messages as Msg[]) : [];
  if (!history.length) return jsonError("缺少对话内容", 400);
  try {
    const r = await chat({
      apiKey: key,
      model: typeof body.model === "string" ? body.model : undefined,
      thinking: body.thinking === true,
      json: true,
      messages: [{ role: "system", content: controlPrompt(s.agent) }, ...history],
      signal: req.signal,
    });
    const p = parsePlan(r.content);
    return Response.json({ raw: r.content, plan: p, usage: r.usage }, { headers: NS });
  } catch (e) {
    if (e instanceof DeepSeekError) return jsonError(e.message, e.status === 401 ? 401 : 502);
    return jsonError("调用 DeepSeek 失败：" + (e instanceof Error ? e.message : "未知错误"), 502);
  }
}

function exec(s: Session, body: Record<string, unknown>) {
  const mode: ApprovalMode = body.mode === "step" ? "step" : "risky";
  const list = Array.isArray(body.actions) ? body.actions.slice(0, 8) : [];
  const inputs: ActionInput[] = [];
  for (const it of list) {
    if (!it || typeof it !== "object") continue;
    const t = (it as { type?: unknown }).type;
    const a = (it as { args?: unknown }).args;
    if (typeof t !== "string" || !(ACTION_TYPES as readonly string[]).includes(t)) continue;
    inputs.push({ type: t as ActionType, args: sanitizeArgs(a && typeof a === "object" ? (a as Record<string, unknown>) : {}) });
  }
  if (!inputs.length) return jsonError("没有有效动作", 400);
  if (!rateLimit(`exec:${s.code}`, 120, 60_000)) return jsonError("动作下发过于频繁", 429);
  const actions = enqueue(s, inputs, mode).map((a) => ({ id: a.id, status: a.status, risk: a.risk }));
  return Response.json({ actions }, { headers: NS });
}
