/* .NET 风格成员：属性、方法、静态成员、对象构造 */
import {
  PSHash, PSObj, ScriptBlock, PSType, PSErr, TimeSpan, StringBuilder, Stopwatch, Rng, Ref, DAYS,
  fail, toStr, toNum, toBool, toArray, psEq, psCmp, formatNumber, formatDate, formatString, formatTimeSpan,
  castTo, typeName, toRegExp, roundEven, parseNumber, ThrowSig,
} from "./runtime";

type IP = any;

const mk = (typeName: string, props: Record<string, any>) => {
  const o = new PSObj(typeName);
  for (const k of Object.keys(props)) o.set(k, props[k]);
  return o;
};

export function psTypeName(v: any): string {
  return typeName(v);
}

export function newMatch(m: RegExpMatchArray | null, input: string): PSObj {
  const o = new PSObj("System.Text.RegularExpressions.Match");
  if (!m) {
    o.set("Success", false);
    o.set("Value", "");
    o.set("Index", 0);
    o.set("Length", 0);
    o.set("Groups", new PSHash());
    return o;
  }
  o.set("Success", true);
  o.set("Value", m[0]);
  o.set("Index", m.index ?? 0);
  o.set("Length", m[0].length);
  const g = new PSHash();
  for (let i = 0; i < m.length; i++)
    g.set(i, mk("System.Text.RegularExpressions.Group", { Success: m[i] !== undefined, Value: m[i] ?? "", Name: String(i), Length: (m[i] ?? "").length }));
  if (m.groups)
    for (const k of Object.keys(m.groups))
      g.set(k, mk("System.Text.RegularExpressions.Group", { Success: m.groups[k] !== undefined, Value: m.groups[k] ?? "", Name: k, Length: (m.groups[k] ?? "").length }));
  o.set("Groups", g);
  void input;
  return o;
}

function allMatches(re: RegExp, s: string): PSObj[] {
  const r = new RegExp(re.source, re.flags.includes("g") ? re.flags : re.flags + "g");
  return [...s.matchAll(r)].map((m) => newMatch(m, s));
}

function ex(type: string, msg: string): never {
  throw new ThrowSig(new PSErr(msg, type, null, type.split(".").pop()!));
}

// ---------------- getMember ----------------
export function getMember(ip: IP, obj: any, name: string): any {
  if (obj === null || obj === undefined) return null;
  const ln = name.toLowerCase();
  if (typeof obj === "string") {
    if (ln === "length") return obj.length;
    return null;
  }
  if (typeof obj === "number" || typeof obj === "boolean") return null;
  if (Array.isArray(obj)) {
    if (ln === "length" || ln === "count" || ln === "longlength") return obj.length;
    if (ln === "rank") return 1;
    if (ln === "syncroot") return obj;
    const out: any[] = [];
    for (const x of obj) {
      const v = getMember(ip, x, name);
      if (v !== null && v !== undefined) out.push(v);
    }
    return out.length === 0 ? null : out;
  }
  if (obj instanceof PSHash) {
    if (obj.has(name)) return obj.get(name);
    switch (ln) {
      case "keys": return obj.keys();
      case "values": return obj.values();
      case "count": return obj.size;
      case "isreadonly": case "isfixedsize": case "issynchronized": return false;
    }
    return null;
  }
  if (obj instanceof PSObj) {
    if (obj.has(name)) {
      const v = obj.get(name);
      return v;
    }
    if (ln === "psobject") {
      const props = obj.entries().filter(([k]) => !String(k).startsWith("__")).map(([k, v]) => mk("System.Management.Automation.PSNoteProperty", { Name: k, Value: v, TypeNameOfValue: typeName(v), MemberType: "NoteProperty" }));
      return mk("System.Management.Automation.PSMemberSet", { Properties: props, TypeNames: [obj.typeName] });
    }
    if (ln === "length" || ln === "count") return null;
    const st = ip.classStatic?.(obj.typeName, name);
    if (st !== undefined) return st;
    return null;
  }
  if (obj instanceof Date) {
    switch (ln) {
      case "year": return obj.getFullYear();
      case "month": return obj.getMonth() + 1;
      case "day": return obj.getDate();
      case "hour": return obj.getHours();
      case "minute": return obj.getMinutes();
      case "second": return obj.getSeconds();
      case "millisecond": return obj.getMilliseconds();
      case "dayofweek": return DAYS[obj.getDay()];
      case "dayofyear": return Math.floor((obj.getTime() - new Date(obj.getFullYear(), 0, 0).getTime()) / 86400000);
      case "date": return new Date(obj.getFullYear(), obj.getMonth(), obj.getDate());
      case "timeofday": return new TimeSpan(((obj.getHours() * 60 + obj.getMinutes()) * 60 + obj.getSeconds()) * 1000 + obj.getMilliseconds());
      case "ticks": return obj.getTime() * 10000 + 621355968000000000;
      case "kind": return "Local";
    }
    return null;
  }
  if (obj instanceof TimeSpan) {
    const ms = obj.ms;
    const tr = (n: number) => (n < 0 ? Math.ceil(n) : Math.floor(n));
    switch (ln) {
      case "days": return tr(ms / 86400000);
      case "hours": return tr(ms / 3600000) % 24;
      case "minutes": return tr(ms / 60000) % 60;
      case "seconds": return tr(ms / 1000) % 60;
      case "milliseconds": return tr(ms) % 1000;
      case "totaldays": return ms / 86400000;
      case "totalhours": return ms / 3600000;
      case "totalminutes": return ms / 60000;
      case "totalseconds": return ms / 1000;
      case "totalmilliseconds": return ms;
      case "ticks": return ms * 10000;
    }
    return null;
  }
  if (obj instanceof PSType) {
    switch (ln) {
      case "name": return obj.name.split(".").pop()!.replace(/`1\[.*$/, "");
      case "fullname": case "assemblyqualifiedname": return obj.name;
      case "namespace": return obj.name.split(".").slice(0, -1).join(".");
      case "basetype": return new PSType("System.Object");
      case "isarray": return obj.name.endsWith("[]");
    }
    return null;
  }
  if (obj instanceof StringBuilder) return ln === "length" ? obj.s.length : null;
  if (obj instanceof Stopwatch) {
    const el = obj.acc + (obj.running ? performance.now() - obj.start : 0);
    if (ln === "elapsedmilliseconds") return Math.floor(el);
    if (ln === "elapsed") return new TimeSpan(el);
    if (ln === "isrunning") return obj.running;
    if (ln === "elapsedticks") return Math.floor(el * 10000);
    return null;
  }
  if (obj instanceof PSErr) {
    switch (ln) {
      case "exception": {
        const o = new PSObj(obj.typeName);
        o.set("Message", obj.message);
        o.set("InnerException", null);
        o.set("Source", "");
        o.set("StackTrace", "");
        o.set("HResult", -2146233088);
        if (obj.thrown instanceof PSObj && /exception/i.test(obj.thrown.typeName)) return obj.thrown;
        return o;
      }
      case "targetobject": return obj.target;
      case "fullyqualifiederrorid": return obj.id;
      case "categoryinfo": return mk("System.Management.Automation.ErrorCategoryInfo", { Category: "NotSpecified", Reason: obj.typeName.split(".").pop(), Activity: obj.cmd, TargetName: toStr(obj.target), __str: `NotSpecified: (${toStr(obj.target)}:) [${obj.cmd}], ${obj.typeName.split(".").pop()}` });
      case "invocationinfo": return mk("System.Management.Automation.InvocationInfo", { MyCommand: obj.cmd, ScriptLineNumber: 1, Line: "", PositionMessage: "", InvocationName: obj.cmd });
      case "scriptstacktrace": return "";
      case "message": return obj.message;
    }
    return null;
  }
  if (obj instanceof RegExp) {
    if (ln === "options") return "None";
    return null;
  }
  if (obj instanceof ScriptBlock) {
    if (ln === "ast") return null;
    return null;
  }
  return null;
}

export function setMember(ip: IP, obj: any, name: string, v: any) {
  if (obj instanceof PSHash || obj instanceof PSObj) {
    obj.set(name, v);
    return;
  }
  if (obj instanceof StringBuilder && name.toLowerCase() === "length") {
    obj.s = obj.s.slice(0, toNum(v));
    return;
  }
  if (obj === null || obj === undefined) fail(`The property '${name}' cannot be found on this object. Verify that the property exists and can be set.`, "System.Management.Automation.RuntimeException", "PropertyAssignmentException");
  if (Array.isArray(obj)) return;
  fail(`The property '${name}' cannot be found on this object. Verify that the property exists and can be set.`, "System.Management.Automation.RuntimeException", "PropertyAssignmentException");
}

// ---------------- 方法 ----------------
function strSplit(s: string, args: any[]): string[] {
  let seps: string[];
  const a0 = args[0];
  if (a0 === undefined || a0 === null) return s.split(/\s+/).filter((x) => x !== "");
  seps = Array.isArray(a0) ? a0.map(toStr) : [toStr(a0)];
  let out: string[];
  if (seps.length === 1 && seps[0].length > 1) out = s.split(seps[0]);
  else {
    const set = new Set(seps.join("").split(""));
    out = [];
    let cur = "";
    for (const c of s) {
      if (set.has(c)) { out.push(cur); cur = ""; } else cur += c;
    }
    out.push(cur);
  }
  const opt = args.find((x) => typeof x === "string" && /RemoveEmptyEntries/i.test(x)) ?? (args.some((x) => x === 1) ? "RemoveEmptyEntries" : "");
  if (opt) out = out.filter((x) => x !== "");
  const cnt = args.find((x) => typeof x === "number" && x > 1);
  if (cnt && out.length > cnt) {
    // 重新合并（简化处理）
    const first = out.slice(0, cnt - 1);
    let rest = s;
    for (const p of first) rest = rest.slice(rest.indexOf(p) + p.length + 1);
    return [...first, rest];
  }
  return out;
}

function ci(args: any[], idx: number): boolean {
  const v = args[idx];
  return typeof v === "string" ? /IgnoreCase/i.test(v) : v === 1 || v === 3 || v === 5;
}

function strMethod(ip: IP, s: string, name: string, a: any[]): any {
  switch (name) {
    case "toupper": case "toupperinvariant": return s.toUpperCase();
    case "tolower": case "tolowerinvariant": return s.toLowerCase();
    case "trim": case "trimstart": case "trimend": {
      const chars = a.length ? a.flatMap((x) => (Array.isArray(x) ? x : [x])).map(toStr).join("") : null;
      const re = chars === null ? "\\s" : "[" + chars.replace(/[\\\]^-]/g, "\\$&") + "]";
      if (name === "trim") return s.replace(new RegExp(`^${re}+|${re}+$`, "g"), "");
      if (name === "trimstart") return s.replace(new RegExp(`^${re}+`), "");
      return s.replace(new RegExp(`${re}+$`), "");
    }
    case "substring": {
      const st = toNum(a[0]);
      const len = a.length > 1 ? toNum(a[1]) : s.length - st;
      if (st < 0 || st > s.length || len < 0 || st + len > s.length)
        ex("System.ArgumentOutOfRangeException", "Index and length must refer to a location within the string. (Parameter 'length')");
      return s.substr(st, len);
    }
    case "replace": {
      const from = toStr(a[0]);
      if (from === "") ex("System.ArgumentException", "String cannot be of zero length. (Parameter 'oldValue')");
      const to = toStr(a[1]);
      if (ci(a, 2)) return s.replace(new RegExp(from.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi"), () => to);
      return s.split(from).join(to);
    }
    case "split": return strSplit(s, a);
    case "contains": return ci(a, 1) ? s.toLowerCase().includes(toStr(a[0]).toLowerCase()) : s.includes(toStr(a[0]));
    case "startswith": return ci(a, 1) ? s.toLowerCase().startsWith(toStr(a[0]).toLowerCase()) : s.startsWith(toStr(a[0]));
    case "endswith": return ci(a, 1) ? s.toLowerCase().endsWith(toStr(a[0]).toLowerCase()) : s.endsWith(toStr(a[0]));
    case "indexof": return ci(a, 2) ? s.toLowerCase().indexOf(toStr(a[0]).toLowerCase(), a[1] as number) : s.indexOf(toStr(a[0]), typeof a[1] === "number" ? a[1] : 0);
    case "lastindexof": return s.lastIndexOf(toStr(a[0]));
    case "indexofany": { const set = toArray(a[0]).map(toStr); let best = -1; for (let i = 0; i < s.length; i++) if (set.includes(s[i])) { best = i; break; } return best; }
    case "padleft": return s.padStart(toNum(a[0]), a.length > 1 ? toStr(a[1]) : " ");
    case "padright": return s.padEnd(toNum(a[0]), a.length > 1 ? toStr(a[1]) : " ");
    case "insert": return s.slice(0, toNum(a[0])) + toStr(a[1]) + s.slice(toNum(a[0]));
    case "remove": return a.length > 1 ? s.slice(0, toNum(a[0])) + s.slice(toNum(a[0]) + toNum(a[1])) : s.slice(0, toNum(a[0]));
    case "tochararray": return s.split("");
    case "equals": return ci(a, 1) ? s.toLowerCase() === toStr(a[0]).toLowerCase() : s === a[0];
    case "compareto": return psCmp(s, a[0], true);
    case "chars": return s[toNum(a[0])];
    case "getenumerator": return s.split("");
    case "clone": case "normalize": case "tostring": return s;
    case "gethashcode": { let h = 0; for (const c of s) h = (h * 31 + c.charCodeAt(0)) | 0; return h; }
    case "isnormalized": return true;
    case "concat": return s + a.map(toStr).join("");
    case "getbytes": return [...new TextEncoder().encode(s)];
  }
  return undefined;
}

export function callMethod(ip: IP, obj: any, name: string, args: any[]): any {
  const ln = name.toLowerCase();
  if (obj === null || obj === undefined) fail(`You cannot call a method on a null-valued expression.`, "System.Management.Automation.RuntimeException", "InvokeMethodOnNull");
  // 通用
  if (ln === "gettype") return new PSType(typeName(obj));
  if (typeof obj === "string") {
    const r = strMethod(ip, obj, ln, args);
    if (r !== undefined || ["clone"].includes(ln)) return r;
    if (ln === "getenumerator") return obj.split("");
  } else if (typeof obj === "number") {
    switch (ln) {
      case "tostring": return args.length && typeof args[0] === "string" ? (/^[xX]\d*$/.test(args[0]) || /^[nNfFpPcCdDeEgG]\d*$/.test(args[0]) || /[0#]/.test(args[0]) ? formatNumber(obj, args[0]) : String(obj)) : args.length && typeof args[0] === "number" ? obj.toString(args[0]) : toStr(obj);
      case "equals": return psEq(obj, args[0]);
      case "compareto": return psCmp(obj, args[0]);
      case "gethashcode": return obj | 0;
      case "isnan": return Number.isNaN(obj);
    }
  } else if (typeof obj === "boolean") {
    if (ln === "tostring") return toStr(obj);
    if (ln === "equals") return obj === args[0];
  } else if (Array.isArray(obj)) {
    const kind = (obj as any).$kind as string | undefined;
    switch (ln) {
      case "contains": return obj.some((x) => psEq(x, args[0]));
      case "indexof": return obj.findIndex((x) => psEq(x, args[0]));
      case "lastindexof": { for (let i = obj.length - 1; i >= 0; i--) if (psEq(obj[i], args[0])) return i; return -1; }
      case "add": {
        if (kind === "HashSet") { if (obj.some((x) => psEq(x, args[0], true))) return false; obj.push(args[0]); return true; }
        if (!kind) fail("Collection was of a fixed size.", "System.NotSupportedException", "NotSupported");
        obj.push(args[0]);
        return kind === "ArrayList" ? obj.length - 1 : undefined;
      }
      case "addrange": obj.push(...toArray(args[0])); return undefined;
      case "remove": { const i = obj.findIndex((x) => psEq(x, args[0])); if (i >= 0) obj.splice(i, 1); return kind === "List" || kind === "HashSet" ? i >= 0 : undefined; }
      case "removeat": obj.splice(toNum(args[0]), 1); return undefined;
      case "removeall": { const sb = args[0]; for (let i = obj.length - 1; i >= 0; i--) if (toBool(ip.callBlock(sb, obj[i]))) obj.splice(i, 1); return undefined; }
      case "insert": obj.splice(toNum(args[0]), 0, args[1]); return undefined;
      case "clear": obj.length = 0; return undefined;
      case "reverse": obj.reverse(); return undefined;
      case "sort": obj.sort((x, y) => psCmp(x, y)); return undefined;
      case "toarray": return obj.slice();
      case "clone": return obj.slice();
      case "getenumerator": return obj;
      case "copyto": { const dst = args[0]; const st = toNum(args[1] ?? 0); obj.forEach((x, i) => (dst[st + i] = x)); return undefined; }
      case "getvalue": return obj[toNum(args[0])];
      case "setvalue": obj[toNum(args[1])] = args[0]; return undefined;
      case "push": obj.push(args[0]); return undefined;
      case "pop": if (!obj.length) ex("System.InvalidOperationException", "Stack empty."); return kind === "Stack" ? obj.pop() : obj.pop();
      case "peek": if (!obj.length) ex("System.InvalidOperationException", kind === "Queue" ? "Queue empty." : "Stack empty."); return kind === "Queue" ? obj[0] : obj[obj.length - 1];
      case "enqueue": obj.push(args[0]); return undefined;
      case "dequeue": if (!obj.length) ex("System.InvalidOperationException", "Queue empty."); return obj.shift();
      case "exists": return obj.some((x) => toBool(ip.callBlock(args[0], x)));
      case "find": { const r = obj.find((x) => toBool(ip.callBlock(args[0], x))); return r === undefined ? null : r; }
      case "findall": return obj.filter((x) => toBool(ip.callBlock(args[0], x)));
      case "getrange": return obj.slice(toNum(args[0]), toNum(args[0]) + toNum(args[1]));
      case "where": {
        const sb = args[0];
        const res = obj.filter((x) => toBool(ip.callBlock(sb, x)));
        const mode = args[1] === undefined ? "default" : toStr(args[1]).toLowerCase();
        if (mode === "first") return res.slice(0, args[2] === undefined ? 1 : toNum(args[2]));
        if (mode === "last") return res.slice(-1);
        if (mode === "skipuntil") { const i = obj.findIndex((x) => toBool(ip.callBlock(sb, x))); return i < 0 ? [] : obj.slice(i); }
        if (mode === "until") { const i = obj.findIndex((x) => toBool(ip.callBlock(sb, x))); return i < 0 ? obj.slice() : obj.slice(0, i); }
        if (mode === "split") return [res, obj.filter((x) => !res.includes(x))];
        return res;
      }
      case "foreach": {
        const sb = args[0];
        const out: any[] = [];
        for (const x of obj) {
          if (sb instanceof ScriptBlock) {
            const r = ip.invoke(sb, [], { item: x, hasItem: true, newScope: false });
            out.push(...r);
          } else if (typeof sb === "string") out.push(getMember(ip, x, sb));
        }
        return out;
      }
      case "tostring": return typeName(obj);
      case "equals": return obj === args[0];
      case "count": return obj.length;
      case "contains_key": return false;
      case "trimtosize": case "ensurecapacity": return undefined;
    }
  } else if (obj instanceof PSHash) {
    switch (ln) {
      case "containskey": case "contains": return obj.has(args[0]);
      case "containsvalue": return obj.values().some((x) => psEq(x, args[0]));
      case "add": if (obj.has(args[0])) ex("System.ArgumentException", `Item has already been added. Key in dictionary: '${toStr(args[0])}'  Key being added: '${toStr(args[0])}'`); obj.set(args[0], args[1]); return undefined;
      case "remove": obj.delete(args[0]); return undefined;
      case "clear": obj.clear(); return undefined;
      case "getenumerator": return obj.entries().map(([k, v]) => mk("System.Collections.DictionaryEntry", { Key: k, Value: v, Name: k }));
      case "clone": { const h = new PSHash(); obj.entries().forEach(([k, v]) => h.set(k, v)); return h; }
      case "tryGetValue".toLowerCase(): {
        if (obj.has(args[0])) { (args[1] as Ref).set(obj.get(args[0])); return true; }
        return false;
      }
      case "item": return obj.get(args[0]);
      case "set_item": obj.set(args[0], args[1]); return undefined;
      case "tostring": return "System.Collections.Hashtable";
      case "equals": return obj === args[0];
      case "copyto": return undefined;
      case "getkeys": return obj.keys();
    }
    if (obj.has(name) && obj.get(name) instanceof ScriptBlock) return ip.callBlockArgs(obj.get(name), args, obj);
  } else if (obj instanceof PSObj) {
    // 类实例方法
    const r = ip.callClassMethod?.(obj, name, args);
    if (r !== NOT_FOUND && r !== undefined) return r.value;
    const pv = obj.get(name);
    if (pv instanceof ScriptBlock) return ip.callBlockArgs(pv, args, obj);
    switch (ln) {
      case "tostring": return toStr(obj);
      case "equals": return obj === args[0];
      case "gethashcode": return 0;
      case "getenumerator": return [obj];
      case "compareto": if (obj.typeName === "System.Version") return psCmp(toStr(obj), toStr(args[0])); break;
      case "getbytes": if (obj.typeName === "System.Text.Encoding") return [...new TextEncoder().encode(toStr(args[0]))]; break;
      case "getstring": if (obj.typeName === "System.Text.Encoding") return new TextDecoder().decode(new Uint8Array(toArray(args[0]).map(toNum))); break;
      case "getmessage": return obj.get("Message");
      case "gettype": return new PSType(obj.typeName);
      case "writeline": case "write": break;
    }
    if (obj.typeName === "System.Text.RegularExpressions.Match" && ln === "nextmatch") return newMatch(null, "");
  } else if (obj instanceof Date) {
    const d = obj;
    switch (ln) {
      case "tostring": return args.length && typeof args[0] === "string" ? formatDate(d, args[0]) : formatDate(d, "M/d/yyyy h:mm:ss tt");
      case "adddays": return new Date(d.getTime() + toNum(args[0]) * 86400000);
      case "addhours": return new Date(d.getTime() + toNum(args[0]) * 3600000);
      case "addminutes": return new Date(d.getTime() + toNum(args[0]) * 60000);
      case "addseconds": return new Date(d.getTime() + toNum(args[0]) * 1000);
      case "addmilliseconds": return new Date(d.getTime() + toNum(args[0]));
      case "addmonths": { const n = new Date(d); n.setMonth(n.getMonth() + toNum(args[0])); return n; }
      case "addyears": { const n = new Date(d); n.setFullYear(n.getFullYear() + toNum(args[0])); return n; }
      case "toshortdatestring": return formatDate(d, "d");
      case "tolongdatestring": return formatDate(d, "D");
      case "toshorttimestring": return formatDate(d, "t");
      case "tolongtimestring": return formatDate(d, "T");
      case "touniversaltime": return new Date(d.getTime());
      case "tolocaltime": return d;
      case "subtract": return args[0] instanceof TimeSpan ? new Date(d.getTime() - args[0].ms) : new TimeSpan(d.getTime() - (args[0] as Date).getTime());
      case "add": return new Date(d.getTime() + (args[0] as TimeSpan).ms);
      case "compareto": return d.getTime() - (args[0] as Date).getTime();
      case "equals": return psEq(d, args[0]);
      case "tofiletime": return d.getTime() * 10000 + 116444736000000000;
      case "tounixtimeseconds": return Math.floor(d.getTime() / 1000);
    }
  } else if (obj instanceof TimeSpan) {
    switch (ln) {
      case "tostring": return formatTimeSpan(obj);
      case "add": return new TimeSpan(obj.ms + (args[0] as TimeSpan).ms);
      case "subtract": return new TimeSpan(obj.ms - (args[0] as TimeSpan).ms);
      case "compareto": return obj.ms - (args[0] as TimeSpan).ms;
      case "equals": return psEq(obj, args[0]);
      case "negate": return new TimeSpan(-obj.ms);
      case "duration": return new TimeSpan(Math.abs(obj.ms));
    }
  } else if (obj instanceof StringBuilder) {
    switch (ln) {
      case "append": obj.s += toStr(args[0]); return obj;
      case "appendline": obj.s += (args.length ? toStr(args[0]) : "") + "\n"; return obj;
      case "appendformat": obj.s += formatString(toStr(args[0]), args.slice(1)); return obj;
      case "insert": obj.s = obj.s.slice(0, toNum(args[0])) + toStr(args[1]) + obj.s.slice(toNum(args[0])); return obj;
      case "clear": obj.s = ""; return obj;
      case "remove": obj.s = obj.s.slice(0, toNum(args[0])) + obj.s.slice(toNum(args[0]) + toNum(args[1])); return obj;
      case "replace": obj.s = obj.s.split(toStr(args[0])).join(toStr(args[1])); return obj;
      case "tostring": return args.length ? obj.s.substr(toNum(args[0]), toNum(args[1])) : obj.s;
    }
  } else if (obj instanceof Stopwatch) {
    switch (ln) {
      case "start": if (!obj.running) { obj.start = performance.now(); obj.running = true; } return undefined;
      case "stop": if (obj.running) { obj.acc += performance.now() - obj.start; obj.running = false; } return undefined;
      case "reset": obj.acc = 0; obj.running = false; return undefined;
      case "restart": obj.acc = 0; obj.start = performance.now(); obj.running = true; return undefined;
      case "tostring": return formatTimeSpan(getMember(ip, obj, "Elapsed"));
    }
  } else if (obj instanceof Rng) {
    switch (ln) {
      case "next": {
        if (args.length === 0) return Math.floor(obj.next() * 2147483647);
        if (args.length === 1) return Math.floor(obj.next() * toNum(args[0]));
        return toNum(args[0]) + Math.floor(obj.next() * (toNum(args[1]) - toNum(args[0])));
      }
      case "nextdouble": return obj.next();
      case "nextbytes": { const a = args[0] as any[]; for (let i = 0; i < a.length; i++) a[i] = Math.floor(obj.next() * 256); return undefined; }
    }
  } else if (obj instanceof RegExp) {
    const s = toStr(args[0]);
    switch (ln) {
      case "match": { const r = new RegExp(obj.source, obj.flags.replace("g", "")); return newMatch(r.exec(s), s); }
      case "matches": return allMatches(obj, s);
      case "ismatch": return new RegExp(obj.source, obj.flags.replace("g", "")).test(s);
      case "replace": return s.replace(new RegExp(obj.source, obj.flags.includes("g") ? obj.flags : obj.flags + "g"), toStr(args[1]).replace(/\$\{(\w+)\}/g, "$<$1>"));
      case "split": return s.split(new RegExp(obj.source, obj.flags.replace("g", "")));
      case "tostring": return obj.source;
    }
  } else if (obj instanceof ScriptBlock) {
    switch (ln) {
      case "invoke": case "invokereturnasis": { const r = ip.invoke(obj, args, { newScope: true }); return r.length === 0 ? undefined : r.length === 1 ? r[0] : r; }
      case "getnewclosure": return obj;
      case "tostring": return obj.src;
    }
  } else if (obj instanceof PSType) {
    switch (ln) {
      case "tostring": return obj.name;
      case "isinstanceoftype": return false;
      case "getmethods": case "getproperties": return [];
    }
  } else if (obj instanceof PSErr) {
    if (ln === "tostring") return obj.message;
  }
  if (ln === "tostring") return toStr(obj);
  if (ln === "equals") return obj === args[0];
  if (ln === "gethashcode") return 0;
  fail(`Method invocation failed because [${typeName(obj)}] does not contain a method named '${name}'.`, "System.Management.Automation.RuntimeException", "MethodNotFound");
}

export const NOT_FOUND = Symbol("nf");

// ---------------- 静态成员 ----------------
export function normType(tn: string): string {
  return tn.toLowerCase().replace(/\s+/g, "").replace(/^system\./, "").replace(/`\d+/g, "");
}

function parseDate(s: string): Date {
  const d = new Date(s);
  if (isNaN(d.getTime())) ex("System.FormatException", `String '${s}' was not recognized as a valid DateTime.`);
  return d;
}

function pathParts(p: string) {
  const norm = p.replace(/\//g, "\\");
  const i = norm.lastIndexOf("\\");
  return { dir: i < 0 ? "" : norm.slice(0, i), file: i < 0 ? norm : norm.slice(i + 1) };
}

export function staticMember(ip: IP, tn: string, name: string, args: any[] | undefined): any {
  const t = normType(tn);
  const ln = name.toLowerCase();
  const call = args !== undefined;
  const a = args ?? [];
  // 用户类
  const cs = ip.classStaticMember?.(tn, name, args);
  if (cs !== NOT_FOUND && cs !== undefined) return cs.value;
  if (ln === "new" && call) return construct(ip, tn, a);
  switch (t) {
    case "math": {
      if (!call) {
        if (ln === "pi") return Math.PI;
        if (ln === "e") return Math.E;
        if (ln === "tau") return Math.PI * 2;
        break;
      }
      const n = (i: number) => toNum(a[i]);
      switch (ln) {
        case "abs": return Math.abs(n(0));
        case "pow": return Math.pow(n(0), n(1));
        case "sqrt": return Math.sqrt(n(0));
        case "cbrt": return Math.cbrt(n(0));
        case "floor": return Math.floor(n(0));
        case "ceiling": return Math.ceil(n(0));
        case "truncate": return Math.trunc(n(0));
        case "round": {
          const d = a.length > 1 && typeof a[1] === "number" ? n(1) : 0;
          const f = Math.pow(10, d);
          const mode = a.find((x) => typeof x === "string") as string | undefined;
          if (mode && /AwayFromZero/i.test(mode)) return Math.sign(n(0)) * Math.round(Math.abs(n(0)) * f) / f;
          return roundEven(Math.round(n(0) * f * 1e9) / 1e9) / f;
        }
        case "max": return Math.max(n(0), n(1));
        case "min": return Math.min(n(0), n(1));
        case "sin": return Math.sin(n(0));
        case "cos": return Math.cos(n(0));
        case "tan": return Math.tan(n(0));
        case "asin": return Math.asin(n(0));
        case "acos": return Math.acos(n(0));
        case "atan": return Math.atan(n(0));
        case "atan2": return Math.atan2(n(0), n(1));
        case "sinh": return Math.sinh(n(0));
        case "cosh": return Math.cosh(n(0));
        case "tanh": return Math.tanh(n(0));
        case "log": return a.length > 1 ? Math.log(n(0)) / Math.log(n(1)) : Math.log(n(0));
        case "log10": return Math.log10(n(0));
        case "log2": return Math.log2(n(0));
        case "exp": return Math.exp(n(0));
        case "sign": return Math.sign(n(0));
        case "clamp": return Math.min(Math.max(n(0), n(1)), n(2));
        case "divrem": return [Math.trunc(n(0) / n(1)), n(0) % n(1)];
      }
      break;
    }
    case "string": {
      if (!call) { if (ln === "empty") return ""; break; }
      switch (ln) {
        case "isnullorempty": return a[0] === null || a[0] === undefined || a[0] === "";
        case "isnullorwhitespace": return a[0] === null || a[0] === undefined || toStr(a[0]).trim() === "";
        case "join": { const items = a.length === 2 && Array.isArray(a[1]) ? a[1] : a.slice(1); return items.map((x: any) => toStr(x)).join(toStr(a[0])); }
        case "format": return formatString(toStr(a[0]), a.length === 2 && Array.isArray(a[1]) ? a[1] : a.slice(1));
        case "concat": return a.map((x) => toStr(x)).join("");
        case "compare": return psCmp(a[0], a[1], !(a[2] === true));
        case "equals": return psEq(a[0], a[1], true);
        case "new": return Array.isArray(a[0]) ? a[0].join("") : toStr(a[0]).repeat(toNum(a[1] ?? 1));
      }
      break;
    }
    case "char": {
      const c = toStr(a[0]);
      switch (ln) {
        case "isdigit": return /^\d$/.test(c);
        case "isletter": return /^\p{L}$/u.test(c);
        case "isletterordigit": return /^[\p{L}\d]$/u.test(c);
        case "isupper": return /^\p{Lu}$/u.test(c);
        case "islower": return /^\p{Ll}$/u.test(c);
        case "iswhitespace": return /^\s$/.test(c);
        case "ispunctuation": return /^\p{P}$/u.test(c);
        case "toupper": return c.toUpperCase();
        case "tolower": return c.toLowerCase();
        case "convertfromutf32": return String.fromCodePoint(toNum(a[0]));
        case "getnumericvalue": return parseInt(c, 10);
      }
      break;
    }
    case "int": case "int32": case "int64": case "long": case "double": case "single": case "decimal": case "uint32": case "byte": case "int16": {
      if (!call) {
        switch (ln) {
          case "maxvalue": return t === "double" || t === "single" ? 1.7976931348623157e308 : t === "long" || t === "int64" ? 9223372036854775807 : t === "byte" ? 255 : t === "int16" ? 32767 : 2147483647;
          case "minvalue": return t === "double" || t === "single" ? -1.7976931348623157e308 : t === "long" || t === "int64" ? -9223372036854775808 : t === "byte" ? 0 : t === "int16" ? -32768 : -2147483648;
          case "nan": return NaN;
          case "positiveinfinity": return Infinity;
          case "negativeinfinity": return -Infinity;
          case "epsilon": return 5e-324;
        }
        break;
      }
      switch (ln) {
        case "parse": { const n = parseNumber(toStr(a[0])); if (n === null) ex("System.FormatException", `The input string '${toStr(a[0])}' was not in a correct format.`); return n; }
        case "tryparse": { const n = parseNumber(toStr(a[0])); const r = a[a.length - 1] as Ref; if (n === null || toStr(a[0]).trim() === "") { r?.set?.(0); return false; } r?.set?.(n); return true; }
        case "isnan": return Number.isNaN(toNum(a[0]));
        case "isinfinity": return !isFinite(toNum(a[0])) && !Number.isNaN(toNum(a[0]));
        case "equals": return psEq(a[0], a[1]);
      }
      break;
    }
    case "convert": {
      switch (ln) {
        case "toint32": case "toint64": case "toint16": case "tobyte": case "touint32": {
          if (typeof a[0] === "string" && a[1] !== undefined) { const r = parseInt(a[0], toNum(a[1])); if (isNaN(r)) ex("System.FormatException", `Could not find any recognizable digits.`); return r; }
          return roundEven(toNum(a[0]));
        }
        case "todouble": case "todecimal": case "tosingle": return toNum(a[0]);
        case "tostring": return a[1] !== undefined && typeof a[0] === "number" ? Math.trunc(a[0]).toString(toNum(a[1])) : toStr(a[0]);
        case "toboolean": return typeof a[0] === "string" ? /^true$/i.test(a[0].trim()) || (!/^false$/i.test(a[0].trim()) && toBool(a[0])) : toBool(a[0]);
        case "tochar": return castTo("char", a[0]);
        case "tobase64string": return btoa(String.fromCharCode(...toArray(a[0]).map(toNum)));
        case "frombase64string": { try { return [...atob(toStr(a[0]))].map((c) => c.charCodeAt(0)); } catch { ex("System.FormatException", "The input is not a valid Base-64 string."); } }
        case "tohexstring": return toArray(a[0]).map((x) => toNum(x).toString(16).padStart(2, "0")).join("").toUpperCase();
      }
      break;
    }
    case "environment": {
      switch (ln) {
        case "newline": return "\r\n";
        case "machinename": return ip.env.get("COMPUTERNAME");
        case "username": return ip.env.get("USERNAME");
        case "userdomainname": return ip.env.get("USERDOMAIN");
        case "osversion": return mk("System.OperatingSystem", { Platform: "Win32NT", Version: "10.0.26100.0", __str: "Microsoft Windows NT 10.0.26100.0" });
        case "currentdirectory": return ip.vfs.cwd;
        case "processorcount": return 8;
        case "is64bitoperatingsystem": case "is64bitprocess": return true;
        case "tickcount": case "tickcount64": return Math.floor(performance.now());
        case "getenvironmentvariable": return ip.env.has(toStr(a[0])) ? ip.env.get(toStr(a[0])) : null;
        case "setenvironmentvariable": ip.env.set(toStr(a[0]), a[1]); return undefined;
        case "getfolderpath": return "C:\\Users\\user\\" + toStr(a[0]);
        case "exit": throw new (ip.ExitSig)(toNum(a[0] ?? 0));
        case "version": return castTo("version", "10.0.0");
        case "stacktrace": return "";
        case "getcommandlineargs": return ["pwsh"];
      }
      break;
    }
    case "datetime": {
      const now = () => new Date();
      switch (ln) {
        case "now": return now();
        case "utcnow": { const n = now(); return new Date(n.getTime() + n.getTimezoneOffset() * 60000); }
        case "today": { const n = now(); return new Date(n.getFullYear(), n.getMonth(), n.getDate()); }
        case "parse": case "parseexact": return parseDate(toStr(a[0]));
        case "tryparse": { const d = new Date(toStr(a[0])); const r = a[a.length - 1] as Ref; if (isNaN(d.getTime())) return false; r?.set?.(d); return true; }
        case "daysinmonth": return new Date(toNum(a[0]), toNum(a[1]), 0).getDate();
        case "isleapyear": { const y = toNum(a[0]); return (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0; }
        case "minvalue": return new Date(-62135596800000);
        case "maxvalue": return new Date(253402300799000);
        case "unixepoch": return new Date(0);
        case "fromunixtimeseconds": return new Date(toNum(a[0]) * 1000);
      }
      break;
    }
    case "timespan": {
      switch (ln) {
        case "fromseconds": return new TimeSpan(toNum(a[0]) * 1000);
        case "fromminutes": return new TimeSpan(toNum(a[0]) * 60000);
        case "fromhours": return new TimeSpan(toNum(a[0]) * 3600000);
        case "fromdays": return new TimeSpan(toNum(a[0]) * 86400000);
        case "frommilliseconds": return new TimeSpan(toNum(a[0]));
        case "zero": return new TimeSpan(0);
        case "parse": return castTo("timespan", a[0]);
      }
      break;
    }
    case "guid": {
      switch (ln) {
        case "newguid": return newGuid();
        case "empty": return "00000000-0000-0000-0000-000000000000";
        case "parse": return toStr(a[0]).toLowerCase();
        case "tryparse": return true;
      }
      break;
    }
    case "array": {
      switch (ln) {
        case "reverse": (a[0] as any[]).reverse(); return undefined;
        case "sort": (a[0] as any[]).sort((x, y) => psCmp(x, y)); return undefined;
        case "indexof": return (a[0] as any[]).findIndex((x) => psEq(x, a[1]));
        case "empty": return [];
        case "copy": { const src = a[0] as any[], dst = a[1] as any[]; const n = toNum(a[2]); for (let i = 0; i < n; i++) dst[i] = src[i]; return undefined; }
        case "exists": return (a[0] as any[]).some((x) => toBool(ip.callBlock(a[1], x)));
      }
      break;
    }
    case "regex": case "text.regularexpressions.regex": {
      switch (ln) {
        case "match": return newMatch(new RegExp(toRegExp(a[1], !(typeof a[2] === "string" && /IgnoreCase/i.test(a[2]))).source, "i").exec(toStr(a[0])), toStr(a[0]));
        case "matches": return allMatches(toRegExp(a[1], false), toStr(a[0]));
        case "ismatch": return new RegExp(toRegExp(a[1], false).source, "i").test(toStr(a[0]));
        case "replace": return toStr(a[0]).replace(toRegExp(a[1], false), toStr(a[2]).replace(/\$\{(\w+)\}/g, "$<$1>"));
        case "split": return toStr(a[0]).split(new RegExp(toRegExp(a[1], false).source, "i"));
        case "escape": return toStr(a[0]).replace(/[.*+?^${}()|[\]\\#\s]/g, "\\$&");
        case "unescape": return toStr(a[0]).replace(/\\(.)/g, "$1");
      }
      break;
    }
    case "console": {
      switch (ln) {
        case "writeline": ip.host.write(a.length ? (a.length > 1 && typeof a[0] === "string" && /\{\d/.test(a[0]) ? formatString(a[0], a.slice(1)) : toStr(a[0])) : "", { kind: "host" }); return undefined;
        case "write": ip.host.write(toStr(a[0]), { kind: "host", nonewline: true }); return undefined;
        case "readline": return ip.readHost("") ?? null;
        case "clear": ip.host.clear(); return undefined;
        case "beep": case "resetcolor": return undefined;
        case "windowwidth": case "bufferwidth": return 120;
        case "windowheight": case "bufferheight": return 30;
        case "foregroundcolor": case "backgroundcolor": return "Gray";
        case "outputencoding": case "inputencoding": return mk("System.Text.Encoding", { WebName: "utf-8", __str: "System.Text.UTF8Encoding" });
        case "keyavailable": return false;
      }
      break;
    }
    case "io.path": {
      switch (ln) {
        case "combine": return a.map(toStr).reduce((x, y) => (/^[A-Za-z]:/.test(y) ? y : x === "" ? y : x.replace(/[\\/]+$/, "") + "\\" + y.replace(/^[\\/]+/, "")));
        case "getfilename": return pathParts(toStr(a[0])).file;
        case "getfilenamewithoutextension": return pathParts(toStr(a[0])).file.replace(/\.[^.]*$/, "");
        case "getextension": { const m = /\.[^.\\/]*$/.exec(pathParts(toStr(a[0])).file); return m ? m[0] : ""; }
        case "getdirectoryname": return pathParts(toStr(a[0])).dir;
        case "getfullpath": return ip.vfs.full(toStr(a[0]));
        case "gettemppath": return "C:\\Users\\user\\AppData\\Local\\Temp\\";
        case "getrandomfilename": return Math.random().toString(36).slice(2, 10) + "." + Math.random().toString(36).slice(2, 5);
        case "gettempfilename": return "C:\\Users\\user\\AppData\\Local\\Temp\\tmp" + Math.random().toString(16).slice(2, 6).toUpperCase() + ".tmp";
        case "directoryseparatorchar": return "\\";
        case "pathseparator": return ";";
        case "isPathRooted".toLowerCase(): return /^([A-Za-z]:)?[\\/]/.test(toStr(a[0]));
        case "changeextension": return toStr(a[0]).replace(/\.[^.\\/]*$/, "") + (toStr(a[1]).startsWith(".") || !toStr(a[1]) ? toStr(a[1]) : "." + toStr(a[1]));
      }
      break;
    }
    case "io.file": {
      const f = ip.vfs;
      switch (ln) {
        case "exists": { const n = f.get(toStr(a[0])); return !!n && !n.dir; }
        case "readalltext": return ip.fsRead(toStr(a[0]));
        case "readalllines": return ip.fsRead(toStr(a[0])).split(/\r?\n/).filter((x: string, i: number, arr: string[]) => !(i === arr.length - 1 && x === ""));
        case "writealltext": f.write(toStr(a[0]), toStr(a[1]), false); return undefined;
        case "writealllines": f.write(toStr(a[0]), toArray(a[1]).map((x) => toStr(x)).join("\n") + "\n", false); return undefined;
        case "appendalltext": f.write(toStr(a[0]), toStr(a[1]), true); return undefined;
        case "delete": f.remove(toStr(a[0]), false); return undefined;
        case "copy": f.copy(toStr(a[0]), toStr(a[1])); return undefined;
        case "move": f.move(toStr(a[0]), toStr(a[1])); return undefined;
      }
      break;
    }
    case "io.directory": {
      const f = ip.vfs;
      switch (ln) {
        case "exists": { const n = f.get(toStr(a[0])); return !!n && n.dir; }
        case "createdirectory": f.mkdir(toStr(a[0])); return undefined;
        case "getcurrentdirectory": return f.cwd;
        case "delete": f.remove(toStr(a[0]), true); return undefined;
        case "getfiles": return f.list(toStr(a[0])).filter((n: any) => !n.dir).map((n: any) => n.path);
        case "getdirectories": return f.list(toStr(a[0])).filter((n: any) => n.dir).map((n: any) => n.path);
      }
      break;
    }
    case "threading.thread": if (ln === "sleep") { ip.sleep(toNum(a[0])); return undefined; } break;
    case "diagnostics.stopwatch": {
      if (ln === "startnew") { const s = new Stopwatch(); s.start = performance.now(); s.running = true; return s; }
      if (ln === "gettimestamp") return Math.floor(performance.now() * 1000);
      if (ln === "frequency") return 1000000;
      break;
    }
    case "text.encoding": {
      if (["utf8", "ascii", "unicode", "utf32", "default", "utf8encoding"].includes(ln)) return mk("System.Text.Encoding", { WebName: ln, __str: "System.Text.UTF8Encoding" });
      break;
    }
    case "bitconverter": break;
    case "random": break;
    case "version": if (ln === "parse") return castTo("version", a[0]); break;
    case "pscustomobject": case "psobject": break;
    case "management.automation.pscustomobject": break;
    case "convert[]": break;
    case "linq.enumerable": {
      const arr = toArray(a[0]);
      switch (ln) {
        case "range": return Array.from({ length: toNum(a[1]) }, (_, i) => toNum(a[0]) + i);
        case "sum": return arr.reduce((s: number, x: any) => s + toNum(x), 0);
        case "count": return arr.length;
        case "max": return Math.max(...arr.map(toNum));
        case "min": return Math.min(...arr.map(toNum));
        case "reverse": return arr.slice().reverse();
        case "toarray": case "tolist": return arr.slice();
        case "first": return arr[0];
        case "last": return arr[arr.length - 1];
      }
      break;
    }
  }
  if (!call && (ip.classes?.has(tn.toLowerCase()) || ip.enums?.has(tn.toLowerCase()))) return null;
  if (call) fail(`Method invocation failed because [${tn}] does not contain a method named '${name}'.`, "System.Management.Automation.RuntimeException", "MethodNotFound");
  fail(`Unable to find static member '${name}' on type [${tn}].`, "System.Management.Automation.RuntimeException", "PropertyNotFoundStrict");
}

function newGuid(): string {
  const h = () => Math.floor(Math.random() * 65536).toString(16).padStart(4, "0");
  const v = ((8 + Math.floor(Math.random() * 4)).toString(16) + h().slice(1));
  return `${h()}${h()}-${h()}-4${h().slice(1)}-${v}-${h()}${h()}${h()}`;
}

// ---------------- 构造 ----------------
export function construct(ip: IP, tn: string, a: any[]): any {
  const base = normType(tn.replace(/\[.*\]$/, ""));
  const arrType = /\[\]$/.test(tn);
  if (arrType) {
    const n = toNum(a[0] ?? 0);
    const def = /^(int|long|byte|double|single|short)/i.test(tn) ? 0 : /^bool/i.test(tn) ? false : null;
    return Array.from({ length: n }, () => def);
  }
  const mkList = (kind: string) => {
    const l: any = [];
    l.$kind = kind;
    if (a.length && typeof a[0] !== "number") l.push(...toArray(a[0]));
    return l;
  };
  switch (base) {
    case "collections.arraylist": case "arraylist": return mkList("ArrayList");
    case "collections.generic.list": case "list": return mkList("List");
    case "collections.generic.stack": case "collections.stack": case "stack": return mkList("Stack");
    case "collections.generic.queue": case "collections.queue": case "queue": return mkList("Queue");
    case "collections.generic.hashset": case "hashset": { const l: any = []; l.$kind = "HashSet"; for (const x of toArray(a[0])) if (!l.some((y: any) => psEq(y, x, true))) l.push(x); return l; }
    case "collections.hashtable": case "hashtable": case "collections.generic.dictionary": case "dictionary": case "collections.generic.sorteddictionary": case "collections.sortedlist": case "collections.specialized.ordereddictionary": case "collections.generic.sortedlist": {
      const h = new PSHash();
      if (a[0] instanceof PSHash) a[0].entries().forEach(([k, v]) => h.set(k, v));
      return h;
    }
    case "psobject": case "pscustomobject": case "management.automation.psobject": return new PSObj();
    case "text.stringbuilder": case "stringbuilder": { const sb = new StringBuilder(); if (typeof a[0] === "string") sb.s = a[0]; return sb; }
    case "random": return new Rng(a.length ? toNum(a[0]) : undefined);
    case "diagnostics.stopwatch": case "stopwatch": return new Stopwatch();
    case "datetime": {
      if (a.length === 0) return new Date(-62135596800000);
      if (a.length === 1) return new Date(toNum(a[0]));
      return new Date(toNum(a[0]), toNum(a[1]) - 1, toNum(a[2]), toNum(a[3] ?? 0), toNum(a[4] ?? 0), toNum(a[5] ?? 0), toNum(a[6] ?? 0));
    }
    case "timespan": {
      if (a.length === 1) return new TimeSpan(toNum(a[0]) / 10000);
      if (a.length === 3) return new TimeSpan(((toNum(a[0]) * 60 + toNum(a[1])) * 60 + toNum(a[2])) * 1000);
      return new TimeSpan((((toNum(a[0]) * 24 + toNum(a[1])) * 60 + toNum(a[2])) * 60 + toNum(a[3])) * 1000 + toNum(a[4] ?? 0));
    }
    case "version": return castTo("version", a.map(toStr).join("."));
    case "guid": return a.length ? toStr(a[0]).toLowerCase() : newGuid();
    case "string": return Array.isArray(a[0]) ? a[0].join("") : toStr(a[0]).repeat(toNum(a[1] ?? 1));
    case "text.regularexpressions.regex": case "regex": return toRegExp(a[0], !(typeof a[1] === "string" && /IgnoreCase/i.test(a[1])));
    case "uri": { const s = toStr(a[0]); const m = /^(\w+):\/\/([^/:?#]+)(?::(\d+))?([^?#]*)(\?[^#]*)?(#.*)?$/.exec(s); return mk("System.Uri", { OriginalString: s, AbsoluteUri: s, Scheme: m?.[1] ?? "", Host: m?.[2] ?? "", Port: m?.[3] ? +m[3] : 80, AbsolutePath: m?.[4] ?? "", Query: m?.[5] ?? "", Fragment: m?.[6] ?? "", __str: s }); }
    case "management.automation.pscredential": case "securestring": return toStr(a[0]);
  }
  if (/exception$/.test(base) || base === "exception") {
    const full = tn.includes(".") ? tn : "System." + tn;
    const o = new PSObj(full);
    o.set("Message", a.length ? toStr(a[0]) : `Exception of type '${full}' was thrown.`);
    o.set("InnerException", a[1] ?? null);
    o.set("Source", "");
    o.set("StackTrace", "");
    return o;
  }
  const inst = ip.instantiate?.(tn, a);
  if (inst !== NOT_FOUND) return inst;
  fail(`Cannot find type [${tn}]: verify that the assembly containing this type is loaded.`, "System.Management.Automation.RuntimeException", "TypeNotFound");
}
