/* PowerShell 解释器主体 */
import { Parser, ParseError } from "./parser";
import {
  PSHash, PSObj, ScriptBlock, PSType, PSErr, ThrowSig, BreakSig, ContinueSig, ReturnSig, ExitSig, Ref, TimeSpan,
  fail, toStr, toNum, toBool, toArray, psEq, psCmp, toRegExp, wildcardToRegExp, castTo, typeIs, isKnownType, arith,
  formatString, roundEven,
} from "./runtime";
import { VFS } from "./vfs";
import * as M from "./members";
import { Scope, Host, WriteOpts, PEntry, Ctx, RawArg } from "./core";
import { CMDLETS, ALIASES, initGlobals } from "./cmdlets";
import { itemsToText, isObjLike, valueText, formatErrorText, propNames } from "./format";

type Sink = (v: any) => void;
const NOT_FOUND = M.NOT_FOUND;

export function emitValue(sink: Sink, v: any) {
  if (v === undefined) return;
  if (Array.isArray(v)) for (const x of v) sink(x);
  else sink(v);
}

const EXPR = new Set(["num", "str", "istr", "var", "arr", "sub", "hash", "sb", "paren", "un", "bin", "bin2", "fmt", "logic", "tern", "coalesce", "range", "member", "mcall", "index", "cast", "type", "assign", "arrlit", "splat"]);

const COMMON: Record<string, [string, boolean]> = {
  erroraction: ["erroraction", false], ea: ["erroraction", false], warningaction: ["warningaction", false], wa: ["warningaction", false],
  informationaction: ["informationaction", false], ia: ["informationaction", false], errorvariable: ["errorvariable", false], ev: ["errorvariable", false],
  outvariable: ["outvariable", false], ov: ["outvariable", false], verbose: ["verbose", true], vb: ["verbose", true], debug: ["debug", true], db: ["debug", true],
  whatif: ["whatif", true], wi: ["whatif", true], confirm: ["confirm", true], cf: ["confirm", true],
};

function typeDefault(t: string | null | undefined): any {
  if (!t) return null;
  const l = t.toLowerCase();
  if (/^(int|int32|long|int64|double|float|single|decimal|byte|short|uint32)$/.test(l)) return 0;
  if (/^(bool|boolean|switch)$/.test(l)) return false;
  if (l === "string") return "";
  if (l.endsWith("[]") || l === "array") return [];
  return null;
}

export class Interp {
  global = new Scope(null);
  funcs = new Map<string, any>();
  aliases = new Map<string, string>();
  classes = new Map<string, any>();
  enums = new Map<string, any>();
  env = new PSHash();
  vfs = new VFS();
  items: any[] = [];
  cur: Scope = this.global;
  stdin: string[] = [];
  depth = 0;
  lastOk = true;
  errors: PSErr[] = [];
  ExitSig = ExitSig;
  errMode: "show" | "null" | "merge" = "show";
  errSink: Sink | null = null;
  suppress = new Set<string>();
  host: Host;
  private real: Host;
  private pending: any[] = [];
  history: string[] = [];
  readonly startTime = Date.now();

  constructor(real: Host) {
    this.real = real;
    this.host = {
      write: (t, o) => {
        this.flush();
        this.real.write(t, o);
      },
      clear: () => {
        this.flush();
        this.real.clear();
      },
    };
    initGlobals(this);
  }

  // ------------- 输出 -------------
  flush() {
    if (this.pending.length) {
      const items = this.pending;
      this.pending = [];
      this.real.write(itemsToText(items), { kind: "out" });
    }
  }
  topSink: Sink = (v) => {
    if (v === null || v === undefined) return;
    if (Array.isArray(v)) {
      v.forEach(this.topSink);
      return;
    }
    if (isObjLike(v)) {
      if (this.pending.length) {
        const f = this.pending[0];
        if (v instanceof PSHash || f instanceof PSHash || propNames(v).join("|") !== propNames(f).join("|") || (v as any).typeName !== f.typeName) this.flush();
      }
      this.pending.push(v);
      return;
    }
    this.flush();
    this.real.write(valueText(v), { kind: v instanceof PSErr ? "err" : "out" });
  };
  out(text: string, o?: WriteOpts) {
    this.host.write(text, o);
  }
  readHost(prompt: string): string | null {
    void prompt;
    return this.stdin.length ? this.stdin.shift()! : null;
  }
  sleep(ms: number) {
    const end = Date.now() + Math.min(ms, 15000);
    while (Date.now() < end) {
      /* busy wait inside worker */
    }
  }
  fsRead(p: string): string {
    return this.vfs.read(p);
  }

  // ------------- 错误 -------------
  toRec(e: any): PSErr {
    if (e instanceof ThrowSig) return e.rec;
    if (e instanceof RangeError && /call stack/i.test(e.message)) return new PSErr("The script failed due to call depth overflow.", "System.Management.Automation.ScriptCallDepthException", null, "CallDepthOverflow");
    return new PSErr(String(e?.message ?? e), "System.Management.Automation.RuntimeException", null, "InternalError");
  }
  nonTerm(rec: PSErr, action?: any) {
    const pref = toStr(action ?? this.lookupVar("erroractionpreference") ?? "Continue").toLowerCase();
    this.errors.unshift(rec);
    this.lastOk = false;
    if (pref === "stop") throw new ThrowSig(rec);
    if (pref === "silentlycontinue" || pref === "ignore") return;
    if (this.errMode === "merge" && this.errSink) this.errSink(rec);
    else if (this.errMode === "show") this.real.write(formatErrorText(rec), { kind: "err" }), void this.flush();
  }

  // ------------- 变量 -------------
  lookupVar(ln: string): any {
    const s = this.cur.find(ln);
    return s ? s.vars.get(ln) : null;
  }
  getVar(n: any, sc: Scope): any {
    const name: string = n.name;
    if (n.scope === "env") return this.env.has(name) ? this.env.get(name) : null;
    const ln = name.toLowerCase();
    switch (ln) {
      case "_": case "psitem": return this.items.length ? this.items[this.items.length - 1] : null;
      case "null": return null;
      case "true": return true;
      case "false": return false;
      case "?": return this.lastOk;
      case "pwd": { const o = new PSObj("System.Management.Automation.PathInfo"); o.set("Path", this.vfs.cwd); o.set("__str", this.vfs.cwd); o.set("Drive", "C"); o.set("Provider", "Microsoft.PowerShell.Core\\FileSystem"); return o; }
      case "error": return this.errors;
      case "$": return null;
    }
    if (n.scope === "global" || n.scope === "script") return this.global.vars.has(ln) ? this.global.vars.get(ln) : null;
    const s = sc.find(ln);
    return s ? s.vars.get(ln) : null;
  }
  setVar(n: any, v: any, sc: Scope) {
    if (n.scope === "env") {
      this.env.set(n.name, v === null ? "" : toStr(v));
      return;
    }
    const ln = String(n.name).toLowerCase();
    if (ln === "_" || ln === "psitem") {
      this.items[this.items.length - 1] = v;
      return;
    }
    if (n.scope === "global" || n.scope === "script") this.global.vars.set(ln, v);
    else sc.vars.set(ln, v);
  }

  // ------------- 运行入口 -------------
  run(src: string): number {
    let ast: any;
    try {
      ast = new Parser(src.replace(/^\uFEFF/, "")).parseScript();
    } catch (e: any) {
      if (e instanceof ParseError) {
        this.real.write("ParserError: " + e.message, { kind: "err" });
        return 1;
      }
      throw e;
    }
    let code = 0;
    this.cur = this.global;
    if (ast.params) {
      try { this.execParam({ params: ast.params }, this.global); } catch { /* ignore */ }
    }
    for (const st of ast.stmts) {
      try {
        this.lastOk = true;
        this.depth = 0;
        this.exec(st, this.global, this.topSink);
        this.flush();
      } catch (e: any) {
        this.flush();
        if (e instanceof ExitSig) {
          code = e.code;
          break;
        }
        if (e instanceof ReturnSig) break;
        if (e instanceof BreakSig || e instanceof ContinueSig) continue;
        const rec = this.toRec(e);
        this.errors.unshift(rec);
        this.lastOk = false;
        this.real.write(formatErrorText(rec), { kind: "err" });
        code = 1;
        break;
      }
    }
    this.flush();
    this.global.vars.set("lastexitcode", code);
    return code;
  }

  // ------------- 语句 -------------
  execStmts(stmts: any[], sc: Scope, sink: Sink) {
    for (const st of stmts) this.exec(st, sc, sink);
  }

  evalStmt(n: any, sc: Scope): any {
    if (EXPR.has(n.t)) return this.ev(n, sc);
    const out: any[] = [];
    this.exec(n, sc, (v) => out.push(v));
    return out.length === 0 ? null : out.length === 1 ? out[0] : out;
  }
  collect(n: any, sc: Scope): any[] {
    const out: any[] = [];
    this.exec(n, sc, (v) => out.push(v));
    return out;
  }

  loopCatch(e: any, label: string | undefined): "break" | "continue" {
    if (e instanceof BreakSig) {
      if (e.label && e.label !== label) throw e;
      return "break";
    }
    if (e instanceof ContinueSig) {
      if (e.label && e.label !== label) throw e;
      return "continue";
    }
    throw e;
  }

  exec(n: any, sc: Scope, sink: Sink): void {
    switch (n.t) {
      case "pipe": return this.runPipe(n, sc, sink);
      case "cmd": return this.runPipe({ t: "pipe", stages: [n] }, sc, sink);
      case "chain": return this.execChain(n, sc, sink);
      case "block": return this.execStmts(n.stmts, sc, sink);
      case "if": return this.execIf(n, sc, sink);
      case "while": return this.execWhile(n, sc, sink);
      case "dowhile": return this.execDoWhile(n, sc, sink);
      case "for": return this.execFor(n, sc, sink);
      case "foreach": return this.execForeach(n, sc, sink);
      case "switch": return this.execSwitch(n, sc, sink);
      case "func": return this.execFunc(n);
      case "try": return this.execTry(n, sc, sink);
      case "throw": return this.execThrow(n, sc);
      case "return": throw new ReturnSig(n.e ? this.evalStmt(n.e, sc) : undefined);
      case "break": throw new BreakSig(n.label);
      case "continue": throw new ContinueSig(n.label);
      case "exit": throw new ExitSig(n.e ? toNum(this.evalStmt(n.e, sc)) : 0);
      case "paramstmt": return this.execParam(n, sc);
      case "classdef": return this.defineClass(n, sc);
      case "enumdef": return this.execEnum(n, sc);
      case "assign": this.evAssign(n, sc); return;
      case "un":
        if (/\+\+|--/.test(n.op)) { this.ev(n, sc); return; }
        break;
      case "cast":
        if (n.type.toLowerCase() === "void") { this.ev(n.e, sc); return; }
        break;
    }
    emitValue(sink, this.ev(n, sc));
  }

  execChain(n: any, sc: Scope, sink: Sink) {
    this.exec(n.l, sc, sink);
    if (n.op === "&&" ? this.lastOk : !this.lastOk) this.exec(n.r, sc, sink);
  }
  execIf(n: any, sc: Scope, sink: Sink) {
    for (const c of n.clauses) if (toBool(this.evalStmt(c.cond, sc))) return this.exec(c.body, sc, sink);
    if (n.els) this.exec(n.els, sc, sink);
  }
  execWhile(n: any, sc: Scope, sink: Sink) {
    while (toBool(this.evalStmt(n.cond, sc))) {
      try { this.exec(n.body, sc, sink); } catch (e) { if (this.loopCatch(e, n.label) === "break") break; }
    }
  }
  execDoWhile(n: any, sc: Scope, sink: Sink) {
    do {
      try { this.exec(n.body, sc, sink); } catch (e) { if (this.loopCatch(e, n.label) === "break") break; }
    } while (n.until ? !toBool(this.evalStmt(n.cond, sc)) : toBool(this.evalStmt(n.cond, sc)));
  }
  execFor(n: any, sc: Scope, sink: Sink) {
    if (n.init) this.exec(n.init, sc, () => {});
    while (n.cond ? toBool(this.evalStmt(n.cond, sc)) : true) {
      try { this.exec(n.body, sc, sink); } catch (e) { if (this.loopCatch(e, n.label) === "break") break; }
      if (n.step) this.exec(n.step, sc, () => {});
    }
  }
  execForeach(n: any, sc: Scope, sink: Sink) {
    const v = this.evalStmt(n.e, sc);
    const list = v === null || v === undefined ? [] : Array.isArray(v) ? v.slice() : [v];
    const nm = n.name.toLowerCase();
    for (const it of list) {
      sc.vars.set(nm, it);
      try { this.exec(n.body, sc, sink); } catch (e) { if (this.loopCatch(e, n.label) === "break") break; }
    }
  }
  execFunc(n: any) {
    const nm = n.name.replace(/^(global|script|local):/i, "").toLowerCase();
    this.funcs.set(nm, { name: n.name.replace(/^(global|script|local):/i, ""), body: n.body, params: n.body.params });
  }
  execThrow(n: any, sc: Scope): never {
    let v: any;
    if (n.e) v = this.evalStmt(n.e, sc);
    else {
      const cur = this.items[this.items.length - 1];
      if (cur instanceof PSErr) throw new ThrowSig(cur);
      v = "ScriptHalted";
    }
    if (v instanceof PSErr) throw new ThrowSig(v);
    if (v instanceof PSObj && /exception$/i.test(v.typeName)) throw new ThrowSig(new PSErr(toStr(v.get("Message")), v.typeName, v, v.typeName.split(".").pop()!, v));
    throw new ThrowSig(new PSErr(toStr(v), "System.Management.Automation.RuntimeException", v, "ScriptHalted", v));
  }
  execParam(n: any, sc: Scope) {
    for (const p of n.params) if (p.def && !sc.vars.has(p.name.toLowerCase())) sc.vars.set(p.name.toLowerCase(), this.ev(p.def, sc));
  }
  execEnum(n: any, sc: Scope) {
    const vals = new Map<string, PSObj>();
    let next = 0;
    for (const m of n.members) {
      const val = m.val ? toNum(this.ev(m.val, sc)) : next;
      next = val + 1;
      const o = new PSObj(n.name);
      o.set("__str", m.name);
      o.set("value__", val);
      vals.set(m.name.toLowerCase(), o);
    }
    this.enums.set(n.name.toLowerCase(), { name: n.name, vals });
  }

  execSwitch(n: any, sc: Scope, sink: Sink) {
    const val = this.evalStmt(n.e, sc);
    const list = Array.isArray(val) ? val : [val];
    const cs = !!n.opts.casesensitive;
    let stop = false;
    for (const item of list) {
      if (stop) break;
      this.items.push(item);
      try {
        let matched = false;
        for (const c of n.clauses) {
          if (c.test === "default") continue;
          let ok = false;
          if (c.test.t === "sb") {
            ok = toBool(this.callBlock(new ScriptBlock(c.test.body, c.test.src), item));
          } else {
            const tv = this.ev(c.test, sc);
            if (n.opts.regex) {
              const re = toRegExp(tv, cs);
              re.lastIndex = 0;
              const m = re.exec(toStr(item));
              ok = !!m;
              if (m) { const h = new PSHash(); m.forEach((x, i) => h.set(i, x)); sc.vars.set("matches", h); }
            } else if (n.opts.wildcard) ok = wildcardToRegExp(toStr(tv), cs).test(toStr(item));
            else ok = psEq(item, tv, cs);
          }
          if (ok) {
            matched = true;
            try { this.exec(c.body, sc, sink); } catch (e) {
              if (e instanceof BreakSig && !e.label) { stop = true; break; }
              if (e instanceof ContinueSig && !e.label) break;
              throw e;
            }
          }
        }
        if (!matched && !stop) {
          const d = n.clauses.find((c: any) => c.test === "default");
          if (d) {
            try { this.exec(d.body, sc, sink); } catch (e) {
              if (e instanceof BreakSig && !e.label) stop = true;
              else if (!(e instanceof ContinueSig && !e.label)) throw e;
            }
          }
        }
      } finally {
        this.items.pop();
      }
    }
  }

  typeMatches(rec: PSErr, t: string): boolean {
    const norm = (s: string) => s.toLowerCase().replace(/^system\./, "");
    const want = norm(t);
    const have = norm(rec.typeName);
    if (want === "exception" || want === "system.exception") return true;
    if (have === want || have.endsWith("." + want)) return true;
    if (want === "management.automation.runtimeexception" || want === "runtimeexception") return true;
    return false;
  }

  execTry(n: any, sc: Scope, sink: Sink) {
    try {
      try {
        this.exec(n.body, sc, sink);
      } catch (e: any) {
        if (e instanceof BreakSig || e instanceof ContinueSig || e instanceof ReturnSig || e instanceof ExitSig) throw e;
        const rec = this.toRec(e);
        let handler: any = null;
        for (const c of n.catches) {
          if (c.types.length === 0 || c.types.some((t: string) => this.typeMatches(rec, t))) { handler = c; break; }
        }
        if (!handler) throw e;
        this.errors.unshift(rec);
        this.lastOk = false;
        this.items.push(rec);
        try {
          this.exec(handler.body, sc, sink);
        } finally {
          this.items.pop();
        }
      }
    } finally {
      if (n.fin) this.exec(n.fin, sc, sink);
    }
  }

  // ------------- 管道与命令 -------------
  runPipe(n: any, sc: Scope, sink: Sink) {
    const stages = n.stages;
    let input: any[] | null = null;
    for (let i = 0; i < stages.length; i++) {
      const last = i === stages.length - 1;
      let buf: any[] | null = null;
      let s: Sink = sink;
      if (!last) {
        buf = [];
        const b = buf;
        s = (v) => b.push(v);
      }
      const st = stages[i];
      if (st.t === "cmd") this.runStage(st, sc, input, s);
      else emitValue(s, this.ev(st, sc));
      input = buf;
    }
  }

  evalArgs(args: any[], sc: Scope): RawArg[] {
    const raw: RawArg[] = [];
    for (const a of args) {
      if (a.kind === "param") {
        raw.push({ kind: "param", name: a.name, hasValue: a.value !== undefined, value: a.value !== undefined ? this.ev(a.value, sc) : undefined });
      } else if (a.e.t === "splat") {
        const v = this.getVar({ name: a.e.name }, sc);
        if (v instanceof PSHash) for (const [k, x] of v.entries()) raw.push({ kind: "param", name: toStr(k), hasValue: true, value: x });
        else for (const x of toArray(v)) raw.push({ kind: "val", v: x });
      } else raw.push({ kind: "val", v: this.ev(a.e, sc) });
    }
    return raw;
  }

  runStage(st: any, sc: Scope, input: any[] | null, sink: Sink) {
    if (!st.redirs || st.redirs.length === 0) return this.runCommand(st, sc, input, sink);
    return this.runStageRedir(st, sc, input, sink);
  }
  runStageRedir(st: any, sc: Scope, input: any[] | null, sink: Sink) {
    let outSink = sink;
    let captured: any[] | null = null;
    let fileTarget: { path: string; append: boolean } | null = null;
    const savedMode = this.errMode, savedErrSink = this.errSink;
    const savedSup = new Set(this.suppress);
    for (const r of st.redirs ?? []) {
      if (r.merge) {
        if (r.stream === "2" || r.stream === "*") { this.errMode = "merge"; this.errSink = sink; }
        continue;
      }
      const t = this.ev(r.target, sc);
      if (r.stream === "2") {
        this.errMode = "null";
      } else if (r.stream === "1" || r.stream === "*") {
        if (t === null) outSink = () => {};
        else {
          captured = [];
          const c = captured;
          outSink = (v) => c.push(v);
          fileTarget = { path: toStr(t), append: !!r.append };
        }
        if (r.stream === "*") this.errMode = "null";
      } else if (t === null) this.suppress.add(r.stream);
    }
    try {
      this.runCommand(st, sc, input, outSink);
      if (fileTarget && captured) this.vfs.write(fileTarget.path, itemsToText(captured) + "\n", fileTarget.append);
    } finally {
      this.errMode = savedMode;
      this.errSink = savedErrSink;
      this.suppress = savedSup;
    }
  }

  resolveName(nm: string): string {
    let n = nm.toLowerCase();
    for (let i = 0; i < 5; i++) {
      const a = this.aliases.get(n) ?? ALIASES[n];
      if (!a) break;
      n = a.toLowerCase();
    }
    return n;
  }

  runCommand(st: any, sc: Scope, input: any[] | null, sink: Sink) {
    let nameV: any = st.name.t === "str" ? st.name.v : this.ev(st.name, sc);
    const raw = this.evalArgs(st.args, sc);
    this.cur = sc;
    if (nameV instanceof ScriptBlock) {
      const vals = raw.map((r) => (r.kind === "val" ? r.v : "-" + r.name));
      this.runSB(nameV, vals, { newScope: !st.dot, scope: sc, input }, sink);
      return;
    }
    if (nameV instanceof PSObj && nameV.has("__cmd")) nameV = nameV.get("__cmd");
    const nm = toStr(nameV);
    const ln = nm.toLowerCase();
    const fnKey = ln.replace(/^(global|script|local):/, "");
    const f = this.funcs.get(fnKey) ?? this.funcs.get(this.resolveName(fnKey));
    if (f) return this.callFunc(f, raw, input, sc, sink);
    const target = this.resolveName(ln);
    const def = CMDLETS.get(target);
    if (def) return this.runCmdlet(def, raw, input, sc, sink);
    return this.runExternal(st, nm, raw, input, sc, sink);
  }

  runCmdlet(def: any, raw: RawArg[], input: any[] | null, sc: Scope, sink: Sink) {
    const { named, extra } = this.bind(def.spec, raw, def.name);
    const ctx: Ctx = {
      ip: this, scope: sc, input, emit: sink, a: named, extra, name: def.name,
      has: (k) => named.has(k.toLowerCase()),
      get: (k, d) => (named.has(k.toLowerCase()) ? named.get(k.toLowerCase()) : d),
      sw: (k) => toBool(named.get(k.toLowerCase())),
      objs: (k) => (input !== null ? input : named.has(k.toLowerCase()) ? toArray(named.get(k.toLowerCase())) : []),
      err: (msg, type, tgt, id) => this.nonTerm(new PSErr(msg, type ?? "System.Management.Automation.RuntimeException", tgt ?? null, id ?? "RuntimeException", undefined, def.name), named.get("erroraction")),
    };
    def.fn(ctx);
  }

  runExternal(st: any, nm: string, raw: RawArg[], input: any[] | null, sc: Scope, sink: Sink) {
    const msg = `The term '${nm}' is not recognized as a name of a cmdlet, function, script file, or executable program.\nCheck the spelling of the name, or if a path was included, verify that the path is correct and try again.`;
    if (/[\\/]/.test(nm) || /\.ps1$/i.test(nm)) {
      const node = this.vfs.get(nm);
      if (node && !node.dir) {
        const body = new Parser(node.content).parseScript();
        const vals = raw.map((r) => (r.kind === "val" ? r.v : "-" + r.name));
        this.runSB(new ScriptBlock(body, node.content), vals, { newScope: !st.dot, scope: sc, input }, sink);
        return;
      }
      fail(msg, "System.Management.Automation.CommandNotFoundException", "CommandNotFoundException");
    }
    this.lastOk = false;
    throw new ThrowSig(new PSErr(msg, "System.Management.Automation.CommandNotFoundException", nm, "CommandNotFoundException", undefined, nm));
  }

  // ------------- 参数绑定 -------------
  matchParam(spec: PEntry[], name: string): PEntry | null {
    const l = name.toLowerCase();
    const exact = spec.find((p) => p.name.toLowerCase() === l || p.aliases.some((a) => a.toLowerCase() === l));
    if (exact) return exact;
    const cands = spec.filter((p) => p.name.toLowerCase().startsWith(l) || p.aliases.some((a) => a.toLowerCase().startsWith(l)));
    if (cands.length === 1) return cands[0];
    if (cands.length > 1)
      throw new ThrowSig(new PSErr(`Parameter cannot be processed because the parameter name '${name}' is ambiguous. Possible matches include: ${cands.map((c) => "-" + c.name).join(" ")}.`, "System.Management.Automation.ParameterBindingException", null, "AmbiguousParameter"));
    return null;
  }

  bind(spec: PEntry[], raw: RawArg[], cmdName: string): { named: Map<string, any>; extra: any[] } {
    const named = new Map<string, any>();
    const vals: any[] = [];
    const bad = (msg: string, id: string): never => {
      throw new ThrowSig(new PSErr(msg, "System.Management.Automation.ParameterBindingException", null, id, undefined, cmdName));
    };
    for (let i = 0; i < raw.length; i++) {
      const it = raw[i];
      if (it.kind === "val") { vals.push(it.v); continue; }
      const p = this.matchParam(spec, it.name);
      if (!p) {
        const c = COMMON[it.name.toLowerCase()];
        if (c) {
          if (c[1]) named.set(c[0], it.hasValue ? toBool(it.value) : true);
          else if (it.hasValue) named.set(c[0], it.value);
          else { const nx = raw[++i]; if (nx && nx.kind === "val") named.set(c[0], nx.v); }
          continue;
        }
        bad(`A parameter cannot be found that matches parameter name '${it.name}'.`, "NamedParameterNotFound");
        continue;
      }
      const key = p.name.toLowerCase();
      if (p.isSwitch) named.set(key, it.hasValue ? toBool(it.value) : true);
      else if (it.hasValue) named.set(key, it.value);
      else {
        const nx = raw[i + 1];
        if (!nx || nx.kind === "param") bad(`Missing an argument for parameter '${p.name}'. Specify a parameter of type 'System.Object' and try again.`, "MissingArgument");
        else { named.set(key, nx.v); i++; }
      }
    }
    const extra: any[] = [];
    const positional = spec.filter((p) => p.pos >= 0 && !named.has(p.name.toLowerCase())).sort((a, b) => a.pos - b.pos);
    let vi = 0;
    for (const p of positional) {
      if (vi >= vals.length) break;
      if (p.rest) { named.set(p.name.toLowerCase(), vals.slice(vi)); vi = vals.length; break; }
      named.set(p.name.toLowerCase(), vals[vi++]);
    }
    while (vi < vals.length) extra.push(vals[vi++]);
    return { named, extra };
  }

  // ------------- 函数调用 -------------
  funcSpec(params: any[]): PEntry[] {
    let pos = 0;
    return params.map((p) => ({
      name: p.name, aliases: [], pos: p.isSwitch ? -1 : p.pos ?? pos++, isSwitch: p.isSwitch, rest: false,
      type: p.type, def: p.def, mandatory: p.mandatory, pipe: p.pipe, validateSet: p.validateSet,
    }));
  }

  bindFunc(params: any[] | null, raw: RawArg[], scope: Scope, fname: string, itemForPipe?: { has: boolean; v: any }) {
    if (!params) {
      const args: any[] = [];
      for (const r of raw) {
        if (r.kind === "val") args.push(r.v);
        else { args.push("-" + r.name); if (r.hasValue) args.push(r.value); }
      }
      scope.vars.set("args", args);
      return;
    }
    const spec = this.funcSpec(params);
    const { named, extra } = this.bind(spec, raw, fname);
    scope.vars.set("args", extra);
    for (const p of spec) {
      const key = p.name.toLowerCase();
      let v: any;
      if (named.has(key)) {
        v = named.get(key);
        if (p.type && (isKnownType(p.type) || p.isSwitch)) v = castTo(p.type, v);
        if (p.validateSet && !p.validateSet.some((x) => x.toLowerCase() === toStr(v).toLowerCase()))
          throw new ThrowSig(new PSErr(`Cannot validate argument on parameter '${p.name}'. The argument "${toStr(v)}" does not belong to the set "${p.validateSet.join(",")}" specified by the ValidateSet attribute. Supply an argument that is in the set and then try the command again.`, "System.Management.Automation.ParameterBindingException", null, "ParameterArgumentValidationError", undefined, fname));
      } else if (itemForPipe?.has && p.pipe) {
        v = itemForPipe.v;
        if (p.type && isKnownType(p.type)) v = castTo(p.type, v);
      } else if (p.def) {
        v = this.evalStmt(p.def, scope);
        if (p.type && isKnownType(p.type)) v = castTo(p.type, v);
      } else if (p.mandatory && !p.pipe) {
        throw new ThrowSig(new PSErr(`Cannot process command because of one or more missing mandatory parameters: ${p.name}.`, "System.Management.Automation.ParameterBindingException", null, "MissingMandatoryParameter", undefined, fname));
      } else v = p.isSwitch ? false : p.pipe ? null : typeDefault(p.type);
      scope.vars.set(key, v);
    }
  }

  callFunc(f: any, raw: RawArg[], input: any[] | null, sc: Scope, sink: Sink) {
    this.runFuncBody(f.body, f.params, f.name, raw, input, sc, sink, undefined);
  }

  runFuncBody(body: any, params: any[] | null, fname: string, raw: RawArg[], input: any[] | null, sc: Scope, sink: Sink, thisObj: any, ret?: { v: any }) {
    if (++this.depth > 1500) { this.depth = 0; fail("The script failed due to call depth overflow.", "System.Management.Automation.ScriptCallDepthException", "CallDepthOverflow"); }
    const scope = new Scope(sc);
    if (thisObj !== undefined) scope.vars.set("this", thisObj);
    const saved = this.cur;
    try {
      this.cur = scope;
      const pipeBound = body.process && params && params.some((p: any) => p.pipe);
      if (!pipeBound) this.bindFunc(params, raw, scope, fname);
      else this.bindFunc(params.map((p: any) => ({ ...p, mandatory: false })), raw, scope, fname);
      this.runBody(body, scope, sink, input, params, raw, fname, !!pipeBound);
    } catch (e) {
      if (e instanceof ReturnSig) {
        if (ret) ret.v = e.value;
        else emitValue(sink, e.value);
      } else throw e;
    } finally {
      this.cur = saved;
      this.depth--;
    }
  }

  runBody(body: any, scope: Scope, sink: Sink, input: any[] | null, params?: any[] | null, raw?: RawArg[], fname?: string, pipeBound?: boolean) {
    if (body.begin || body.process || body.end) {
      if (body.begin) this.exec(body.begin, scope, sink);
      if (body.process) {
        const itemsIn = input === null ? [undefined] : input;
        for (const it of itemsIn) {
          const has = input !== null;
          if (has) this.items.push(it);
          try {
            if (pipeBound && has) this.bindFunc(params!, raw!, scope, fname!, { has: true, v: it });
            this.exec(body.process, scope, sink);
          } catch (e) {
            if (!(e instanceof ReturnSig)) throw e;
            emitValue(sink, e.value);
          } finally {
            if (has) this.items.pop();
          }
        }
      }
      if (body.end) this.exec(body.end, scope, sink);
    } else {
      if (input !== null) scope.vars.set("input", input);
      this.execStmts(body.stmts, scope, sink);
    }
  }

  runSB(sb: ScriptBlock, args: any[], o: any, sink: Sink) {
    const saved = this.cur;
    const base: Scope = o.scope ?? (sb as any).closure ?? this.cur;
    const scope = o.newScope === false ? base : new Scope(base);
    if (o.thisObj !== undefined) scope.vars.set("this", o.thisObj);
    const body = sb.body;
    let pushed = false;
    if (o.hasItem) { this.items.push(o.item); pushed = true; }
    if (++this.depth > 1500) { this.depth = 0; fail("The script failed due to call depth overflow.", "System.Management.Automation.ScriptCallDepthException", "CallDepthOverflow"); }
    try {
      this.cur = scope;
      if (body.params) this.bindFunc(body.params, args.map((v) => ({ kind: "val", v }) as RawArg), scope, "scriptblock");
      else if (o.newScope !== false) scope.vars.set("args", args);
      this.runBody(body, scope, sink, o.input ?? null);
    } catch (e) {
      if (e instanceof ReturnSig) emitValue(sink, e.value);
      else throw e;
    } finally {
      if (pushed) this.items.pop();
      this.cur = saved;
      this.depth--;
    }
  }

  invoke(sb: ScriptBlock, args: any[] = [], o: any = {}): any[] {
    const out: any[] = [];
    this.runSB(sb, args, o, (v) => out.push(v));
    return out;
  }
  callBlock(sb: ScriptBlock, item: any): any {
    const r = this.invoke(sb, [], { item, hasItem: true, newScope: false });
    return r.length === 0 ? null : r.length === 1 ? r[0] : r;
  }
  callBlockArgs(sb: ScriptBlock, args: any[], thisObj?: any): any {
    const r = this.invoke(sb, args, { newScope: true, thisObj });
    return r.length === 0 ? undefined : r.length === 1 ? r[0] : r;
  }
  /** 执行字符串代码（Invoke-Expression） */
  evalString(code: string, sc: Scope, sink: Sink) {
    let ast: any;
    try {
      ast = new Parser(code).parseScript();
    } catch (e: any) {
      if (e instanceof ParseError) fail(e.message, "System.Management.Automation.ParseException", "ParseException");
      throw e;
    }
    this.execStmts(ast.stmts, sc, sink);
  }

  // ------------- 表达式 -------------
  typeNameOf(n: any): string {
    return n.t === "type" ? n.name : toStr(this.ev(n, this.cur));
  }

  ev(n: any, sc: Scope): any {
    switch (n.t) {
      case "num": case "str": return n.v;
      case "var": return this.getVar(n, sc);
      case "istr": return this.evIstr(n, sc);
      case "arr": return this.evArr(n, sc);
      case "sub": return this.evSub(n, sc);
      case "hash": return this.evHash(n, sc);
      case "sb": return new ScriptBlock(n.body, n.src);
      case "paren": return this.evalStmt(n.e, sc);
      case "arrlit": return this.evArrLit(n, sc);
      case "splat": return this.getVar({ name: n.name }, sc);
      case "type": return new PSType(n.name);
      case "un": return this.evUnary(n, sc);
      case "bin2": return arith(n.op, this.ev(n.l, sc), this.ev(n.r, sc));
      case "fmt": return this.evFmt(n, sc);
      case "logic": return this.evLogic(n, sc);
      case "tern": return toBool(this.ev(n.c, sc)) ? this.ev(n.a, sc) : this.ev(n.b, sc);
      case "coalesce": return this.evCoalesce(n, sc);
      case "range": return this.evRange(n, sc);
      case "bin": return this.evBin(n, sc);
      case "member": return this.evMember(n, sc);
      case "mcall": return this.evMcall(n, sc);
      case "index": return this.getIndex(this.ev(n.obj, sc), this.ev(n.idx, sc));
      case "cast": return this.evCast(n, sc);
      case "assign": return this.evAssign(n, sc);
    }
    return this.evalStmt(n, sc);
  }
  evIstr(n: any, sc: Scope): string {
    let s = "";
    for (const p of n.parts) s += typeof p === "string" ? p : toStr(this.ev(p, sc), this.ofs());
    return s;
  }
  evArr(n: any, sc: Scope): any[] {
    const out: any[] = [];
    this.execStmts(n.stmts, sc, (v) => out.push(v));
    return out;
  }
  evSub(n: any, sc: Scope): any {
    const out: any[] = [];
    this.execStmts(n.stmts, sc, (v) => out.push(v));
    return out.length === 0 ? null : out.length === 1 ? out[0] : out;
  }
  evHash(n: any, sc: Scope): PSHash {
    const h = new PSHash();
    for (const [k, v] of n.pairs) h.set(this.ev(k, sc), this.evalStmt(v, sc));
    return h;
  }
  evArrLit(n: any, sc: Scope): any[] {
    return n.items.map((x: any) => this.ev(x, sc));
  }
  evFmt(n: any, sc: Scope): string {
    const r = this.ev(n.r, sc);
    return formatString(toStr(this.ev(n.l, sc)), Array.isArray(r) ? r : [r]);
  }
  evLogic(n: any, sc: Scope): boolean {
    const l = toBool(this.ev(n.l, sc));
    if (n.op === "and") return l ? toBool(this.ev(n.r, sc)) : false;
    if (n.op === "or") return l ? true : toBool(this.ev(n.r, sc));
    return l !== toBool(this.ev(n.r, sc));
  }
  evCoalesce(n: any, sc: Scope): any {
    const l = this.ev(n.l, sc);
    return l !== null && l !== undefined ? l : this.ev(n.r, sc);
  }
  evRange(n: any, sc: Scope): any[] {
    const l = this.ev(n.l, sc), r = this.ev(n.r, sc);
    if (typeof l === "string" && typeof r === "string" && l.length === 1 && r.length === 1 && isNaN(Number(l))) {
      const a = l.charCodeAt(0), b = r.charCodeAt(0);
      const out: string[] = [];
      if (a <= b) for (let i = a; i <= b; i++) out.push(String.fromCharCode(i));
      else for (let i = a; i >= b; i--) out.push(String.fromCharCode(i));
      return out;
    }
    const a = Math.trunc(toNum(l)), b = Math.trunc(toNum(r));
    if (Math.abs(b - a) > 50_000_000) fail("The range is too large.");
    const out: number[] = [];
    if (a <= b) for (let i = a; i <= b; i++) out.push(i);
    else for (let i = a; i >= b; i--) out.push(i);
    return out;
  }

  ofs(): string {
    const v = this.global.vars.get("ofs");
    return typeof v === "string" ? v : " ";
  }

  evCast(n: any, sc: Scope): any {
    const tn: string = n.type;
    const ltn = tn.toLowerCase();
    if (ltn === "ref") {
      const t = n.e;
      return new Ref(() => this.ev(t, sc), (v) => this.setTarget(t, v, sc));
    }
    const v = this.ev(n.e, sc);
    if (this.classes.has(ltn)) {
      if (v instanceof PSHash) {
        const o = this.instantiate(tn, []);
        for (const [k, x] of v.entries()) (o as PSObj).set(toStr(k), x);
        return o;
      }
      return v;
    }
    if (this.enums.has(ltn)) {
      const e = this.enums.get(ltn);
      if (typeof v === "string") { const x = e.vals.get(v.toLowerCase()); if (x) return x; fail(`Cannot convert value "${v}" to type "${e.name}". Error: "Unable to match the identifier name ${v} to a valid enumerator name."`); }
      for (const o of e.vals.values()) if (o.get("value__") === v) return o;
      return v;
    }
    const base = M.normType(tn);
    if (/^(collections\.)?(generic\.)?(arraylist|list|stack|queue|hashset)$/.test(base) || /^collections\.generic\.(list|hashset|queue|stack)/.test(base)) return M.construct(this, tn, [v]);
    if (/^collections\.generic\.dictionary|^hashtable$/.test(base) && v instanceof PSHash) return v;
    return castTo(tn, v);
  }

  evUnary(n: any, sc: Scope): any {
    switch (n.op) {
      case "neg": { const v = this.ev(n.e, sc); return v instanceof TimeSpan ? new TimeSpan(-v.ms) : -toNum(v); }
      case "pos": return toNum(this.ev(n.e, sc));
      case "not": return !toBool(this.ev(n.e, sc));
      case "bnot": return ~toNum(this.ev(n.e, sc));
      case "join": return toArray(this.ev(n.e, sc)).map((x) => toStr(x)).join("");
      case "split": return toStr(this.ev(n.e, sc)).split(/\s+/).filter((x) => x !== "");
      case "pre++": case "pre--": case "post++": case "post--": {
        const old = this.ev(n.e, sc);
        const nv = toNum(old) + (n.op.endsWith("++") ? 1 : -1);
        this.setTarget(n.e, nv, sc);
        return n.op.startsWith("pre") ? nv : old === null ? 0 : old;
      }
    }
    fail("Unknown unary operator " + n.op);
  }

  scalarCmp(op: string, l: any, r: any, cs: boolean, sc: Scope): boolean {
    switch (op) {
      case "eq": return psEq(l, r, cs);
      case "ne": return !psEq(l, r, cs);
      case "gt": return psCmp(l, r, cs) > 0;
      case "ge": return psCmp(l, r, cs) >= 0;
      case "lt": return psCmp(l, r, cs) < 0;
      case "le": return psCmp(l, r, cs) <= 0;
      case "like": return wildcardToRegExp(toStr(r), cs).test(toStr(l));
      case "notlike": return !wildcardToRegExp(toStr(r), cs).test(toStr(l));
      case "match": case "notmatch": {
        const re = toRegExp(r, cs);
        re.lastIndex = 0;
        const m = re.exec(toStr(l));
        if (op === "match" && m) {
          const h = new PSHash();
          m.forEach((x, i) => { if (x !== undefined) h.set(i, x); });
          if (m.groups) for (const k of Object.keys(m.groups)) h.set(k, m.groups[k]);
          sc.vars.set("matches", h);
        }
        return op === "match" ? !!m : !m;
      }
    }
    return false;
  }

  evBin(n: any, sc: Scope): any {
    const op: string = n.op;
    if (op === "is" || op === "isnot" || op === "as") {
      const l = this.ev(n.l, sc);
      const tn = n.r.t === "type" ? n.r.name : toStr(this.ev(n.r, sc));
      if (op === "as") { try { return castTo(tn, l); } catch { return null; } }
      let r = typeIs(l, tn);
      if (!r && l instanceof PSObj) r = M.normType(l.typeName) === M.normType(tn) || l.typeName.toLowerCase() === tn.toLowerCase();
      return op === "is" ? r : !r;
    }
    const l = this.ev(n.l, sc);
    const r = this.ev(n.r, sc);
    const cs = !!n.cs;
    switch (op) {
      case "eq": case "ne": case "gt": case "ge": case "lt": case "le": case "like": case "notlike": case "match": case "notmatch":
        if (Array.isArray(l)) return l.filter((x) => this.scalarCmp(op, x, r, cs, sc));
        return this.scalarCmp(op, l, r, cs, sc);
      case "contains": return toArray(l).some((x) => psEq(x, r, cs));
      case "notcontains": return !toArray(l).some((x) => psEq(x, r, cs));
      case "in": return toArray(r).some((x) => psEq(l, x, cs));
      case "notin": return !toArray(r).some((x) => psEq(l, x, cs));
      case "replace": {
        const pr = Array.isArray(r) ? r : [r, ""];
        const re = toRegExp(pr[0], cs);
        const rep = toStr(pr[1]).replace(/\$\{(\w+)\}/g, "$<$1>").replace(/\$0/g, "$&");
        const doIt = (s: any): string => {
          re.lastIndex = 0;
          if (pr[1] instanceof ScriptBlock) {
            const sb = pr[1];
            return toStr(s).replace(re, (...a: any[]) => toStr(this.callBlock(sb, M.newMatch(a.slice(0, -2) as any, ""))));
          }
          return toStr(s).replace(re, rep);
        };
        return Array.isArray(l) ? l.map(doIt) : doIt(l);
      }
      case "split": {
        const pat = Array.isArray(r) ? r[0] : r;
        const max = Array.isArray(r) && r.length > 1 ? toNum(r[1]) : 0;
        const one = (v: any) => {
          const s = toStr(v);
          const simple = Array.isArray(r) && r.length > 2 && /simplematch/i.test(toStr(r[2]));
          const re = simple ? new RegExp(toStr(pat).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), cs ? "g" : "gi") : toRegExp(pat, cs);
          if (pat instanceof ScriptBlock) { const out: string[] = []; let cur = ""; for (const c of s) { if (toBool(this.callBlock(pat, c))) { out.push(cur); cur = ""; } else cur += c; } out.push(cur); return out; }
          if (max > 0) {
            const out: string[] = [];
            let last = 0;
            re.lastIndex = 0;
            let m: RegExpExecArray | null;
            while (out.length < max - 1 && (m = re.exec(s))) {
              if (m[0] === "") { re.lastIndex++; continue; }
              out.push(s.slice(last, m.index));
              last = m.index + m[0].length;
            }
            out.push(s.slice(last));
            return out;
          }
          return s.split(new RegExp(re.source, re.flags.replace("g", "")));
        };
        return Array.isArray(l) ? l.flatMap(one) : one(l);
      }
      case "join": return toArray(l).map((x) => toStr(x)).join(toStr(r));
      case "band": return toNum(l) & toNum(r);
      case "bor": return toNum(l) | toNum(r);
      case "bxor": return toNum(l) ^ toNum(r);
      case "shl": return toNum(l) << toNum(r);
      case "shr": return toNum(l) >> toNum(r);
    }
    fail("Unknown operator -" + op);
  }

  getIndex(obj: any, idx: any): any {
    if (obj === null || obj === undefined) fail("Cannot index into a null array.", "System.Management.Automation.RuntimeException", "NullArray");
    if (Array.isArray(idx)) return idx.map((i) => this.getIndex(obj, i));
    if (Array.isArray(obj)) {
      let i = toNum(idx);
      if (i < 0) i += obj.length;
      const v = obj[i];
      return v === undefined ? null : v;
    }
    if (typeof obj === "string") {
      let i = toNum(idx);
      if (i < 0) i += obj.length;
      return i >= 0 && i < obj.length ? obj[i] : null;
    }
    if (obj instanceof PSHash || obj instanceof PSObj) return obj.get(idx);
    if (obj instanceof Date || typeof obj === "number") fail(`Unable to index into an object of type "${M.psTypeName(obj)}".`, "System.Management.Automation.RuntimeException", "CannotIndex");
    return null;
  }

  evMember(n: any, sc: Scope): any {
    const name = typeof n.name === "string" ? n.name : toStr(this.ev(n.name, sc));
    if (n.isStatic) {
      const tn = n.obj.t === "type" ? n.obj.name : (this.ev(n.obj, sc) as PSType).name;
      this.cur = sc;
      return M.staticMember(this, tn, name, undefined);
    }
    const obj = this.ev(n.obj, sc);
    this.cur = sc;
    const v = M.getMember(this, obj, name);
    if (v === null || v === undefined) {
      const ln = name.toLowerCase();
      if (obj === null || obj === undefined) return ln === "count" || ln === "length" ? 0 : null;
      if ((ln === "count" || ln === "length") && !(obj instanceof PSHash && false) && !(typeof obj === "string")) return obj instanceof PSObj && obj.has(name) ? v : 1;
      return v ?? null;
    }
    return v;
  }

  evMcall(n: any, sc: Scope): any {
    const name = typeof n.name === "string" ? n.name : toStr(this.ev(n.name, sc));
    const args = n.args.map((a: any) => this.ev(a, sc));
    this.cur = sc;
    if (n.isStatic) {
      const tn = n.obj.t === "type" ? n.obj.name : (this.ev(n.obj, sc) as PSType).name;
      return M.staticMember(this, tn, name, args);
    }
    const obj = this.ev(n.obj, sc);
    if (obj instanceof ScriptBlock && name.toLowerCase() === "getnewclosure") return this.makeClosure(obj, sc);
    return M.callMethod(this, obj, name, args);
  }

  makeClosure(sb: ScriptBlock, sc: Scope): ScriptBlock {
    const snap = new Scope(this.global);
    let s: Scope | null = sc;
    const chain: Scope[] = [];
    while (s && s !== this.global) { chain.unshift(s); s = s.parent; }
    for (const c of chain) for (const [k, v] of c.vars) snap.vars.set(k, v);
    const nb = new ScriptBlock(sb.body, sb.src);
    (nb as any).closure = snap;
    return nb;
  }

  // ------------- 赋值 -------------
  evAssign(n: any, sc: Scope): any {
    let v = this.evalStmt(n.value, sc);
    if (n.op) {
      const cur = this.ev(n.target, sc);
      if (n.op === "??") {
        if (cur !== null && cur !== undefined) return cur;
      } else v = arith(n.op, cur, v);
    }
    this.setTarget(n.target, v, sc);
    return v;
  }

  setTarget(t: any, v: any, sc: Scope): void {
    switch (t.t) {
      case "var": return this.setVar(t, v, sc);
      case "member": {
        const name = typeof t.name === "string" ? t.name : toStr(this.ev(t.name, sc));
        if (t.isStatic) {
          const tn = t.obj.t === "type" ? t.obj.name : "";
          this.setClassStatic(tn, name, v);
          return;
        }
        return M.setMember(this, this.ev(t.obj, sc), name, v);
      }
      case "index": {
        const obj = this.ev(t.obj, sc);
        const idx = this.ev(t.idx, sc);
        if (obj === null || obj === undefined) fail("Cannot index into a null array.", "System.Management.Automation.RuntimeException", "NullArray");
        if (Array.isArray(obj)) {
          let i = toNum(idx);
          if (i < 0) i += obj.length;
          if (i < 0 || i >= obj.length) fail("Index was outside the bounds of the array.", "System.IndexOutOfRangeException", "IndexOutOfRange");
          obj[i] = v;
          return;
        }
        if (obj instanceof PSHash || obj instanceof PSObj) { obj.set(idx, v); return; }
        fail(`Unable to index into an object of type "${M.psTypeName(obj)}".`);
        return;
      }
      case "cast": return this.setTarget(t.e, castTo(t.type, v), sc);
      case "arrlit": {
        const vals = toArray(v);
        t.items.forEach((it: any, i: number) => {
          const val = i === t.items.length - 1 && vals.length > t.items.length ? vals.slice(i) : vals[i] ?? null;
          this.setTarget(it, val, sc);
        });
        return;
      }
    }
    fail("Invalid assignment target.");
  }

  // ------------- 类 -------------
  defineClass(n: any, sc: Scope) {
    const def: any = { name: n.name, base: n.base, props: [], methods: [], ctors: [], statics: new Map<string, any>() };
    for (const m of n.members) {
      if (m.kind === "prop") {
        def.props.push(m);
        if (m.isStatic) def.statics.set(m.name.toLowerCase(), m.def ? this.evalStmt(m.def, sc) : typeDefault(m.type));
      } else if (m.kind === "method") def.methods.push(m);
      else if (m.kind === "ctor") def.ctors.push(m);
    }
    this.classes.set(n.name.toLowerCase(), def);
  }

  classChain(name: string): any[] {
    const chain: any[] = [];
    let c = this.classes.get(name.toLowerCase());
    while (c) {
      chain.unshift(c);
      c = c.base ? this.classes.get(String(c.base).toLowerCase()) : null;
    }
    return chain;
  }

  instantiate(tn: string, args: any[]): any {
    const chain = this.classChain(tn);
    if (!chain.length) return NOT_FOUND;
    const obj = new PSObj(chain[chain.length - 1].name);
    const sc = new Scope(this.global);
    for (const c of chain)
      for (const p of c.props)
        if (!p.isStatic) obj.set(p.name, p.def ? this.evalStmt(p.def, sc) : typeDefault(p.type));
    const runCtor = (ci: number, a: any[]) => {
      const c = chain[ci];
      const ctor = c.ctors.find((x: any) => (x.body.params?.length ?? 0) === a.length) ?? (a.length === 0 ? null : null);
      if (!ctor) {
        if (a.length && !c.ctors.length && ci > 0) return runCtor(ci - 1, a);
        if (a.length) fail(`Cannot find an overload for "new" and the argument count: "${a.length}".`, "System.Management.Automation.MethodException", "MethodCountCouldNotFindBest");
        if (ci > 0) runCtor(ci - 1, []);
        return;
      }
      if (ci > 0) {
        if (ctor.baseArgs) {
          const tmp = new Scope(this.global);
          this.bindFunc(ctor.body.params, a.map((v) => ({ kind: "val", v }) as RawArg), tmp, c.name);
          runCtor(ci - 1, ctor.baseArgs.map((x: any) => this.ev(x, tmp)));
        } else runCtor(ci - 1, []);
      }
      this.runFuncBody(ctor.body, ctor.body.params, c.name, a.map((v) => ({ kind: "val", v }) as RawArg), null, this.global, () => {}, obj);
    };
    runCtor(chain.length - 1, args);
    return obj;
  }

  callClassMethod(obj: PSObj, name: string, args: any[]): any {
    const chain = this.classChain(obj.typeName);
    if (!chain.length) return NOT_FOUND;
    const ln = name.toLowerCase();
    for (let i = chain.length - 1; i >= 0; i--) {
      const ms = chain[i].methods.filter((m: any) => m.name.toLowerCase() === ln && !m.isStatic);
      const m = ms.find((x: any) => (x.body.params?.length ?? 0) === args.length);
      if (m) return { value: this.runMethod(m, args, obj) };
    }
    return NOT_FOUND;
  }

  runMethod(m: any, args: any[], thisObj: any): any {
    return this.runMethodReturn(m, args, thisObj);
  }

  classStaticMember(tn: string, name: string, args: any[] | undefined): any {
    const ltn = M.normType(tn.replace(/^\[|\]$/g, ""));
    const en = this.enums.get(ltn);
    if (en && args === undefined) {
      const v = en.vals.get(name.toLowerCase());
      if (v) return { value: v };
    }
    const chain = this.classChain(ltn);
    if (!chain.length) return NOT_FOUND;
    const ln = name.toLowerCase();
    if (args === undefined) {
      for (let i = chain.length - 1; i >= 0; i--) if (chain[i].statics.has(ln)) return { value: chain[i].statics.get(ln) };
      return NOT_FOUND;
    }
    if (ln === "new") return { value: this.instantiate(tn, args) };
    for (let i = chain.length - 1; i >= 0; i--) {
      const m = chain[i].methods.find((x: any) => x.name.toLowerCase() === ln && x.isStatic && (x.body.params?.length ?? 0) === args.length);
      if (m) return { value: this.runStaticMethod(m, args) };
    }
    return NOT_FOUND;
  }
  runStaticMethod(m: any, args: any[]): any {
    return this.runMethodReturn(m, args, undefined);
  }
  private runMethodReturn(m: any, args: any[], thisObj: any): any {
    const ret = { v: undefined as any };
    this.runFuncBody(m.body, m.body.params, m.name, args.map((v) => ({ kind: "val", v }) as RawArg), null, this.global, () => {}, thisObj, ret);
    return ret.v !== undefined && m.type && isKnownType(m.type) && m.type.toLowerCase() !== "void" ? castTo(m.type, ret.v) : ret.v;
  }
  setClassStatic(tn: string, name: string, v: any) {
    for (const c of this.classChain(M.normType(tn))) if (c.statics.has(name.toLowerCase())) { c.statics.set(name.toLowerCase(), v); return; }
  }
}

export { roundEven };
