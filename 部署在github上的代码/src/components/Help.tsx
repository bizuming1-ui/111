import { downloadAurora } from "../sim/runtime";

const code = "rounded bg-white/5 px-1 py-0.5 font-mono text-[12px] text-emerald-200";

function Row(props: { k: string; children: React.ReactNode }) {
  return (
    <tr>
      <td className="whitespace-nowrap py-1.5 pr-4 align-top font-mono text-emerald-200">{props.k}</td>
      <td className="py-1.5 text-slate-300">{props.children}</td>
    </tr>
  );
}

export function Help() {
  return (
    <div className="space-y-6 text-sm leading-relaxed text-slate-300">
      <section>
        <h3 className="mb-1 font-semibold text-emerald-300">在这里运行</h3>
        <p>
          左边已经载入 <b>v16 单元</b>（内含完整 v15，SHA-256 校验）：点「▶ 运行」。想试别的 Kaggle 代码就整段粘贴覆盖；<code className={code}># %%</code> 会拆成多个单元，
          <code className={code}>!pip install</code> 走 micropip，<code className={code}>import numpy / pandas / scipy / sklearn</code> 会自动下载对应的 Pyodide 包。浏览器里没有
          gcc / rustc / 子进程，游戏单元会自动改用位级一致的 JS 孪生实现（地形在页面里生成）。
        </p>
        <p className="mt-2 text-slate-400">
          整个模拟器是<b>单个 html 文件</b>：Worker、仓库镜像（<code className={code}>mc</code> + v12–v16）、Aurora 材质包都内嵌在页面里，唯一需要联网的是从 CDN 下载 Pyodide（约 10 MB，浏览器会缓存）。
        </p>
      </section>

      <section>
        <h3 className="mb-1 font-semibold text-emerald-300">在 Kaggle 上运行</h3>
        <ol className="list-decimal space-y-1 pl-5">
          <li>
            点「复制 v16 单元」（或「下载 .py」），到 Kaggle 新建 Notebook，打开右侧 <b>Internet</b> 开关，粘贴到<b>一个</b>代码单元，Run。必须复制到最后一行 <code className={code}>NS16 = run_v16()</code>。
          </li>
          <li>单元会从你的 GitHub 取 <code className={code}>mc</code> + v12/v13 层（SHA-256 校验）；v14 / v15 / v16 的文件都内嵌在单元里，不需要上传任何东西。</li>
          <li>
            Aurora HD 材质包从未上传到你的 GitHub，所以 v14 一直回退到 v9 材质；v15/v16 会在机器上用 Rust 重新烘焙（约 10–15 秒，按发布的 SHA-256 校验）。想省掉：把{" "}
            <button className="text-emerald-300 underline" onClick={downloadAurora}>
              aurora.mkp (1.4 MB)
            </button>{" "}
            上传到仓库 <code className={code}>部署在github上的代码/public/repo/v12/packs/aurora.mkp</code>——这份文件我已验证：压缩后 SHA-256 与清单里发布的 14f6b04c… 完全一致。
          </li>
          <li>跑完后 <code className={code}>/kaggle/working/minekaggle_v15.html</code> 是独立游戏页（含 v16 补丁），下载后用 Chrome / Edge 打开，帧率最高、用本机显卡。</li>
        </ol>
      </section>

      <section>
        <h3 className="mb-1 font-semibold text-emerald-300">v16 Vanguard 改了什么（深度，不是更大）</h3>
        <table className="w-full text-left text-xs">
          <tbody className="divide-y divide-white/5">
            <Row k="长按 Q">
              原版在 <code className={code}>keydown</code> 里直接丢弃所有按键重复（<code className={code}>if (e.repeat …) return</code>），所以长按没有任何效果。v16：第一下仍是原版（丢 1 个）；继续按住 0.28 秒后速率从 8 个/秒线性加速到 40 个/秒（上限可调），同一阵爆发合并成<b>一个</b>掉落实体；
              <b> Ctrl+Q</b> 丢整组。
            </Row>
            <Row k="拾取">
              原版：拾取半径 0.95 格、吸附半径 ≈1.6 格、吸附力只是 18 格/秒² 的加速度、新掉落物 0.5 秒后才能捡。v16：拾取 1.75 格、磁吸 7.5 格、缓动拉力最高 34 格/秒、延迟 0.12 秒。
              磁吸只拉得下的东西（背包满了不会来回抖动），也不会把你刚丢出去的东西吸回来（你走开 2.5 格之后才恢复）。
            </Row>
            <Row k="掉落物预算">原版超过 250 个会静默删除最老的掉落物（物品凭空消失）。v16：相同物品聚在一起会合并（不丢任何东西），上限 640；只绘制最近的 140 个。</Row>
            <Row k="画质">「高」档获得余量：超采样上限 1.5→1.75、阴影贴图 2048→3072、各向异性 8→16、倒角更强。帧时间调节器仍按 分辨率→POM→光线→泛光 的顺序先降，弱显卡不会更差。<code className={code}>QUALITY=False</code> 恢复 v15 外观。</Row>
            <Row k="吞吐引擎">
              游戏显示之后，C 写的 <code className={code}>pulse16</code>（pthread + 自动向量化 FMA / STREAM-triad）在每个核心上填满<b>空闲</b>算力到 CPU_TARGET，并常驻一块真正被写入的工作集（RAM_FRACTION × 容器内存），内存紧张时立刻收缩（不会 OOM）。没有 gcc 时回退到 NumPy / BLAS。
              它是「负载」而不是游戏产出；<code className={code}>PROFILE="light"</code> 或 <code className={code}>ENGINE=False</code> 关闭。
            </Row>
          </tbody>
        </table>
      </section>

      <section>
        <h3 className="mb-1 font-semibold text-emerald-300">CPU / 内存怎么控制（CONFIG16，改单元顶部的字典）</h3>
        <table className="w-full text-left text-xs">
          <tbody className="divide-y divide-white/5">
            <Row k="PROFILE">light：6 秒烘焙、无后台负载 · balanced：85% CPU + 30% 内存 · <b>max（默认）</b>：97% CPU + 60% 内存，Forge 4000 轮 / 40 秒，Forge 守护进程 CPU_TARGET 1.0</Row>
            <Row k="CPU_TARGET / RAM_FRACTION">覆盖档位的数值；RAM_MAX_GB（默认 24）是硬上限，RAM_FLOOR_GB（默认 3）是「空闲内存低于它就立刻归还」的底线</Row>
            <Row k="GAME">页面侧参数，例如 {"{"}"magnet": 9, "grab": 2.0, "qMax": 60, "drawMax": 200{"}"}</Row>
            <Row k="V15 / V11">转发给 v15 加载器的 CONFIG14（REPO、REF、FORGE_SECONDS……）/ v11 核心的 CONFIG（SEED、ROOM、PLAYER_NAME……）</Row>
            <Row k="telemetry16()">任意单元里调用：实测 CPU %、内存、Forge 守护进程、吞吐引擎状态；<code className={code}>pulse_status()</code> · <code className={code}>stop_pulse()</code> · <code className={code}>stop_forge()</code></Row>
          </tbody>
        </table>
        <p className="mt-2 text-xs text-slate-400">
          诚实说明：负载只会占用「空闲」算力（SCHED_IDLE + nice 19），你自己的 Notebook 计算、游戏构建和 Forge 永远优先；Kaggle 的硬件上限（核数、内存、会话时长）任何代码都改不了，请遵守 Kaggle 的使用条款。
        </p>
      </section>

      <section>
        <h3 className="mb-1 font-semibold text-emerald-300">语言分工</h3>
        <p className="text-xs text-slate-400">
          Python（加载器、补丁引擎、治理器回退）· C（pulse16、forge15、地形）· Rust（Forge 审计孪生、Aurora 材质烘焙）· JavaScript / GLSL（页面内玩法与着色器、forge15.mjs）· TypeScript / React（本模拟器）· NumPy / BLAS（无 gcc 时的负载）。
          没有用到的语言（Numba / Cython / polars）我没有硬塞进去——它们在这个流水线里找不到真实的工作可做。
        </p>
      </section>
    </div>
  );
}
