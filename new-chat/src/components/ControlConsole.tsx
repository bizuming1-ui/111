"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import Link from "next/link";
import TunnelBadge from "@/components/TunnelBadge";
import { copyText } from "@/lib/clipboard";

type Risk = "safe" | "caution" | "danger" | "blocked";
type Act = { id: number; type: string; args: Record<string, unknown>; summary: string; risk: Risk; reason: string; status: string; ok?: boolean; output?: string; ms?: number; rev: number };
type Turn =
  | { kind: "user"; text: string }
  | { kind: "ai"; thought: string; say: string; ids: number[]; done: boolean }
  | { kind: "gen"; say: string; script: string }
  | { kind: "sys"; text: string; err?: boolean };
type Session = { code: string; ctl: string; base: string; full: string; oneLiner: string; python: string; public: boolean };
type Agent = { host?: string; user?: string; os?: string; ps?: string; screen?: string; browser?: string; uia?: boolean; kind?: string };
type Hist = { role: "user" | "assistant"; content: string };
type Mode = "generate" | "risky" | "step";

const TERMINAL = new Set(["done", "error", "denied", "cancelled"]);
const MAX_STEPS = 25;
const MODELS = ["deepseek-flash", "deepseek-v4-pro"];
const EXAMPLES = [
  "列出占用内存最多的 10 个进程，用表格显示",
  "打开记事本，写一句「你好，ScreenBeam」并另存到桌面 hello.txt",
  "用浏览器打开 bing.com 搜索「今日新闻」，读取前 5 条结果标题",
  "把桌面上的 .png 截图预览一下，准备按月份整理（先只列出，不要移动）",
];

const RISK_STYLE: Record<Risk, string> = {
  safe: "border-emerald-400/30 bg-emerald-400/10 text-emerald-300",
  caution: "border-amber-400/30 bg-amber-400/10 text-amber-200",
  danger: "border-orange-400/40 bg-orange-500/15 text-orange-300",
  blocked: "border-red-400/40 bg-red-500/15 text-red-300",
};
const RISK_LABEL: Record<Risk, string> = { safe: "只读", caution: "会改动", danger: "危险", blocked: "已拦截" };
const STATUS_LABEL: Record<string, string> = { pending: "等待你确认", queued: "排队中", running: "执行中…", done: "完成", error: "失败", denied: "已拒绝", cancelled: "已撤销" };
const STATUS_COLOR: Record<string, string> = { pending: "text-orange-300", queued: "text-slate-400", running: "text-cyan-300", done: "text-emerald-300", error: "text-red-300", denied: "text-red-300", cancelled: "text-slate-500" };

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const ls = {
  get: (k: string, d = "") => (typeof window === "undefined" ? d : (localStorage.getItem(k) ?? d)),
  set: (k: string, v: string) => localStorage.setItem(k, v),
};

export default function ControlConsole() {
  const [apiKey, setApiKey] = useState("");
  const [model, setModel] = useState(MODELS[0]);
  const [thinking, setThinking] = useState(false);
  const [mode, setMode] = useState<Mode>("risky");
  const [session, setSession] = useState<Session | null>(null);
  const [baseInput, setBaseInput] = useState("");
  const [online, setOnline] = useState(false);
  const [agent, setAgent] = useState<Agent | null>(null);
  const [actions, setActions] = useState<Act[]>([]);
  const [turns, setTurns] = useState<Turn[]>([]);
  const [goal, setGoal] = useState("");
  const [busy, setBusy] = useState(false);
  const [showScreen, setShowScreen] = useState(true);
  const [toast, setToast] = useState("");
  const [creating, setCreating] = useState(false);
  const [showKey, setShowKey] = useState(false);

  const actRef = useRef(new Map<number, Act>());
  const histRef = useRef<Hist[]>([]);
  const stopRef = useRef(false);
  const abortRef = useRef<AbortController | null>(null);
  const lastScript = useRef("");
  const endRef = useRef<HTMLDivElement>(null);
  const modeRef = useRef(mode);
  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  /* ------------------------------ 持久化 ------------------------------ */
  /* 从浏览器存储恢复设置：必须在挂载后读取（避免 SSR 水合不一致），属于合法的外部系统同步 */
  /* eslint-disable react-hooks/set-state-in-effect */
  useEffect(() => {
    setApiKey(ls.get("sb_ds_key"));
    setModel(ls.get("sb_ds_model", MODELS[0]));
    setThinking(ls.get("sb_ds_thinking") === "1");
    setMode((ls.get("sb_ctl_mode", "risky") as Mode) || "risky");
    try {
      const raw = sessionStorage.getItem("sb_ctl_session");
      if (raw) {
        const s = JSON.parse(raw) as Session;
        setSession(s);
        setBaseInput(s.base);
      }
    } catch {
      /* ignore */
    }
  }, []);
  /* eslint-enable react-hooks/set-state-in-effect */

  const flash = useCallback((m: string) => {
    setToast(m);
    setTimeout(() => setToast(""), 1800);
  }, []);
  const copy = useCallback(
    async (text: string, what: string) => {
      flash((await copyText(text)) ? `已复制：${what}` : "复制失败，请手动选择文本");
    },
    [flash]
  );

  const headers = useCallback(
    (extra?: Record<string, string>) => ({ "Content-Type": "application/json", ...(apiKey ? { "x-deepseek-key": apiKey } : {}), ...(session ? { "x-control-token": session.ctl } : {}), ...extra }),
    [apiKey, session]
  );

  /* ------------------------------ 状态长轮询 ------------------------------ */
  const endSession = useCallback((msg: string) => {
    sessionStorage.removeItem("sb_ctl_session");
    actRef.current = new Map();
    setActions([]);
    setSession(null);
    setOnline(false);
    setAgent(null);
    setTurns((t) => [...t, { kind: "sys", text: msg, err: true }]);
  }, []);

  useEffect(() => {
    if (!session) return;
    const ac = new AbortController();
    let alive = true;
    void (async () => {
      let rev = 0;
      let fails = 0;
      while (alive) {
        try {
          const r = await fetch(`/api/control/${session.code}/state?after=${rev}`, { headers: { "x-control-token": session.ctl }, signal: ac.signal, cache: "no-store" });
          if (r.status === 403 || r.status === 404 || r.status === 410) {
            if (alive) endSession("会话已结束或服务器已重启，请重新创建会话。");
            return;
          }
          if (!r.ok) throw new Error(String(r.status));
          const j = (await r.json()) as { rev: number; online: boolean; agent: Agent | null; ended: boolean; actions: Act[] };
          fails = 0;
          rev = j.rev;
          setOnline(j.online);
          setAgent(j.agent);
          if (j.actions.length) {
            for (const a of j.actions) actRef.current.set(a.id, a);
            setActions([...actRef.current.values()].sort((p, q) => p.id - q.id));
          }
          if (j.ended) {
            if (alive) endSession("会话已结束。");
            return;
          }
        } catch {
          if (!alive) return;
          fails++;
          await sleep(Math.min(500 * 2 ** Math.min(fails, 4), 8000));
        }
      }
    })();
    return () => {
      alive = false;
      ac.abort();
    };
  }, [session, endSession]);

  const actionSig = actions.map((a) => a.status).join(",");
  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth", block: "end" });
  }, [turns, actionSig]);

  /* ------------------------------ 会话 ------------------------------ */
  const createSession = async () => {
    setCreating(true);
    try {
      const r = await fetch("/api/control/sessions", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ base: baseInput.trim() || undefined }) });
      const j = await r.json();
      if (!r.ok) throw new Error(j.error ?? "创建失败");
      const s: Session = { code: j.code, ctl: j.ctlToken, base: j.base, full: j.full, oneLiner: j.oneLiner, python: j.python, public: j.public };
      sessionStorage.setItem("sb_ctl_session", JSON.stringify(s));
      actRef.current = new Map();
      setActions([]);
      setSession(s);
      setBaseInput(s.base);
      setTurns((t) => [...t, { kind: "sys", text: "会话已创建。点击左侧「复制 PowerShell 7 代码」，粘贴到你电脑的 PowerShell 7 回车，输入 YES 确认后即可连接。" }]);
    } catch (e) {
      flash(e instanceof Error ? e.message : "创建失败");
    } finally {
      setCreating(false);
    }
  };

  const applyBase = async () => {
    if (!session) return;
    const r = await fetch(`/api/control/${session.code}/script?base=${encodeURIComponent(baseInput.trim())}`, { headers: { "x-control-token": session.ctl } });
    const j = await r.json();
    if (!r.ok) return flash(j.error ?? "更新失败");
    const s = { ...session, base: j.base, full: j.full, oneLiner: j.oneLiner, python: j.python };
    sessionStorage.setItem("sb_ctl_session", JSON.stringify(s));
    setSession(s);
    flash("已按新的服务器地址重新生成代码");
  };

  const emergencyStop = async (end = false) => {
    stopRef.current = true;
    abortRef.current?.abort();
    if (!session) return;
    await fetch(`/api/control/${session.code}/stop`, { method: "POST", headers: headers(), body: JSON.stringify({ end }) }).catch(() => {});
    flash(end ? "已断开代理并结束会话" : "已紧急停止：待办动作已撤销，运行中的动作会被中止");
  };

  const decide = async (id: number, allow: boolean) => {
    if (!session) return;
    await fetch(`/api/control/${session.code}/approve`, { method: "POST", headers: headers(), body: JSON.stringify({ id, allow }) });
  };

  /* ------------------------------ AI 循环 ------------------------------ */
  const pushTurn = (t: Turn) => setTurns((p) => [...p, t]);

  const waitTerminal = async (ids: number[]) => {
    const t0 = Date.now();
    while (!stopRef.current && Date.now() - t0 < 15 * 60_000) {
      const list = ids.map((i) => actRef.current.get(i));
      if (list.every((a) => a && TERMINAL.has(a.status))) return list as Act[];
      await sleep(250);
    }
    return ids.map((i) => actRef.current.get(i)).filter(Boolean) as Act[];
  };

  const formatObs = (list: Act[]) =>
    "OBSERVATION：\n" +
    list
      .map((a) => {
        const st = a.status === "done" ? "成功" : a.status === "error" ? "失败" : a.status === "denied" ? "被拒绝" : a.status === "cancelled" ? "已撤销" : a.status;
        const out = (a.output ?? "").slice(0, 6000);
        return `#${a.id} ${a.type}（${a.summary}）→ ${st}${a.ms != null ? ` ${a.ms}ms` : ""}\n${out || "(无输出)"}`;
      })
      .join("\n\n");

  const callJson = async (url: string, body: unknown, signal: AbortSignal) => {
    const r = await fetch(url, { method: "POST", headers: headers(), body: JSON.stringify(body), signal });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(j.error ?? `请求失败 (${r.status})`);
    return j;
  };

  const runGenerate = async (text: string) => {
    const ac = new AbortController();
    abortRef.current = ac;
    pushTurn({ kind: "user", text });
    try {
      const j = await callJson("/api/control/generate", { prompt: text, current: lastScript.current, history: histRef.current.slice(-6), model, thinking }, ac.signal);
      histRef.current.push({ role: "user", content: text }, { role: "assistant", content: j.raw });
      lastScript.current = j.script;
      pushTurn({ kind: "gen", say: j.say, script: j.script });
    } catch (e) {
      if (!ac.signal.aborted) pushTurn({ kind: "sys", text: e instanceof Error ? e.message : "失败", err: true });
    }
  };

  const runGoal = async (text: string) => {
    if (!session) return;
    const ac = new AbortController();
    abortRef.current = ac;
    pushTurn({ kind: "user", text });
    histRef.current.push({ role: "user", content: text });
    let badJson = 0;
    for (let step = 1; step <= MAX_STEPS && !stopRef.current; step++) {
      let res: { raw: string; plan: { thought: string; say: string; actions: { type: string; args: Record<string, unknown> }[]; done: boolean } | null };
      try {
        res = await callJson(`/api/control/${session.code}/plan`, { messages: histRef.current, model, thinking }, ac.signal);
      } catch (e) {
        if (!ac.signal.aborted) pushTurn({ kind: "sys", text: e instanceof Error ? e.message : "规划失败", err: true });
        return;
      }
      histRef.current.push({ role: "assistant", content: res.raw });
      if (!res.plan) {
        if (++badJson > 2) return pushTurn({ kind: "sys", text: "模型连续返回了无法解析的内容，已停止。可换个模型或重新描述任务。", err: true });
        histRef.current.push({ role: "user", content: "你上一条输出不是合法 JSON。请只输出符合约定的 JSON 对象。" });
        continue;
      }
      const plan = res.plan;
      if (!plan.actions.length) {
        pushTurn({ kind: "ai", thought: plan.thought, say: plan.say, ids: [], done: plan.done });
        if (plan.done) return;
        histRef.current.push({ role: "user", content: "没有收到任何动作。如果任务已完成请设 done=true，否则请给出下一步动作。" });
        continue;
      }
      let ex: { actions: { id: number }[] };
      try {
        ex = await callJson(`/api/control/${session.code}/exec`, { actions: plan.actions, mode: modeRef.current === "step" ? "step" : "risky" }, ac.signal);
      } catch (e) {
        if (!ac.signal.aborted) pushTurn({ kind: "sys", text: e instanceof Error ? e.message : "下发失败", err: true });
        return;
      }
      const ids = ex.actions.map((a) => a.id);
      pushTurn({ kind: "ai", thought: plan.thought, say: plan.say, ids, done: plan.done });
      const finished = await waitTerminal(ids);
      if (stopRef.current) return;
      histRef.current.push({ role: "user", content: formatObs(finished) });
      if (plan.done) return;
    }
    if (!stopRef.current) pushTurn({ kind: "sys", text: `已达到单次任务的最大步数 ${MAX_STEPS}，已暂停。可继续发送指令让它接着做。` });
  };

  const send = async () => {
    const text = goal.trim();
    if (!text || busy) return;
    if (!apiKey) return flash("请先在左侧填写 DeepSeek API Key");
    if (mode !== "generate" && !session) return flash("请先创建控制会话，或切换到「仅生成代码」");
    if (mode !== "generate" && !online) pushTurn({ kind: "sys", text: "提示：本机代理当前不在线，动作会排队等待代理连接。" });
    setGoal("");
    setBusy(true);
    stopRef.current = false;
    try {
      if (mode === "generate") await runGenerate(text);
      else await runGoal(text);
    } finally {
      setBusy(false);
    }
  };

  const reset = () => {
    histRef.current = [];
    lastScript.current = "";
    setTurns([]);
  };

  const byId = useMemo(() => new Map(actions.map((a) => [a.id, a])), [actions]);
  const pending = actions.filter((a) => a.status === "pending");
  const connected = !!session && online;

  /* ------------------------------ 渲染 ------------------------------ */
  const card = "rounded-xl border border-white/10 bg-white/[0.03] p-4";
  const input = "w-full rounded-lg border border-white/10 bg-slate-900 px-3 py-2 text-sm outline-none focus:border-cyan-400/50";

  return (
    <div className="mx-auto w-full max-w-[1500px] px-4 py-5">
      <header className="mb-4 flex flex-wrap items-end justify-between gap-3">
        <div>
          <Link href="/" className="text-xs text-slate-500 hover:text-cyan-300">← ScreenBeam</Link>
          <h1 className="text-xl font-semibold">AI 控制电脑 <span className="ml-2 rounded bg-cyan-400/10 px-2 py-0.5 text-xs font-normal text-cyan-300">DeepSeek</span></h1>
          <p className="text-xs text-slate-400">用自然语言指挥你的电脑：DeepSeek 规划 → 你放行 → 本机 PowerShell 7 代理执行 → 结果回传 → 继续规划。</p>
        </div>
        <Link href="/powershell" className="rounded-lg border border-white/15 px-3 py-1.5 text-sm hover:bg-white/10">PowerShell 7 模拟器 →</Link>
      </header>

      <div className="mb-4"><TunnelBadge compact /></div>

      <div className="grid gap-4 xl:grid-cols-[400px_1fr]">
        <aside className="space-y-4">
          <section className={card}>
            <h2 className="mb-2 text-sm font-semibold text-cyan-300">① DeepSeek</h2>
            <div className="flex gap-2">
              <input type={showKey ? "text" : "password"} value={apiKey} onChange={(e) => { setApiKey(e.target.value); ls.set("sb_ds_key", e.target.value.trim()); }} placeholder="sk-… DeepSeek API Key" className={input} autoComplete="off" spellCheck={false} />
              <button onClick={() => setShowKey((v) => !v)} className="shrink-0 rounded-lg border border-white/10 px-2 text-xs text-slate-300">{showKey ? "隐藏" : "显示"}</button>
            </div>
            <div className="mt-2 flex gap-2">
              <input list="sb-models" value={model} onChange={(e) => { setModel(e.target.value); ls.set("sb_ds_model", e.target.value); }} className={input} />
              <datalist id="sb-models">{MODELS.map((m) => <option key={m} value={m} />)}</datalist>
              <label className="flex shrink-0 items-center gap-1 text-xs text-slate-300"><input type="checkbox" checked={thinking} onChange={(e) => { setThinking(e.target.checked); ls.set("sb_ds_thinking", e.target.checked ? "1" : "0"); }} />深度思考</label>
            </div>
            <p className="mt-2 text-[11px] leading-4 text-slate-500">Key 只保存在本浏览器的 localStorage，随每次请求转发给 DeepSeek，服务器不落盘。也可在服务器环境变量设置 DEEPSEEK_API_KEY（仅本机直连访问时使用）。</p>
          </section>

          <section className={card}>
            <h2 className="mb-2 text-sm font-semibold text-cyan-300">② 工作方式</h2>
            <select value={mode} onChange={(e) => { setMode(e.target.value as Mode); ls.set("sb_ctl_mode", e.target.value); }} className={input}>
              <option value="generate">仅生成代码 — 复制后自己粘贴到 PowerShell 7 运行</option>
              <option value="risky">连接本机 — 仅危险操作需要确认（推荐）</option>
              <option value="step">连接本机 — 每一步都需要确认</option>
            </select>
            <p className="mt-2 text-[11px] leading-4 text-slate-500">无论哪种方式：删除 / 注册表 / 关机 / 结束进程 / 下载执行等危险动作一定要你点「允许」；格式化、清盘、删根目录会被直接拦截。</p>
          </section>

          {mode !== "generate" && (
            <section className={card}>
              <div className="mb-2 flex items-center justify-between">
                <h2 className="text-sm font-semibold text-cyan-300">③ 连接你的电脑</h2>
                <span className={`flex items-center gap-1.5 text-xs ${connected ? "text-emerald-300" : "text-slate-400"}`}>
                  <span className={`h-2 w-2 rounded-full ${connected ? "bg-emerald-400" : "bg-slate-600"}`} />
                  {!session ? "未创建会话" : connected ? "代理在线" : "等待代理连接"}
                </span>
              </div>
              {!session ? (
                <button onClick={createSession} disabled={creating} className="w-full rounded-lg bg-gradient-to-r from-cyan-400 to-blue-500 py-2 text-sm font-semibold text-slate-950 disabled:opacity-50">{creating ? "创建中…" : "创建控制会话"}</button>
              ) : (
                <div className="space-y-2">
                  <div className="flex gap-2">
                    <input value={baseInput} onChange={(e) => setBaseInput(e.target.value)} className={input} placeholder="站点地址（你的电脑能访问到的）" />
                    <button onClick={applyBase} className="shrink-0 rounded-lg border border-white/10 px-2 text-xs">应用</button>
                  </div>
                  {!session.public && !/^https?:\/\/(localhost|127\.|\[::1\])/.test(session.base) && <p className="text-[11px] text-amber-300">公网通道还没就绪，这个地址可能只有服务器本机能打开。等上方状态条变绿后点「应用」，或填写你的公网域名。</p>}
                  <button onClick={() => copy(session.full, "PowerShell 7 完整代码")} className="w-full rounded-lg bg-emerald-500 py-2 text-sm font-semibold text-slate-950 hover:brightness-110">📋 复制 PowerShell 7 代码（完整）</button>
                  <div className="grid grid-cols-2 gap-2">
                    <button onClick={() => copy(session.oneLiner, "一行命令")} className="rounded-lg border border-white/15 py-1.5 text-xs hover:bg-white/10">复制一行命令</button>
                    <button onClick={() => copy(session.python, "Python 备用命令")} className="rounded-lg border border-white/15 py-1.5 text-xs hover:bg-white/10">复制 Python 备用命令</button>
                  </div>
                  <ol className="list-decimal space-y-0.5 pl-4 text-[11px] leading-4 text-slate-400">
                    <li>在你的电脑上打开 <b>PowerShell 7</b>（开始菜单搜索 pwsh）。</li>
                    <li>右键粘贴整段代码，回车；按提示输入 <b>YES</b> 确认。</li>
                    <li>本窗口会打印每个动作；<b>Ctrl+C</b> 随时终止。</li>
                  </ol>
                  {agent && (
                    <div className="rounded-lg bg-black/30 p-2 text-[11px] leading-4 text-slate-300">
                      {agent.host} · {agent.user} · {agent.screen}<br />
                      PS {agent.ps} · UIA {agent.uia ? "✓" : "✗"} · 浏览器 {agent.browser || "—"}
                    </div>
                  )}
                  <div className="grid grid-cols-2 gap-2">
                    <button onClick={() => emergencyStop(false)} className="rounded-lg border border-red-400/50 py-1.5 text-xs font-semibold text-red-300 hover:bg-red-500/10">⛔ 紧急停止</button>
                    <button onClick={() => emergencyStop(true)} className="rounded-lg border border-white/15 py-1.5 text-xs hover:bg-white/10">断开并结束会话</button>
                  </div>
                </div>
              )}
            </section>
          )}

          {mode !== "generate" && session && (
            <section className={card}>
              <div className="mb-2 flex items-center justify-between">
                <h2 className="text-sm font-semibold text-cyan-300">实时屏幕</h2>
                <label className="flex items-center gap-1 text-xs text-slate-400"><input type="checkbox" checked={showScreen} onChange={(e) => setShowScreen(e.target.checked)} />显示</label>
              </div>
              {showScreen ? (
                <>
                  {/* eslint-disable-next-line @next/next/no-img-element */}
                  <img src={`/api/rooms/${session.code}/stream`} alt="本机屏幕" className="aspect-video w-full rounded-lg bg-black object-contain" />
                  <p className="mt-1 text-[11px] text-slate-500">画面红点 = 当前光标。仅在有人观看时才推流。观看页：<a className="text-cyan-300" href={`/v/${session.code}`} target="_blank" rel="noreferrer">/v/{session.code}</a>（知道此网址的人都能看，请勿外发）</p>
                </>
              ) : <p className="text-xs text-slate-500">已隐藏（代理此时不会推送画面）。</p>}
            </section>
          )}
        </aside>

        <section className="flex min-h-[640px] flex-col rounded-xl border border-white/10 bg-[#0b1220]">
          <div className="flex items-center justify-between border-b border-white/10 px-4 py-2 text-xs text-slate-400">
            <span>{mode === "generate" ? "代码生成" : "任务对话"} · {model}{thinking ? " · 深度思考" : ""}</span>
            <button onClick={reset} className="hover:text-white">清空对话</button>
          </div>

          <div className="flex-1 space-y-3 overflow-auto p-4" style={{ maxHeight: "70vh" }}>
            {turns.length === 0 && (
              <div className="rounded-lg border border-dashed border-white/10 p-4 text-sm text-slate-400">
                <p className="mb-2">描述你想让电脑做的事，例如：</p>
                <div className="flex flex-wrap gap-2">{EXAMPLES.map((e) => <button key={e} onClick={() => setGoal(e)} className="rounded-full border border-white/10 px-3 py-1 text-xs text-slate-300 hover:border-cyan-400/50 hover:text-cyan-200">{e}</button>)}</div>
              </div>
            )}
            {turns.map((t, i) => {
              if (t.kind === "user") return <div key={i} className="ml-auto max-w-[85%] whitespace-pre-wrap rounded-xl bg-cyan-500/15 px-3 py-2 text-sm">{t.text}</div>;
              if (t.kind === "sys") return <div key={i} className={`rounded-lg px-3 py-2 text-xs ${t.err ? "bg-red-500/10 text-red-300" : "bg-white/5 text-slate-300"}`}>{t.text}</div>;
              if (t.kind === "gen")
                return (
                  <div key={i} className="max-w-[95%] space-y-2 rounded-xl border border-white/10 bg-white/[0.03] p-3">
                    {t.say && <p className="whitespace-pre-wrap text-sm">{t.say}</p>}
                    <CodeBlock code={t.script} onCopy={() => copy(t.script, "PowerShell 7 代码")} />
                  </div>
                );
              return (
                <div key={i} className="max-w-[95%] space-y-2 rounded-xl border border-white/10 bg-white/[0.03] p-3">
                  {t.thought && <p className="text-xs italic text-slate-500">💭 {t.thought}</p>}
                  {t.say && <p className="whitespace-pre-wrap text-sm">{t.say}</p>}
                  {t.ids.map((id) => {
                    const a = byId.get(id);
                    return a ? <ActionCard key={id} a={a} onDecide={decide} onCopy={copy} /> : <div key={id} className="text-xs text-slate-500">#{id} 同步中…</div>;
                  })}
                  {t.done && <p className="text-[11px] text-emerald-400">✓ 任务结束</p>}
                </div>
              );
            })}
            {busy && <div className="text-xs text-cyan-300">● DeepSeek 工作中{pending.length ? `（${pending.length} 个动作等你确认）` : ""}…</div>}
            <div ref={endRef} />
          </div>

          <div className="border-t border-white/10 p-3">
            <div className="flex gap-2">
              <textarea
                value={goal}
                onChange={(e) => setGoal(e.target.value)}
                onKeyDown={(e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); void send(); } }}
                rows={3}
                placeholder={mode === "generate" ? "描述需求，生成可粘贴到 PowerShell 7 的脚本…（Ctrl+Enter 发送；可继续追问修改）" : "告诉 AI 要在你的电脑上做什么…（Ctrl+Enter 发送）"}
                className={`${input} resize-none`}
              />
              <div className="flex w-28 shrink-0 flex-col gap-2">
                <button onClick={send} disabled={busy || !goal.trim()} className="flex-1 rounded-lg bg-cyan-500 text-sm font-semibold text-slate-950 disabled:opacity-40">{busy ? "执行中" : "发送"}</button>
                {busy && <button onClick={() => (mode === "generate" ? abortRef.current?.abort() : emergencyStop(false))} className="rounded-lg border border-red-400/50 py-1 text-xs text-red-300">■ 停止</button>}
              </div>
            </div>
          </div>
        </section>
      </div>

      {toast && <div className="fixed bottom-5 left-1/2 -translate-x-1/2 rounded-lg bg-slate-800 px-4 py-2 text-sm shadow-lg ring-1 ring-white/10">{toast}</div>}
    </div>
  );
}

function CodeBlock({ code, onCopy }: { code: string; onCopy: () => void }) {
  return (
    <div className="overflow-hidden rounded-lg border border-white/10 bg-black/40">
      <div className="flex items-center justify-between border-b border-white/10 px-2 py-1 text-[11px] text-slate-400">
        <span>PowerShell 7</span>
        <button onClick={onCopy} className="rounded bg-emerald-500 px-2 py-0.5 font-semibold text-slate-950 hover:brightness-110">📋 复制 PowerShell 7 代码</button>
      </div>
      <pre className="max-h-72 overflow-auto p-2 font-mono text-[12px] leading-4 text-slate-200">{code}</pre>
    </div>
  );
}

function ActionCard({ a, onDecide, onCopy }: { a: Act; onDecide: (id: number, allow: boolean) => void; onCopy: (t: string, what: string) => void }) {
  const code = a.type === "powershell" ? String(a.args.code ?? "") : "";
  return (
    <div className={`rounded-lg border p-2 text-xs ${a.status === "pending" ? "border-orange-400/50 bg-orange-500/5" : "border-white/10 bg-black/20"}`}>
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-mono text-slate-500">#{a.id}</span>
        <span className={`rounded border px-1.5 py-0.5 text-[10px] ${RISK_STYLE[a.risk]}`} title={a.reason}>{RISK_LABEL[a.risk]}</span>
        <span className="flex-1 text-slate-200">{a.summary}</span>
        <span className={STATUS_COLOR[a.status] ?? "text-slate-400"}>{STATUS_LABEL[a.status] ?? a.status}{a.ms != null ? ` · ${a.ms}ms` : ""}</span>
      </div>
      {a.status === "pending" && (
        <div className="mt-2 flex items-center gap-2">
          <span className="text-orange-300">{a.risk === "danger" ? `危险操作（${a.reason}），需要你确认：` : "需要你确认："}</span>
          <button onClick={() => onDecide(a.id, true)} className="rounded bg-emerald-500 px-3 py-1 font-semibold text-slate-950">允许</button>
          <button onClick={() => onDecide(a.id, false)} className="rounded border border-red-400/50 px-3 py-1 text-red-300">拒绝</button>
        </div>
      )}
      {code ? <div className="mt-2"><CodeBlock code={code} onCopy={() => onCopy(code, "PowerShell 7 代码")} /></div> : Object.keys(a.args).length > 0 && (
        <details className="mt-1 text-slate-400"><summary className="cursor-pointer">参数</summary><pre className="overflow-auto p-1 font-mono text-[11px]">{JSON.stringify(a.args, null, 2)}</pre></details>
      )}
      {a.output && (
        <details className="mt-1" open={a.status === "error" || a.status === "denied"}>
          <summary className="cursor-pointer text-slate-400">输出（{a.output.length} 字符）</summary>
          <pre className={`max-h-60 overflow-auto whitespace-pre-wrap break-words p-1 font-mono text-[11px] ${a.ok === false || a.status === "denied" ? "text-red-300" : "text-slate-300"}`}>{a.output}</pre>
        </details>
      )}
    </div>
  );
}
