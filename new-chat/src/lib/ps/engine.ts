/* PowerShell 引擎公共入口（在 Worker 中运行） */
import { Interp } from "./interp";
import type { Host } from "./core";

export interface RunResult {
  code: number;
  cwd: string;
}

export class PSEngine {
  ip: Interp;
  constructor(host: Host) {
    this.ip = new Interp(host);
  }
  run(src: string, stdin: string[] = []): RunResult {
    this.ip.stdin = stdin.slice();
    this.ip.history.push(src.split("\n")[0].slice(0, 200));
    const code = this.ip.run(src);
    return { code, cwd: this.ip.vfs.cwd };
  }
  get cwd() {
    return this.ip.vfs.cwd;
  }
}
