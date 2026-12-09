import Simulator from "@/components/Simulator";

const CHANGES = [
  ["Lumen 画面", "在原有后期着色器里加入一个 V17 变体：双边局部对比(12 点黄金角采样、亮度比域、保色相、无光晕)、自然饱和、电影肩部 + 暖色辉光 + 冷暗/暖亮分色。Low / Medium / High 也能用，不再只有 4K / 8K。"],
  ["F8 实时 A/B", "游戏里按 F8 在 Lumen 与 v16 画面之间即时切换，选择保存在 localStorage。F9 摄影模式保持可用（分块渲染时只做逐像素步骤，不会出现拼缝）。"],
  ["构建期着色器证明", "Kaggle 里加载器会联网下载 Khronos glslangValidator，把最终后期着色器按 GLSL ES 1.00（WebGL1 实际运行的标准）编译检查，通过才发布；之后页面里还有显卡编译检查和自动回退到 v16 两道保险。"],
  ["install_tool / install_deb / pip_ensure", "三个通用函数：在 Kaggle 会话里下载并安装任意程序（压缩包、符号链接、哈希校验、冒烟测试、缓存），无需 root。"],
  ["不破坏原功能", "v11 核心 `mc` 以及 v12–v16 各层一字未改：世界、存档、操作、联机、配方、手感完全相同。每个补丁都是“恰好出现一次”的锚点，不匹配就丢弃整层，绝不强行打补丁。"],
];

const STEPS = [
  "在本页左侧选择「v17 Lumen」(已自动载入) 或点「清空并粘贴」贴入你自己的完整 Kaggle 代码，然后点「▶ 运行」。",
  "首次运行会从 CDN 下载 Pyodide (约 10 MB)。浏览器里没有 gcc / rustc / node，加载器会自动改用逐字节一致的 JS 孪生实现，生成的是同一个世界。",
  "运行结束后「游戏」标签会直接打开 minekaggle_*.html，可全屏或下载；在游戏里点击画面捕获鼠标，按 F8 对比新旧画面。",
  "在真正的 Kaggle 里：新建 Notebook，把 v17 单元格整段粘贴到一个代码格并 Run。要有网络（Settings → Internet On）才能流式获取仓库与下载工具。",
];

export default function HomePage() {
  return (
    <main className="mx-auto max-w-[1500px] px-4 py-6">
      <header className="mb-5 flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-2xl font-extrabold tracking-tight">
            MineKaggle <span className="text-emerald-400">v17 Lumen</span> · 浏览器 Kaggle 模拟器
          </h1>
          <p className="mt-1 text-sm text-zinc-400">更深，而不是更大：同一个世界、同样的存档与操作，只把画面做得更好。</p>
        </div>
        <div className="flex gap-2 text-sm">
          <a href="/kaggle/kaggle_cell_v17.py" download className="rounded-lg border border-emerald-500/60 px-3 py-1.5 text-emerald-300 hover:bg-emerald-500/10">
            下载 v17 单元格 (.py)
          </a>
          <a href="/kaggle/kaggle_cell_v16.py" download className="rounded-lg border border-zinc-700 px-3 py-1.5 text-zinc-300 hover:bg-zinc-800">
            v16 原版
          </a>
        </div>
      </header>

      <Simulator />

      <div className="mt-6 grid gap-4 lg:grid-cols-2">
        <section className="rounded-xl border border-zinc-800 bg-zinc-900/70 p-5">
          <h2 className="mb-3 text-lg font-bold">v17 做了什么</h2>
          <ul className="space-y-3 text-sm text-zinc-300">
            {CHANGES.map(([t, d]) => (
              <li key={t}>
                <b className="text-emerald-300">{t}</b>：{d}
              </li>
            ))}
          </ul>
          <p className="mt-4 rounded-lg bg-zinc-950 p-3 text-xs leading-5 text-zinc-400">
            关于 v16 的 <code>pulse16</code> 后台负载引擎：它只是占满 CPU / 内存，对游戏没有任何产出，也不符合 Kaggle 对空闲负载的规则，所以 v17 默认不启动它
            (<code>CONFIG17[&quot;ENGINE&quot;] = True</code> 可恢复)。真正有用的多核计算——地形烘焙 (C 4 线程)、Forge 光照图 (C / Rust 双实现逐位一致) ——全部保留。
          </p>
        </section>
        <section className="rounded-xl border border-zinc-800 bg-zinc-900/70 p-5">
          <h2 className="mb-3 text-lg font-bold">如何运行</h2>
          <ol className="list-decimal space-y-3 pl-5 text-sm text-zinc-300">
            {STEPS.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ol>
          <h3 className="mt-5 mb-2 text-sm font-bold text-zinc-200">可调开关 (单元格顶部)</h3>
          <pre className="overflow-auto rounded-lg bg-zinc-950 p-3 text-xs leading-5 text-zinc-300">{`CONFIG17["LOOK"] = False        # 完全回到 v16 画面
CONFIG17["STRENGTH"] = {"clarity": 0.4, "vibrance": 0.2, "aces": 0.1}
CONFIG17["VALIDATE"] = False    # 跳过 glslang 下载
CONFIG17["V16"] = {"PROFILE": "balanced", "GAME": {"magnet": 9}}`}</pre>
        </section>
      </div>
    </main>
  );
}
