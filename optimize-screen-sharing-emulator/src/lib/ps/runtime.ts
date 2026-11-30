/* PowerShell 运行时：值模型、类型转换、运算符、格式化 */

export class Dict {
  m = new Map<string, [any, any]>();
  static nk(k: any): string {
    return typeof k === "string" ? "s:" + k.toLowerCase() : "o:" + String(k);
  }
  get(k: any): any {
    const e = this.m.get(Dict.nk(k));
    return e ? e[1] : null;
  }
  has(k: any) {
    return this.m.has(Dict.nk(k));
  }
  set(k: any, v: any) {
    const nk = Dict.nk(k);
    const e = this.m.get(nk);
    if (e) e[1] = v;
    else this.m.set(nk, [k, v]);
  }
  delete(k: any) {
    return this.m.delete(Dict.nk(k));
  }
  keys(): any[] {
    return [...this.m.values()].map((e) => e[0]);
  }
  values(): any[] {
    return [...this.m.values()].map((e) => e[1]);
  }
  entries(): [any, any][] {
    return [...this.m.values()].map((e) => [e[0], e[1]] as [any, any]);
  }
  get size() {
    return this.m.size;
  }
  clear() {
    this.m.clear();
  }
}
export class PSHash extends Dict {}
export class PSObj extends Dict {
  constructor(public typeName = "System.Management.Automation.PSCustomObject") {
    super();
  }
}
export class ScriptBlock {
  constructor(public body: any, public src: string) {}
}
export class PSType {
  constructor(public name: string) {}
}
export class PSErr {
  constructor(
    public message: string,
    public typeName = "System.Management.Automation.RuntimeException",
    public target: any = null,
    public id = "RuntimeException",
    public thrown: any = undefined,
    public cmd = ""
  ) {}
}
export class ThrowSig {
  constructor(public rec: PSErr) {}
}
export class BreakSig {
  constructor(public label?: string) {}
}
export class ContinueSig {
  constructor(public label?: string) {}
}
export class ReturnSig {
  constructor(public value: any) {}
}
export class ExitSig {
  constructor(public code: number) {}
}
export class FormatOut {
  constructor(public text: string) {}
}
export class Ref {
  constructor(public get: () => any, public set: (v: any) => void) {}
}
export class TimeSpan {
  constructor(public ms: number) {}
}
export class StringBuilder {
  s = "";
}
export class Stopwatch {
  start = 0;
  acc = 0;
  running = false;
}
export class Rng {
  state: number;
  constructor(seed?: number) {
    this.state = seed === undefined ? (Math.random() * 2 ** 31) | 0 : seed | 0;
  }
  next(): number {
    // mulberry32
    let t = (this.state += 0x6d2b79f5);
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  }
}

export function fail(msg: string, type = "System.Management.Automation.RuntimeException", id = "RuntimeException"): never {
  throw new ThrowSig(new PSErr(msg, type, null, id));
}

export function numStr(n: number): string {
  if (Number.isNaN(n)) return "NaN";
  if (!isFinite(n)) return n > 0 ? "Infinity" : "-Infinity";
  if (Number.isInteger(n)) {
    if (Math.abs(n) < 1e21) return String(n);
    return n.toExponential().replace("e+", "E+").replace("e-", "E-");
  }
  let s = n.toPrecision(15);
  if (s.includes("e")) {
    const [m, e] = s.split("e");
    const mm = m.includes(".") ? m.replace(/0+$/, "").replace(/\.$/, "") : m;
    const sign = e[0] === "-" ? "-" : "+";
    const digits = e.replace(/^[+-]/, "").padStart(2, "0");
    return `${mm}E${sign}${digits}`;
  }
  if (s.includes(".")) s = s.replace(/0+$/, "").replace(/\.$/, "");
  return s;
}

export function typeName(v: any): string {
  if (v === null || v === undefined) return "";
  if (typeof v === "string") return "System.String";
  if (typeof v === "boolean") return "System.Boolean";
  if (typeof v === "number")
    return Number.isInteger(v) ? (Math.abs(v) <= 2147483647 ? "System.Int32" : "System.Int64") : "System.Double";
  if (Array.isArray(v))
    return (v as any).$kind === "List" ? "System.Collections.Generic.List`1[System.Object]" : (v as any).$kind === "ArrayList" ? "System.Collections.ArrayList" : "System.Object[]";
  if (v instanceof PSHash) return "System.Collections.Hashtable";
  if (v instanceof PSObj) return v.typeName;
  if (v instanceof ScriptBlock) return "System.Management.Automation.ScriptBlock";
  if (v instanceof Date) return "System.DateTime";
  if (v instanceof TimeSpan) return "System.TimeSpan";
  if (v instanceof PSErr) return "System.Management.Automation.ErrorRecord";
  if (v instanceof PSType) return "System.RuntimeType";
  if (v instanceof RegExp) return "System.Text.RegularExpressions.Regex";
  if (v instanceof StringBuilder) return "System.Text.StringBuilder";
  if (v instanceof Stopwatch) return "System.Diagnostics.Stopwatch";
  if (v instanceof Rng) return "System.Random";
  return "System.Object";
}

export const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
export const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

export function toStr(v: any, ofsArg?: any): string {
  const ofs: string = typeof ofsArg === "string" ? ofsArg : " ";
  if (v === null || v === undefined) return "";
  switch (typeof v) {
    case "string":
      return v;
    case "boolean":
      return v ? "True" : "False";
    case "number":
      return numStr(v);
  }
  if (Array.isArray(v)) return v.map((x) => toStr(x, ofs)).join(ofs);
  if (v instanceof PSHash) return "System.Collections.Hashtable";
  if (v instanceof PSObj) {
    if (v.typeName === "System.Version") return v.get("Major") + "." + v.get("Minor") + (v.has("Patch") ? "." + v.get("Patch") : "");
    if (v.has("__str")) return String(v.get("__str"));
    if (v.typeName.includes("FileInfo") || v.typeName.includes("DirectoryInfo")) return String(v.get("FullName"));
    if (v.typeName.includes("Process")) return `System.Diagnostics.Process (${v.get("ProcessName")})`;
    if (v.typeName === "System.Management.Automation.PSCustomObject")
      return "@{" + v.entries().map(([k, x]) => `${k}=${toStr(x)}`).join("; ") + "}";
    return v.typeName;
  }
  if (v instanceof ScriptBlock) return v.src;
  if (v instanceof Date) return formatDate(v, "MM/dd/yyyy HH:mm:ss");
  if (v instanceof TimeSpan) return formatTimeSpan(v);
  if (v instanceof PSErr) return v.message;
  if (v instanceof PSType) return v.name;
  if (v instanceof RegExp) return v.source;
  if (v instanceof StringBuilder) return v.s;
  if (v instanceof FormatOut) return v.text;
  return String(v);
}

export function formatTimeSpan(t: TimeSpan): string {
  const neg = t.ms < 0;
  let ms = Math.abs(t.ms);
  const d = Math.floor(ms / 86400000);
  ms -= d * 86400000;
  const h = Math.floor(ms / 3600000);
  ms -= h * 3600000;
  const m = Math.floor(ms / 60000);
  ms -= m * 60000;
  const s = Math.floor(ms / 1000);
  ms = Math.round(ms - s * 1000);
  const p = (n: number, w = 2) => String(n).padStart(w, "0");
  return (neg ? "-" : "") + (d ? d + "." : "") + `${p(h)}:${p(m)}:${p(s)}` + (ms ? "." + p(ms, 3) + "0000" : "");
}

export function toBool(v: any): boolean {
  if (v === null || v === undefined) return false;
  if (typeof v === "boolean") return v;
  if (typeof v === "number") return v !== 0;
  if (typeof v === "string") return v.length > 0;
  if (Array.isArray(v)) return v.length === 0 ? false : v.length === 1 ? toBool(v[0]) : true;
  return true;
}

export function parseNumber(s: string): number | null {
  const t = s.trim();
  if (t === "") return 0;
  if (/^[+-]?0x[0-9a-f]+$/i.test(t)) return t[0] === "-" ? -parseInt(t.slice(3), 16) : parseInt(t.replace(/^\+/, ""), 16);
  if (/^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i.test(t)) return Number(t);
  return null;
}

export function toNum(v: any, targetArg?: any): number {
  const target: string = typeof targetArg === "string" ? targetArg : "System.Int32";
  if (v === null || v === undefined) return 0;
  if (typeof v === "number") return v;
  if (typeof v === "boolean") return v ? 1 : 0;
  if (typeof v === "string") {
    const n = parseNumber(v);
    if (n === null)
      fail(`Cannot convert value "${v}" to type "${target}". Error: "The input string '${v}' was not in a correct format."`, "System.Management.Automation.PSInvalidCastException", "InvalidArgument");
    return n;
  }
  if (v instanceof Date) return v.getTime();
  if (v instanceof TimeSpan) return v.ms;
  if (Array.isArray(v) && v.length === 1) return toNum(v[0], target);
  fail(`Cannot convert "${toStr(v)}" to type "${target}".`, "System.Management.Automation.PSInvalidCastException", "InvalidArgument");
}

export function roundEven(n: number): number {
  const f = Math.floor(n);
  const d = n - f;
  if (d < 0.5) return f;
  if (d > 0.5) return f + 1;
  return f % 2 === 0 ? f : f + 1;
}

export function toArray(v: any): any[] {
  if (v === null || v === undefined) return [];
  if (Array.isArray(v)) return v;
  return [v];
}

// ---------- 比较 ----------
export function psEq(a: any, b: any, cs = false): boolean {
  if (a === null || a === undefined) return b === null || b === undefined;
  if (b === null || b === undefined) return false;
  if (typeof a === "string") {
    const bs = toStr(b);
    return cs ? a === bs : a.toLowerCase() === bs.toLowerCase();
  }
  if (typeof a === "number") {
    if (typeof b === "string") {
      const n = parseNumber(b);
      return n !== null && n === a;
    }
    return a === (typeof b === "boolean" ? (b ? 1 : 0) : b);
  }
  if (typeof a === "boolean") return a === toBool(b);
  if (a instanceof Date) return b instanceof Date && a.getTime() === b.getTime();
  if (a instanceof TimeSpan) return b instanceof TimeSpan && a.ms === b.ms;
  return a === b;
}
export function psCmp(a: any, b: any, cs = false): number {
  if (a === null || a === undefined) a = typeof b === "number" ? 0 : "";
  if (b === null || b === undefined) b = typeof a === "number" ? 0 : "";
  if (typeof a === "number") {
    const nb = typeof b === "number" ? b : toNum(b);
    return a < nb ? -1 : a > nb ? 1 : 0;
  }
  if (a instanceof Date && b instanceof Date) return a.getTime() - b.getTime();
  if (a instanceof TimeSpan && b instanceof TimeSpan) return a.ms - b.ms;
  if (typeof a === "boolean") return Number(a) - Number(toBool(b));
  const sa = toStr(a);
  const sb = toStr(b);
  if (cs) return sa < sb ? -1 : sa > sb ? 1 : 0;
  const la = sa.toLowerCase();
  const lb = sb.toLowerCase();
  return la < lb ? -1 : la > lb ? 1 : 0;
}

// ---------- 正则 / 通配符 ----------
const reCache = new Map<string, RegExp>();
export function toRegExp(pat: any, cs: boolean, extra = ""): RegExp {
  if (pat instanceof RegExp) return pat;
  const p = toStr(pat);
  const key = (cs ? "c" : "i") + extra + ":" + p;
  let r = reCache.get(key);
  if (!r) {
    let src = p;
    let flags = "g" + extra + (cs ? "" : "i");
    while (/^\(\?[imsx]+\)/.test(src)) {
      const m = /^\(\?([imsx]+)\)/.exec(src)!;
      for (const f of m[1]) {
        if (f === "i" && !flags.includes("i")) flags += "i";
        if (f === "s" && !flags.includes("s")) flags += "s";
        if (f === "m" && !flags.includes("m")) flags += "m";
      }
      src = src.slice(m[0].length);
    }
    src = src.replace(/\\A/g, "^").replace(/\\Z/g, "$").replace(/\\z/g, "$");
    if (/\\p\{/.test(src) && !flags.includes("u")) flags += "u";
    try {
      r = new RegExp(src, flags);
    } catch (e: any) {
      fail(`Cannot parse the regular expression '${p}': ${e.message}`, "System.ArgumentException", "InvalidRegex");
    }
    reCache.set(key, r!);
  }
  r!.lastIndex = 0;
  return r!;
}
export function wildcardToRegExp(p: string, cs = false): RegExp {
  let s = "^";
  for (let i = 0; i < p.length; i++) {
    const c = p[i];
    if (c === "*") s += ".*";
    else if (c === "?") s += ".";
    else if (c === "[") {
      const j = p.indexOf("]", i + 1);
      if (j > i) {
        s += "[" + p.slice(i + 1, j).replace(/\\/g, "\\\\") + "]";
        i = j;
      } else s += "\\[";
    } else if (c === "`" && i + 1 < p.length) s += p[++i].replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    else s += c.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }
  return new RegExp(s + "$", cs ? "s" : "is");
}

// ---------- 数字 / 日期格式化 ----------
function group(intPart: string): string {
  return intPart.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}
export function formatNumber(n: number, fmt: string): string {
  if (fmt === "" || fmt === undefined) return numStr(n);
  const m = /^([a-zA-Z])(\d*)$/.exec(fmt);
  if (m) {
    const c = m[1];
    const prec = m[2] === "" ? undefined : parseInt(m[2], 10);
    switch (c.toUpperCase()) {
      case "N": {
        const s = Math.abs(n).toFixed(prec ?? 2);
        const [i, f] = s.split(".");
        return (n < 0 && Number(s) !== 0 ? "-" : "") + group(i) + (f ? "." + f : "");
      }
      case "F":
        return n.toFixed(prec ?? 2);
      case "D":
        return (n < 0 ? "-" : "") + String(Math.abs(Math.trunc(n))).padStart(prec ?? 1, "0");
      case "P": {
        const s = Math.abs(n * 100).toFixed(prec ?? 2);
        const [i, f] = s.split(".");
        return (n < 0 ? "-" : "") + group(i) + (f ? "." + f : "") + "%";
      }
      case "C": {
        const s = Math.abs(n).toFixed(prec ?? 2);
        const [i, f] = s.split(".");
        return (n < 0 ? "-" : "") + "$" + group(i) + (f ? "." + f : "");
      }
      case "X": {
        const h = (n < 0 ? n >>> 0 : Math.trunc(n)).toString(16).padStart(prec ?? 1, "0");
        return c === "X" ? h.toUpperCase() : h;
      }
      case "E": {
        const s = n.toExponential(prec ?? 6);
        const [mm, e] = s.split("e");
        return mm + (c === "E" ? "E" : "e") + e[0] + e.slice(1).padStart(3, "0");
      }
      case "G":
        return prec === undefined ? numStr(n) : String(Number(n.toPrecision(prec)));
      case "R":
        return numStr(n);
    }
  }
  const first = fmt.search(/[0#,.]/);
  if (first < 0) return fmt;
  let last = first;
  for (let i = fmt.length - 1; i >= first; i--)
    if (/[0#,.]/.test(fmt[i])) {
      last = i;
      break;
    }
  const prefix = fmt.slice(0, first).replace(/['"\\]/g, "");
  const suffix = fmt.slice(last + 1).replace(/['"\\]/g, "");
  const core = fmt.slice(first, last + 1);
  const pct = fmt.includes("%");
  const val = pct ? n * 100 : n;
  const [ip, fp = ""] = core.split(".");
  const thousands = ip.includes(",");
  const minInt = (ip.match(/0/g) || []).length;
  const minFrac = (fp.match(/0/g) || []).length;
  const maxFrac = fp.replace(/[^0#]/g, "").length;
  const s = Math.abs(val).toFixed(maxFrac);
  let [i, f = ""] = s.split(".");
  while (f.length > minFrac && f.endsWith("0")) f = f.slice(0, -1);
  i = i.replace(/^0+/, "");
  i = i.padStart(minInt, "0");
  if (thousands) i = group(i);
  const neg = val < 0 && Number(s) !== 0;
  return prefix + (neg ? "-" : "") + i + (f ? "." + f : "") + suffix;
}

export function formatDate(d: Date, fmt: string): string {
  const p = (n: number, w = 2) => String(n).padStart(w, "0");
  if (fmt.length === 1) {
    switch (fmt) {
      case "d": return formatDate(d, "M/d/yyyy");
      case "D": return formatDate(d, "dddd, MMMM d, yyyy");
      case "t": return formatDate(d, "h:mm tt");
      case "T": return formatDate(d, "h:mm:ss tt");
      case "f": return formatDate(d, "dddd, MMMM d, yyyy h:mm tt");
      case "F": return formatDate(d, "dddd, MMMM d, yyyy h:mm:ss tt");
      case "g": return formatDate(d, "M/d/yyyy h:mm tt");
      case "G": return formatDate(d, "M/d/yyyy h:mm:ss tt");
      case "s": return formatDate(d, "yyyy-MM-ddTHH:mm:ss");
      case "u": return formatDate(new Date(d.getTime() + d.getTimezoneOffset() * 60000), "yyyy-MM-dd HH:mm:ssZ");
      case "o": case "O": return formatDate(d, "yyyy-MM-ddTHH:mm:ss.fffffffzzz");
      case "M": case "m": return formatDate(d, "MMMM d");
      case "Y": case "y": return formatDate(d, "MMMM yyyy");
      case "R": case "r": return formatDate(d, "ddd, dd MMM yyyy HH:mm:ss 'GMT'");
    }
  }
  let out = "";
  for (let i = 0; i < fmt.length; ) {
    const c = fmt[i];
    let j = i;
    while (j < fmt.length && fmt[j] === c) j++;
    const n = j - i;
    if (c === "'" || c === '"') {
      const e = fmt.indexOf(c, i + 1);
      out += fmt.slice(i + 1, e < 0 ? fmt.length : e);
      i = e < 0 ? fmt.length : e + 1;
      continue;
    }
    if (c === "\\") {
      out += fmt[i + 1] ?? "";
      i += 2;
      continue;
    }
    switch (c) {
      case "y": out += n >= 3 ? p(d.getFullYear(), n) : p(d.getFullYear() % 100, n); break;
      case "M": out += n === 1 ? d.getMonth() + 1 : n === 2 ? p(d.getMonth() + 1) : n === 3 ? MONTHS[d.getMonth()].slice(0, 3) : MONTHS[d.getMonth()]; break;
      case "d": out += n === 1 ? d.getDate() : n === 2 ? p(d.getDate()) : n === 3 ? DAYS[d.getDay()].slice(0, 3) : DAYS[d.getDay()]; break;
      case "H": out += n === 1 ? d.getHours() : p(d.getHours()); break;
      case "h": { const h = d.getHours() % 12 || 12; out += n === 1 ? h : p(h); break; }
      case "m": out += n === 1 ? d.getMinutes() : p(d.getMinutes()); break;
      case "s": out += n === 1 ? d.getSeconds() : p(d.getSeconds()); break;
      case "f": out += p(d.getMilliseconds(), 3).padEnd(n, "0").slice(0, n); break;
      case "t": out += (d.getHours() < 12 ? "AM" : "PM").slice(0, n === 1 ? 1 : 2); break;
      case "z": {
        const o = -d.getTimezoneOffset();
        const sign = o >= 0 ? "+" : "-";
        const a = Math.abs(o);
        out += n === 1 ? sign + Math.floor(a / 60) : n === 2 ? sign + p(Math.floor(a / 60)) : `${sign}${p(Math.floor(a / 60))}:${p(a % 60)}`;
        break;
      }
      case "K": {
        const o = -d.getTimezoneOffset();
        out += `${o >= 0 ? "+" : "-"}${p(Math.floor(Math.abs(o) / 60))}:${p(Math.abs(o) % 60)}`;
        break;
      }
      default: out += fmt.slice(i, j);
    }
    i = j;
  }
  return out;
}

export function formatString(fmt: string, args: any[]): string {
  return fmt.replace(/\{\{|\}\}|\{(\d+)(?:,(-?\d+))?(?::([^}]*))?\}/g, (m, idx, align, spec) => {
    if (m === "{{") return "{";
    if (m === "}}") return "}";
    const i = parseInt(idx, 10);
    if (i >= args.length)
      fail("Index (zero based) must be greater than or equal to zero and less than the size of the argument list.", "System.FormatException", "FormatError");
    const v = args[i];
    let s: string;
    if (spec !== undefined && spec !== "") {
      if (typeof v === "number") s = formatNumber(v, spec);
      else if (v instanceof Date) s = formatDate(v, spec);
      else s = toStr(v);
    } else s = toStr(v);
    if (align) {
      const w = parseInt(align, 10);
      s = w < 0 ? s.padEnd(-w) : s.padStart(w);
    }
    return s;
  });
}

export function typeIs(v: any, name: string): boolean {
  const t = name.toLowerCase().replace(/^system\./, "");
  if (v === null || v === undefined) return false;
  switch (t) {
    case "string": return typeof v === "string";
    case "int": case "int32": case "long": case "int64": case "short": case "byte": return typeof v === "number" && Number.isInteger(v);
    case "double": case "float": case "single": case "decimal": return typeof v === "number" && !Number.isInteger(v);
    case "bool": case "boolean": return typeof v === "boolean";
    case "array": case "object[]": return Array.isArray(v);
    case "hashtable": case "collections.hashtable": return v instanceof PSHash;
    case "pscustomobject": case "psobject": return v instanceof PSObj;
    case "scriptblock": case "management.automation.scriptblock": return v instanceof ScriptBlock;
    case "datetime": return v instanceof Date;
    case "timespan": return v instanceof TimeSpan;
    case "char": return typeof v === "string" && v.length === 1;
    case "regex": case "text.regularexpressions.regex": return v instanceof RegExp;
    case "object": return true;
    case "valuetype": return typeof v === "number" || typeof v === "boolean" || v instanceof Date;
    case "collections.arraylist": return Array.isArray(v) && (v as any).$kind === "ArrayList";
    case "exception": return v instanceof PSObj && /exception$/i.test(v.typeName);
    case "management.automation.errorrecord": case "errorrecord": return v instanceof PSErr;
  }
  return typeName(v).toLowerCase().replace(/^system\./, "") === t;
}

const KNOWN_TYPES = new Set(
  "int int32 int16 short long int64 uint16 uint32 uint64 byte sbyte double float single decimal string char bool boolean switch array object[] string[] int[] int32[] long[] double[] bool[] char[] byte[] object hashtable ordered pscustomobject psobject datetime timespan version regex void guid xml ref scriptblock securestring psobject[] collections.hashtable".split(" ")
);
export function isKnownType(n: string) {
  return KNOWN_TYPES.has(n.toLowerCase().replace(/^system\./, ""));
}

export function castTo(tn: string, v: any): any {
  const t = tn.toLowerCase().replace(/^system\./, "").replace(/^management\.automation\./, "");
  switch (t) {
    case "int": case "int32": case "uint32": case "int16": case "short": case "uint16": case "byte": case "sbyte": case "long": case "int64": case "uint64": {
      const n = roundEven(toNum(v, "System." + (t === "int" ? "Int32" : tn)));
      if ((t === "int" || t === "int32") && (n > 2147483647 || n < -2147483648))
        fail(`Cannot convert value "${toStr(v)}" to type "System.Int32". Error: "Value was either too large or too small for an Int32."`, "System.Management.Automation.PSInvalidCastException", "InvalidArgument");
      if (t === "byte" && (n < 0 || n > 255)) fail(`Cannot convert value "${toStr(v)}" to type "System.Byte". Error: "Value was either too large or too small for an unsigned byte."`);
      return n;
    }
    case "double": case "float": case "single": case "decimal": return toNum(v, "System." + (t === "float" ? "Single" : t[0].toUpperCase() + t.slice(1)));
    case "string": return toStr(v);
    case "char": if (typeof v === "number") return String.fromCharCode(v); return toStr(v).slice(0, 1);
    case "bool": case "boolean": case "switch": return toBool(v);
    case "array": case "object[]": return Array.isArray(v) ? v : toArray(v);
    case "string[]": return toArray(v).map((x) => toStr(x));
    case "int[]": case "int32[]": case "long[]": return toArray(v).map((x) => roundEven(toNum(x)));
    case "double[]": return toArray(v).map((x) => toNum(x));
    case "bool[]": return toArray(v).map(toBool);
    case "char[]": return typeof v === "string" ? v.split("") : toArray(v).map((x) => castTo("char", x));
    case "byte[]": return toArray(v).map((x) => toNum(x) & 255);
    case "datetime": {
      if (v instanceof Date) return v;
      if (typeof v === "number") return new Date(v);
      const d = new Date(toStr(v));
      if (isNaN(d.getTime()))
        fail(`Cannot convert value "${toStr(v)}" to type "System.DateTime". Error: "String '${toStr(v)}' was not recognized as a valid DateTime."`, "System.Management.Automation.PSInvalidCastException", "InvalidArgument");
      return d;
    }
    case "timespan": {
      if (v instanceof TimeSpan) return v;
      const m = /^(?:(\d+)\.)?(\d+):(\d+):(\d+)(?:\.(\d+))?$/.exec(toStr(v));
      if (m) return new TimeSpan((+(m[1] || 0) * 86400 + +m[2] * 3600 + +m[3] * 60 + +m[4]) * 1000 + (m[5] ? +("0." + m[5]) * 1000 : 0));
      return new TimeSpan(toNum(v));
    }
    case "version": {
      if (v instanceof PSObj && v.typeName === "System.Version") return v;
      const parts = toStr(v).split(".").map((x) => parseInt(x, 10));
      if (parts.length < 2 || parts.some(isNaN)) fail(`Cannot convert value "${toStr(v)}" to type "System.Version". Error: "Version string portion was too short or too long."`);
      const o = new PSObj("System.Version");
      o.set("Major", parts[0]);
      o.set("Minor", parts[1]);
      if (parts.length > 2) o.set("Patch", parts[2]);
      return o;
    }
    case "regex": case "text.regularexpressions.regex": return toRegExp(v, false);
    case "hashtable": case "collections.hashtable": case "ordered": {
      if (v instanceof PSHash) return v;
      const h = new PSHash();
      if (v instanceof PSObj) v.entries().forEach(([k, x]) => h.set(k, x));
      return h;
    }
    case "pscustomobject": case "psobject": {
      if (v instanceof PSObj) return v;
      if (v instanceof PSHash) {
        const o = new PSObj();
        v.entries().forEach(([k, x]) => o.set(toStr(k), x));
        return o;
      }
      return v;
    }
    case "object": case "scriptblock": case "psobject[]": return v;
    case "void": return undefined;
    case "guid": case "securestring": case "xml": return toStr(v);
  }
  if (t.endsWith("[]")) return toArray(v);
  fail(`Unable to find type [${tn}].`, "System.Management.Automation.RuntimeException", "TypeNotFound");
}

// ---------- 运算符 ----------
export function add(l: any, r: any): any {
  if (Array.isArray(l)) return l.concat(Array.isArray(r) ? r : [r]);
  if (l === null || l === undefined) return r;
  if (typeof l === "string") return l + toStr(r);
  if (typeof l === "number") {
    if (typeof r === "string") {
      const n = parseNumber(r);
      if (n === null) fail(`Cannot convert value "${r}" to type "System.Int32". Error: "The input string '${r}' was not in a correct format."`, "System.Management.Automation.PSInvalidCastException");
      return l + n;
    }
    return l + toNum(r);
  }
  if (l instanceof PSHash && r instanceof PSHash) {
    const h = new PSHash();
    l.entries().forEach(([k, v]) => h.set(k, v));
    r.entries().forEach(([k, v]) => {
      if (h.has(k)) fail(`Item has already been added. Key in dictionary: '${toStr(k)}'  Key being added: '${toStr(k)}'`, "System.ArgumentException");
      h.set(k, v);
    });
    return h;
  }
  if (l instanceof Date && r instanceof TimeSpan) return new Date(l.getTime() + r.ms);
  if (l instanceof TimeSpan && r instanceof TimeSpan) return new TimeSpan(l.ms + r.ms);
  fail(`Method invocation failed because [${typeName(l)}] does not contain a method named 'op_Addition'.`, "System.Management.Automation.RuntimeException", "OperatorNotDefined");
}
export function arith(op: string, l: any, r: any): any {
  switch (op) {
    case "+": return add(l, r);
    case "-":
      if (l instanceof Date && r instanceof Date) return new TimeSpan(l.getTime() - r.getTime());
      if (l instanceof Date && r instanceof TimeSpan) return new Date(l.getTime() - r.ms);
      if (l instanceof TimeSpan && r instanceof TimeSpan) return new TimeSpan(l.ms - r.ms);
      return toNum(l) - toNum(r);
    case "*":
      if (typeof l === "string") { const n = toNum(r); return n <= 0 ? "" : l.repeat(n); }
      if (Array.isArray(l)) { const n = toNum(r); let a: any[] = []; for (let i = 0; i < n; i++) a = a.concat(l); return a; }
      return toNum(l) * toNum(r);
    case "/": {
      const d = toNum(r);
      if (d === 0) fail("Attempted to divide by zero.", "System.DivideByZeroException", "RuntimeException");
      return toNum(l) / d;
    }
    case "%": {
      const d = toNum(r);
      if (d === 0) fail("Attempted to divide by zero.", "System.DivideByZeroException", "RuntimeException");
      return toNum(l) % d;
    }
  }
  fail("Unknown operator " + op);
}
