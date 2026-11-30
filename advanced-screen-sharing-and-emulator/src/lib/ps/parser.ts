/* PowerShell 解析器：手写递归下降，区分命令模式与表达式模式 */

export class ParseError extends Error {
  constructor(msg: string) {
    super(msg);
  }
}

type N = any;

const CMP_OPS = new Set([
  "eq", "ne", "gt", "ge", "lt", "le", "like", "notlike", "match", "notmatch", "replace", "contains", "notcontains",
  "in", "notin", "is", "isnot", "as", "split", "join", "band", "bor", "bxor", "shl", "shr",
]);
const CS_OPS = new Set(["eq", "ne", "gt", "ge", "lt", "le", "like", "notlike", "match", "notmatch", "replace", "contains", "notcontains", "in", "notin", "split"]);
const STMT_KW = new Set(["if", "while", "do", "for", "foreach", "switch", "function", "filter", "try", "return", "break", "continue", "throw", "exit", "param", "trap", "using", "class", "enum"]);
const SCOPES = new Set(["env", "global", "script", "local", "private", "using"]);

const isSQ = (c: string | undefined) => c === "'" || c === "‘" || c === "’" || c === "‚" || c === "‛";
const isDQ = (c: string | undefined) => c === '"' || c === "“" || c === "”" || c === "„";
const isWs = (c: string | undefined) => c === " " || c === "\t" || c === "\u00a0";

export class Parser {
  i = 0;
  nl = 0;
  noComma = 0;
  constructor(public s: string) {}

  err(msg: string, at = this.i): never {
    const before = this.s.slice(0, at);
    const line = before.split("\n").length;
    const col = at - before.lastIndexOf("\n");
    throw new ParseError(`${msg} (line ${line}, char ${col})`);
  }
  eof() {
    return this.i >= this.s.length;
  }
  ch(o = 0): string {
    return this.s[this.i + o] as string;
  }

  // ---------- 空白 ----------
  ws(nl: boolean = this.nl > 0) {
    for (;;) {
      const c = this.s[this.i];
      if (isWs(c)) this.i++;
      else if (c === "`" && (this.s[this.i + 1] === "\n" || (this.s[this.i + 1] === "\r" && this.s[this.i + 2] === "\n"))) this.i += this.s[this.i + 1] === "\n" ? 2 : 3;
      else if (nl && (c === "\n" || c === "\r")) this.i++;
      else if (c === "#") {
        while (this.i < this.s.length && this.s[this.i] !== "\n") this.i++;
      } else if (c === "<" && this.s[this.i + 1] === "#") {
        const e = this.s.indexOf("#>", this.i + 2);
        this.i = e < 0 ? this.s.length : e + 2;
      } else break;
    }
  }
  skipSep() {
    for (;;) {
      this.ws(true);
      if (this.s[this.i] === ";") this.i++;
      else break;
    }
  }
  expect(c: string) {
    this.ws();
    if (this.s[this.i] !== c) this.err(`Missing '${c}'` + (this.eof() ? " (unexpected end of input)" : `, found '${this.s[this.i]}'`));
    this.i++;
  }

  // ---------- 入口 ----------
  parseScript(): N {
    const body = this.parseSbodyInner(null);
    if (!this.eof()) this.err(`Unexpected token '${this.ch()}' in expression or statement.`);
    return body;
  }

  parseSbodyInner(close: string | null): N {
    const saveNl = this.nl, saveNc = this.noComma;
    this.nl = 0;
    this.noComma = 0;
    this.skipSep();
    while (this.ch() === "[" && /^\[\s*(CmdletBinding|OutputType)/i.test(this.s.slice(this.i, this.i + 40))) {
      this.readBracket();
      this.skipSep();
    }
    let params: N = null;
    if (this.kwAt() === "param") {
      this.i += 5;
      this.ws(true);
      params = this.parseParamList();
    }
    this.skipSep();
    let node: N;
    const w = this.kwAt();
    if (w && /^(begin|process|end|dynamicparam)$/.test(w) && /^\s*\{/.test(this.s.slice(this.i + w.length))) {
      const blocks: any = {};
      for (;;) {
        this.skipSep();
        const k = this.kwAt();
        if (k && /^(begin|process|end|dynamicparam)$/.test(k)) {
          this.i += k.length;
          blocks[k] = this.parseBlock();
        } else break;
      }
      node = { t: "sbody", params, ...blocks, stmts: [] };
    } else {
      node = { t: "sbody", params, stmts: this.parseStatements(close) };
    }
    this.nl = saveNl;
    this.noComma = saveNc;
    return node;
  }

  kwAt(): string | null {
    const m = /^[A-Za-z]+/.exec(this.s.slice(this.i, this.i + 20));
    if (!m) return null;
    const c2 = this.s[this.i + m[0].length];
    if (c2 !== undefined && /[\w\-.:\\/]/.test(c2)) return null;
    return m[0].toLowerCase();
  }

  parseStatements(close: string | null): N[] {
    const stmts: N[] = [];
    for (;;) {
      this.skipSep();
      if (this.eof()) break;
      const c = this.ch();
      if (close && c === close) break;
      if (c === "}" || c === ")") this.err(`Unexpected token '${c}' in expression or statement.`);
      stmts.push(this.parseStatement());
      this.ws(false);
      const d = this.ch();
      if (!(d === undefined || d === "\n" || d === "\r" || d === ";" || d === close)) {
        const prev = this.s.slice(0, this.i).trimEnd().slice(-1);
        if (prev !== "}") this.err(`Unexpected token '${this.s.slice(this.i).split(/\s/)[0]}' in expression or statement.`);
      }
    }
    return stmts;
  }

  parseBlock(): N {
    this.ws(true);
    if (this.ch() !== "{") this.err("Missing statement block. Expected '{'.");
    this.i++;
    const saveNl = this.nl, saveNc = this.noComma;
    this.nl = 0;
    this.noComma = 0;
    const stmts = this.parseStatements("}");
    if (this.ch() !== "}") this.err("Missing closing '}' in statement block or type definition.");
    this.i++;
    this.nl = saveNl;
    this.noComma = saveNc;
    return { t: "block", stmts };
  }

  parseScriptBlock(): N {
    const start = this.i;
    this.i++; // {
    const body = this.parseSbodyInner("}");
    if (this.ch() !== "}") this.err("Missing closing '}' in statement block or type definition.");
    this.i++;
    return { t: "sb", body, src: this.s.slice(start, this.i) };
  }

  inParens<T>(fn: () => T): T {
    const sn = this.nl, sc = this.noComma;
    this.nl = 1;
    this.noComma = 0;
    const r = fn();
    this.nl = sn;
    this.noComma = sc;
    return r;
  }
  parseParenCond(): N {
    this.ws(true);
    if (this.ch() !== "(") this.err("Missing '(' after keyword.");
    this.i++;
    const e = this.inParens(() => {
      this.ws();
      const st = this.parseStatement();
      this.ws();
      return st;
    });
    if (this.ch() !== ")") this.err(`Missing ')' , found '${this.ch() ?? "end of input"}'`);
    this.i++;
    return e;
  }

  // ---------- 语句 ----------
  parseStatement(): N {
    this.ws(false);
    if (this.ch() === ":" && /[A-Za-z_]/.test(this.ch(1) ?? "")) {
      const m = /^:([\w]+)/.exec(this.s.slice(this.i))!;
      this.i += m[0].length;
      this.ws(true);
      const st = this.parseStatement();
      st.label = m[1];
      return st;
    }
    const kw = this.kwAt();
    if (kw && STMT_KW.has(kw)) {
      const save = this.i;
      this.i += kw.length;
      switch (kw) {
        case "if": return this.parseIf();
        case "while": {
          const cond = this.parseParenCond();
          return { t: "while", cond, body: this.parseBlock() };
        }
        case "do": {
          const body = this.parseBlock();
          this.ws(true);
          const k = this.kwAt();
          if (k !== "while" && k !== "until") this.err("Missing while or until keyword in do loop.");
          this.i += k.length;
          return { t: "dowhile", body, cond: this.parseParenCond(), until: k === "until" };
        }
        case "for": return this.parseFor();
        case "foreach": return this.parseForeach();
        case "switch": return this.parseSwitch();
        case "function": case "filter": return this.parseFunction();
        case "try": return this.parseTry();
        case "trap": { this.parseBlock(); return { t: "block", stmts: [] }; }
        case "return": case "throw": case "exit": {
          this.ws(false);
          const c = this.ch();
          let e: N = null;
          if (!(c === undefined || c === "\n" || c === "\r" || c === ";" || c === "}" || c === ")")) e = this.parsePipeline();
          return { t: kw, e };
        }
        case "break": case "continue": {
          this.ws(false);
          const m = /^[A-Za-z_]\w*/.exec(this.s.slice(this.i));
          if (m) this.i += m[0].length;
          return { t: kw, label: m ? m[0] : undefined };
        }
        case "param": {
          this.ws(true);
          return { t: "paramstmt", params: this.parseParamList() };
        }
        case "using": {
          while (!this.eof() && this.ch() !== "\n") this.i++;
          return { t: "block", stmts: [] };
        }
        case "class": case "enum":
          this.i = save;
          return this.parseClass(kw);
      }
    }
    return this.parsePipeline();
  }

  parseIf(): N {
    const clauses: N[] = [];
    let els: N = null;
    clauses.push({ cond: this.parseParenCond(), body: this.parseBlock() });
    for (;;) {
      const save = this.i;
      this.ws(true);
      const k = this.kwAt();
      if (k === "elseif") {
        this.i += 6;
        clauses.push({ cond: this.parseParenCond(), body: this.parseBlock() });
      } else if (k === "else") {
        this.i += 4;
        els = this.parseBlock();
        break;
      } else {
        this.i = save;
        break;
      }
    }
    return { t: "if", clauses, els };
  }

  parseFor(): N {
    this.ws(true);
    if (this.ch() !== "(") this.err("Missing '(' after for.");
    this.i++;
    const part = (end: string): N => {
      this.ws(true);
      if (this.ch() === end) return null;
      const st = this.inParens(() => this.parseStatement());
      this.ws(true);
      return st;
    };
    const init = part(";");
    if (this.ch() === ";") this.i++;
    const cond = part(";");
    if (this.ch() === ";") this.i++;
    const step = part(")");
    this.ws(true);
    if (this.ch() !== ")") this.err("Missing ')' in for statement.");
    this.i++;
    return { t: "for", init, cond, step, body: this.parseBlock() };
  }

  parseForeach(): N {
    this.ws(true);
    if (this.ch() === "-") {
      // foreach -parallel 等：忽略参数
      const m = /^-\w+/.exec(this.s.slice(this.i))!;
      this.i += m[0].length;
      this.ws(true);
    }
    if (this.ch() !== "(") this.err("Missing '(' after foreach.");
    this.i++;
    this.ws(true);
    if (this.ch() !== "$") this.err("Missing variable name after foreach.");
    this.i++;
    const m = /^[\w:]+/.exec(this.s.slice(this.i));
    if (!m) this.err("Missing variable name after foreach.");
    this.i += m[0].length;
    this.ws(true);
    if (this.kwAt() !== "in") this.err("Missing 'in' after variable in foreach loop.");
    this.i += 2;
    const e = this.inParens(() => {
      this.ws();
      const x = this.parsePipeline();
      this.ws();
      return x;
    });
    if (this.ch() !== ")") this.err("Missing ')' in foreach statement.");
    this.i++;
    return { t: "foreach", name: m[0], e, body: this.parseBlock() };
  }

  parseSwitch(): N {
    const opts: any = {};
    for (;;) {
      this.ws(true);
      if (this.ch() === "-") {
        const m = /^-(\w+)/.exec(this.s.slice(this.i))!;
        this.i += m[0].length;
        opts[m[1].toLowerCase()] = true;
      } else break;
    }
    const e = this.parseParenCond();
    this.ws(true);
    if (this.ch() !== "{") this.err("Missing '{' in switch statement.");
    this.i++;
    const sn = this.nl, sc = this.noComma;
    this.nl = 0;
    this.noComma = 0;
    const clauses: N[] = [];
    for (;;) {
      this.skipSep();
      if (this.ch() === "}") { this.i++; break; }
      if (this.eof()) this.err("Missing '}' in switch statement.");
      let test: N;
      if (this.kwAt() === "default" && /^\s*\{/.test(this.s.slice(this.i + 7))) {
        this.i += 7;
        test = "default";
      } else if (/[A-Za-z_]/.test(this.ch()) ) {
        const m = /^[^\s{]+/.exec(this.s.slice(this.i))!;
        this.i += m[0].length;
        test = { t: "str", v: m[0] };
      } else test = this.parseUnary();
      clauses.push({ test, body: this.parseBlock() });
    }
    this.nl = sn;
    this.noComma = sc;
    return { t: "switch", e, opts, clauses };
  }

  parseFunction(): N {
    const start = this.i;
    this.ws(false);
    const m = /^[^\s({]+/.exec(this.s.slice(this.i));
    if (!m) this.err("Missing function name after function keyword.");
    this.i += m[0].length;
    let params: N = null;
    this.ws(true);
    if (this.ch() === "(") params = this.parseParamList();
    this.ws(true);
    if (this.ch() !== "{") this.err("Missing function body. Expected '{'.");
    const bs = this.i;
    this.i++;
    const body = this.parseSbodyInner("}");
    if (this.ch() !== "}") this.err("Missing closing '}' in function body.");
    this.i++;
    if (params && !body.params) body.params = params;
    void start;
    return { t: "func", name: m[0], body, src: this.s.slice(bs, this.i) };
  }

  parseTry(): N {
    const body = this.parseBlock();
    const catches: N[] = [];
    let fin: N = null;
    for (;;) {
      const save = this.i;
      this.ws(true);
      const k = this.kwAt();
      if (k === "catch") {
        this.i += 5;
        const types: string[] = [];
        this.ws(false);
        while (this.ch() === "[") {
          types.push(this.readBracket().slice(1, -1).trim());
          this.ws(false);
          if (this.ch() === ",") { this.i++; this.ws(false); }
        }
        catches.push({ types, body: this.parseBlock() });
      } else if (k === "finally") {
        this.i += 7;
        fin = this.parseBlock();
      } else {
        this.i = save;
        break;
      }
    }
    if (!catches.length && !fin) this.err("The Try statement is missing its Catch or Finally block.");
    return { t: "try", body, catches, fin };
  }

  // 简易 class 支持：属性 / 方法 / 构造函数 / static
  parseClass(kw: string): N {
    this.i += kw.length;
    this.ws(false);
    const m = /^[\w]+/.exec(this.s.slice(this.i));
    if (!m) this.err("Missing name after class.");
    this.i += m[0].length;
    this.ws(false);
    let base: string | null = null;
    if (this.ch() === ":") {
      this.i++;
      this.ws(false);
      const b = /^[\w.]+/.exec(this.s.slice(this.i))!;
      base = b[0];
      this.i += b[0].length;
    }
    this.ws(true);
    if (this.ch() !== "{") this.err("Missing '{' in class definition.");
    this.i++;
    const sn = this.nl, sc = this.noComma;
    this.nl = 0;
    this.noComma = 0;
    const members: N[] = [];
    const values: string[] = [];
    for (;;) {
      this.skipSep();
      if (this.ch() === "}") { this.i++; break; }
      if (this.eof()) this.err("Missing '}' in class definition.");
      if (kw === "enum") {
        const n = /^[\w]+/.exec(this.s.slice(this.i));
        if (!n) this.err("Invalid enum member.");
        this.i += n[0].length;
        this.ws(false);
        let val: N = null;
        if (this.ch() === "=") { this.i++; this.ws(false); val = this.parseTernary(); }
        values.push(n[0]);
        members.push({ kind: "enumval", name: n[0], val });
        continue;
      }
      let isStatic = false, hidden = false;
      let type: string | null = null;
      for (;;) {
        this.ws(false);
        const k = this.kwAt();
        if (k === "static") { isStatic = true; this.i += 6; }
        else if (k === "hidden") { hidden = true; this.i += 6; }
        else if (this.ch() === "[") {
          const raw = this.readBracket().slice(1, -1).trim();
          if (!/\(/.test(raw)) type = raw;
        } else break;
      }
      void hidden;
      const rest = this.s.slice(this.i);
      if (this.ch() === "$") {
        this.i++;
        const nm = /^[\w]+/.exec(this.s.slice(this.i))!;
        this.i += nm[0].length;
        this.ws(false);
        let def: N = null;
        if (this.ch() === "=") { this.i++; this.ws(false); def = this.parseStatement(); }
        members.push({ kind: "prop", name: nm[0], type, def, isStatic });
      } else {
        const nm = /^[\w]+/.exec(rest);
        if (!nm) this.err(`Unexpected token '${this.ch()}' in class definition.`);
        this.i += nm[0].length;
        this.ws(false);
        if (this.ch() !== "(") this.err("Missing '(' in method definition.");
        const params = this.parseParamList();
        this.ws(false);
        let baseArgs: N[] | null = null;
        if (this.ch() === ":") {
          this.i += 1;
          this.ws(false);
          this.i += 4; // base
          this.ws(false);
          this.i++;
          baseArgs = [];
          this.inParens(() => {
            this.noComma++;
            this.ws();
            while (this.ch() !== ")") {
              baseArgs!.push(this.parseTernary());
              this.ws();
              if (this.ch() === ",") { this.i++; this.ws(); }
            }
            this.noComma--;
          });
          this.i++;
        }
        this.ws(true);
        const bs = this.i;
        this.i++;
        const body = this.parseSbodyInner("}");
        if (this.ch() !== "}") this.err("Missing '}' in method body.");
        this.i++;
        body.params = params;
        members.push({ kind: nm[0] === m[0] && !type ? "ctor" : "method", name: nm[0], type, body, isStatic, baseArgs, src: this.s.slice(bs, this.i) });
      }
    }
    this.nl = sn;
    this.noComma = sc;
    return { t: kw === "enum" ? "enumdef" : "classdef", name: m[0], base, members, values };
  }

  readBracket(): string {
    const start = this.i;
    let depth = 0;
    for (; this.i < this.s.length; this.i++) {
      const c = this.s[this.i];
      if (isSQ(c)) {
        this.i++;
        while (this.i < this.s.length && !isSQ(this.s[this.i])) this.i++;
      } else if (isDQ(c)) {
        this.i = this.scanDQ(this.i);
      } else if (c === "[") depth++;
      else if (c === "]") {
        depth--;
        if (depth === 0) {
          this.i++;
          return this.s.slice(start, this.i);
        }
      }
    }
    this.err("Missing ']'", start);
  }

  parseParamList(): N[] {
    this.ws(true);
    if (this.ch() !== "(") this.err("Missing '(' in parameter list.");
    this.i++;
    const defs: N[] = [];
    for (;;) {
      this.ws(true);
      if (this.ch() === ",") { this.i++; continue; }
      if (this.ch() === ")") { this.i++; break; }
      if (this.eof()) this.err("Missing ')' in parameter list.");
      let type: string | null = null, mandatory = false, pos: number | null = null, pipe = false;
      let validateSet: string[] | null = null;
      while (this.ch() === "[") {
        const inner = this.readBracket().slice(1, -1).trim();
        if (/^[A-Za-z_][\w.]*(\[\])?$/.test(inner) && !/^(Parameter|CmdletBinding|Alias|AllowNull|AllowEmptyString|AllowEmptyCollection)$/i.test(inner)) type = inner;
        else if (/^Parameter/i.test(inner)) {
          mandatory = /Mandatory(?!\s*=\s*\$false)/i.test(inner);
          const pm = /Position\s*=\s*(\d+)/i.exec(inner);
          if (pm) pos = parseInt(pm[1], 10);
          pipe = /ValueFromPipeline(?!ByPropertyName)(?!\s*=\s*\$false)/i.test(inner);
        } else if (/^ValidateSet/i.test(inner)) {
          const vs = /ValidateSet\s*\(([^)]*)\)/i.exec(inner);
          if (vs) validateSet = [...vs[1].matchAll(/['"]([^'"]*)['"]/g)].map((x) => x[1]);
        }
        this.ws(true);
      }
      if (this.ch() !== "$") this.err(`Unexpected token '${this.ch()}' in parameter list.`);
      this.i++;
      const m = /^(\w+|\{[^}]*\})/.exec(this.s.slice(this.i));
      if (!m) this.err("Missing parameter name.");
      this.i += m[0].length;
      const name = m[0].replace(/^\{|\}$/g, "");
      this.ws(true);
      let def: N = null;
      if (this.ch() === "=") {
        this.i++;
        this.ws(true);
        this.noComma++;
        def = this.parseTernary();
        this.noComma--;
      }
      defs.push({ name, type, def, mandatory, pos, pipe, validateSet, isSwitch: !!type && type.toLowerCase() === "switch" });
    }
    return defs;
  }

  // ---------- 管道 ----------
  parsePipeline(): N {
    const stages: N[] = [];
    for (;;) {
      this.ws();
      stages.push(this.parseStage());
      // 允许下一行以 | 开头
      const save = this.i;
      this.ws(true);
      if (this.ch() === "|" && this.ch(1) !== "|") {
        this.i++;
        this.ws(true);
        continue;
      }
      this.i = save;
      this.ws();
      break;
    }
    let node: N = stages.length === 1 && stages[0].t !== "cmd" ? stages[0] : { t: "pipe", stages };
    this.ws();
    if ((this.ch() === "&" && this.ch(1) === "&") || (this.ch() === "|" && this.ch(1) === "|")) {
      const op = this.s.substr(this.i, 2);
      this.i += 2;
      this.ws(true);
      node = { t: "chain", op, l: node, r: this.parsePipeline() };
    }
    return node;
  }

  isBareCommandStart(): boolean {
    const c = this.ch();
    if (c === undefined) return false;
    if (/[A-Za-z_]/.test(c)) return true;
    if (c === "\\" || c === "~") return true;
    if (c === "." && (this.ch(1) === "\\" || this.ch(1) === "/" || (this.ch(1) === "." && (this.ch(2) === "\\" || this.ch(2) === "/")))) return true;
    if ((c === "%" || c === "?") && /[\s{]/.test(this.ch(1) ?? " ")) return true;
    if (c === "/" && /[\w.]/.test(this.ch(1) ?? " ")) return true;
    return false;
  }

  parseStage(): N {
    const c = this.ch();
    if (c === "&" && this.ch(1) !== "&") {
      this.i++;
      this.ws();
      return this.parseCommandRest(this.parseCommandTarget(), false);
    }
    if (c === "." && /\s/.test(this.ch(1) ?? " ")) {
      this.i++;
      this.ws();
      return this.parseCommandRest(this.parseCommandTarget(), true);
    }
    if (this.isBareCommandStart()) {
      const w = this.readBare(true);
      return this.parseCommandRest({ t: "str", v: w.text, bare: true }, false);
    }
    return this.parseExpression();
  }

  parseCommandTarget(): N {
    const c = this.ch();
    if (c === "$" || c === "(" || c === "{" || isSQ(c) || isDQ(c)) return this.parsePostfix(this.parsePrimary());
    const w = this.readBare(true);
    return { t: "str", v: w.text };
  }

  readBare(isName = false): { text: string; hasVar: boolean; raw: string } {
    let out = "";
    let raw = "";
    let hasVar = false;
    const start = this.i;
    while (!this.eof()) {
      const c = this.ch();
      if (isWs(c) || c === "\n" || c === "\r" || c === ";" || c === "|" || c === ")" || c === "}" || c === "{" || c === "," || c === "(" || c === ">") {
        break;
      }
      if (c === "&" && this.ch(1) === "&") break;
      if (c === "`") {
        const n = this.ch(1);
        if (n === undefined) { this.i++; break; }
        out += n; raw += "`" + n;
        this.i += 2;
        continue;
      }
      if (c === "$" && /[A-Za-z_{(]/.test(this.ch(1) ?? "")) hasVar = true;
      out += c; raw += c;
      this.i++;
    }
    void isName;
    if (this.i === start) this.err(`Unexpected token '${this.ch()}' in expression or statement.`);
    return { text: out, hasVar, raw };
  }

  parseCommandRest(name: N, dot: boolean): N {
    const args: N[] = [];
    const redirs: N[] = [];
    for (;;) {
      this.ws(false);
      const c = this.ch();
      if (c === undefined || c === "\n" || c === "\r" || c === ";" || c === "|" || c === ")" || c === "}") break;
      if (c === "&" && this.ch(1) === "&") break;
      const rm = /^(\d|\*)?>>?(&\d)?/.exec(this.s.slice(this.i, this.i + 6));
      if (rm && (c === ">" || /[\d*]/.test(c))) {
        this.i += rm[0].length;
        const append = rm[0].includes(">>");
        const stream = rm[1] ?? "1";
        if (rm[2]) redirs.push({ stream, merge: rm[2].slice(1) });
        else {
          this.ws(false);
          redirs.push({ stream, append, target: this.parseArgValue() });
        }
        continue;
      }
      if (c === "-" && /[A-Za-z_?]/.test(this.ch(1) ?? "")) {
        const m = /^-([A-Za-z_?][\w]*)/.exec(this.s.slice(this.i))!;
        this.i += m[0].length;
        if (this.ch() === ":" && !/\s/.test(this.ch(1) ?? " ")) {
          this.i++;
          args.push({ kind: "param", name: m[1], value: this.parseArgValue() });
        } else args.push({ kind: "param", name: m[1] });
        continue;
      }
      args.push({ kind: "val", e: this.parseArgList() });
    }
    return { t: "cmd", name, args, redirs, dot };
  }

  parseArgList(): N {
    const v = this.parseArgValue();
    this.ws(false);
    if (this.ch() === ",") {
      const items = [v];
      while (this.ch() === ",") {
        this.i++;
        this.ws(true);
        items.push(this.parseArgValue());
        this.ws(false);
      }
      return { t: "arrlit", items };
    }
    return v;
  }

  parseArgValue(): N {
    const c = this.ch();
    if (c === undefined) this.err("Unexpected end of input.");
    if (c === "$") {
      if (this.ch(1) === "(") return this.parsePostfix(this.parsePrimary());
      const save = this.i;
      const node = this.parseVariable();
      const n = this.ch();
      if (n !== undefined && (n === "\\" || n === "/" || /[\w$]/.test(n)) ) {
        this.i = save;
        return this.bareToNode(this.readBare());
      }
      return this.parsePostfix(node);
    }
    if (c === "(" ) return this.parsePostfix(this.parsePrimary());
    if (c === "@") {
      const n = this.ch(1);
      if (n === "(" || n === "{" || n === "'" || n === '"') return this.parsePostfix(this.parsePrimary());
      if (/[A-Za-z_]/.test(n ?? "")) {
        this.i++;
        const m = /^\w+/.exec(this.s.slice(this.i))!;
        this.i += m[0].length;
        return { t: "splat", name: m[0] };
      }
    }
    if (c === "{") return this.parseScriptBlock();
    if (isSQ(c) || isDQ(c)) return this.parsePostfix(this.parsePrimary());
    if (c === "[") {
      const save = this.i;
      const inner = this.readBracket().slice(1, -1).trim();
      this.i = save;
      if (/^[A-Za-z_][\w.]*(\[\])?$/.test(inner)) return this.parsePostfix(this.parsePrimary());
    }
    return this.bareToNode(this.readBare());
  }

  bareToNode(w: { text: string; hasVar: boolean; raw: string }): N {
    if (w.hasVar) return this.interpolate(w.raw, true);
    const nm = /^(?:0x[0-9a-f]+|(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)([ld])?(kb|mb|gb|tb|pb)?$/i.exec(w.text);
    if (nm) return { t: "num", v: this.numValue(w.text) };
    return { t: "str", v: w.text };
  }

  numValue(text: string): number {
    const m = /^(0x[0-9a-f]+|(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)([ld])?(kb|mb|gb|tb|pb)?$/i.exec(text)!;
    let v = m[1].toLowerCase().startsWith("0x") ? parseInt(m[1], 16) : Number(m[1]);
    if (m[3]) v *= { kb: 1024, mb: 1024 ** 2, gb: 1024 ** 3, tb: 1024 ** 4, pb: 1024 ** 5 }[m[3].toLowerCase() as "kb"];
    return v;
  }

  // ---------- 表达式 ----------
  parseExpression(): N {
    return this.parseAssign();
  }

  isAssignable(n: N): boolean {
    if (!n) return false;
    if (n.t === "var" || n.t === "member" || n.t === "index") return true;
    if (n.t === "cast") return this.isAssignable(n.e);
    if (n.t === "arrlit") return n.items.every((x: N) => this.isAssignable(x));
    return false;
  }

  parseAssign(): N {
    const left = this.parseTernary();
    this.ws(false);
    const m = /^(\?\?|\+|-|\*|\/|%)?=(?!=)/.exec(this.s.slice(this.i, this.i + 4));
    if (m && this.isAssignable(left)) {
      this.i += m[0].length;
      this.ws(true);
      const value = this.parseStatement();
      return { t: "assign", op: m[1] ?? "", target: left, value };
    }
    return left;
  }

  parseTernary(): N {
    const c = this.parseCoalesce();
    this.ws();
    if (this.ch() === "?" && /\s/.test(this.ch(1) ?? "x")) {
      this.i++;
      this.ws(true);
      const a = this.parseTernary();
      this.ws(true);
      if (this.ch() !== ":") this.err("Missing ':' in ternary expression.");
      this.i++;
      this.ws(true);
      const b = this.parseTernary();
      return { t: "tern", c, a, b };
    }
    return c;
  }

  parseCoalesce(): N {
    let l = this.parseLogical();
    for (;;) {
      this.ws();
      if (this.ch() === "?" && this.ch(1) === "?" && this.ch(2) !== "=") {
        this.i += 2;
        this.ws(true);
        l = { t: "coalesce", l, r: this.parseLogical() };
      } else return l;
    }
  }

  dashOp(): { op: string; cs: boolean; len: number } | null {
    if (this.ch() !== "-") return null;
    const m = /^-([A-Za-z]+)(?![\w])/.exec(this.s.slice(this.i, this.i + 16));
    if (!m) return null;
    let w = m[1].toLowerCase();
    let cs = false;
    if (!CMP_OPS.has(w) && !["and", "or", "xor", "f", "not", "bnot"].includes(w)) {
      if (w.length > 1 && (w[0] === "c" || w[0] === "i") && CS_OPS.has(w.slice(1))) {
        cs = w[0] === "c";
        w = w.slice(1);
      } else return null;
    }
    return { op: w, cs, len: m[0].length };
  }

  parseLogical(): N {
    let l = this.parseComparison();
    for (;;) {
      this.ws();
      const d = this.dashOp();
      if (!d || !["and", "or", "xor"].includes(d.op)) return l;
      this.i += d.len;
      this.ws(true);
      l = { t: "logic", op: d.op, l, r: this.parseComparison() };
    }
  }

  parseComparison(): N {
    let l = this.parseAdditive();
    for (;;) {
      this.ws();
      const d = this.dashOp();
      if (!d || !CMP_OPS.has(d.op)) return l;
      this.i += d.len;
      this.ws(true);
      l = { t: "bin", op: d.op, cs: d.cs, l, r: this.parseAdditive() };
    }
  }

  parseAdditive(): N {
    let l = this.parseMul();
    for (;;) {
      this.ws();
      const c = this.ch();
      if ((c === "+" || c === "-") && this.ch(1) !== "=" && !(c === "-" && /[A-Za-z]/.test(this.ch(1) ?? "")) && !(this.ch(1) === c)) {
        this.i++;
        this.ws(true);
        l = { t: "bin2", op: c, l, r: this.parseMul() };
      } else return l;
    }
  }

  parseMul(): N {
    let l = this.parseFormat();
    for (;;) {
      this.ws();
      const c = this.ch();
      if ((c === "*" || c === "/" || c === "%") && this.ch(1) !== "=") {
        this.i++;
        this.ws(true);
        l = { t: "bin2", op: c, l, r: this.parseFormat() };
      } else return l;
    }
  }

  parseFormat(): N {
    let l = this.parseRange();
    for (;;) {
      this.ws();
      const d = this.dashOp();
      if (!d || d.op !== "f") return l;
      this.i += d.len;
      this.ws(true);
      l = { t: "fmt", l, r: this.parseRange() };
    }
  }

  parseRange(): N {
    let l = this.parseComma();
    for (;;) {
      this.ws();
      if (this.ch() === "." && this.ch(1) === ".") {
        this.i += 2;
        this.ws(true);
        l = { t: "range", l, r: this.parseComma() };
      } else return l;
    }
  }

  parseComma(): N {
    const first = this.parseUnary();
    this.ws();
    if (this.ch() === "," && this.noComma === 0) {
      const items = [first];
      while (this.ch() === ",") {
        this.i++;
        this.ws(true);
        items.push(this.parseUnary());
        this.ws();
      }
      return { t: "arrlit", items };
    }
    return first;
  }

  parseUnary(): N {
    this.ws();
    const c = this.ch();
    if (c === "-") {
      const d = this.dashOp();
      if (d && ["not", "bnot", "split", "join"].includes(d.op)) {
        this.i += d.len;
        this.ws(true);
        return { t: "un", op: d.op, e: this.parseUnary() };
      }
      if (this.ch(1) === "-") {
        this.i += 2;
        return { t: "un", op: "pre--", e: this.parseUnary() };
      }
      this.i++;
      return { t: "un", op: "neg", e: this.parseUnary() };
    }
    if (c === "+") {
      if (this.ch(1) === "+") {
        this.i += 2;
        return { t: "un", op: "pre++", e: this.parseUnary() };
      }
      this.i++;
      return { t: "un", op: "pos", e: this.parseUnary() };
    }
    if (c === "!") {
      this.i++;
      return { t: "un", op: "not", e: this.parseUnary() };
    }
    if (c === ",") {
      this.i++;
      return { t: "arrlit", items: [this.parseUnary()] };
    }
    return this.parsePostfix(this.parsePrimary());
  }

  parseMemberName(): N | string {
    const c = this.ch();
    if (c === "$") return this.parseVariable();
    if (c === "(") return this.parsePrimary();
    if (isSQ(c) || isDQ(c)) return this.parsePrimary();
    const m = /^[A-Za-z_][\w]*/.exec(this.s.slice(this.i));
    if (!m) this.err(`Unexpected token '${c ?? "end of input"}' after '.'`);
    this.i += m[0].length;
    return m[0];
  }

  parseCallArgs(): N[] {
    this.i++; // (
    const args: N[] = [];
    const sn = this.nl, sc = this.noComma;
    this.nl = 1;
    this.noComma = 1;
    this.ws();
    while (this.ch() !== ")") {
      if (this.eof()) this.err("Missing ')' in method call.");
      args.push(this.parseTernary());
      this.ws();
      if (this.ch() === ",") {
        this.i++;
        this.ws();
      } else if (this.ch() !== ")") this.err(`Unexpected token '${this.ch()}' in method call.`);
    }
    this.i++;
    this.nl = sn;
    this.noComma = sc;
    return args;
  }

  parsePostfix(e: N): N {
    for (;;) {
      const c = this.ch();
      if (c === "." && this.ch(1) !== ".") {
        this.i++;
        const name = this.parseMemberName();
        if (this.ch() === "(") e = { t: "mcall", obj: e, name, args: this.parseCallArgs(), isStatic: false };
        else e = { t: "member", obj: e, name, isStatic: false };
      } else if (c === ":" && this.ch(1) === ":") {
        this.i += 2;
        const name = this.parseMemberName();
        if (this.ch() === "(") e = { t: "mcall", obj: e, name, args: this.parseCallArgs(), isStatic: true };
        else e = { t: "member", obj: e, name, isStatic: true };
      } else if (c === "[") {
        this.i++;
        const sn = this.nl, sc = this.noComma;
        this.nl = 1;
        this.noComma = 0;
        this.ws();
        const idx = this.parseExpression();
        this.ws();
        if (this.ch() !== "]") this.err("Missing ']' in index expression.");
        this.i++;
        this.nl = sn;
        this.noComma = sc;
        e = { t: "index", obj: e, idx };
      } else if ((c === "+" && this.ch(1) === "+") || (c === "-" && this.ch(1) === "-")) {
        if (!(e.t === "var" || e.t === "member" || e.t === "index")) return e;
        this.i += 2;
        e = { t: "un", op: c === "+" ? "post++" : "post--", e };
      } else return e;
    }
  }

  parseVariable(): N {
    this.i++; // $
    const c = this.ch();
    if (c === "{") {
      const e = this.s.indexOf("}", this.i);
      if (e < 0) this.err("Missing '}' in variable name.");
      let name = this.s.slice(this.i + 1, e);
      this.i = e + 1;
      let scope: string | undefined;
      const m = /^(\w+):(.+)$/.exec(name);
      if (m && SCOPES.has(m[1].toLowerCase())) { scope = m[1].toLowerCase(); name = m[2]; }
      return { t: "var", name, scope };
    }
    if (c === "?" || c === "$" || c === "^") {
      this.i++;
      return { t: "var", name: c };
    }
    const m = /^\w+/.exec(this.s.slice(this.i));
    if (!m) this.err("Variable reference is not valid. '$' was not followed by a valid variable name character.");
    this.i += m[0].length;
    let name = m[0];
    let scope: string | undefined;
    if (this.ch() === ":" && this.ch(1) !== ":" && SCOPES.has(name.toLowerCase())) {
      const m2 = /^:([\w.\-]+)/.exec(this.s.slice(this.i));
      if (m2) {
        scope = name.toLowerCase();
        name = m2[1];
        this.i += m2[0].length;
      }
    }
    return { t: "var", name, scope };
  }

  parsePrimary(): N {
    const c = this.ch();
    if (c === undefined) this.err("Unexpected end of input.");
    if (c === "$") {
      if (this.ch(1) === "(") {
        this.i += 2;
        const sn = this.nl, sc = this.noComma;
        this.nl = 0;
        this.noComma = 0;
        const stmts = this.parseStatements(")");
        if (this.ch() !== ")") this.err("Missing ')' in subexpression.");
        this.i++;
        this.nl = sn;
        this.noComma = sc;
        return { t: "sub", stmts };
      }
      return this.parseVariable();
    }
    if (c === "(") {
      this.i++;
      const e = this.inParens(() => {
        this.ws();
        const st = this.parseStatement();
        this.ws();
        return st;
      });
      if (this.ch() !== ")") this.err(`Missing ')' in expression, found '${this.ch() ?? "end of input"}'.`);
      this.i++;
      return { t: "paren", e };
    }
    if (c === "@") {
      const n = this.ch(1);
      if (n === "(") {
        this.i += 2;
        const sn = this.nl, sc = this.noComma;
        this.nl = 0;
        this.noComma = 0;
        const stmts = this.parseStatements(")");
        if (this.ch() !== ")") this.err("Missing ')' in array expression.");
        this.i++;
        this.nl = sn;
        this.noComma = sc;
        return { t: "arr", stmts };
      }
      if (n === "{") return this.parseHash();
      if (n === '"' || n === "'") return this.parseHere();
      if (/[A-Za-z_]/.test(n ?? "")) {
        this.i++;
        const m = /^\w+/.exec(this.s.slice(this.i))!;
        this.i += m[0].length;
        return { t: "splat", name: m[0] };
      }
      this.err("Unexpected token '@' in expression or statement.");
    }
    if (c === "{") return this.parseScriptBlock();
    if (isDQ(c)) {
      const e = this.scanDQ(this.i);
      const raw = this.s.slice(this.i + 1, e - 1);
      this.i = e;
      return this.interpolate(raw, false);
    }
    if (isSQ(c)) {
      let j = this.i + 1;
      let out = "";
      for (;;) {
        if (j >= this.s.length) this.err("The string is missing the terminator: '.", this.i);
        if (isSQ(this.s[j])) {
          if (isSQ(this.s[j + 1])) { out += "'"; j += 2; continue; }
          break;
        }
        out += this.s[j++];
      }
      this.i = j + 1;
      return { t: "str", v: out };
    }
    if (/\d/.test(c) || (c === "." && /\d/.test(this.ch(1) ?? ""))) {
      const m = /^(0x[0-9a-f]+|(?:\d+(?:\.\d+)?|\.\d+)(?:e[+-]?\d+)?)([ld])?(kb|mb|gb|tb|pb)?/i.exec(this.s.slice(this.i))!;
      this.i += m[0].length;
      return { t: "num", v: this.numValue(m[0]) };
    }
    if (c === "[") {
      const raw = this.readBracket();
      const name = raw.slice(1, -1).replace(/\s+/g, "");
      if (this.ch() === ":" && this.ch(1) === ":") return { t: "type", name };
      const save = this.i;
      this.ws(false);
      const n = this.ch();
      if (n !== undefined && (/[$"'(@\[\d“”‘’]/.test(n) || (n === "-" && /[\d$(.]/.test(this.ch(1) ?? "")) || (n === "!" ))) {
        return { t: "cast", type: name, e: this.parseUnary() };
      }
      this.i = save;
      return { t: "type", name };
    }
    this.err(`Unexpected token '${this.s.slice(this.i).split(/\s/)[0]}' in expression or statement.`);
  }

  parseHash(): N {
    this.i += 2;
    const sn = this.nl, sc = this.noComma;
    this.nl = 0;
    this.noComma = 0;
    const pairs: [N, N][] = [];
    for (;;) {
      this.skipSep();
      if (this.ch() === "}") { this.i++; break; }
      if (this.eof()) this.err("Missing '}' in hash literal.");
      let key: N;
      const c = this.ch();
      if (isSQ(c) || isDQ(c) || c === "$" || c === "(") key = this.parsePrimary();
      else {
        const m = /^[^\s=;}]+/.exec(this.s.slice(this.i));
        if (!m) this.err("Invalid hash literal key.");
        this.i += m[0].length;
        key = /^\d+$/.test(m[0]) ? { t: "num", v: Number(m[0]) } : { t: "str", v: m[0] };
      }
      this.ws(true);
      if (this.ch() !== "=") this.err("Missing '=' operator after key in hash literal.");
      this.i++;
      this.ws(true);
      const val = this.parseStatement();
      pairs.push([key, val]);
      this.ws(false);
    }
    this.nl = sn;
    this.noComma = sc;
    return { t: "hash", pairs };
  }

  parseHere(): N {
    const q = this.s[this.i + 1];
    this.i += 2;
    while (!this.eof() && this.ch() !== "\n") this.i++;
    this.i++;
    const body = this.s.slice(this.i);
    const m = new RegExp("(^|\\r?\\n)[ \\t]*" + (q === '"' ? '"' : "'") + "@").exec(body);
    if (!m) this.err("The string is missing the terminator.");
    const content = body.slice(0, m.index);
    this.i += m.index + m[0].length;
    if (q === "'") return { t: "str", v: content };
    return this.interpolate(content, true);
  }

  scanDQ(start: number): number {
    let j = start + 1;
    for (;;) {
      if (j >= this.s.length) this.err("The string is missing the terminator: \".", start);
      const c = this.s[j];
      if (c === "`") j += 2;
      else if (isDQ(c)) {
        if (isDQ(this.s[j + 1])) j += 2;
        else return j + 1;
      } else if (c === "$" && this.s[j + 1] === "(") j = this.matchParen(this.s, j + 1) + 1;
      else j++;
    }
  }

  matchParen(s: string, open: number): number {
    let depth = 0;
    for (let j = open; j < s.length; j++) {
      const c = s[j];
      if (c === "(") depth++;
      else if (c === ")") {
        depth--;
        if (depth === 0) return j;
      } else if (isSQ(c)) {
        j++;
        while (j < s.length && !isSQ(s[j])) j++;
      } else if (isDQ(c)) {
        j = this.scanDQin(s, j) - 1;
      }
    }
    this.err("Missing ')' in subexpression.");
  }
  scanDQin(s: string, start: number): number {
    let j = start + 1;
    while (j < s.length) {
      const c = s[j];
      if (c === "`") j += 2;
      else if (isDQ(c)) {
        if (isDQ(s[j + 1])) j += 2;
        else return j + 1;
      } else if (c === "$" && s[j + 1] === "(") j = this.matchParen(s, j + 1) + 1;
      else j++;
    }
    return s.length;
  }

  interpolate(raw: string, here: boolean): N {
    const parts: (string | N)[] = [];
    let buf = "";
    const flush = () => {
      if (buf) parts.push(buf);
      buf = "";
    };
    for (let k = 0; k < raw.length; ) {
      const c = raw[k];
      if (c === "`") {
        const n = raw[k + 1];
        if (n === undefined) { k++; continue; }
        const map: Record<string, string> = { n: "\n", t: "\t", r: "\r", "0": "\0", a: "\x07", b: "\b", f: "\f", v: "\v" };
        buf += map[n] ?? n;
        k += 2;
      } else if (!here && isDQ(c) && isDQ(raw[k + 1])) {
        buf += '"';
        k += 2;
      } else if (c === "$") {
        const n = raw[k + 1];
        if (n === "(") {
          const end = this.matchParen(raw, k + 1);
          const p = new Parser(raw.slice(k + 2, end));
          const stmts = p.parseStatements(null);
          flush();
          parts.push({ t: "sub", stmts });
          k = end + 1;
        } else if (n === "{") {
          const e = raw.indexOf("}", k);
          if (e < 0) { buf += c; k++; continue; }
          let name = raw.slice(k + 2, e);
          let scope: string | undefined;
          const m = /^(\w+):(.+)$/.exec(name);
          if (m && SCOPES.has(m[1].toLowerCase())) { scope = m[1].toLowerCase(); name = m[2]; }
          flush();
          parts.push({ t: "var", name, scope });
          k = e + 1;
        } else if (n !== undefined && /[A-Za-z_]/.test(n)) {
          const m = /^\w+/.exec(raw.slice(k + 1))!;
          let name = m[0];
          let len = m[0].length;
          let scope: string | undefined;
          if (raw[k + 1 + len] === ":" && SCOPES.has(name.toLowerCase())) {
            const m2 = /^:([\w]+)/.exec(raw.slice(k + 1 + len));
            if (m2) { scope = name.toLowerCase(); name = m2[1]; len += m2[0].length; }
          }
          flush();
          parts.push({ t: "var", name, scope });
          k += 1 + len;
        } else if (n === "?" || n === "$" || n === "^" || (n !== undefined && /\d/.test(n))) {
          flush();
          if (/\d/.test(n)) {
            const m = /^\d+/.exec(raw.slice(k + 1))!;
            parts.push({ t: "var", name: m[0] });
            k += 1 + m[0].length;
          } else {
            parts.push({ t: "var", name: n });
            k += 2;
          }
        } else {
          buf += c;
          k++;
        }
      } else {
        buf += c;
        k++;
      }
    }
    flush();
    if (parts.length === 0) return { t: "str", v: "" };
    if (parts.length === 1 && typeof parts[0] === "string") return { t: "str", v: parts[0] };
    return { t: "istr", parts };
  }
}

export function parseScript(src: string): N {
  return new Parser(src.replace(/^\uFEFF/, "")).parseScript();
}
