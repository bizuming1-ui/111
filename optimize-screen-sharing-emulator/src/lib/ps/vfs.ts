/* 内存虚拟文件系统（Windows 风格路径） */
import { fail } from "./runtime";

export class VNode {
  children?: Map<string, VNode>;
  constructor(public name: string, public dir: boolean, public content = "", public mtime = new Date(), public path = "") {
    if (dir) this.children = new Map();
  }
  get size() {
    return this.dir ? 0 : new TextEncoder().encode(this.content).length;
  }
}

const HOME = "C:\\Users\\user";

export class VFS {
  root = new VNode("C:", true, "", new Date(), "C:\\");
  cwd = HOME;
  stack: string[] = [];

  constructor() {
    for (const d of ["Users\\user\\Documents", "Users\\user\\Downloads", "Users\\user\\Desktop", "Users\\Public", "Windows\\System32", "Program Files", "Program Files (x86)", "Temp", "Users\\user\\AppData\\Local\\Temp"])
      this.mkdir("C:\\" + d);
    this.write(HOME + "\\Documents\\notes.txt", "PowerShell 7.7.0 emulator\nline two\nline three\n", false);
    this.write(HOME + "\\Documents\\data.csv", "Name,Age,City\nAlice,30,Paris\nBob,25,Berlin\nCarol,41,Tokyo\n", false);
    this.write(HOME + "\\Desktop\\hello.ps1", 'Write-Host "Hello from hello.ps1" -ForegroundColor Green\n', false);
    this.write("C:\\Windows\\System32\\drivers.txt", "demo\n", false);
  }

  full(p: string, base = this.cwd): string {
    let s = p.replace(/\//g, "\\");
    if (s === "~" || s.startsWith("~\\")) s = HOME + s.slice(1);
    let drive = "C:";
    const dm = /^([A-Za-z]):(.*)$/.exec(s);
    let rest: string;
    if (dm) {
      drive = dm[1].toUpperCase() + ":";
      s = dm[2];
      if (s.startsWith("\\")) rest = s;
      else rest = (base.toUpperCase().startsWith(drive) ? base.slice(2) : "\\") + "\\" + s;
    } else if (s.startsWith("\\")) rest = s;
    else rest = base.slice(2) + "\\" + s;
    const out: string[] = [];
    for (const seg of rest.split("\\")) {
      if (seg === "" || seg === ".") continue;
      if (seg === "..") out.pop();
      else out.push(seg);
    }
    return drive + "\\" + out.join("\\");
  }

  segs(full: string) {
    return full.slice(3).split("\\").filter(Boolean);
  }

  get(p: string): VNode | null {
    const f = this.full(p);
    if (!f.toUpperCase().startsWith("C:")) return null;
    let n = this.root;
    let cur = "C:";
    for (const seg of this.segs(f)) {
      if (!n.dir) return null;
      const c = n.children!.get(seg.toLowerCase());
      if (!c) return null;
      cur += "\\" + c.name;
      c.path = cur;
      n = c;
    }
    return n;
  }

  mkdir(p: string): VNode {
    const f = this.full(p);
    let n = this.root;
    let cur = "C:";
    for (const seg of this.segs(f)) {
      let c = n.children!.get(seg.toLowerCase());
      cur += "\\" + seg;
      if (!c) {
        c = new VNode(seg, true, "", new Date(), cur);
        n.children!.set(seg.toLowerCase(), c);
      } else if (!c.dir) fail(`An item with the specified name ${f} already exists.`, "System.IO.IOException", "NewItemIOError");
      n = c;
    }
    return n;
  }

  write(p: string, text: string, append: boolean): VNode {
    const f = this.full(p);
    const i = f.lastIndexOf("\\");
    const dirPath = f.slice(0, i) || "C:\\";
    const name = f.slice(i + 1);
    const dir = this.get(dirPath);
    if (!dir || !dir.dir) fail(`Could not find a part of the path '${f}'.`, "System.IO.DirectoryNotFoundException", "WriteError");
    let n = dir.children!.get(name.toLowerCase());
    if (n && n.dir) fail(`Access to the path '${f}' is denied.`, "System.UnauthorizedAccessException", "WriteError");
    if (!n) {
      n = new VNode(name, false, "", new Date(), f);
      dir.children!.set(name.toLowerCase(), n);
    }
    n.content = append ? n.content + text : text;
    n.mtime = new Date();
    return n;
  }

  read(p: string): string {
    const n = this.get(p);
    if (!n) fail(`Cannot find path '${this.full(p)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", "PathNotFound");
    if (n.dir) fail(`Access to the path '${this.full(p)}' is denied.`, "System.UnauthorizedAccessException", "ReadError");
    return n.content;
  }

  list(p: string): VNode[] {
    const n = this.get(p);
    if (!n) fail(`Cannot find path '${this.full(p)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", "PathNotFound");
    if (!n.dir) return [n];
    const base = this.full(p);
    return [...n.children!.values()]
      .sort((a, b) => (a.dir === b.dir ? a.name.toLowerCase().localeCompare(b.name.toLowerCase()) : a.dir ? -1 : 1))
      .map((c) => {
        c.path = (base.endsWith("\\") ? base : base + "\\") + c.name;
        return c;
      });
  }

  parentOf(f: string): VNode | null {
    const i = f.lastIndexOf("\\");
    return this.get(f.slice(0, i) || "C:\\");
  }

  remove(p: string, recurse: boolean) {
    const f = this.full(p);
    const n = this.get(f);
    if (!n) fail(`Cannot find path '${f}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", "PathNotFound");
    if (n.dir && n.children!.size && !recurse) fail(`The item at ${f} has children and the Recurse parameter was not specified.`, "System.InvalidOperationException", "RemoveItemIOError");
    if (f.length <= 3) fail("Cannot remove the root.", "System.IO.IOException", "RemoveItemIOError");
    const par = this.parentOf(f)!;
    par.children!.delete(n.name.toLowerCase());
  }

  copy(src: string, dst: string) {
    const n = this.get(src);
    if (!n) fail(`Cannot find path '${this.full(src)}' because it does not exist.`, "System.Management.Automation.ItemNotFoundException", "PathNotFound");
    let target = this.full(dst);
    const t = this.get(target);
    if (t && t.dir) target = target.replace(/\\$/, "") + "\\" + n.name;
    this.copyNode(n, target);
  }
  private copyNode(n: VNode, target: string) {
    if (n.dir) {
      this.mkdir(target);
      for (const c of n.children!.values()) this.copyNode(c, target + "\\" + c.name);
    } else this.write(target, n.content, false);
  }

  move(src: string, dst: string) {
    this.copy(src, dst);
    this.remove(src, true);
  }
}
