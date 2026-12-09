/** plain-language help for the errors people actually meet when a Kaggle cell runs in the browser simulator */
export function diagnose(err: string, mirrorOn: boolean): string[] {
  const tips: string[] = [];
  if (/cannot obtain mc|no mirror reachable/.test(err)) {
    tips.push(
      mirrorOn
        ? "加载器没有找到核心文件 mc。本站镜像 (/repo/) 已在最前面却仍失败, 多半是浏览器拦截了同源请求: 刷新页面后重试。"
        : "加载器没有找到核心文件 mc。请勾选「本站镜像优先」再运行; 旧版单元里的 GitHub 目录名少了“上”字 (部署在github的代码 ≠ 部署在github上的代码), 所以所有网址都是 404 —— 请点「载入修复版加载器」。",
    );
  }
  if (/SyntaxError/.test(err)) tips.push("粘贴的代码有语法错误: 请确认复制的是完整单元 (从第一行 # -*- coding 到最后一行), 并且引号没有被聊天软件替换成弯引号。");
  if (/No module named '(numpy|pandas|scipy|sklearn|torch|tensorflow|cv2|matplotlib)/.test(err)) {
    tips.push("该库不在浏览器版 Python 里。模拟器适合运行纯 Python / 标准库的 Kaggle 单元 (例如 MineKaggle); 数据科学库请在真实的 Kaggle 里运行。");
  }
  if (/MemoryError|out of memory|Aborted\(\)/i.test(err)) tips.push("浏览器内存不足: 关闭其它标签页后重试, 或在代码里调小 BAKE_CHUNKS。");
  if (/Worker 错误|module worker/.test(err)) tips.push("浏览器不支持 module Web Worker: 请使用最新版 Chrome / Edge / Firefox / Safari。");
  return tips;
}
