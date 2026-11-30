/* 内置 cmdlet 库 */
import {
  PSHash, PSObj, ScriptBlock, PSErr, ThrowSig, TimeSpan, FormatOut, Ref, Stopwatch, Rng,
  fail, toStr, toNum, toBool, toArray, psEq, psCmp, wildcardToRegExp, toRegExp, castTo, formatDate, formatTimeSpan, typeName, numStr,
} from "./runtime";
import { compileSpec, CmdDef, Ctx } from "./core";
import * as M from "./members";
import { formatTable, formatList, itemsToText, propNames, isObjLike, cellStr } from "./format";
import { VNode } from "./vfs";

export const CMDLETS = new Map<string, CmdDef>();
function def(name: string, spec: string, fn: (c: Ctx) => void) {
  CMDLETS.set(name.toLowerCase(), { name, spec: compileSpec(spec), fn });
}

export const ALIASES: Record<string, string> = {
  ls: "get-childitem", dir: "get-childitem", gci: "get-childitem", cat: "get-content", gc: "get-content", type: "get-content",
  echo: "write-output", write: "write-output", cd: "set-location", chdir: "set-location", sl: "set-location", pwd: "get-location", gl: "get-location",
  sleep: "start-sleep", "%": "foreach-object", foreach: "foreach-object", "?": "where-object", where: "where-object", select: "select-object",
  sort: "sort-object", group: "group-object", measure: "measure-object", iex: "invoke-expression", icm: "invoke-command", ft: "format-table",
  fl: "format-list", fw: "format-wide", gm: "get-member", sc: "set-content", ac: "add-content", clc: "clear-content", rm: "remove-item",
  del: "remove-item", erase: "remove-item", rmdir: "remove-item", ri: "remove-item", cp: "copy-item", copy: "copy-item", cpi: "copy-item",
  mv: "move-item", move: "move-item", mi: "move-item", ren: "rename-item", rni: "rename-item", md: "mkdir", ni: "new-item", cls: "clear-host",
  clear: "clear-host", man: "get-help", help: "get-help", h: "get-history", history: "get-history", kill: "stop-process", ps: "get-process",
  gps: "get-process", spps: "stop-process", gsv: "get-service", gv: "get-variable", sv: "set-variable", set: "set-variable", rv: "remove-variable",
  nv: "new-variable", gal: "get-alias", sal: "set-alias", nal: "new-alias", gcm: "get-command", gi: "get-item", iwr: "invoke-webrequest",
  curl: "invoke-webrequest", wget: "invoke-webrequest", irm: "invoke-restmethod", oh: "out-host", tee: "tee-object", sls: "select-string",
  epcsv: "export-csv", ipcsv: "import-csv", rvpa: "resolve-path", popd: "pop-location", pushd: "push-location", start: "start-process",
  saps: "start-process", compare: "compare-object", diff: "compare-object", gjb: "get-job", sajb: "start-job", rcjb: "receive-job",
  wjb: "wait-job", rjb: "remove-job", gu: "get-unique", powershell: "pwsh", gdr: "get-psdrive", gcb: "get-clipboard", scb: "set-clipboard",
  ac2: "add-content", clv: "clear-variable", epal: "export-alias", "cvpa": "convert-path", ise: "pwsh",
};

// ---------------- 通用辅助 ----------------
const mkObj = (tn: string, props: Record<string, any>) => {
  const o = new PSObj(tn);
  for (const k of Object.keys(props)) o.set(k, props[k]);
  return o;
};
const pget = (c: Ctx, x: any, n: string) => M.getMember(c.ip, x, n);

function guard(c: Ctx, fn: () => void) {
  try {
    fn();
  } catch (e) {
    if (e instanceof ThrowSig && /IO|ItemNotFound|UnauthorizedAccess|InvalidOperation/.test(e.rec.typeName)) c.err(e.rec.message, e.rec.typeName, null, e.rec.id);
    else throw e;
  }
}

type PropSel = { name: string; get: (x: any) => any };
function resolveProps(c: Ctx, props: any[], sample: any): PropSel[] {
  const out: PropSel[] = [];
  for (const p of props.flatMap((x) => (Array.isArray(x) ? x : [x]))) {
    if (p instanceof PSHash) {
      const name = p.get("name") ?? p.get("n") ?? p.get("label") ?? p.get("l");
      const expr = p.get("expression") ?? p.get("e");
      const fs = p.get("formatstring") ?? p.get("f");
      out.push({
        name: toStr(name ?? (expr instanceof ScriptBlock ? expr.src : expr)),
        get: (x) => {
          const v = expr instanceof ScriptBlock ? c.ip.callBlock(expr, x) : pget(c, x, toStr(expr));
          return fs && typeof v === "number" ? M.staticMember(c.ip, "string", "Format", ["{0:" + toStr(fs) + "}", v]) : v;
        },
      });
    } else if (p instanceof ScriptBlock) out.push({ name: p.src.replace(/^\{\s*|\s*\}$/g, ""), get: (x) => c.ip.callBlock(p, x) });
    else {
      const s = toStr(p);
      if (s.includes("*")) {
        const re = wildcardToRegExp(s);
        const names = isObjLike(sample) ? propNames(sample) : [];
        for (const n of names) if (re.test(n)) out.push({ name: n, get: (x) => pget(c, x, n) });
      } else out.push({ name: s, get: (x) => pget(c, x, s) });
    }
  }
  return out;
}

function project(c: Ctx, items: any[], props: any[]): PSObj[] {
  const sel = resolveProps(c, props, items[0]);
  return items.map((it) => {
    const o = new PSObj();
    for (const s of sel) o.set(s.name, s.get(it));
    return o;
  });
}

function writeHost(c: Ctx, text: string, o: any = {}) {
  c.ip.out(text, o);
}

// ---------------- 输出 ----------------
def("Write-Host", "Object:0* Separator NoNewline:s ForegroundColor|fore BackgroundColor|back", (c) => {
  const objs = c.input !== null && !c.has("object") ? c.input : toArray(c.get("object", []));
  const sep = c.has("separator") ? toStr(c.get("separator")) : " ";
  const text = objs.flatMap((o) => (Array.isArray(o) ? o : [o])).map((o) => toStr(o)).join(sep);
  writeHost(c, text, { kind: "host", fg: c.has("foregroundcolor") ? toStr(c.get("foregroundcolor")) : undefined, bg: c.has("backgroundcolor") ? toStr(c.get("backgroundcolor")) : undefined, nonewline: c.sw("nonewline") });
});
def("Write-Output", "InputObject:0* NoEnumerate:s", (c) => {
  const objs = c.input !== null && !c.has("inputobject") ? c.input : toArray(c.get("inputobject", []));
  for (const o of objs) {
    if (c.sw("noenumerate")) c.emit(o);
    else if (Array.isArray(o)) o.forEach((x) => c.emit(x));
    else c.emit(o);
  }
});
def("Write-Error", "Message:0 Exception ErrorId Category TargetObject RecommendedAction CategoryActivity", (c) => {
  const ex = c.get("exception");
  const msg = c.has("message") ? toStr(c.get("message")) : ex instanceof PSObj ? toStr(ex.get("Message")) : ex instanceof PSErr ? ex.message : "";
  const rec = new PSErr(msg, "Microsoft.PowerShell.Commands.WriteErrorException", c.get("targetobject") ?? null, toStr(c.get("errorid", "Microsoft.PowerShell.Commands.WriteErrorException")), undefined, "Write-Error");
  c.ip.nonTerm(rec, c.get("erroraction"));
});
def("Write-Warning", "Message:0", (c) => {
  if (c.ip.suppress.has("3") || /^(silentlycontinue|ignore)$/i.test(toStr(c.get("warningaction", "")))) return;
  writeHost(c, "WARNING: " + toStr(c.get("message")), { kind: "warn" });
});
def("Write-Verbose", "Message:0", (c) => {
  if (c.sw("verbose") || /^continue$/i.test(toStr(c.ip.lookupVar("verbosepreference")))) writeHost(c, "VERBOSE: " + toStr(c.get("message")), { kind: "verbose" });
});
def("Write-Debug", "Message:0", (c) => {
  if (c.sw("debug") || /^continue$/i.test(toStr(c.ip.lookupVar("debugpreference")))) writeHost(c, "DEBUG: " + toStr(c.get("message")), { kind: "debug" });
});
def("Write-Information", "MessageData:0 Tags", (c) => {
  if (/^continue$/i.test(toStr(c.get("informationaction", c.ip.lookupVar("informationpreference"))))) writeHost(c, toStr(c.get("messagedata")), { kind: "info" });
});
def("Write-Progress", "Activity:0 Status:1 Id PercentComplete CurrentOperation Completed:s", () => {});
def("Out-Host", "InputObject:0 Paging:s", (c) => {
  for (const x of c.objs("inputobject")) c.ip.topSink(x);
  c.ip.flush();
});
def("Out-Default", "InputObject:0", (c) => {
  for (const x of c.objs("inputobject")) c.ip.topSink(x);
  c.ip.flush();
});
def("Out-Null", "InputObject:0", () => {});
def("Out-String", "InputObject:0 Stream:s Width", (c) => {
  const t = itemsToText(c.objs("inputobject").flatMap((x) => (Array.isArray(x) ? x : [x])));
  if (c.sw("stream")) t.split("\n").forEach((l) => c.emit(l));
  else c.emit(t + "\n");
});
def("Out-File", "FilePath|Path:0 Encoding:1 Append:s Force:s NoClobber:s Width InputObject", (c) => {
  const items = c.objs("inputobject");
  guard(c, () => c.ip.vfs.write(toStr(c.get("filepath")), itemsToText(items) + "\n", c.sw("append")));
});
def("Clear-Host", "", (c) => c.ip.host.clear());
def("Read-Host", "Prompt:0 AsSecureString:s MaskInput:s", (c) => {
  const prompt = c.has("prompt") ? toStr(c.get("prompt")) : "";
  const v = c.ip.readHost(prompt);
  writeHost(c, prompt + (prompt ? ": " : "") + (c.sw("assecurestring") || c.sw("maskinput") ? "" : v ?? ""), { kind: "host" });
  c.emit(v ?? "");
});

// ---------------- 格式化 ----------------
def("Format-Table", "Property:0* AutoSize:s Wrap:s HideTableHeaders:s GroupBy View Force:s", (c) => {
  const items = c.objs("inputobject").flatMap((x) => (Array.isArray(x) ? x : [x]));
  if (!items.length) return;
  let text: string;
  if (c.has("property")) {
    const rows = project(c, items, toArray(c.get("property")));
    text = formatTable(rows, propNames(rows[0]));
  } else text = formatTable(items);
  if (c.sw("hidetableheaders")) text = text.split("\n").filter((_, i) => i !== 1 && i !== 2).join("\n");
  c.emit(new FormatOut(text));
});
def("Format-List", "Property:0* Force:s GroupBy View", (c) => {
  const items = c.objs("inputobject").flatMap((x) => (Array.isArray(x) ? x : [x]));
  if (!items.length) return;
  if (c.has("property")) {
    const rows = project(c, items, toArray(c.get("property")));
    c.emit(new FormatOut(formatList(rows, rows[0] ? propNames(rows[0]) : [])));
  } else c.emit(new FormatOut(formatList(items, isObjLike(items[0]) ? propNames(items[0]) : undefined)));
});
def("Format-Wide", "Property:0 Column AutoSize:s", (c) => {
  const items = c.objs("inputobject").flatMap((x) => (Array.isArray(x) ? x : [x]));
  const names = items.map((x) => (c.has("property") ? toStr(pget(c, x, toStr(c.get("property")))) : isObjLike(x) ? toStr(pget(c, x, "Name")) : toStr(x)));
  const cols = c.has("column") ? toNum(c.get("column")) : 2;
  const w = Math.max(0, ...names.map((n) => n.length)) + 2;
  const lines: string[] = [];
  for (let i = 0; i < names.length; i += cols) lines.push(names.slice(i, i + cols).map((n) => n.padEnd(w)).join("").trimEnd());
  c.emit(new FormatOut("\n" + lines.join("\n") + "\n"));
});

// ---------------- 管道 ----------------
def("Select-Object", "Property:0* ExpandProperty First Last Skip SkipLast Unique:s Index InputObject Wait:s", (c) => {
  let items = c.input !== null ? c.input.slice() : toArray(c.get("inputobject", []));
  if (c.has("index")) { const idx = toArray(c.get("index")).map(toNum); items = idx.map((i) => items[i]).filter((x) => x !== undefined); }
  if (c.has("skip")) items = items.slice(toNum(c.get("skip")));
  if (c.has("skiplast")) items = items.slice(0, Math.max(0, items.length - toNum(c.get("skiplast"))));
  if (c.has("first")) items = items.slice(0, toNum(c.get("first")));
  if (c.has("last")) items = items.slice(Math.max(0, items.length - toNum(c.get("last"))));
  if (c.has("expandproperty")) {
    const p = toStr(c.get("expandproperty"));
    for (const it of items) {
      const v = pget(c, it, p);
      if (Array.isArray(v)) v.forEach((x) => c.emit(x));
      else c.emit(v);
    }
    return;
  }
  if (c.has("property") && items.length) {
    let rows: any[] = project(c, items, toArray(c.get("property")));
    if (c.sw("unique")) {
      const seen = new Set<string>();
      rows = rows.filter((r) => { const k = r.values().map(toStr).join("\u0001").toLowerCase(); if (seen.has(k)) return false; seen.add(k); return true; });
    }
    rows.forEach((r) => c.emit(r));
    return;
  }
  if (c.sw("unique")) {
    const seen = new Set<string>();
    items = items.filter((x) => { const k = toStr(x).toLowerCase(); if (seen.has(k)) return false; seen.add(k); return true; });
  }
  items.forEach((x) => c.emit(x));
});

def("Where-Object", "FilterScript:0 Property:1 Value:2 EQ:s CEQ:s NE:s CNE:s GT:s CGT:s GE:s CGE:s LT:s CLT:s LE:s CLE:s Like:s CLike:s NotLike:s CNotLike:s Match:s CMatch:s NotMatch:s CNotMatch:s Contains:s CContains:s NotContains:s CNotContains:s In:s CIn:s NotIn:s CNotIn:s Is:s IsNot:s InputObject", (c) => {
  const items = c.input ?? toArray(c.get("inputobject", []));
  const fs = c.get("filterscript");
  if (fs instanceof ScriptBlock) {
    for (const it of items) if (toBool(c.ip.callBlock(fs, it))) c.emit(it);
    return;
  }
  let prop = c.get("property");
  let val = c.get("value");
  if (fs !== undefined) {
    if (prop === undefined) prop = fs;
    else { val = c.has("value") ? val : prop; prop = fs; }
    if (!c.has("value") && c.has("property") && fs !== undefined && typeof c.get("property") !== "undefined" && c.get("property") !== fs) val = c.get("property");
  }
  const ops = ["eq", "ne", "gt", "ge", "lt", "le", "like", "notlike", "match", "notmatch", "contains", "notcontains", "in", "notin", "is", "isnot"];
  let op = "";
  let cs = false;
  for (const o of ops) {
    if (c.sw(o)) op = o;
    if (c.sw("c" + o)) { op = o; cs = true; }
  }
  const p = toStr(prop);
  for (const it of items) {
    const v = pget(c, it, p);
    let ok: boolean;
    if (!op) ok = c.has("value") || val !== undefined ? psEq(v, val) : toBool(v);
    else if (op === "contains") ok = toArray(v).some((x) => psEq(x, val, cs));
    else if (op === "notcontains") ok = !toArray(v).some((x) => psEq(x, val, cs));
    else if (op === "in") ok = toArray(val).some((x) => psEq(v, x, cs));
    else if (op === "notin") ok = !toArray(val).some((x) => psEq(v, x, cs));
    else if (op === "is" || op === "isnot") ok = (typeName(v).toLowerCase().includes(toStr(val).toLowerCase())) === (op === "is");
    else ok = c.ip.scalarCmp(op, v, val, cs, c.scope);
    if (ok) c.emit(it);
  }
});

def("ForEach-Object", "Process:0* Begin End MemberName InputObject Parallel ThrottleLimit TimeoutSeconds AsJob:s ArgumentList", (c) => {
  const items = c.input ?? toArray(c.get("inputobject", []));
  let begin = c.get("begin"), proc: any = c.get("process"), end = c.get("end");
  let procs = toArray(proc);
  if (c.has("parallel")) procs = [c.get("parallel")];
  else if (procs.length >= 2 && procs.every((x) => x instanceof ScriptBlock)) { begin = procs[0]; end = procs[2]; procs = [procs[1]]; }
  const sc = c.scope;
  const run = (sb: ScriptBlock, item?: any, has = false) => c.ip.runSB(sb, [], { scope: sc, newScope: false, item, hasItem: has }, c.emit);
  if (begin instanceof ScriptBlock) run(begin);
  const p = procs[0];
  const mn = c.has("membername") ? toStr(c.get("membername")) : typeof p === "string" ? p : null;
  for (const it of items) {
    if (mn !== null) {
      const args = toArray(c.get("argumentlist", []));
      const v = args.length || (p !== undefined && c.has("membername") && false) ? M.callMethod(c.ip, it, mn, args) : (() => { try { return pget(c, it, mn); } catch { return null; } })();
      if (Array.isArray(v)) v.forEach((x) => c.emit(x)); else if (v !== undefined) c.emit(v);
    } else if (p instanceof ScriptBlock) run(p, it, true);
  }
  if (end instanceof ScriptBlock) run(end);
});

function sortKeys(c: Ctx, props: any[] | null): { get: (x: any) => any; desc?: boolean }[] {
  if (!props) return [{ get: (x) => x }];
  const out: { get: (x: any) => any; desc?: boolean }[] = [];
  for (const p of props.flatMap((x) => (Array.isArray(x) ? x : [x]))) {
    if (p instanceof PSHash) {
      const e = p.get("expression") ?? p.get("e");
      const d = p.get("descending") ?? p.get("desc");
      const a = p.get("ascending");
      out.push({ get: (x) => (e instanceof ScriptBlock ? c.ip.callBlock(e, x) : pget(c, x, toStr(e))), desc: d !== null ? toBool(d) : a !== null ? !toBool(a) : undefined });
    } else if (p instanceof ScriptBlock) out.push({ get: (x) => c.ip.callBlock(p, x) });
    else out.push({ get: (x) => pget(c, x, toStr(p)) });
  }
  return out;
}

def("Sort-Object", "Property:0* Descending:s Unique:s CaseSensitive:s Top Bottom Stable:s InputObject", (c) => {
  let items = (c.input ?? toArray(c.get("inputobject", []))).slice();
  const keys = sortKeys(c, c.has("property") ? toArray(c.get("property")) : null);
  const cs = c.sw("casesensitive");
  const keyed = items.map((it) => ({ it, k: keys.map((k) => k.get(it)) }));
  keyed.sort((a, b) => {
    for (let i = 0; i < keys.length; i++) {
      const r = psCmp(a.k[i], b.k[i], cs);
      if (r !== 0) return (keys[i].desc ?? c.sw("descending")) ? -r : r;
    }
    return 0;
  });
  items = keyed.map((x) => x.it);
  if (c.sw("unique")) {
    const out: any[] = [];
    let lastK: any[] | null = null;
    for (const kx of keyed) {
      if (lastK && lastK.every((v, i) => psEq(v, kx.k[i], cs))) continue;
      lastK = kx.k;
      out.push(kx.it);
    }
    items = out;
  }
  if (c.has("top")) items = items.slice(0, toNum(c.get("top")));
  if (c.has("bottom")) items = items.slice(-toNum(c.get("bottom")));
  items.forEach((x) => c.emit(x));
});

def("Group-Object", "Property:0* NoElement:s AsHashTable:s AsString:s CaseSensitive:s InputObject", (c) => {
  const items = c.input ?? toArray(c.get("inputobject", []));
  const keys = c.has("property") ? sortKeys(c, toArray(c.get("property"))) : [{ get: (x: any) => x }];
  const groups = new Map<string, { name: any; items: any[] }>();
  for (const it of items) {
    const kv = keys.map((k) => k.get(it));
    const name = kv.length === 1 ? toStr(kv[0]) : kv.map(toStr).join(", ");
    const gk = c.sw("casesensitive") ? name : name.toLowerCase();
    if (!groups.has(gk)) groups.set(gk, { name: kv.length === 1 ? kv[0] : name, items: [] });
    groups.get(gk)!.items.push(it);
  }
  if (c.sw("ashashtable")) {
    const h = new PSHash();
    for (const g of groups.values()) h.set(c.sw("asstring") ? toStr(g.name) : g.name, g.items);
    c.emit(h);
    return;
  }
  for (const g of groups.values()) {
    const o = new PSObj("Microsoft.PowerShell.Commands.GroupInfo");
    o.set("Count", g.items.length);
    o.set("Name", toStr(g.name));
    if (!c.sw("noelement")) o.set("Group", g.items);
    c.emit(o);
  }
});

def("Measure-Object", "Property:0* Sum:s Average:s Minimum:s Maximum:s Line:s Word:s Character:s IgnoreWhiteSpace:s InputObject", (c) => {
  const items = c.input ?? toArray(c.get("inputobject", []));
  const o = new PSObj("Microsoft.PowerShell.Commands.GenericMeasureInfo");
  const prop = c.has("property") ? toStr(toArray(c.get("property"))[0]) : null;
  if (c.sw("line") || c.sw("word") || c.sw("character")) {
    const text = items.map((x) => toStr(x));
    const mo = new PSObj("Microsoft.PowerShell.Commands.TextMeasureInfo");
    mo.set("Lines", c.sw("line") ? text.length : null);
    mo.set("Words", c.sw("word") ? text.join(" ").split(/\s+/).filter(Boolean).length : null);
    mo.set("Characters", c.sw("character") ? text.join("").length : null);
    c.emit(mo);
    return;
  }
  const vals = items.map((x) => (prop ? pget(c, x, prop) : x)).filter((x) => x !== null && x !== undefined);
  o.set("Count", prop ? vals.length : items.length);
  const nums = c.sw("sum") || c.sw("average") ? vals.map((x) => toNum(x)) : [];
  o.set("Average", c.sw("average") ? (nums.length ? nums.reduce((a, b) => a + b, 0) / nums.length : null) : null);
  o.set("Sum", c.sw("sum") ? nums.reduce((a, b) => a + b, 0) : null);
  o.set("Maximum", c.sw("maximum") ? (vals.length ? vals.reduce((a, b) => (psCmp(a, b) >= 0 ? a : b)) : null) : null);
  o.set("Minimum", c.sw("minimum") ? (vals.length ? vals.reduce((a, b) => (psCmp(a, b) <= 0 ? a : b)) : null) : null);
  o.set("Property", prop);
  c.emit(o);
});

def("Measure-Command", "Expression:0 InputObject", (c) => {
  const sb = c.get("expression");
  const t0 = performance.now();
  if (sb instanceof ScriptBlock) c.ip.invoke(sb, [], { scope: c.scope, newScope: false });
  c.emit(new TimeSpan(performance.now() - t0));
});

def("Compare-Object", "ReferenceObject:0 DifferenceObject:1 Property IncludeEqual:s ExcludeDifferent:s", (c) => {
  const a = toArray(c.get("referenceobject")), b = toArray(c.get("differenceobject"));
  const key = (x: any) => (c.has("property") ? toStr(pget(c, x, toStr(toArray(c.get("property"))[0]))) : toStr(x)).toLowerCase();
  const kb = new Set(b.map(key)), ka = new Set(a.map(key));
  const mk = (x: any, s: string) => { const o = new PSObj(); o.set(c.has("property") ? toStr(toArray(c.get("property"))[0]) : "InputObject", c.has("property") ? pget(c, x, toStr(toArray(c.get("property"))[0])) : x); o.set("SideIndicator", s); return o; };
  if (c.sw("includeequal")) a.filter((x) => kb.has(key(x))).forEach((x) => c.emit(mk(x, "==")));
  if (!c.sw("excludedifferent")) {
    a.filter((x) => !kb.has(key(x))).forEach((x) => c.emit(mk(x, "<=")));
    b.filter((x) => !ka.has(key(x))).forEach((x) => c.emit(mk(x, "=>")));
  }
});

def("Tee-Object", "FilePath:0 Variable Append:s InputObject", (c) => {
  const items = c.objs("inputobject");
  if (c.has("variable")) c.scope.vars.set(toStr(c.get("variable")).toLowerCase(), items.length === 1 ? items[0] : items);
  if (c.has("filepath")) guard(c, () => c.ip.vfs.write(toStr(c.get("filepath")), itemsToText(items) + "\n", c.sw("append")));
  items.forEach((x) => c.emit(x));
});

def("Get-Unique", "InputObject AsString:s", (c) => {
  let last: any = undefined;
  let first = true;
  for (const x of c.objs("inputobject")) {
    if (first || toStr(x) !== toStr(last)) c.emit(x);
    last = x;
    first = false;
  }
});

def("Join-String", "InputObject Property Separator:0 OutputPrefix OutputSuffix SingleQuote:s DoubleQuote:s", (c) => {
  const items = c.objs("inputobject").map((x) => toStr(c.has("property") ? pget(c, x, toStr(c.get("property"))) : x));
  const q = c.sw("singlequote") ? "'" : c.sw("doublequote") ? '"' : "";
  c.emit(toStr(c.get("outputprefix", "")) + items.map((s) => q + s + q).join(toStr(c.get("separator", ""))) + toStr(c.get("outputsuffix", "")));
});

def("Select-String", "Pattern:0* Path:1 InputObject SimpleMatch:s CaseSensitive:s NotMatch:s AllMatches:s Context Quiet:s List:s", (c) => {
  const pats = toArray(c.get("pattern"));
  const cs = c.sw("casesensitive");
  const res = pats.map((p) => (c.sw("simplematch") ? new RegExp(toStr(p).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), cs ? "g" : "gi") : toRegExp(p, cs)));
  const emitFor = (lines: string[], file: string | null) => {
    lines.forEach((line, i) => {
      const ms = res.map((re) => { re.lastIndex = 0; return [...line.matchAll(new RegExp(re.source, re.flags.includes("g") ? re.flags : re.flags + "g"))]; });
      const hit = ms.some((m) => m.length > 0);
      if (hit === c.sw("notmatch")) return;
      const o = new PSObj("Microsoft.PowerShell.Commands.MatchInfo");
      o.set("__str", file ? `${file}:${i + 1}:${line}` : line);
      o.set("Line", line);
      o.set("LineNumber", i + 1);
      o.set("Filename", file ? file.split("\\").pop() : "InputStream");
      o.set("Path", file ?? "InputStream");
      o.set("Pattern", toStr(pats[0]));
      o.set("Matches", ms.flat().map((m) => M.newMatch(m, line)));
      if (c.sw("quiet")) { c.emit(true); return; }
      c.emit(o);
    });
  };
  if (c.has("path")) {
    for (const p of toArray(c.get("path"))) guard(c, () => emitFor(c.ip.vfs.read(toStr(p)).split(/\r?\n/).filter((x: string, i: number, a: string[]) => !(i === a.length - 1 && x === "")), c.ip.vfs.full(toStr(p))));
  } else emitFor((c.input ?? toArray(c.get("inputobject", []))).flatMap((x) => toStr(x).split(/\r?\n/)), null);
});

// ---------------- 调用 ----------------
def("Invoke-Expression", "Command:0", (c) => {
  c.ip.evalString(toStr(c.get("command")), c.scope, c.emit);
});
def("Invoke-Command", "ScriptBlock:0 ArgumentList InputObject ComputerName Session NoNewScope:s", (c) => {
  const sb = c.get("scriptblock");
  if (!(sb instanceof ScriptBlock)) fail("Cannot bind argument to parameter 'ScriptBlock' because it is null.");
  c.ip.runSB(sb, toArray(c.get("argumentlist", [])), { scope: c.scope, newScope: !c.sw("nonewscope"), input: c.input }, c.emit);
});
def("Start-Job", "ScriptBlock:0 ArgumentList Name InitializationScript", (c) => {
  const sb = c.get("scriptblock");
  const ip = c.ip;
  ip.jobs = ip.jobs ?? [];
  const out: any[] = [];
  let state = "Completed";
  try { ip.runSB(sb, toArray(c.get("argumentlist", [])), { scope: ip.global, newScope: true }, (v: any) => out.push(v)); } catch (e: any) { state = "Failed"; out.push(ip.toRec(e)); }
  const job = mkObj("System.Management.Automation.PSRemotingJob", { Id: ip.jobs.length + 1, Name: toStr(c.get("name", "Job" + (ip.jobs.length + 1))), State: state, HasMoreData: true });
  (job as any).out = out;
  ip.jobs.push(job);
  c.emit(job);
});
def("Get-Job", "Id:0 Name", (c) => (c.ip.jobs ?? []).forEach((j: any) => c.emit(j)));
def("Wait-Job", "Job:0 Timeout Any:s", (c) => toArray(c.get("job", c.ip.jobs ?? [])).forEach((j) => c.emit(j)));
def("Receive-Job", "Job:0 Keep:s Wait:s AutoRemoveJob:s", (c) => {
  for (const j of toArray(c.get("job", c.ip.jobs ?? []))) { ((j as any).out ?? []).forEach((x: any) => c.emit(x)); if (!c.sw("keep")) (j as any).out = []; }
});
def("Remove-Job", "Job:0 Force:s", (c) => { c.ip.jobs = (c.ip.jobs ?? []).filter((j: any) => !toArray(c.get("job")).includes(j)); });

// ---------------- 变量 / 别名 / 命令 ----------------
function varEntries(c: Ctx, pat: string): [string, any][] {
  const re = wildcardToRegExp(pat);
  const seen = new Map<string, any>();
  let s: any = c.scope;
  while (s) { for (const [k, v] of s.vars) if (!seen.has(k)) seen.set(k, v); s = s.parent; }
  return [...seen.entries()].filter(([k]) => re.test(k));
}
def("Get-Variable", "Name:0* ValueOnly:s Scope", (c) => {
  const names = c.has("name") ? toArray(c.get("name")).map(toStr) : ["*"];
  for (const n of names) {
    const es = varEntries(c, n);
    if (!es.length && !n.includes("*")) { c.err(`Cannot find a variable with the name '${n}'.`, "System.Management.Automation.ItemNotFoundException", n, "VariableNotFound"); continue; }
    for (const [k, v] of es) c.emit(c.sw("valueonly") ? v : mkObj("System.Management.Automation.PSVariable", { Name: k, Value: v }));
  }
});
def("Set-Variable", "Name:0 Value:1 Scope Option Force:s PassThru:s Description", (c) => {
  const sc = /global|script/i.test(toStr(c.get("scope", ""))) ? c.ip.global : c.scope;
  sc.vars.set(toStr(c.get("name")).toLowerCase(), c.get("value", null));
  if (c.sw("passthru")) c.emit(c.get("value"));
});
CMDLETS.set("new-variable", { ...CMDLETS.get("set-variable")!, name: "New-Variable" });
def("Remove-Variable", "Name:0* Scope Force:s", (c) => { for (const n of toArray(c.get("name"))) c.scope.find(toStr(n).toLowerCase())?.vars.delete(toStr(n).toLowerCase()); });
def("Clear-Variable", "Name:0* Scope Force:s", (c) => { for (const n of toArray(c.get("name"))) c.scope.find(toStr(n).toLowerCase())?.vars.set(toStr(n).toLowerCase(), null); });
def("Get-Alias", "Name:0*", (c) => {
  const all: Record<string, string> = { ...ALIASES };
  c.ip.aliases.forEach((v: string, k: string) => (all[k] = v));
  const pats = c.has("name") ? toArray(c.get("name")).map((x) => wildcardToRegExp(toStr(x))) : null;
  for (const k of Object.keys(all).sort()) if (!pats || pats.some((p) => p.test(k))) {
    const t = CMDLETS.get(all[k])?.name ?? all[k];
    c.emit(mkObj("System.Management.Automation.AliasInfo", { CommandType: "Alias", Name: k, Definition: t, __str: `${k} -> ${t}` }));
  }
});
def("Set-Alias", "Name:0 Value:1 Description Option Force:s Scope", (c) => c.ip.aliases.set(toStr(c.get("name")).toLowerCase(), toStr(c.get("value"))));
CMDLETS.set("new-alias", { ...CMDLETS.get("set-alias")!, name: "New-Alias" });
def("Get-Command", "Name:0* CommandType Module All:s ListImported:s", (c) => {
  const pats = c.has("name") ? toArray(c.get("name")).map((x) => wildcardToRegExp(toStr(x))) : [wildcardToRegExp("*")];
  let found = false;
  const emit = (n: string, t: string, src: string) => { found = true; c.emit(mkObj("System.Management.Automation.CmdletInfo", { CommandType: t, Name: n, Version: "7.7.0.0", Source: src })); };
  for (const d of CMDLETS.values()) if (pats.some((p) => p.test(d.name))) emit(d.name, "Cmdlet", "Microsoft.PowerShell.Utility");
  for (const f of c.ip.funcs.values()) if (pats.some((p) => p.test(f.name))) emit(f.name, "Function", "");
  for (const k of Object.keys(ALIASES)) if (c.has("name") && pats.some((p) => p.test(k))) emit(k, "Alias", "");
  if (!found && c.has("name")) c.err(`The term '${toStr(toArray(c.get("name"))[0])}' is not recognized as a name of a cmdlet, function, script file, or executable program.`, "System.Management.Automation.CommandNotFoundException", null, "CommandNotFoundException");
});
def("Get-Help", "Name:0 Full:s Examples:s Detailed:s Online:s", (c) => {
  const n = toStr(c.get("name", "about_PowerShell"));
  const d = CMDLETS.get(c.ip.resolveName(n));
  writeHost(c, `\nNAME\n    ${d ? d.name : n}\n\nSYNOPSIS\n    ${d ? "Built-in cmdlet of the emulated PowerShell 7.7.0 runtime." : "No help topic found in the emulator."}\n\nSYNTAX\n    ${d ? d.name + " " + d.spec.map((p) => (p.isSwitch ? `[-${p.name}]` : `[-${p.name} <Object>]`)).join(" ") : n}\n`, { kind: "out" });
});
def("Get-Member", "Name:0 MemberType InputObject Static:s Force:s", (c) => {
  const items = c.objs("inputobject");
  const seen = new Set<string>();
  for (const it of items) {
    const tn = typeName(it);
    if (seen.has(tn)) continue;
    seen.add(tn);
    const rows: [string, string][] = [];
    if (isObjLike(it)) propNames(it).forEach((p) => rows.push([p, "NoteProperty"]));
    else if (typeof it === "string") ["Length"].forEach((p) => rows.push([p, "Property"]));
    const common = typeof it === "string" ? ["Contains", "EndsWith", "IndexOf", "Insert", "PadLeft", "PadRight", "Remove", "Replace", "Split", "StartsWith", "Substring", "ToCharArray", "ToLower", "ToUpper", "Trim", "TrimEnd", "TrimStart"] : it instanceof Date ? ["AddDays", "AddHours", "AddMinutes", "AddMonths", "AddYears", "ToString", "Year", "Month", "Day", "Hour", "Minute", "Second", "DayOfWeek"] : Array.isArray(it) ? ["Add", "Contains", "IndexOf", "Clear", "Count", "Length", "Where", "ForEach"] : [];
    common.forEach((m) => rows.push([m, /^[A-Z][a-z]+$/.test(m) && ["Year", "Month", "Day", "Hour", "Minute", "Second", "DayOfWeek", "Count", "Length"].includes(m) ? "Property" : "Method"]));
    rows.sort((a, b) => a[0].localeCompare(b[0]));
    for (const [n, t] of rows) if (!c.has("name") || wildcardToRegExp(toStr(c.get("name"))).test(n)) c.emit(mkObj("Microsoft.PowerShell.Commands.MemberDefinition", { TypeName: tn, Name: n, MemberType: t, Definition: n }));
  }
});
def("Add-Member", "MemberType:0 Name:1 Value:2 SecondValue InputObject NotePropertyName NotePropertyValue NotePropertyMembers PassThru:s Force:s TypeName", (c) => {
  const target = c.input !== null ? c.input[0] : c.get("inputobject");
  if (!(target instanceof PSObj || target instanceof PSHash)) fail("Add-Member: the target object does not support dynamic members in this emulator.");
  if (c.has("notepropertyname")) target.set(toStr(c.get("notepropertyname")), c.get("notepropertyvalue", null));
  else if (c.has("notepropertymembers") && c.get("notepropertymembers") instanceof PSHash) (c.get("notepropertymembers") as PSHash).entries().forEach(([k, v]) => target.set(k, v));
  else {
    const mt = toStr(c.get("membertype", "NoteProperty")).toLowerCase();
    let v = c.get("value", null);
    if (mt === "scriptproperty" && v instanceof ScriptBlock) v = c.ip.callBlockArgs(v, [], target) ?? null;
    target.set(toStr(c.get("name")), v);
  }
  if (c.sw("passthru")) c.emit(target);
});
def("New-Object", "TypeName:0 ArgumentList:1 Property Strict:s", (c) => {
  const tn = toStr(c.get("typename"));
  let a = c.get("argumentlist", []);
  a = Array.isArray(a) ? a : [a];
  const o = M.construct(c.ip, tn, a);
  const props = c.get("property");
  if (props instanceof PSHash) for (const [k, v] of props.entries()) M.setMember(c.ip, o, toStr(k), v);
  c.emit(o);
});
def("New-Guid", "", (c) => c.emit(M.staticMember(c.ip, "guid", "NewGuid", [])));
def("Get-Random", "Maximum:0 Minimum:1 InputObject Count SetSeed", (c) => {
  const pool = c.input ?? (c.has("inputobject") ? toArray(c.get("inputobject")) : null);
  const rnd = c.ip.rng ?? (c.ip.rng = new Rng());
  if (c.has("setseed")) c.ip.rng = new Rng(toNum(c.get("setseed")));
  const r = () => (c.ip.rng ?? rnd).next();
  if (pool || (c.has("maximum") && Array.isArray(c.get("maximum")))) {
    const arr = (pool ?? toArray(c.get("maximum"))).slice();
    const n = c.has("count") ? Math.min(toNum(c.get("count")), arr.length) : 1;
    for (let i = 0; i < n; i++) c.emit(arr.splice(Math.floor(r() * arr.length), 1)[0]);
    return;
  }
  const max = c.has("maximum") ? toNum(c.get("maximum")) : 2147483647;
  const min = c.has("minimum") ? toNum(c.get("minimum")) : 0;
  const n = c.has("count") ? toNum(c.get("count")) : 1;
  for (let i = 0; i < n; i++) c.emit(Number.isInteger(max) && Number.isInteger(min) ? min + Math.floor(r() * (max - min)) : min + r() * (max - min));
});
def("Start-Sleep", "Seconds:0 Milliseconds", (c) => c.ip.sleep(c.has("milliseconds") ? toNum(c.get("milliseconds")) : toNum(c.get("seconds", 0)) * 1000));
def("Get-Date", "Date:0 Year Month Day Hour Minute Second Millisecond Format:1 UFormat DisplayHint AsUTC:s", (c) => {
  let d = c.has("date") ? castTo("datetime", c.get("date")) : c.input && c.input.length ? castTo("datetime", c.input[0]) : new Date();
  d = new Date(d.getTime());
  if (c.has("year") || c.has("month") || c.has("day") || c.has("hour") || c.has("minute") || c.has("second") || c.has("millisecond"))
    d = new Date(
      c.has("year") ? toNum(c.get("year")) : d.getFullYear(), c.has("month") ? toNum(c.get("month")) - 1 : d.getMonth(), c.has("day") ? toNum(c.get("day")) : d.getDate(),
      c.has("hour") ? toNum(c.get("hour")) : d.getHours(), c.has("minute") ? toNum(c.get("minute")) : d.getMinutes(), c.has("second") ? toNum(c.get("second")) : d.getSeconds(),
      c.has("millisecond") ? toNum(c.get("millisecond")) : d.getMilliseconds());
  if (c.sw("asutc")) d = new Date(d.getTime() + d.getTimezoneOffset() * 60000);
  if (c.has("format")) {
    const f = toStr(c.get("format"));
    c.emit(formatDate(d, f));
  } else if (c.has("uformat")) {
    const p = (n: number, w = 2) => String(n).padStart(w, "0");
    const map: Record<string, string> = {
      Y: String(d.getFullYear()), y: p(d.getFullYear() % 100), m: p(d.getMonth() + 1), d: p(d.getDate()), H: p(d.getHours()), M: p(d.getMinutes()), S: p(d.getSeconds()),
      I: p(d.getHours() % 12 || 12), p: d.getHours() < 12 ? "AM" : "PM", A: formatDate(d, "dddd"), a: formatDate(d, "ddd"), B: formatDate(d, "MMMM"), b: formatDate(d, "MMM"),
      e: String(d.getDate()).padStart(2, " "), j: p(Math.floor((d.getTime() - new Date(d.getFullYear(), 0, 0).getTime()) / 86400000), 3), Z: formatDate(d, "zzz"), z: formatDate(d, "zzz").replace(":", ""),
      s: String(Math.floor(d.getTime() / 1000)), "%": "%", D: formatDate(d, "MM/dd/yy"), T: formatDate(d, "HH:mm:ss"), F: formatDate(d, "yyyy-MM-dd"), u: String(d.getDay() || 7), w: String(d.getDay()),
    };
    c.emit(toStr(c.get("uformat")).replace(/%(.)/g, (_, k) => map[k] ?? "%" + k));
  } else c.emit(d);
});
def("New-TimeSpan", "Start:0 End:1 Days Hours Minutes Seconds Milliseconds", (c) => {
  if (c.has("start")) {
    const s = castTo("datetime", c.get("start"));
    const e = c.has("end") ? castTo("datetime", c.get("end")) : new Date();
    c.emit(new TimeSpan(e.getTime() - s.getTime()));
  } else c.emit(new TimeSpan(((toNum(c.get("days", 0)) * 24 + toNum(c.get("hours", 0))) * 60 + toNum(c.get("minutes", 0))) * 60000 + toNum(c.get("seconds", 0)) * 1000 + toNum(c.get("milliseconds", 0))));
});
def("Get-History", "Id:0 Count", (c) => c.ip.history.forEach((h: string, i: number) => c.emit(mkObj("Microsoft.PowerShell.Commands.HistoryInfo", { Id: i + 1, CommandLine: h }))));
def("Clear-History", "", (c) => (c.ip.history.length = 0));

// ---------------- 系统信息（模拟） ----------------
const PROCS: [string, number, number, number, number][] = [
  ["System", 4, 0.1, 0.2, 120.4], ["Registry", 92, 4.4, 24.1, 5.3], ["smss", 380, 0.5, 1.2, 0.1], ["csrss", 512, 2.1, 5.8, 3.4], ["wininit", 592, 1.2, 3.9, 0.2],
  ["services", 676, 5.8, 9.6, 12.8], ["lsass", 684, 9.9, 18.2, 20.6], ["svchost", 808, 14.2, 27.5, 41.2], ["explorer", 4120, 88.4, 142.7, 96.7],
  ["pwsh", 5316, 74.1, 98.3, 3.2], ["msedge", 6040, 210.5, 342.8, 215.9], ["Code", 7788, 180.2, 290.1, 120.4], ["Teams", 8204, 160.3, 220.9, 88.1],
];
def("Get-Process", "Name:0* Id Module FileVersionInfo IncludeUserName:s", (c) => {
  const pats = c.has("name") ? toArray(c.get("name")).map((x) => wildcardToRegExp(toStr(x))) : null;
  let found = 0;
  for (const [n, id, pm, ws, cpu] of PROCS) {
    if (pats && !pats.some((p) => p.test(n))) continue;
    if (c.has("id") && !toArray(c.get("id")).map(toNum).includes(id)) continue;
    found++;
    c.emit(mkObj("System.Diagnostics.Process", { NPM: Math.round(pm / 8), PM: pm, WS: ws, CPU: cpu, Id: id, SI: id < 700 ? 0 : 1, ProcessName: n, Name: n, Handles: 200 + (id % 700), Path: `C:\\Windows\\System32\\${n}.exe` }));
  }
  if (!found && (pats || c.has("id"))) c.err(c.has("id") ? `Cannot find a process with the process identifier ${toStr(c.get("id"))}.` : `Cannot find a process with the name "${toStr(toArray(c.get("name"))[0])}". Verify the process name and call the cmdlet again.`, "Microsoft.PowerShell.Commands.ProcessCommandException", null, "NoProcessFoundForGivenName");
});
def("Stop-Process", "Name:0* Id:0 Force:s PassThru:s", () => {});
def("Start-Process", "FilePath:0 ArgumentList:1 Wait:s NoNewWindow:s PassThru:s", () => {});
const SERVICES: [string, string, string][] = [["Running", "Spooler", "Print Spooler"], ["Running", "WinRM", "Windows Remote Management (WS-Management)"], ["Running", "W32Time", "Windows Time"], ["Stopped", "wuauserv", "Windows Update"], ["Running", "Dhcp", "DHCP Client"], ["Running", "Dnscache", "DNS Client"], ["Stopped", "BITS", "Background Intelligent Transfer Service"]];
def("Get-Service", "Name:0* DisplayName", (c) => {
  const pats = c.has("name") ? toArray(c.get("name")).map((x) => wildcardToRegExp(toStr(x))) : null;
  for (const [st, n, d] of SERVICES) if (!pats || pats.some((p) => p.test(n))) c.emit(mkObj("System.ServiceProcess.ServiceController", { Status: st, Name: n, DisplayName: d }));
});
def("Get-Host", "", (c) => c.emit(c.ip.global.vars.get("host")));
def("Get-Culture", "", (c) => c.emit(mkObj("System.Globalization.CultureInfo", { Name: "en-US", DisplayName: "English (United States)", __str: "en-US" })));
def("Get-TimeZone", "", (c) => c.emit(mkObj("System.TimeZoneInfo", { Id: Intl.DateTimeFormat().resolvedOptions().timeZone, __str: Intl.DateTimeFormat().resolvedOptions().timeZone })));
def("Get-ExecutionPolicy", "List:s", (c) => c.emit("RemoteSigned"));
for (const n of ["Set-ExecutionPolicy", "Set-StrictMode", "Import-Module", "Set-PSDebug", "Add-Type", "Remove-Module", "Start-Transcript", "Stop-Transcript", "Set-PSReadLineOption", "Register-ArgumentCompleter", "Update-FormatData", "Enable-PSRemoting", "Wait-Debugger", "Set-TimeZone"])
  def(n, "Name:0* Version Scope Force:s Policy Value TypeDefinition AssemblyName MemberDefinition Language PassThru:s ErrorAction", () => {});
def("Get-Module", "Name:0* ListAvailable:s", (c) => c.emit(mkObj("System.Management.Automation.PSModuleInfo", { Name: "Microsoft.PowerShell.Utility", Version: "7.0.0.0", ModuleType: "Manifest" })));
def("Get-PSDrive", "Name:0*", (c) => { c.emit(mkObj("System.Management.Automation.PSDriveInfo", { Name: "C", Used: 120, Free: 380, Provider: "FileSystem", Root: "C:\\" })); c.emit(mkObj("System.Management.Automation.PSDriveInfo", { Name: "Env", Used: null, Free: null, Provider: "Environment", Root: "" })); });
def("Get-Clipboard", "", (c) => c.emit(c.ip.clip ?? ""));
def("Set-Clipboard", "Value:0", (c) => (c.ip.clip = toStr(c.input ? c.input.join("\n") : c.get("value"))));
def("Get-Verb", "Verb:0*", (c) => ["Add", "Get", "Set", "New", "Remove", "Start", "Stop", "Invoke", "Write", "Read"].forEach((v) => c.emit(mkObj("System.Management.Automation.VerbInfo", { Verb: v, Group: "Common" }))));
def("ConvertFrom-StringData", "StringData:0", (c) => {
  const h = new PSHash();
  toStr(c.input ? c.input.join("\n") : c.get("stringdata")).split(/\r?\n/).forEach((l) => { const i = l.indexOf("="); if (i > 0 && !l.trim().startsWith("#")) h.set(l.slice(0, i).trim(), l.slice(i + 1).trim()); });
  c.emit(h);
});

// 模拟原生命令
def("whoami", "", (c) => c.emit("desktop-ps77\\user"));
def("hostname", "", (c) => c.emit("DESKTOP-PS77"));
def("ipconfig", "All:s", (c) => c.emit("\nWindows IP Configuration\n\nEthernet adapter Ethernet0:\n\n   IPv4 Address. . . . . . . . . . . : 192.168.1.23\n   Subnet Mask . . . . . . . . . . . : 255.255.255.0\n   Default Gateway . . . . . . . . . : 192.168.1.1\n"));
def("ping", "Target:0 n:1 t:s", (c) => {
  const host = toStr(c.get("target", "localhost"));
  c.emit(`\nPinging ${host} with 32 bytes of data:`);
  for (let i = 0; i < 4; i++) c.emit(`Reply from ${host === "localhost" ? "127.0.0.1" : "93.184.216.34"}: bytes=32 time=${5 + i}ms TTL=57`);
  c.emit("\nPing statistics: Packets: Sent = 4, Received = 4, Lost = 0 (0% loss)");
});
def("pwsh", "Command|c:0 File NoProfile:s NoLogo:s NonInteractive:s Version|v:s ExecutionPolicy WorkingDirectory", (c) => {
  if (c.sw("version")) c.emit("PowerShell 7.7.0");
  else if (c.has("command")) c.ip.evalString(toStr(c.get("command")), c.scope, c.emit);
  else c.emit("PowerShell 7.7.0");
});
def("cmd", "c|C:0* k:s", (c) => {
  const line = toArray(c.get("c", [])).map(toStr).join(" ");
  const m = /^echo\s+(.*)$/i.exec(line);
  c.emit(m ? m[1] : "Microsoft Windows [Version 10.0.26100.1]");
});

// ---------------- 文件系统 ----------------
function fileObj(ip: any, n: VNode, dirPath: string): PSObj {
  const full = n.path || dirPath.replace(/\\$/, "") + "\\" + n.name;
  const dn = full.slice(0, full.lastIndexOf("\\")) || "C:\\";
  const ext = n.dir ? "" : /\.[^.]*$/.exec(n.name)?.[0] ?? "";
  void ip;
  return mkObj(n.dir ? "System.IO.DirectoryInfo" : "System.IO.FileInfo", {
    Mode: n.dir ? "d----" : "-a---", LastWriteTime: n.mtime, Length: n.dir ? null : n.size, Name: n.name, FullName: full,
    DirectoryName: n.dir ? dn : dn, BaseName: ext ? n.name.slice(0, -ext.length) : n.name, Extension: ext, PSIsContainer: n.dir,
    CreationTime: n.mtime, Exists: true, Attributes: n.dir ? "Directory" : "Archive", Parent: dn,
  });
}
function expandPath(c: Ctx, p: string): VNode[] {
  const full = c.ip.vfs.full(p);
  const i = full.lastIndexOf("\\");
  const leaf = full.slice(i + 1);
  if (/[*?[]/.test(leaf)) {
    const dir = full.slice(0, i) || "C:\\";
    const re = wildcardToRegExp(leaf);
    return c.ip.vfs.list(dir).filter((n: VNode) => re.test(n.name));
  }
  const n = c.ip.vfs.get(full);
  if (!n) return [];
  n.path = full;
  return [n];
}
function envItems(c: Ctx): PSObj[] {
  return c.ip.env.entries().map(([k, v]: [any, any]) => mkObj("System.Collections.DictionaryEntry", { Name: k, Value: v }));
}

def("Get-ChildItem", "Path:0 Filter Include Exclude Recurse|r:s Force:s Name:s File:s Directory:s Depth Attributes LiteralPath", (c) => {
  const pathArg = toStr(c.get("path", c.get("literalpath", ".")));
  if (/^env:\\?$/i.test(pathArg)) { envItems(c).sort((a, b) => psCmp(a.get("Name"), b.get("Name"))).forEach((x) => c.emit(x)); return; }
  const inc = c.has("include") ? toArray(c.get("include")).map((x) => wildcardToRegExp(toStr(x))) : null;
  const exc = c.has("exclude") ? toArray(c.get("exclude")).map((x) => wildcardToRegExp(toStr(x))) : null;
  const filt = c.has("filter") ? wildcardToRegExp(toStr(c.get("filter"))) : null;
  const maxDepth = c.has("depth") ? toNum(c.get("depth")) : c.sw("recurse") ? Infinity : 0;
  const ok = (n: VNode) =>
    (!filt || filt.test(n.name)) && (!inc || inc.some((r) => r.test(n.name))) && (!exc || !exc.some((r) => r.test(n.name))) &&
    (!c.sw("file") || !n.dir) && (!c.sw("directory") || n.dir);
  const walk = (nodes: VNode[], depth: number) => {
    const sorted = nodes.slice().sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
    for (const n of sorted) if (ok(n)) c.emit(c.sw("name") ? n.name : fileObj(c.ip, n, n.path));
    if (depth < maxDepth) for (const n of sorted) if (n.dir) walk(c.ip.vfs.list(n.path), depth + 1);
  };
  guard(c, () => {
    const full = c.ip.vfs.full(pathArg);
    const leaf = full.slice(full.lastIndexOf("\\") + 1);
    const wild = /[*?[]/.test(leaf);
    const nodes = expandPath(c, pathArg);
    if (!nodes.length) { c.err(`Cannot find path '${full}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", full, "PathNotFound"); return; }
    if (wild) walk(nodes, 0);
    else for (const n of nodes) {
      if (n.dir) walk(c.ip.vfs.list(n.path), 0);
      else if (ok(n)) c.emit(c.sw("name") ? n.name : fileObj(c.ip, n, n.path));
    }
  });
});
def("Get-Item", "Path:0* Force:s LiteralPath", (c) => {
  for (const p of toArray(c.get("path", c.get("literalpath", ".")))) {
    const ps = toStr(p);
    if (/^env:/i.test(ps)) { const k = ps.slice(4).replace(/^\\/, ""); c.emit(mkObj("System.Collections.DictionaryEntry", { Name: k, Value: c.ip.env.get(k) })); continue; }
    const nodes = expandPath(c, ps);
    if (!nodes.length) c.err(`Cannot find path '${c.ip.vfs.full(ps)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", ps, "PathNotFound");
    nodes.forEach((n) => c.emit(fileObj(c.ip, n, n.path)));
  }
});
def("Get-Content", "Path:0* Raw:s TotalCount|First|Head Tail Encoding ReadCount Delimiter LiteralPath Wait:s", (c) => {
  for (const p of toArray(c.get("path", c.get("literalpath")))) {
    guard(c, () => {
      const ps = toStr(p);
      let nodes = expandPath(c, ps);
      if (!nodes.length) { c.err(`Cannot find path '${c.ip.vfs.full(ps)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", ps, "PathNotFound"); return; }
      nodes = nodes.filter((n) => !n.dir);
      for (const n of nodes) {
        if (c.sw("raw")) { c.emit(n.content); continue; }
        let lines = n.content.split(/\r?\n/);
        if (lines[lines.length - 1] === "") lines.pop();
        if (c.has("totalcount")) lines = lines.slice(0, toNum(c.get("totalcount")));
        if (c.has("tail")) lines = lines.slice(-toNum(c.get("tail")));
        lines.forEach((l) => c.emit(l));
      }
    });
  }
});
function writeContent(c: Ctx, append: boolean) {
  const value = c.input !== null ? c.input : toArray(c.get("value", []));
  const text = value.flatMap((x) => (Array.isArray(x) ? x : [x])).map((x) => toStr(x)).join("\n") + (c.sw("nonewline") ? "" : "\n");
  for (const p of toArray(c.get("path", c.get("literalpath")))) guard(c, () => c.ip.vfs.write(toStr(p), text, append));
}
def("Set-Content", "Path:0* Value:1* Encoding Force:s NoNewline:s LiteralPath PassThru:s", (c) => writeContent(c, false));
def("Add-Content", "Path:0* Value:1* Encoding Force:s NoNewline:s LiteralPath PassThru:s", (c) => writeContent(c, true));
def("Clear-Content", "Path:0* Force:s", (c) => { for (const p of toArray(c.get("path"))) guard(c, () => c.ip.vfs.write(toStr(p), "", false)); });
def("New-Item", "Path:0 Name ItemType:1 Value Force:s", (c) => {
  let p = toStr(c.get("path", "."));
  if (c.has("name")) p = p.replace(/[\\/]$/, "") + "\\" + toStr(c.get("name"));
  const type = toStr(c.get("itemtype", c.has("value") ? "File" : "File")).toLowerCase();
  guard(c, () => {
    const exists = c.ip.vfs.get(p);
    if (exists && !c.sw("force")) { c.err(`An item with the specified name ${c.ip.vfs.full(p)} already exists.`, "System.IO.IOException", p, "NewItemIOError"); return; }
    let n: VNode;
    if (/dir|folder/.test(type)) n = c.ip.vfs.mkdir(p);
    else n = c.ip.vfs.write(p, c.has("value") ? toStr(c.get("value")) : "", false);
    n.path = c.ip.vfs.full(p);
    c.emit(fileObj(c.ip, n, n.path));
  });
});
def("mkdir", "Path:0 Name Force:s", (c) => {
  let p = toStr(c.get("path"));
  if (c.has("name")) p = p.replace(/[\\/]$/, "") + "\\" + toStr(c.get("name"));
  guard(c, () => { const n = c.ip.vfs.mkdir(p); n.path = c.ip.vfs.full(p); c.emit(fileObj(c.ip, n, n.path)); });
});
def("Remove-Item", "Path:0* Recurse:s Force:s LiteralPath Include Exclude", (c) => {
  for (const p of toArray(c.get("path", c.get("literalpath")))) {
    const nodes = expandPath(c, toStr(p));
    if (!nodes.length) { c.err(`Cannot find path '${c.ip.vfs.full(toStr(p))}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", p, "PathNotFound"); continue; }
    for (const n of nodes) guard(c, () => c.ip.vfs.remove(n.path || toStr(p), c.sw("recurse")));
  }
});
def("Copy-Item", "Path:0 Destination:1 Recurse:s Force:s PassThru:s", (c) => guard(c, () => { c.ip.vfs.copy(toStr(c.get("path")), toStr(c.get("destination"))); }));
def("Move-Item", "Path:0 Destination:1 Force:s PassThru:s", (c) => guard(c, () => { c.ip.vfs.move(toStr(c.get("path")), toStr(c.get("destination"))); }));
def("Rename-Item", "Path:0 NewName:1 Force:s PassThru:s", (c) =>
  guard(c, () => {
    const full = c.ip.vfs.full(toStr(c.get("path")));
    c.ip.vfs.move(full, full.slice(0, full.lastIndexOf("\\") + 1) + toStr(c.get("newname")));
  }));
def("Test-Path", "Path:0* PathType IsValid:s LiteralPath", (c) => {
  for (const p of toArray(c.get("path", c.get("literalpath")))) {
    const ps = toStr(p);
    if (c.sw("isvalid")) { c.emit(ps.trim() !== "" && !/[<>|"?*]/.test(ps.replace(/^[A-Za-z]:/, ""))); continue; }
    if (/^env:/i.test(ps)) { c.emit(c.ip.env.has(ps.slice(4).replace(/^\\/, ""))); continue; }
    const nodes = expandPath(c, ps);
    const t = toStr(c.get("pathtype", "any")).toLowerCase();
    c.emit(nodes.length > 0 && (t === "any" || (t === "container" ? nodes[0].dir : t === "leaf" ? !nodes[0].dir : true)));
  }
});
def("Resolve-Path", "Path:0* Relative:s", (c) => {
  for (const p of toArray(c.get("path"))) {
    const nodes = expandPath(c, toStr(p));
    if (!nodes.length) c.err(`Cannot find path '${c.ip.vfs.full(toStr(p))}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", p, "PathNotFound");
    nodes.forEach((n) => c.emit(mkObj("System.Management.Automation.PathInfo", { Path: n.path, __str: n.path })));
  }
});
def("Convert-Path", "Path:0*", (c) => toArray(c.get("path")).forEach((p) => c.emit(c.ip.vfs.full(toStr(p)))));
def("Join-Path", "Path:0* ChildPath:1 AdditionalChildPath:2*", (c) => {
  const kids = [toStr(c.get("childpath", "")), ...toArray(c.get("additionalchildpath", [])).map(toStr)];
  for (const p of toArray(c.get("path"))) c.emit(kids.reduce((acc, k) => (k === "" ? acc : acc.replace(/[\\/]+$/, "") + "\\" + k.replace(/^[\\/]+/, "")), toStr(p)));
});
def("Split-Path", "Path:0* Parent:s Leaf:s Qualifier:s NoQualifier:s LeafBase:s Extension:s IsAbsolute:s Resolve:s", (c) => {
  for (const p0 of toArray(c.get("path"))) {
    const p = toStr(p0).replace(/\//g, "\\");
    const i = p.replace(/\\+$/, "").lastIndexOf("\\");
    const leaf = i < 0 ? p.replace(/^[A-Za-z]:/, "") : p.replace(/\\+$/, "").slice(i + 1);
    if (c.sw("isabsolute")) c.emit(/^([A-Za-z]:)?\\/.test(p));
    else if (c.sw("leaf")) c.emit(leaf);
    else if (c.sw("leafbase")) c.emit(leaf.replace(/\.[^.]*$/, ""));
    else if (c.sw("extension")) c.emit(/\.[^.]*$/.exec(leaf)?.[0] ?? "");
    else if (c.sw("qualifier")) c.emit(/^[A-Za-z]:/.exec(p)?.[0] ?? "");
    else if (c.sw("noqualifier")) c.emit(p.replace(/^[A-Za-z]:/, ""));
    else c.emit(i < 0 ? "" : p.slice(0, i) || "\\");
  }
});
def("Get-Location", "PSDrive PSProvider Stack:s", (c) => c.emit(c.ip.getVar({ name: "pwd" }, c.scope)));
def("Set-Location", "Path:0 PassThru:s LiteralPath", (c) => {
  const p = toStr(c.get("path", c.get("literalpath", "~")));
  const n = c.ip.vfs.get(p);
  if (!n || !n.dir) { c.err(`Cannot find path '${c.ip.vfs.full(p)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", p, "PathNotFound"); return; }
  c.ip.vfs.cwd = c.ip.vfs.full(p);
  if (c.sw("passthru")) c.emit(c.ip.getVar({ name: "pwd" }, c.scope));
});
def("Push-Location", "Path:0", (c) => {
  c.ip.vfs.stack.push(c.ip.vfs.cwd);
  if (c.has("path")) { const p = toStr(c.get("path")); if (c.ip.vfs.get(p)?.dir) c.ip.vfs.cwd = c.ip.vfs.full(p); }
});
def("Pop-Location", "", (c) => { const p = c.ip.vfs.stack.pop(); if (p) c.ip.vfs.cwd = p; });

// ---------------- JSON / CSV ----------------
function toJsonVal(c: Ctx, v: any, depth: number, max: number): any {
  if (v === null || v === undefined) return null;
  if (typeof v === "string" || typeof v === "boolean") return v;
  if (typeof v === "number") return Number.isFinite(v) ? v : null;
  if (v instanceof Date) return formatDate(v, "yyyy-MM-ddTHH:mm:ss.fffK").replace(/\+00:00$/, "Z");
  if (depth > max) return toStr(v);
  if (Array.isArray(v)) return v.map((x) => toJsonVal(c, x, depth + 1, max));
  if (v instanceof PSHash || v instanceof PSObj) {
    const o: Record<string, any> = {};
    for (const [k, x] of v.entries()) if (!String(k).startsWith("__")) o[toStr(k)] = toJsonVal(c, x, depth + 1, max);
    return o;
  }
  return toStr(v);
}
function jsonText(v: any, compress: boolean, ind = 0): string {
  const pad = (n: number) => "  ".repeat(n);
  if (v === null) return "null";
  if (typeof v === "string") return JSON.stringify(v);
  if (typeof v !== "object") return String(v);
  if (Array.isArray(v)) {
    if (!v.length) return "[]";
    if (compress) return "[" + v.map((x) => jsonText(x, true)).join(",") + "]";
    return "[\n" + v.map((x) => pad(ind + 1) + jsonText(x, false, ind + 1)).join(",\n") + "\n" + pad(ind) + "]";
  }
  const ks = Object.keys(v);
  if (!ks.length) return "{}";
  if (compress) return "{" + ks.map((k) => JSON.stringify(k) + ":" + jsonText(v[k], true)).join(",") + "}";
  return "{\n" + ks.map((k) => pad(ind + 1) + JSON.stringify(k) + ": " + jsonText(v[k], false, ind + 1)).join(",\n") + "\n" + pad(ind) + "}";
}
def("ConvertTo-Json", "InputObject:0 Depth Compress:s EnumsAsStrings:s AsArray:s", (c) => {
  const items = c.input ?? [c.get("inputobject")];
  let val: any = items.length === 1 ? items[0] : items;
  if (c.sw("asarray") && !Array.isArray(val)) val = [val];
  c.emit(jsonText(toJsonVal(c, val, 0, c.has("depth") ? toNum(c.get("depth")) : 2), c.sw("compress")));
});
function fromJsonVal(v: any, asHash: boolean): any {
  if (v === null || typeof v !== "object") return v;
  if (Array.isArray(v)) return v.map((x) => fromJsonVal(x, asHash));
  const o = asHash ? new PSHash() : new PSObj();
  for (const k of Object.keys(v)) o.set(k, fromJsonVal(v[k], asHash));
  return o;
}
def("ConvertFrom-Json", "InputObject:0 AsHashtable:s Depth NoEnumerate:s", (c) => {
  const text = c.input ? c.input.map(toStr).join("\n") : toStr(c.get("inputobject"));
  let parsed: any;
  try { parsed = JSON.parse(text); } catch (e: any) { c.err(`Conversion from JSON failed with error: ${e.message}`, "System.ArgumentException", text, "JsonException"); return; }
  const r = fromJsonVal(parsed, c.sw("ashashtable"));
  if (Array.isArray(r) && !c.sw("noenumerate")) r.forEach((x) => c.emit(x)); else c.emit(r);
});
const csvQ = (s: string, d: string) => '"' + s.replace(/"/g, '""') + '"' + (d ? "" : "");
def("ConvertTo-Csv", "InputObject:0 Delimiter:1 NoTypeInformation:s UseQuotes", (c) => {
  const items = (c.input ?? toArray(c.get("inputobject"))).filter(isObjLike);
  if (!items.length) return;
  const d = toStr(c.get("delimiter", ","));
  const names = propNames(items[0]);
  c.emit(names.map((n) => csvQ(n, d)).join(d));
  for (const it of items) c.emit(names.map((n) => csvQ(cellStr((it as any).get(n)), d)).join(d));
});
def("Export-Csv", "Path:0 InputObject Delimiter NoTypeInformation:s Append:s Force:s Encoding", (c) => {
  const items = (c.input ?? toArray(c.get("inputobject"))).filter(isObjLike);
  const d = toStr(c.get("delimiter", ","));
  const names = items.length ? propNames(items[0]) : [];
  const lines = [names.map((n) => csvQ(n, d)).join(d), ...items.map((it) => names.map((n) => csvQ(cellStr((it as any).get(n)), d)).join(d))];
  guard(c, () => c.ip.vfs.write(toStr(c.get("path")), lines.join("\n") + "\n", c.sw("append")));
});
function parseCsv(text: string, d: string, header?: string[]): PSObj[] {
  const rows: string[][] = [];
  let row: string[] = [], cur = "", q = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (q) { if (ch === '"') { if (text[i + 1] === '"') { cur += '"'; i++; } else q = false; } else cur += ch; }
    else if (ch === '"') q = true;
    else if (ch === d) { row.push(cur); cur = ""; }
    else if (ch === "\n" || ch === "\r") { if (ch === "\r" && text[i + 1] === "\n") i++; row.push(cur); cur = ""; if (row.some((x) => x !== "") || row.length > 1) rows.push(row); row = []; }
    else cur += ch;
  }
  if (cur !== "" || row.length) { row.push(cur); rows.push(row); }
  const hdr = header ?? rows.shift() ?? [];
  return rows.map((r) => { const o = new PSObj("System.Management.Automation.PSCustomObject"); hdr.forEach((h, i) => o.set(h, r[i] ?? null)); return o; });
}
def("ConvertFrom-Csv", "InputObject:0 Delimiter:1 Header", (c) => {
  const text = (c.input ?? toArray(c.get("inputobject"))).map(toStr).join("\n");
  parseCsv(text, toStr(c.get("delimiter", ",")), c.has("header") ? toArray(c.get("header")).map(toStr) : undefined).forEach((o) => c.emit(o));
});
def("Import-Csv", "Path:0 Delimiter:1 Header Encoding", (c) =>
  guard(c, () => parseCsv(c.ip.vfs.read(toStr(c.get("path"))), toStr(c.get("delimiter", ",")), c.has("header") ? toArray(c.get("header")).map(toStr) : undefined).forEach((o) => c.emit(o))));

// ---------------- 网络（同步 XHR，仅 Worker 内可用） ----------------
function httpCall(c: Ctx, isRest: boolean) {
  const uri = toStr(c.get("uri"));
  const X: any = (globalThis as any).XMLHttpRequest;
  if (!X) { c.err("Network access is not available in this environment.", "System.Net.Http.HttpRequestException", uri, "WebCmdletWebResponseException"); return; }
  try {
    const x = new X();
    x.open(toStr(c.get("method", "GET")).toUpperCase(), uri, false);
    const h = c.get("headers");
    if (h instanceof PSHash) h.entries().forEach(([k, v]) => x.setRequestHeader(toStr(k), toStr(v)));
    let body = c.get("body", null);
    if (body instanceof PSHash || body instanceof PSObj) { body = JSON.stringify(toJsonVal(c, body, 0, 10)); x.setRequestHeader("Content-Type", "application/json"); }
    x.send(body === null ? null : toStr(body));
    if (x.status >= 400) { c.err(`Response status code does not indicate success: ${x.status} (${x.statusText}).`, "Microsoft.PowerShell.Commands.HttpResponseException", uri, "WebCmdletWebResponseException"); return; }
    const text = x.responseText as string;
    if (isRest) {
      try { const r = fromJsonVal(JSON.parse(text), false); if (Array.isArray(r)) r.forEach((i) => c.emit(i)); else c.emit(r); } catch { c.emit(text); }
    } else c.emit(mkObj("Microsoft.PowerShell.Commands.HtmlWebResponseObject", { StatusCode: x.status, StatusDescription: x.statusText, Content: text, RawContentLength: text.length }));
  } catch (e: any) {
    c.err(`Unable to connect to ${uri}: ${e.message ?? e}`, "System.Net.Http.HttpRequestException", uri, "WebCmdletWebResponseException");
  }
}
const WEB = "Uri:0 Method Body Headers ContentType UseBasicParsing:s OutFile TimeoutSec";
def("Invoke-WebRequest", WEB, (c) => httpCall(c, false));
def("Invoke-RestMethod", WEB, (c) => httpCall(c, true));

// ---------------- 全局变量初始化 ----------------
export function initGlobals(ip: any) {
  const v = (n: string, x: any) => ip.global.vars.set(n.toLowerCase(), x);
  const ver = castTo("version", "7.7.0");
  const t = new PSHash();
  t.set("PSVersion", ver);
  t.set("PSEdition", "Core");
  t.set("GitCommitId", "7.7.0");
  t.set("OS", "Microsoft Windows 10.0.26100");
  t.set("Platform", "Win32NT");
  t.set("PSCompatibleVersions", ["1.0", "2.0", "3.0", "4.0", "5.0", "5.1", "6.0", "7.0"]);
  t.set("PSRemotingProtocolVersion", castTo("version", "2.3"));
  t.set("SerializationVersion", castTo("version", "1.1.0.1"));
  t.set("WSManStackVersion", castTo("version", "3.0"));
  v("PSVersionTable", t);
  v("HOME", "C:\\Users\\user");
  v("PID", 5316);
  v("PSHOME", "C:\\Program Files\\PowerShell\\7");
  v("PROFILE", "C:\\Users\\user\\Documents\\PowerShell\\Microsoft.PowerShell_profile.ps1");
  v("ShellId", "Microsoft.PowerShell");
  v("IsWindows", true); v("IsLinux", false); v("IsMacOS", false); v("IsCoreCLR", true);
  v("PSScriptRoot", ""); v("PSCommandPath", "");
  v("ErrorActionPreference", "Continue"); v("WarningPreference", "Continue"); v("VerbosePreference", "SilentlyContinue");
  v("DebugPreference", "SilentlyContinue"); v("InformationPreference", "SilentlyContinue"); v("ProgressPreference", "Continue");
  v("ConfirmPreference", "High"); v("WhatIfPreference", false); v("MaximumHistoryCount", 4096);
  v("LASTEXITCODE", 0); v("args", []);
  v("MyInvocation", mkObj("System.Management.Automation.InvocationInfo", { MyCommand: "", ScriptName: "", InvocationName: "", Line: "", PSCommandPath: "", PSScriptRoot: "" }));
  const raw = mkObj("System.Management.Automation.Internal.Host.InternalHostRawUserInterface", {
    WindowSize: mkObj("System.Management.Automation.Host.Size", { Width: 120, Height: 30, __str: "120,30" }),
    BufferSize: mkObj("System.Management.Automation.Host.Size", { Width: 120, Height: 3000, __str: "120,3000" }),
    ForegroundColor: "Gray", BackgroundColor: "Black", WindowTitle: "PowerShell 7.7.0",
  });
  v("Host", mkObj("System.Management.Automation.Internal.Host.InternalHost", { Name: "ConsoleHost", Version: ver, InstanceId: "7a1c0d9e-3b4f-4f6a-9d1e-0c5b7f2a1e00", UI: mkObj("System.Management.Automation.Internal.Host.InternalHostUserInterface", { RawUI: raw }), CurrentCulture: "en-US" }));
  const envs: Record<string, string> = {
    USERNAME: "user", USERDOMAIN: "DESKTOP-PS77", COMPUTERNAME: "DESKTOP-PS77", OS: "Windows_NT", USERPROFILE: "C:\\Users\\user", HOMEDRIVE: "C:", HOMEPATH: "\\Users\\user",
    SystemRoot: "C:\\Windows", windir: "C:\\Windows", SystemDrive: "C:", ProgramFiles: "C:\\Program Files", TEMP: "C:\\Users\\user\\AppData\\Local\\Temp", TMP: "C:\\Users\\user\\AppData\\Local\\Temp",
    APPDATA: "C:\\Users\\user\\AppData\\Roaming", LOCALAPPDATA: "C:\\Users\\user\\AppData\\Local", PROCESSOR_ARCHITECTURE: "AMD64", NUMBER_OF_PROCESSORS: "8",
    PATH: "C:\\Program Files\\PowerShell\\7;C:\\Windows\\system32;C:\\Windows;C:\\Windows\\System32\\Wbem", PATHEXT: ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.MSC;.CPL", ComSpec: "C:\\Windows\\system32\\cmd.exe",
    PSModulePath: "C:\\Users\\user\\Documents\\PowerShell\\Modules;C:\\Program Files\\PowerShell\\Modules",
  };
  for (const k of Object.keys(envs)) ip.env.set(k, envs[k]);
  void Ref; void Stopwatch; void numStr; void formatTimeSpan;
}
