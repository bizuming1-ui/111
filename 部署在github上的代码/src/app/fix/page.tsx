import fs from "fs";
import path from "path";
import Link from "next/link";
import CopyButton from "@/components/CopyButton";
import DoctorPanel from "@/components/DoctorPanel";
import { REPO } from "@/lib/repo";

export const metadata = { title: "报错原因与修复 · MineKaggle" };

const VERIFIED: [string, string][] = [
  ["Python 原生 · 联网 · 整条链路", "GitHub → SHA-256 清单 → 9 个补丁 (哈希 == 作者验证值) → Rust 补烘焙材质包 (raw SHA-256 吻合) → C 审计 → 执行 mc 核心 → 生成 3.1 MB 游戏页 (Python + C + C++ + Rust + JS + TS 六语言流水线)"],
  ["Pyodide (浏览器同款) · 镜像", "同步 XHR + x-user-defined 字节映射, 7 个请求, 材质包内嵌, 游戏页 2.3 MB, 7/7 检查通过"],
  ["Pyodide · 直连 GitHub (无镜像)", "自动找到「部署在github上的代码/public/repo/」; 仓库缺材质包时优雅降级为 v9 材质"],
  ["故意写错目录", "AUTO_ROOT 通过 GitHub 文件列表 / jsDelivr 数据 API 自动发现真实目录"],
  ["Internet 关闭 + 挂载数据集", "mc 与 v13 层文件都从 /kaggle/input 找到, 带 SHA-256 校验"],
  ["旧版单元 · 无镜像", "原样复现 OSError: cannot obtain mc —— 证明根因就是目录名"],
];

export default function FixPage() {
  const cell = fs.readFileSync(path.join(process.cwd(), "public", "repo", "v13", "kaggle_cell.py"), "utf8");
  return (
    <div className="mx-auto max-w-5xl space-y-8 px-5 py-8">
      <div className="flex items-center justify-between">
        <h1 className="text-2xl font-semibold text-emerald-300">OSError: cannot obtain mc —— 原因与修复</h1>
        <Link href="/" className="rounded-md bg-slate-800 px-3 py-1.5 text-sm hover:bg-slate-700">← 回到模拟器</Link>
      </div>

      <section className="space-y-2 rounded-xl border border-red-900/60 bg-red-950/30 p-4 text-sm leading-6">
        <h2 className="text-base font-semibold text-red-300">根因: 目录名少了一个字</h2>
        <p>
          加载器在 <code className="rounded bg-slate-800 px-1">ROOTS</code> 里写的是 <code className="rounded bg-slate-800 px-1 text-red-300">部署在github的代码/public/repo/</code>,
          而仓库里真实的文件夹是 <code className="rounded bg-slate-800 px-1 text-emerald-300">部署在github上的代码/public/repo/</code> (多一个“上”字)。
          另外两个候选位置 (仓库根目录、<code>public/repo/</code>) 在你的仓库里也不存在, 所以 raw.githubusercontent.com 与三个 jsDelivr 域名对 <code>mc</code> 全部返回 404。
          404 只表示“文件不在那儿”, 加载器不会把它当网络故障打印, 最后只剩一句没有细节的 <code>cannot obtain mc</code>。
        </p>
        <p>游戏核心 <code>mc</code> 一个字节都没动 (SHA-256 仍是 765b129b…), v12 / v13 的补丁、JS 内核、材质包算法也都没动 —— 所以原有功能不会被破坏。</p>
      </section>

      <section className="space-y-2 text-sm leading-6">
        <h2 className="text-base font-semibold text-slate-100">这次修复改了什么 (v13 → v13.1, 更深而不是更大)</h2>
        <ul className="list-disc space-y-1 pl-5 text-slate-300">
          <li><b>目录名更正</b>, 并保留对仓库根目录 / <code>public/repo/</code> 的兼容。</li>
          <li><b>AUTO_ROOT 自动发现</b>: 已知目录都不对时, 向 GitHub 树 API (被屏蔽时用 jsDelivr 数据 API) 要真实文件列表, 找出 <code>mc</code> 与 <code>v13/manifest.json</code> 同级的目录。以后改文件夹名也不会再崩。</li>
          <li><b>Kaggle Input 全面支持</b>: 以前只认裸文件 <code>mc</code>; 现在挂载包含整个仓库目录的数据集, 核心和 v12 / v13 层文件都能从 <code>/kaggle/input</code> 找到 (有哈希就校验), 关掉 Internet 也能跑。</li>
          <li><b>失败时说人话</b>: 逐主机汇总 (例如 <code>raw.githubusercontent.com: 404 x3</code>) 并判断是“没开 Internet”还是“文件不在已知目录”。</li>
          <li><b>材质包自愈</b>: 你的仓库漏传了 <code>v12/packs/aurora.mkp</code> (清单里有, 仓库里没有) —— 机器上有 rustc + node 时由 <code>aurora.rs</code> 现场烘焙, 仅当 raw SHA-256 与公布值一致才采用; 否则回落 v9 材质, 游戏照常运行。</li>
          <li><b>PERF 开关</b> 与 <code>apply_patches(groups)</code> 补回 (README 与 <code>build_manifest.py</code> 一直在引用它们, 但 Kaggle 版单元里缺失)。</li>
        </ul>
      </section>

      <section className="space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-base font-semibold">修复版 Kaggle 单元 (整段复制到 Kaggle 的一个代码单元里)</h2>
          <CopyButton text={cell} label="复制整段代码" />
          <a href="/repo/v13/kaggle_cell.py" download="kaggle_cell_v13.1.py" className="rounded-md bg-slate-700 px-3 py-1.5 text-sm hover:bg-slate-600">下载 .py</a>
          <Link href="/" className="rounded-md bg-sky-500 px-3 py-1.5 text-sm font-medium text-slate-950 hover:bg-sky-400">在模拟器里运行它</Link>
        </div>
        <pre className="max-h-72 overflow-auto rounded-xl border border-slate-800 bg-slate-900 p-3 text-[11px] leading-4 text-slate-300">{cell}</pre>
      </section>

      <section className="space-y-3">
        <h2 className="text-base font-semibold">仓库体检</h2>
        <p className="text-sm text-slate-400">读取 GitHub 上的文件列表, 对照 v13 清单检查每个文件是否存在、大小是否正确。</p>
        <DoctorPanel defaultRepo={REPO} />
      </section>

      <section className="space-y-2 text-sm leading-6">
        <h2 className="text-base font-semibold">补传缺失文件 (可选, 但能恢复 Aurora HD 材质)</h2>
        <p className="text-slate-300">
          下载上传包, 解压后把里面的 <code>部署在github上的代码</code> 文件夹拖进仓库根目录即可 (目录结构与现有仓库完全一致, 只会补上缺的
          <code> v12/packs/aurora.mkp</code> 与 <code>v13/native/light_fixture.bin</code>, 并更新 <code>v13/kaggle_cell.py</code>)。
          两个二进制文件都是用仓库自带的 Rust / JS / C 源码重新生成的, SHA-256 与清单逐位一致。
        </p>
        <div className="flex gap-2">
          <a href="/api/repo-zip" className="rounded-md bg-emerald-500 px-3 py-1.5 font-medium text-slate-950 hover:bg-emerald-400">下载上传包 (嵌套目录)</a>
          <a href="/api/repo-zip?layout=flat" className="rounded-md bg-slate-700 px-3 py-1.5 hover:bg-slate-600">平铺版 (文件放仓库根目录时用)</a>
        </div>
      </section>

      <section className="space-y-2 text-sm">
        <h2 className="text-base font-semibold">已经跑过的验证</h2>
        <div className="overflow-hidden rounded-xl border border-slate-800">
          {VERIFIED.map(([a, b]) => (
            <div key={a} className="grid gap-2 border-b border-slate-800 p-2 last:border-0 sm:grid-cols-[220px_1fr]">
              <div className="font-medium text-emerald-300">✔ {a}</div>
              <div className="text-slate-300">{b}</div>
            </div>
          ))}
        </div>
        <p className="text-xs text-slate-500">可重复: <code>node tools/sim-e2e.mjs</code> (真 Pyodide) · <code>python3 tools/test_cell.py full|discover|offline|nonet</code> (原生)</p>
      </section>
    </div>
  );
}
