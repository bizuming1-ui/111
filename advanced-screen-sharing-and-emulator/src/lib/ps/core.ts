/* 解释器核心共享类型：作用域、参数规格、宿主接口 */

export class Scope {
  vars = new Map<string, any>();
  constructor(public parent: Scope | null) {}
  find(n: string): Scope | null {
    let s: Scope | null = this;
    while (s) {
      if (s.vars.has(n)) return s;
      s = s.parent;
    }
    return null;
  }
}

export interface WriteOpts {
  kind?: "out" | "err" | "warn" | "verbose" | "debug" | "info" | "host";
  fg?: string;
  bg?: string;
  nonewline?: boolean;
}
export interface Host {
  write(text: string, o?: WriteOpts): void;
  clear(): void;
}

export interface PEntry {
  name: string;
  aliases: string[];
  pos: number;
  isSwitch: boolean;
  rest: boolean;
  type?: string | null;
  def?: any;
  mandatory?: boolean;
  pipe?: boolean;
  validateSet?: string[] | null;
}

export function compileSpec(spec: string): PEntry[] {
  return spec
    .split(/\s+/)
    .filter(Boolean)
    .map((tok) => {
      const [namePart, flags = ""] = tok.split(":");
      const [name, ...aliases] = namePart.split("|");
      const pm = /\d+/.exec(flags);
      return { name, aliases, pos: pm ? parseInt(pm[0], 10) : -1, isSwitch: flags.includes("s"), rest: flags.includes("*") };
    });
}

export interface Ctx {
  ip: any;
  scope: Scope;
  input: any[] | null;
  emit: (v: any) => void;
  a: Map<string, any>;
  extra: any[];
  name: string;
  has(n: string): boolean;
  get(n: string, d?: any): any;
  sw(n: string): boolean;
  /** 管道输入优先，否则取参数值（展开数组） */
  objs(n: string): any[];
  err(msg: string, type?: string, target?: any, id?: string): void;
}

export interface CmdDef {
  name: string;
  spec: PEntry[];
  fn: (c: Ctx) => void;
}

export type RawArg = { kind: "param"; name: string; hasValue: boolean; value?: any } | { kind: "val"; v: any };
