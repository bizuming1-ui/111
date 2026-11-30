/**
 * AI 控制中心（进程内）：会话、动作队列、审批、审计。
 * 通信全部是普通 HTTP 长轮询（与共享屏幕同一套思路，穿过任何隧道 / CDN 都不会被缓冲）：
 *   本机代理   GET  next    取已放行的动作（挂起至多 20 秒）；POST result 回传输出
 *   网页控制端 GET  state   取变化的动作 / 代理状态（rev 递增）；POST exec / approve / stop
 */
import { randomBytes } from "crypto";
import { eq, sql } from "drizzle-orm";
import { db } from "@/db";
import { controlActions, controlSessions, rooms } from "@/db/schema";
import { createRoom, hashToken } from "@/lib/rooms";
import { endLive, getLive } from "@/lib/hub";
import { classify, summarize, type ActionInput, type Risk } from "./risk";
import { safeEq, sha } from "./util";

export type ApprovalMode = "step" | "risky";
export type Status = "pending" | "queued" | "running" | "done" | "error" | "denied" | "cancelled";

export interface Action {
  id: number;
  type: string;
  args: Record<string, unknown>;
  summary: string;
  risk: Risk;
  reason: string;
  status: Status;
  ok?: boolean;
  output?: string;
  ms?: number;
  createdAt: number;
  rev: number;
}

export interface AgentInfo {
  host?: string;
  user?: string;
  os?: string;
  ps?: string;
  screen?: string;
  browser?: string;
  uia?: boolean;
  kind?: string;
}

export interface Session {
  code: string;
  ctlHash: string;
  agentHash: string;
  /** 仅创建会话的那个进程持有；服务重启后需重新创建会话 */
  agentToken: string | null;
  mode: ApprovalMode;
  agent: AgentInfo | null;
  lastAgentSeen: number;
  lastCtlSeen: number;
  actions: Action[];
  nextId: number;
  rev: number;
  abortSeq: number;
  ended: boolean;
  ctlWaiters: Set<() => void>;
  agentWake: (() => void) | null;
}

const WAIT = 20_000;
const MAX_OUT = 20_000;
const MAX_ACTIONS = 200;

const g = globalThis as typeof globalThis & { __ctlSessions?: Map<string, Session> };
const sessions: Map<string, Session> = g.__ctlSessions ?? (g.__ctlSessions = new Map());

/* ------------------------------- 会话生命周期 ------------------------------ */

export async function createSession(title: string) {
  const { code, token: agentToken } = await createRoom(title, "agent");
  const ctlToken = randomBytes(24).toString("hex");
  await db.insert(controlSessions).values({ code, controllerTokenHash: sha(ctlToken) });
  sessions.set(code, mk(code, sha(ctlToken), hashToken(agentToken), agentToken));
  return { code, ctlToken, agentToken };
}

function mk(code: string, ctlHash: string, agentHash: string, agentToken: string | null): Session {
  return {
    code,
    ctlHash,
    agentHash,
    agentToken,
    mode: "risky",
    agent: null,
    lastAgentSeen: 0,
    lastCtlSeen: Date.now(),
    actions: [],
    nextId: 1,
    rev: 1,
    abortSeq: 0,
    ended: false,
    ctlWaiters: new Set(),
    agentWake: null,
  };
}

export async function loadSession(code: string): Promise<Session | null> {
  if (!/^[a-z0-9]{6,24}$/.test(code)) return null;
  const hot = sessions.get(code);
  if (hot) return hot.ended ? null : hot;
  const [row] = await db
    .select({ ctl: controlSessions.controllerTokenHash, ended: controlSessions.endedAt, agent: rooms.hostTokenHash })
    .from(controlSessions)
    .innerJoin(rooms, eq(rooms.code, controlSessions.code))
    .where(eq(controlSessions.code, code))
    .limit(1);
  if (!row || row.ended) return null;
  const s = mk(code, row.ctl, row.agent, null);
  sessions.set(code, s);
  return s;
}

export const authController = (s: Session, token: string | null) => !!token && safeEq(sha(token), s.ctlHash);
export const authAgent = (s: Session, token: string | null) => !!token && safeEq(hashToken(token), s.agentHash);

export function agentOnline(s: Session): boolean {
  return !s.ended && Date.now() - s.lastAgentSeen < 30_000;
}

/* ---------------------------------- 事件 ---------------------------------- */

function bump(s: Session, a?: Action) {
  s.rev++;
  if (a) a.rev = s.rev;
  for (const w of [...s.ctlWaiters]) w();
}

export async function waitState(s: Session, after: number, signal: AbortSignal) {
  s.lastCtlSeen = Date.now();
  if (s.rev <= after && !signal.aborted && !s.ended) {
    await new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(t);
        s.ctlWaiters.delete(done);
        signal.removeEventListener("abort", done);
        resolve();
      };
      const t = setTimeout(done, WAIT);
      s.ctlWaiters.add(done);
      signal.addEventListener("abort", done);
    });
  }
  s.lastCtlSeen = Date.now();
  return {
    rev: s.rev,
    ended: s.ended,
    online: agentOnline(s),
    agent: s.agent,
    mode: s.mode,
    // 首次（after=0）返回全部，之后只返回有变化的动作
    actions: s.actions.filter((a) => a.rev > after).map(pub),
  };
}

const pub = (a: Action) => ({ id: a.id, type: a.type, args: a.args, summary: a.summary, risk: a.risk, reason: a.reason, status: a.status, ok: a.ok, output: a.output, ms: a.ms, createdAt: a.createdAt, rev: a.rev });

/* ---------------------------------- 动作 ---------------------------------- */

/** 入队：先做风险分级。blocked 直接拒绝；danger（或「每步确认」模式）等待网页上点「允许」。 */
export function enqueue(s: Session, inputs: ActionInput[], mode: ApprovalMode): Action[] {
  s.mode = mode;
  const out: Action[] = [];
  for (const inp of inputs) {
    const { risk, reason } = classify(inp);
    const a: Action = {
      id: s.nextId++,
      type: inp.type,
      args: inp.args,
      summary: summarize(inp),
      risk,
      reason,
      status: "queued",
      createdAt: Date.now(),
      rev: 0,
    };
    if (risk === "blocked") {
      a.status = "denied";
      a.output = `被安全策略拒绝：${reason}。如确需执行，请自行在本机 PowerShell 中手动运行。`;
    } else if (risk === "danger" || mode === "step") a.status = "pending";
    s.actions.push(a);
    out.push(a);
    bump(s, a);
    void dbInsert(s.code, a);
  }
  if (s.actions.length > MAX_ACTIONS) s.actions.splice(0, s.actions.length - MAX_ACTIONS);
  s.agentWake?.();
  return out;
}

export function approve(s: Session, id: number, allow: boolean): Action | null {
  const a = s.actions.find((x) => x.id === id);
  if (!a || a.status !== "pending") return null;
  a.status = allow ? "queued" : "denied";
  if (!allow) a.output = "用户拒绝执行";
  bump(s, a);
  if (allow) s.agentWake?.();
  else void dbFinish(s.code, a);
  return a;
}

/** 紧急停止：撤销所有待审批 / 排队动作，并通知正在运行的动作中止；end=true 则结束会话并让代理退出 */
export function stop(s: Session, end: boolean) {
  s.abortSeq++;
  for (const a of s.actions) {
    if (a.status === "pending" || a.status === "queued") {
      a.status = "cancelled";
      a.output = "已被紧急停止撤销";
      bump(s, a);
      void dbFinish(s.code, a);
    }
  }
  if (end) {
    s.ended = true;
    void db.update(controlSessions).set({ endedAt: new Date() }).where(eq(controlSessions.code, s.code)).catch(() => {});
    const room = getLive(s.code);
    if (room) endLive(room);
    void db.update(rooms).set({ endedAt: new Date() }).where(eq(rooms.code, s.code)).catch(() => {});
  }
  bump(s);
  s.agentWake?.();
}

/** 代理取任务：只给已放行（queued）的动作，按序号顺序；没有则挂起至多 20 秒 */
export async function nextForAgent(s: Session, signal: AbortSignal) {
  s.lastAgentSeen = Date.now();
  const take = () => s.actions.filter((a) => a.status === "queued").sort((p, q) => p.id - q.id);
  let list = take();
  if (!list.length && !signal.aborted && !s.ended) {
    await new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(t);
        if (s.agentWake === done) s.agentWake = null;
        signal.removeEventListener("abort", done);
        resolve();
      };
      const t = setTimeout(done, WAIT);
      s.agentWake?.();
      s.agentWake = done;
      signal.addEventListener("abort", done);
    });
    list = take();
  }
  const wasOffline = !agentOnline(s);
  s.lastAgentSeen = Date.now();
  if (wasOffline) bump(s);
  for (const a of list) {
    a.status = "running";
    bump(s, a);
  }
  return { actions: list.map((a) => ({ id: a.id, type: a.type, args: a.args })), abort: s.abortSeq, end: s.ended };
}

export function agentHello(s: Session, info: AgentInfo) {
  const clean: AgentInfo = {};
  for (const k of ["host", "user", "os", "ps", "screen", "browser", "kind"] as const) if (typeof info[k] === "string") clean[k] = info[k]!.slice(0, 120);
  clean.uia = !!info.uia;
  s.agent = clean;
  s.lastAgentSeen = Date.now();
  bump(s);
  void db.update(controlSessions).set({ agentInfo: JSON.stringify(clean), agentLastSeenAt: new Date() }).where(eq(controlSessions.code, s.code)).catch(() => {});
}

export function agentResult(s: Session, id: number, ok: boolean, output: string, ms: number) {
  s.lastAgentSeen = Date.now();
  const a = s.actions.find((x) => x.id === id);
  if (!a || a.status !== "running") return false;
  a.status = ok ? "done" : "error";
  a.ok = ok;
  a.output = output.length > MAX_OUT ? output.slice(0, MAX_OUT) + `\n…（已截断，共 ${output.length} 字符）` : output;
  a.ms = Math.max(0, Math.round(ms));
  bump(s, a);
  void dbFinish(s.code, a);
  return true;
}

export const touchAgent = (s: Session) => {
  s.lastAgentSeen = Date.now();
};

/* --------------------------------- 审计日志 -------------------------------- */

async function dbInsert(code: string, a: Action) {
  try {
    await db.insert(controlActions).values({ sessionCode: code, seq: a.id, type: a.type, summary: a.summary.slice(0, 400), risk: a.risk, status: a.status });
    await db.update(controlSessions).set({ actionCount: sql`${controlSessions.actionCount} + 1` }).where(eq(controlSessions.code, code));
  } catch {
    /* 审计失败不影响控制 */
  }
}

async function dbFinish(code: string, a: Action) {
  try {
    await db
      .update(controlActions)
      .set({ status: a.status, result: (a.output ?? "").slice(0, 4000), durationMs: a.ms ?? null, finishedAt: new Date() })
      .where(sql`${controlActions.sessionCode} = ${code} and ${controlActions.seq} = ${a.id}`);
  } catch {
    /* ignore */
  }
}

/* ---------------------------------- 清理 ---------------------------------- */

const gg = globalThis as typeof globalThis & { __ctlSweep?: ReturnType<typeof setInterval> };
if (!gg.__ctlSweep) {
  gg.__ctlSweep = setInterval(() => {
    const now = Date.now();
    for (const [code, s] of sessions) {
      const idle = now - Math.max(s.lastAgentSeen, s.lastCtlSeen);
      if (s.ended ? idle > 60_000 : idle > 2 * 3600_000) sessions.delete(code);
    }
  }, 30_000);
  gg.__ctlSweep.unref?.();
}
