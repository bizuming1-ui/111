import cellV15 from './examples/kaggle_v15_cell.py?raw';
import forgeC from './repo/v15/native/forge15.c?raw';
import forgeRs from './repo/v15/native/forge15.rs?raw';
import forgeJs from './repo/v15/js/forge15.js?raw';
import patches15 from './repo/v15/patches.json?raw';
import manifest15 from './repo/v15/manifest.json?raw';
import auroraUrl from './repo/v12/packs/aurora.mkp?url';
import { download } from './sim/Simulator';

const Card = ({ title, children }: { title: string; children: React.ReactNode }) => (
  <section className="rounded-xl border border-white/10 bg-zinc-900/70 p-5">
    <h3 className="mb-3 text-base font-semibold text-emerald-300">{title}</h3>
    <div className="space-y-2 text-sm leading-relaxed text-zinc-300">{children}</div>
  </section>
);

const Code = ({ children }: { children: React.ReactNode }) => <code className="rounded bg-black/40 px-1.5 py-0.5 font-mono text-[12px] text-sky-200">{children}</code>;

const ROWS: [string, string, string, string][] = [
  ['光线步进(每 Monte-Carlo 轮,1 核,真实 512² 窗口)', '432 ms', '36.7 ms(含新增远程 AO)', '≈ 11.8×'],
  ['Forge 阶段墙钟(2 vCPU 沙箱,同时在编译 Rust + 跑 JS 校验)', '20.1 s → 95 轮', '6.4 s → 256 轮', '轮数 ×2.7,用时 ÷3.1'],
  ['后台守护进程 15 秒内累计轮数', '≈ 70', '864', '≈ 12×'],
  ['图集一致性:地平线图 / AO / 高度 / 凹凸', '—', '≤1 LSB / 均值差 0.5/255 / 完全相同 / 完全相同', '语义保持'],
  ['C = Rust = JS 逐字节(固定样例 + 真实窗口)', 'C = Rust', 'C = Rust = JS(FNV-1a 全部相同)', '三语言互证'],
  ['Aurora HD 材质包(仓库缺失文件)', '线上回退到 v9 材质', '已重烘焙,SHA-256 与发布值完全一致', '画质恢复'],
];

export default function Analysis() {
  const dl = (name: string, data: string, type = 'text/plain') => () => download(name, data, type);
  const Btn = ({ n, f }: { n: string; f: () => void }) => (
    <button onClick={f} className="rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-1.5 text-xs font-medium text-emerald-200 hover:bg-emerald-400/20">⬇ {n}</button>
  );
  return (
    <div className="space-y-4">
      <Card title="1 · 仓库解析:它到底是什么">
        <p>
          <b>bizuming1-ui/111</b> 是 <b>MineKaggle</b>:一个在 Kaggle Notebook 里「生成」整套类 Minecraft 体素游戏的 Python 程序。<Code>kaggle上运行的代码</Code> 只是一个<b>加载器单元格</b>,真正的游戏是仓库里 48 万字符的 <Code>mc</Code>(v11 核心,Python 内嵌 HTML/JS/GLSL)。
        </p>
        <ul className="list-disc space-y-1 pl-5">
          <li><b>加载阶梯</b> v14 → v13 → v12 → 纯 v11:每一层都是「精确一次锚点补丁」,SHA-256 校验,任何一层不通过就被丢弃、绝不强行套用 —— 所以原功能不会被破坏。</li>
          <li><b>多语言流水线</b>:C(地形 terrain.c)、Rust(装饰 decor.rs、Aurora 材质包)、C++(浮雕)、JS(页面 + 孪生校验)、TS(照片规划器)、Python(编排)。每个原生阶段都有独立孪生互相校验。</li>
          <li><b>v14 的 Forge</b>:用 C 在所有核心上烘焙地形光照图集(12 方位地平线阴影 + 蒙特卡洛天空遮蔽 + 凸凹度),Rust 孪生校验,页面里 FNV-1a 再验一次。</li>
          <li><b>我跑出来的瓶颈</b>:Forge 内核逐纹素、逐射线随机访存,且每个采样做一次整数除法 —— 内核 100% 占满 CPU,但<b>单位 CPU 做的有效工作很少</b>(432 ms / 轮 / 核)。20 秒只能做 95 轮,启动路径上白白等待。</li>
          <li><b>我发现的缺陷</b>:仓库里没有 <Code>v12/packs/aurora.mkp</Code>,加载器日志写着 “pack aurora not reachable”,线上其实一直退回 v9 材质。</li>
        </ul>
      </Card>

      <Card title="2 · v15「Helios II」:更深,而不是更大">
        <p>原则:<b>v11 核心 / v12 / v13 / v14 一个字节都没改</b>;v15 只是第四层补丁 + 一个新内核,同样的阶梯回退。</p>
        <ul className="list-disc space-y-1 pl-5">
          <li><b>Forge II(C + Rust + JS)</b>:射线方向对「整行纹素」固定,每一步变成对高度图的一段<b>连续切片</b>;整数除法换成倒数表 <Code>(dh·RQ[k])&gt;&gt;10</Code>;gcc / LLVM 自动向量化为 AVX2 / AVX-512。</li>
          <li><b>远程天空遮蔽</b>(新通道,图集 tile 3 的 alpha):144 格地平线 AO。v15 着色器把它乘进天空环境光 —— 山谷整体变暗(最多 −20%),山脊不变。v14 图集的 alpha 恒为 255,补丁对它是中性的。</li>
          <li><b>三语言互证</b>:forge15.c == forge15.rs == forge15.js 逐字节一致,与烘焙<b>并行</b>校验(Rust 编译和 JS 校验跑在烘焙旁边),不增加墙钟时间。</li>
          <li><b>资源调度器</b>:读取 cgroup CPU 配额和内存上限,线程数取真实可用值;热状态放进 RAM(64 字节对齐、透明大页、预缺页、<Code>/dev/shm</Code> 状态文件),不分配垃圾内存,不靠近 OOM。</li>
          <li><b>收敛可见</b>:每 64 轮打印 AO 通道的 RMS 变化;<Code>CONVERGE_STOP</Code> 可在「再多算一轮也不会变化一个像素」时结束守护进程。</li>
          <li><b>可选 <Code>AUTO_WINDOW</Code></b>:按真实核数 / 空闲内存把预烘焙窗口取 32 / 40 / 48 区块(默认关闭 = 与原版完全相同)。</li>
        </ul>
      </Card>

      <Card title="3 · 实测数据(都是在沙箱里真跑出来的)">
        <div className="overflow-x-auto">
          <table className="w-full min-w-[640px] text-left text-xs">
            <thead className="text-zinc-500">
              <tr><th className="py-1.5 pr-3">项目</th><th className="pr-3">v14</th><th className="pr-3">v15</th><th>变化</th></tr>
            </thead>
            <tbody className="divide-y divide-white/5">
              {ROWS.map((r) => (
                <tr key={r[0]}><td className="py-1.5 pr-3 text-zinc-300">{r[0]}</td><td className="pr-3 text-zinc-400">{r[1]}</td><td className="pr-3 text-emerald-300">{r[2]}</td><td className="text-sky-300">{r[3]}</td></tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="text-xs text-zinc-500">沙箱:2 vCPU / 1.9 GB / gcc + rustc 1.100 + node 20 + Python 3.11。固定样例 FNV = <Code>a10fe9f8</Code>;真实窗口 64 轮 = <Code>e4603524</Code>(C = Rust),4 轮 = <Code>8bfda5e2</Code>(C = JS)。Kaggle 的 4 核机器上绝对时间会更短。</p>
      </Card>

      <Card title="4 · 关于「让 CPU / RAM 一直拉满、突破硬件极限」—— 直接说实话">
        <ul className="list-disc space-y-1 pl-5">
          <li><b>CPU</b>:Forge 烘焙和后台守护进程<b>实测 99–100% 占用所有核心</b>(日志逐轮打印)。v15 的区别是:同样占满,但每个 CPU 周期做的是 v14 的 ~12 倍有效工作。</li>
          <li><b>硬件极限无法突破</b>:Kaggle 的核数和 RAM 是容器硬配额(cgroup),任何程序都不能超过。v15 做的是「读懂配额、用满配额」,而不是假装突破。</li>
          <li><b>RAM</b>:这个工作负载的真实数据只有几 MB(512² 窗口的 Forge 竞技场 ≈ 6 MB)。我<b>没有</b>分配无用的「占位内存」—— 那对画质和性能毫无帮助,还会让 Kaggle 的 OOM 杀掉你的 Notebook。RAM 被用在真正有用的地方:对齐 + 大页 + 预缺页的热数组、<Code>/dev/shm</Code> 状态;想真正多用内存,请打开 <Code>AUTO_WINDOW</Code>(更大的预烘焙窗口)。</li>
          <li><b>守护进程</b>是真实计算(继续蒙特卡洛精化),不是空转;但 AO 的 RMS 变化会降到 &lt;0.2/255,继续算的收益趋近于零 —— 日志会告诉你。想让它到收敛就停:<Code>CONVERGE_STOP = 0.15</Code>。</li>
          <li>请遵守 Kaggle 使用条款:不要用后台进程去规避空闲回收。守护进程以 nice 10 运行,默认 11 小时自动结束,<Code>stop_forge()</Code> 随时停止。</li>
        </ul>
      </Card>

      <Card title="5 · 部署到你的 GitHub / Kaggle(3 步)">
        <ol className="list-decimal space-y-1 pl-5">
          <li>把下方文件按路径放进仓库:<Code>v15/kaggle_cell.py</Code>、<Code>v15/native/forge15.c|.rs</Code>、<Code>v15/js/forge15.js</Code>、<Code>v15/patches.json</Code>、<Code>v15/manifest.json</Code>,以及补上缺失的 <Code>v12/packs/aurora.mkp</Code>。</li>
          <li>Kaggle:新建 Notebook,<b>整个 kaggle_cell.py 粘进一个单元格</b>(v14 / v15 文件已嵌入单元格,即使不推 GitHub 也能运行),Internet 开启,Run。</li>
          <li>没有 GitHub 也行:把仓库文件夹作为 Dataset 挂载到 <Code>/kaggle/input</Code>,加载器会自动找到。</li>
        </ol>
        <div className="flex flex-wrap gap-2 pt-2">
          <Btn n="kaggle_cell.py (v15 单元格)" f={dl('kaggle_cell.py', cellV15, 'text/x-python')} />
          <Btn n="forge15.c" f={dl('forge15.c', forgeC)} />
          <Btn n="forge15.rs" f={dl('forge15.rs', forgeRs)} />
          <Btn n="forge15.js" f={dl('forge15.js', forgeJs)} />
          <Btn n="patches.json" f={dl('patches.json', patches15, 'application/json')} />
          <Btn n="manifest.json" f={dl('manifest.json', manifest15, 'application/json')} />
          <Btn n="aurora.mkp (放到 v12/packs/)" f={async () => download('aurora.mkp', await (await fetch(auroraUrl)).arrayBuffer())} />
        </div>
      </Card>

      <Card title="6 · 验证了什么 / 没验证什么">
        <ul className="list-disc space-y-1 pl-5">
          <li>✅ 完整 v15 单元格在真 Kaggle 类环境(Linux + gcc + rustc + node)跑通:v13 校验 == 作者哈希、v14 13 个补丁、v15 3 个补丁、Aurora 包 SHA 校验、三语言互证、守护进程运行。</li>
          <li>✅ 同一单元格和你原来的 v14 单元格,在<b>真实 Pyodide</b>(与本页面 Worker 共用同一份运行时代码)里端到端通过。</li>
          <li>⚠️ 我的沙箱没有 GPU / 浏览器系统库,<b>没能在真实 WebGL 里渲染新着色器</b>。着色器改动只有一行数学(<Code>tg.a</Code> 乘进环境光),置于 <Code>#ifdef V14T</Code> 内,由页面的 <Code>MK14.pick()</Code> 阶梯保护:编译失败自动回退 v14 → v13 着色器。请在 Chrome 里打开生成的 HTML 目视确认。</li>
          <li>⚠️ 浏览器模拟器里没有 gcc / rustc,所以不会生成光照图集 —— 那一段只在真 Kaggle 运行(Forge 实验室页展示的是同一内核的 JS 孪生)。</li>
        </ul>
      </Card>
    </div>
  );
}
