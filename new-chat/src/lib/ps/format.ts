/* 输出格式化：表格 / 列表 / 默认视图 */
import { PSObj, PSHash, PSErr, ScriptBlock, TimeSpan, PSType, FormatOut, toStr, formatDate, formatTimeSpan } from "./runtime";

export type Col = { h: string; get: (o: any) => string; right?: boolean };

export function cellStr(v: any): string {
  if (v === null || v === undefined) return "";
  if (Array.isArray(v)) return "{" + v.map(cellStr).join(", ") + "}";
  if (v instanceof PSHash) return "System.Collections.Hashtable";
  if (v instanceof Date) return formatDate(v, "M/d/yyyy h:mm:ss tt");
  return toStr(v).replace(/\r?\n/g, " ");
}

export function propNames(o: any): string[] {
  if (o instanceof PSObj || o instanceof PSHash) return o.keys().map(String).filter((k) => !k.startsWith("__"));
  return [];
}
export function propVal(o: any, name: string): any {
  if (o instanceof PSObj || o instanceof PSHash) return o.get(name);
  return null;
}

export function isStringy(v: any): boolean {
  if (v instanceof PSObj) {
    return v.has("__str") || v.typeName === "System.Version" || v.typeName === "System.Management.Automation.PathInfo";
  }
  return false;
}
export function isObjLike(v: any): boolean {
  return (v instanceof PSObj && !isStringy(v)) || v instanceof PSHash;
}

export function renderTable(cols: Col[], rows: any[], minWidths: number[] = []): string {
  const cells = rows.map((r) => cols.map((c) => c.get(r)));
  const widths = cols.map((c, i) => Math.max(c.h.length, minWidths[i] ?? 0, ...cells.map((r) => r[i].length)));
  const total = () => widths.reduce((a, b) => a + b, 0) + widths.length - 1;
  while (total() > 118) {
    let mi = 0;
    widths.forEach((w, i) => { if (w > widths[mi]) mi = i; });
    if (widths[mi] <= 8) break;
    widths[mi]--;
  }
  const fit = (s: string, i: number) => (s.length > widths[i] ? s.slice(0, Math.max(0, widths[i] - 1)) + "…" : s);
  const pad = (s: string, i: number, right?: boolean) => (right ? fit(s, i).padStart(widths[i]) : fit(s, i).padEnd(widths[i]));
  const lines: string[] = [];
  lines.push(cols.map((c, i) => pad(c.h, i, c.right)).join(" ").trimEnd());
  lines.push(cols.map((c, i) => pad("-".repeat(c.h.length), i, c.right)).join(" ").trimEnd());
  for (const r of cells) lines.push(r.map((s, i) => pad(s, i, cols[i].right)).join(" ").trimEnd());
  return lines.join("\n");
}

function colsFor(names: string[], rows: any[]): Col[] {
  return names.map((n) => {
    const first = rows.find((r) => propVal(r, n) !== null && propVal(r, n) !== undefined);
    return { h: n, get: (o) => cellStr(propVal(o, n)), right: first !== undefined && typeof propVal(first, n) === "number" };
  });
}

// ---------- 特殊视图 ----------
const R = (h: string, get: (o: any) => string): Col => ({ h, get, right: true });
const L = (h: string, get: (o: any) => string): Col => ({ h, get });
const pv = (n: string) => (o: any) => cellStr(propVal(o, n));

function viewFor(typeName: string): Col[] | null {
  if (/Process$/.test(typeName))
    return [R("NPM(K)", pv("NPM")), R("PM(M)", pv("PM")), R("WS(M)", pv("WS")), R("CPU(s)", pv("CPU")), R("Id", pv("Id")), R("SI", pv("SI")), L("ProcessName", pv("ProcessName"))];
  if (/ServiceController$/.test(typeName)) return [L("Status", pv("Status")), L("Name", pv("Name")), L("DisplayName", pv("DisplayName"))];
  return null;
}

function fileView(): Col[] {
  return [
    L("Mode", pv("Mode")),
    { h: "LastWriteTime", get: (o) => formatDate(propVal(o, "LastWriteTime"), "M/d/yyyy  h:mm tt") },
    R("Length", (o) => (propVal(o, "PSIsContainer") ? "" : cellStr(propVal(o, "Length")))),
    L("Name", pv("Name")),
  ];
}

export function formatDefault(items: any[]): string {
  if (!items.length) return "";
  const first = items[0];
  if (first instanceof PSHash) {
    return items
      .map((h) => {
        if (h.size === 0) return "";
        const cols: Col[] = [L("Name", (e) => cellStr(e[0])), L("Value", (e) => cellStr(e[1]))];
        return "\n" + renderTable(cols, h.entries(), [31]) + "\n";
      })
      .join("\n");
  }
  const tn: string = first.typeName ?? "";
  if (/FileInfo$|DirectoryInfo$/.test(tn)) {
    let out = "";
    let lastDir: string | null = null;
    let group: any[] = [];
    const flush = () => {
      if (group.length) out += `\n    Directory: ${lastDir}\n\n` + renderTable(fileView(), group) + "\n";
      group = [];
    };
    for (const it of items) {
      const d = String(propVal(it, "DirectoryName") ?? "");
      if (d !== lastDir) { flush(); lastDir = d; }
      group.push(it);
    }
    flush();
    return out;
  }
  const view = viewFor(tn);
  if (view) return "\n" + renderTable(view, items) + "\n";
  const names = propNames(first);
  if (names.length === 0) return items.map((o) => toStr(o)).join("\n");
  if (names.length <= 4) return "\n" + renderTable(colsFor(names, items), items) + "\n";
  return formatList(items, names);
}

export function formatTable(items: any[], names?: string[], autosize = true): string {
  void autosize;
  if (!items.length) return "";
  if (!names) {
    if (items[0] instanceof PSHash || items.every((x) => !isObjLike(x))) {
      if (items[0] instanceof PSHash) return formatDefault(items);
      return "\n" + renderTable([{ h: "Value", get: cellStr }], items) + "\n";
    }
    const tn = (items[0] as any).typeName ?? "";
    const v = viewFor(tn);
    if (v) return "\n" + renderTable(v, items) + "\n";
    if (/FileInfo$|DirectoryInfo$/.test(tn)) return formatDefault(items);
    names = propNames(items[0]);
  }
  return "\n" + renderTable(colsFor(names, items), items) + "\n";
}

export function formatList(items: any[], names?: string[]): string {
  if (!items.length) return "";
  const blocks = items.map((o) => {
    const ns = names ?? (isObjLike(o) ? propNames(o) : ["Value"]);
    const w = Math.max(...ns.map((n) => n.length));
    return ns.map((n) => `${n.padEnd(w)} : ${cellStr(isObjLike(o) ? propVal(o, n) : o)}`).join("\n");
  });
  return "\n" + blocks.join("\n\n") + "\n";
}

export function valueText(v: any): string {
  if (v === null || v === undefined) return "";
  if (v instanceof FormatOut) return v.text;
  if (typeof v === "string") return v;
  if (v instanceof Date) return formatDate(v, "dddd, MMMM d, yyyy h:mm:ss tt");
  if (v instanceof TimeSpan) return formatList([timeSpanObj(v)], ["Days", "Hours", "Minutes", "Seconds", "Milliseconds", "Ticks", "TotalDays", "TotalHours", "TotalMinutes", "TotalSeconds", "TotalMilliseconds"]).replace(/^\n|\n$/g, "");
  if (v instanceof PSErr) return formatErrorText(v);
  if (v instanceof ScriptBlock) return v.src.replace(/^\{|\}$/g, "");
  if (v instanceof PSType) return "\nIsPublic IsSerial Name                                     BaseType\n-------- -------- ----                                     --------\nTrue     True     " + v.name.split(".").pop()!.padEnd(40) + " System.Object\n";
  if (Array.isArray(v)) return v.map(valueText).join("\n");
  return toStr(v);
}

function timeSpanObj(t: TimeSpan): PSObj {
  const o = new PSObj("System.TimeSpan");
  const tr = (n: number) => (n < 0 ? Math.ceil(n) : Math.floor(n));
  o.set("Days", tr(t.ms / 86400000));
  o.set("Hours", tr(t.ms / 3600000) % 24);
  o.set("Minutes", tr(t.ms / 60000) % 60);
  o.set("Seconds", tr(t.ms / 1000) % 60);
  o.set("Milliseconds", tr(t.ms) % 1000);
  o.set("Ticks", t.ms * 10000);
  o.set("TotalDays", t.ms / 86400000);
  o.set("TotalHours", t.ms / 3600000);
  o.set("TotalMinutes", t.ms / 60000);
  o.set("TotalSeconds", t.ms / 1000);
  o.set("TotalMilliseconds", t.ms);
  void formatTimeSpan;
  return o;
}

export function errShort(rec: PSErr): string {
  if (rec.cmd) return rec.cmd;
  if (rec.thrown !== undefined && !(rec.thrown instanceof PSObj)) return "Exception";
  if (rec.id === "RuntimeException") return "RuntimeException";
  return rec.typeName.split(".").pop() ?? "Error";
}
export function formatErrorText(rec: PSErr): string {
  return `${errShort(rec)}: ${rec.message}`;
}

// 将一组输出转为文本（Out-String / 重定向用）
export function itemsToText(items: any[]): string {
  const lines: string[] = [];
  let pending: any[] = [];
  const flush = () => {
    if (pending.length) lines.push(formatDefault(pending));
    pending = [];
  };
  for (const it of items) {
    if (isObjLike(it)) {
      if (pending.length && (it instanceof PSHash || pending[0] instanceof PSHash || propNames(it).join("|") !== propNames(pending[0]).join("|"))) flush();
      pending.push(it);
    } else {
      flush();
      lines.push(valueText(it));
    }
  }
  flush();
  return lines.join("\n");
}
