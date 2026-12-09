import Link from "next/link";

const pipeline = [
  { lang: "Python", file: "mc (编排)", role: "探测工具链、并行编译、校验、zlib 多核打包、生成 HTML、显示游戏", c: "bg-sky-400/15 text-sky-300" },
  { lang: "C", file: "terrain.c", role: "大陆 / 生物群系 / 洞穴 / 矿物,gcc -O3 + ctypes 多线程烘焙 32×32 区块", c: "bg-amber-400/15 text-amber-300" },
  { lang: "Rust", file: "decor.rs", role: "森林、仙人掌、木屋、废塔、洞穴蠕虫;工作窃取队列吃满所有核心", c: "bg-orange-400/15 text-orange-300" },
  { lang: "C++", file: "relief.cpp", role: "出生点区域的山体阴影浮雕图", c: "bg-fuchsia-400/15 text-fuchsia-300" },
  { lang: "TypeScript", file: "photo.ts", role: "16K 摄影模式切片规划", c: "bg-blue-400/15 text-blue-300" },
  { lang: "JavaScript", file: "game.template.html", role: "约 4500 行:Web Worker 流式区块、WebGL 渲染、联机、合成表", c: "bg-yellow-400/15 text-yellow-200" },
];

const audits = [
  ["地形", "C 烘焙 ≡ JS 孪生生成器,抽样区块逐字节相同 (FNV-1a)"],
  ["噪声", "noise_check.c ≡ 页面 JS 噪声 (node 比对)"],
  ["3-D 物品", "Python ≡ C ≡ JS 三份挤出实现,64 个随机掩码"],
  ["合成表", "4 套独立匹配器 (JS 哈希 / JS 参考 / Python / C) 互相校验 70 条配方"],
  ["无限高度", "World.selfTest():扩展 / 收缩 / 存档往返 / 与 64 层孪生窗口光照相等"],
  ["着色器", "启动时编译测试,驱动拒绝就回退到旧版着色器"],
];

const results: [string, string][] = [
  ["烘焙世界 (seed 20240607, 32×32 区块)", "v12 与 v11 完全一致 (base64 逐字符相同)"],
  ["v12 补丁", "每一处都必须「恰好匹配一次」,否则构建失败;共 27 处精确补丁,全部通过"],
  ["资源包材质", "31 种照片级材质 × 3 档 (192 / 96 / 48 px),共 7.9 MB;SHA-256 + 每图块 FNV-1a"],
  ["抗锯齿", "以 2× 超采样合成 (384² 内容) 后做盒式滤波,裂缝 / 颗粒 / 草叶边缘无锯齿"],
  ["图集准备耗时 (High 档, node 实测)", "程序化合成 865 ms → 载入资源包 217 ms"],
  ["Python ↔ JS 交叉验证", "verify_pack.py 独立解析每个 .mkp,与 JS 烘焙器的哈希逐项一致"],
  ["资源包测试", "12 项:正常、被篡改 1 字节、不同美术、首个源失效、全部不可达、关闭"],
  ["模拟器测试", "在真实 Pyodide 中运行完整 v12 单元格 (≈0.9 s) 与精简单元格,全部通过"],
];

export default function Home() {
  return (
    <main className="mx-auto max-w-6xl space-y-14 px-5 py-10">
      <section>
        <p className="text-sm font-medium text-emerald-300">MineKaggle v11 Apex → v12 Prism</p>
        <h1 className="mt-2 text-4xl font-bold leading-tight text-white md:text-5xl">更深,而不是更大。</h1>
        <p className="mt-4 max-w-3xl text-lg text-slate-300">
          原仓库只有一个 472 KB、6614 行的 Python 单元格。v12 保持世界、存档、操作、联机、合成表、着色器和流水线<b className="text-white">一字不改</b>,
          把照片级材质移到 GitHub、烘焙成抗锯齿资源包,并配上一个能在浏览器里运行完整 Kaggle 代码的模拟器。
        </p>
        <div className="mt-6 flex flex-wrap gap-3">
          <Link href="/simulator" className="rounded-md bg-emerald-500 px-5 py-2.5 font-semibold text-black hover:bg-emerald-400">
            打开浏览器模拟器
          </Link>
          <Link href="/publish" className="rounded-md border border-white/20 px-5 py-2.5 hover:bg-white/10">
            发布到 GitHub
          </Link>
        </div>
      </section>

      <section>
        <h2 className="text-2xl font-semibold text-white">1 · v11 的解剖</h2>
        <p className="mt-2 max-w-3xl text-slate-400">一个单元格里六种语言协作。Python 把 C、Rust、C++、TS 的源码写到磁盘、编译、运行,再把结果压缩进一个 HTML,由 JS 游戏读取。</p>
        <div className="mt-5 grid gap-3 md:grid-cols-2">
          {pipeline.map((p) => (
            <div key={p.lang} className="rounded-lg border border-white/10 bg-white/[0.03] p-4">
              <div className="flex items-center gap-2">
                <span className={`rounded px-2 py-0.5 text-xs font-semibold ${p.c}`}>{p.lang}</span>
                <code className="text-xs text-slate-500">{p.file}</code>
              </div>
              <p className="mt-2 text-sm text-slate-300">{p.role}</p>
            </div>
          ))}
        </div>
        <h3 className="mt-8 text-lg font-semibold text-white">它为什么可靠:孪生实现 + 逐字节校验 + 失败回退</h3>
        <div className="mt-3 overflow-hidden rounded-lg border border-white/10">
          {audits.map(([k, v]) => (
            <div key={k} className="flex gap-4 border-b border-white/5 px-4 py-2.5 text-sm last:border-0">
              <span className="w-20 shrink-0 font-medium text-emerald-300">{k}</span>
              <span className="text-slate-300">{v}</span>
            </div>
          ))}
        </div>
        <p className="mt-3 text-sm text-slate-400">v12 沿用这套哲学:每个新能力都在开关后面,自检失败就静默回到 v11 的行为。</p>
      </section>

      <section>
        <h2 className="text-2xl font-semibold text-white">2 · 我发现的问题,以及 v12 的解法</h2>
        <div className="mt-4 grid gap-4 md:grid-cols-3">
          {[
            ["材质在玩家 CPU 上现算", "每次启动,主线程要逐像素合成 31 种照片级材质 (最高 192² 像素 / 张)。运行时预算有限,做不起超采样;烘焙器离线做 2× 超采样只要 8 秒。", "离线烘焙 → GitHub 资源包"],
            ["资源只能内嵌", "6 种语言的源码和 380 KB 的页面全塞在一个单元格里,不能 diff、不能 CI、不能热更新。", "拆分成 mk/src、mk/web,CI 重编译 C / C++ / Rust 并校验"],
            ["要粘贴 500 KB", "每次都得粘贴整个文件,版本不可追踪。", "30 行精简单元格:下载 → SHA-256 校验 → 缓存 → 运行;离线仍可粘贴完整版"],
          ].map(([t, d, s]) => (
            <div key={t} className="rounded-lg border border-white/10 bg-white/[0.03] p-4">
              <h3 className="font-semibold text-white">{t}</h3>
              <p className="mt-2 text-sm text-slate-400">{d}</p>
              <p className="mt-3 text-sm font-medium text-emerald-300">→ {s}</p>
            </div>
          ))}
        </div>
      </section>

      <section>
        <h2 className="text-2xl font-semibold text-white">3 · 关键设计:由「浏览器」下载资源包</h2>
        <div className="mt-3 max-w-3xl space-y-3 text-slate-300">
          <p>
            游戏运行在<b className="text-white">你的浏览器</b>里,而不是 Kaggle 内核里。所以资源包由页面自己从 GitHub 下载 (jsDelivr → raw.githubusercontent.com):
            即使 Kaggle 内核没开 Internet,只要你的浏览器能访问 GitHub,就能用上高画质。内核有网络时,会把分支钉成提交 SHA,保证清单与资源永远来自同一次提交。
          </p>
          <p>
            安全网:美术哈希必须一致 → 包大小 + SHA-256 → 每个图块 FNV-1a → v9 的「平均色不超过 30/255」检验 → 下载最多等待 3.5 秒,迟到的包会在游戏中热替换图集。
            任何一步失败,该图块 (或整个包) 就回到 v11 的程序化材质。
          </p>
        </div>
      </section>

      <section>
        <h2 className="text-2xl font-semibold text-white">4 · 实测结果</h2>
        <div className="mt-4 overflow-hidden rounded-lg border border-white/10">
          {results.map(([k, v]) => (
            <div key={k} className="grid gap-1 border-b border-white/5 px-4 py-2.5 text-sm last:border-0 md:grid-cols-[18rem_1fr] md:gap-4">
              <span className="font-medium text-slate-200">{k}</span>
              <span className="text-slate-400">{v}</span>
            </div>
          ))}
        </div>
        <h3 className="mt-8 text-lg font-semibold text-white">程序化 (上) vs 超采样烘焙 (下)</h3>
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img src="/github-repo/mk/packs/prism-ssaa/preview_compare.png" alt="procedural vs baked" className="mt-3 w-full rounded-lg border border-white/10 [image-rendering:auto]" />
      </section>

      <section className="rounded-lg border border-amber-400/30 bg-amber-400/5 p-5">
        <h2 className="text-lg font-semibold text-amber-200">需要如实说明的边界</h2>
        <ul className="mt-2 list-disc space-y-1.5 pl-5 text-sm text-slate-300">
          <li>浏览器里没有 gcc / rustc。模拟器中游戏用逐字节等价的 JS 孪生生成器 (v11 就是这样设计的),世界一模一样,只是没有原生烘焙加速。</li>
          <li>资源包必须先推送到你的 GitHub 仓库 (见「发布」页) 才会在 Kaggle 里生效;在此之前页面会静默回退到 v11 材质。模拟器自带本站镜像,可以立即体验。</li>
          <li>我没有在真实 GPU 上目测游戏画面。画质改进通过数值检验 (平均色、哈希、自检) 和对比图来验证;若 Kaggle 的输出 iframe 的 CSP 禁止外联,会自动回退。</li>
          <li>Kaggle 上的 numpy 以外的重型库 (torch、tensorflow 等) 在浏览器 WebAssembly 里不可用;模拟器会明确提示。</li>
        </ul>
      </section>
    </main>
  );
}
