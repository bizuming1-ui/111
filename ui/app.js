<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="theme-color" content="#1b1b1d">
  <meta name="color-scheme" content="dark">
  <title>Nimbus</title>
  <link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='g' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop stop-color='%2364d2ff'/%3E%3Cstop offset='.5' stop-color='%230a84ff'/%3E%3Cstop offset='1' stop-color='%23bf5af2'/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width='64' height='64' rx='15' fill='url(%23g)'/%3E%3Cpath d='M22 17l24 16-11 2-5 11z' fill='white'/%3E%3C/svg%3E">
  <link rel="stylesheet" href="app.css">
</head>
<body>
  <div class="window">
    <aside class="sidebar">
      <div class="traffic">
        <button class="light red" data-window="close" title="Quit Nimbus"></button>
        <button class="light yellow" data-window="minimize" title="Minimize"></button>
        <button class="light green" data-window="zoom" title="Zoom"></button>
      </div>
      <div class="brand">
        <div class="logo"><svg viewBox="0 0 24 24"><path d="M7 4.5l12 8-5.6 1.1-2.5 5.6z" fill="currentColor"/></svg></div>
        <div><strong>Nimbus</strong><span>Computer Use</span></div>
      </div>
      <button class="nav primary" id="newTask"><svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>New task</button>
      <button class="nav" id="openLibrary"><svg viewBox="0 0 24 24"><path d="M4 7l8-4 8 4-8 4zM4 12l8 4 8-4M4 17l8 4 8-4"/></svg>Skills &amp; Agents</button>
      <div class="section">Recent</div>
      <div class="history" id="history"></div>
      <button class="nav" id="openSettings"><svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M19.1 4.9L17 7M7 17l-2.1 2.1"/></svg>Settings</button>
    </aside>

    <main class="main">
      <header class="toolbar">
        <div class="title">
          <strong id="title">New task</strong>
          <span class="status" id="status"><i></i><b id="statusText">Ready</b></span>
        </div>
        <select class="agent" id="agent" aria-label="Agent" title="Choose agent"></select>
        <button class="live-toggle" id="liveToggle" type="button" title="Live view (auto during tasks)"><i></i>Live</button>
        <div class="dlg-tools toolbar-tools" data-tools></div>
        <div class="segmented" id="quality" role="radiogroup" aria-label="画面质量">
          <button data-width="1024" title="1024 px 帧：上传最小、响应最快">极速</button>
          <button data-width="1280" title="1280 px 帧（默认）">均衡</button>
          <button data-width="1920" title="1920 px 帧：小字和小图标更清楚">精细</button>
        </div>
      </header>

      <section class="livefeed" id="live" hidden>
        <img id="liveImage" alt="Live screen (click for full screen)">
        <span id="liveInfo">Connecting…</span>
      </section>

      <div class="sense" id="sense" hidden></div>
      <div class="sense" id="modelBar" hidden></div>

      <div class="timeline" id="timeline">
        <div class="hero" id="hero">
          <div class="orb"><span></span><span></span><span></span></div>
          <h1>What should I do on your PC?</h1>
          <p>DeepSeek-V4.1-Flash-1214 · 看着你的桌面操作鼠标键盘 · 打字或开口下任务</p>
          <div class="suggestions">
            <button data-task="Open Notepad and write a four-line poem about autumn; do not save"><b>✍️ Write a poem</b><span>Open Notepad and type</span></button>
            <button data-task="Open Calculator, compute 1284 × 37 and tell me the result"><b>🧮 Calculate</b><span>Use Calculator and read the result</span></button>
            <button data-task="Open Edge, search today's tech news and summarize the top three headlines"><b>🌐 News</b><span>Browse and summarize</span></button>
            <button data-task="Count files and sizes by type in my Downloads folder; read only"><b>📁 Analyze files</b><span>Inspect Downloads</span></button>
          </div>
        </div>
      </div>

      <footer class="composer">
        <div class="box">
          <textarea id="input" rows="1" placeholder="Describe a task…  Enter to send · Shift+Enter for new line"></textarea>
          <button class="mic" id="mic" type="button" title="语音输入（执行中说话即纠偏，说“停”停止）">🎙</button>
          <button class="send" id="send" title="Send">
            <svg class="up" viewBox="0 0 24 24"><path d="M12 19V5M6 11l6-6 6 6"/></svg>
            <svg class="square" viewBox="0 0 24 24"><rect x="7" y="7" width="10" height="10" rx="2"/></svg>
          </button>
        </div>
        <div class="hint"><span id="meter">Hold Esc to stop · move the mouse to take over</span></div>
      </footer>
    </main>
  </div>

  <div class="overlay" id="sheet" hidden>
    <form class="sheet" id="settings">
      <div class="sheet-head"><h2>Settings</h2><div class="dlg-tools" data-tools></div></div>
      <label>DeepSeek API Key（platform.deepseek.com/api_keys，模型 DeepSeek-V4.1-Flash-1214）
        <input type="password" name="apiKey" autocomplete="off" placeholder="sk-…">
        <small id="keyState">Encrypted locally with Windows DPAPI</small>
      </label>
      <label>备用 Key（可选，每行一个；输入 - 清除）
        <textarea name="extraKeys" rows="2" autocomplete="off" spellcheck="false" placeholder="sk-…"></textarea>
      </label>
      <label>接口地址（留空 = api.deepseek.com，也可填网关地址）
        <input name="apiUrl" spellcheck="false" autocomplete="off" placeholder="api.deepseek.com">
      </label>
      <label>网络线路
        <select name="route">
          <option value="auto">自动：实测系统代理与直连，走快的（推荐）</option>
          <option value="direct">直连（绕过系统代理）</option>
          <option value="system">跟随系统代理</option>
        </select>
      </label>
      <label>深度思考（reasoning_effort）
        <select name="thinking">
          <option value="smart">智能（推荐）：首步与出错时超级深度（max），常规步深度（high）</option>
          <option value="max">每一步超级深度思考（max）：最强，每步更慢、费用更高</option>
          <option value="on">每一步深度思考（high），连续出错升 max</option>
          <option value="fast">快速连点：首步 max，常规步轻度（low），出错升档</option>
          <option value="auto">极速：平时不思考，出错时才思考</option>
          <option value="off">关闭</option>
        </select>
      </label>
      <label class="switch">引导模式（只在屏幕上标注，不操作鼠标键盘）<input type="checkbox" name="guide"><i></i></label>
      <label class="switch">截图上用红十字标出上次点击位置（纠偏更准）<input type="checkbox" name="marker" checked><i></i></label>
      <div class="row">
        <label>连点间隔 ms（12–30）<input type="number" name="clickIntervalMs" min="12" max="30" value="18"></label>
        <label>带截图的历史步数<input type="number" name="historyImages" min="1" max="5" value="3"></label>
      </div>
      <div class="row">
        <label>控件列表最多字符（0 = 不发送）<input type="number" name="treeChars" min="0" max="7000" value="3500"></label>
        <label>单步最大输出 Token<input type="number" name="maxTokens" min="256" max="16384" value="8192"></label>
      </div>
      <label class="switch">高清截图（≥1680 px、无色度抽样，看小字更准，稍慢）<input type="checkbox" name="hiRes"><i></i></label>
      <label>模型坐标系
        <select name="coordSpace">
          <option value="norm">0-1000 归一化（推荐）</option>
          <option value="pixel">原图像素 W×H</option>
        </select>
      </label>
      <label class="switch">按原图宽度发送截图（超过约 1300×1300 像素时自动缩小；关闭后按下面的截图宽度）<input type="checkbox" name="originalFrame" checked><i></i></label>
      <label class="switch">本地 OCR 校准落点（控件读不到时，不联网）<input type="checkbox" name="localOcr" checked><i></i></label>
      <div class="row">
        <label>截图宽度（像素）<input type="number" name="frameWidth" min="640" max="2560" value="1280"></label>
        <label>截图画质<input type="number" name="imageQuality" min="50" max="95" value="85"></label>
      </div>
      <div class="row">
        <label>单步最长等待秒数<input type="number" name="turnTimeoutSec" min="10" max="180" value="45"></label>
      </div>
      <label class="switch">截图加坐标刻度（点得更准）<input type="checkbox" name="grid"><i></i></label>
      <label class="switch">一次回复允许多个动作（连续快速点击）<input type="checkbox" name="batch" checked><i></i></label>
      <label class="switch">RIL 紧凑动作程序（边生成边执行，更快更省 Token）<input type="checkbox" name="ril" checked><i></i></label>
      <label class="switch">Smart wait: end waits early when the screen settles<input type="checkbox" name="smartWait" checked><i></i></label>
      <label class="switch">Fast settle: continue as soon as the screen has changed and gone still<input type="checkbox" name="fastSettle" checked><i></i></label>
      <label class="switch">Text sub-tasks（并行处理）<input type="checkbox" name="subagents" checked><i></i></label>
      <label>Approval policy
        <select name="approval">
          <option value="strict">Strict: approve every action</option>
          <option value="smart">Smart: approve sensitive actions (recommended)</option>
          <option value="auto">Auto: only dangerous commands</option>
        </select>
      </label>
      <div class="row">
        <label>Action speed
          <select name="speed">
            <option value="turbo">Turbo (instant, no pulse)</option>
            <option value="fast">Fast</option>
            <option value="balanced">Balanced</option>
            <option value="deliberate">Slow demo</option>
          </select>
        </label>
        <label>Window while running
          <select name="hud">
            <option value="mini">Mini floating window</option>
            <option value="minimize">Minimize</option>
            <option value="keep">Keep</option>
          </select>
        </label>
      </div>
      <div class="row">
        <label>Max steps<input type="number" name="maxSteps" min="5" max="200" value="60"></label>
      </div>
      <label class="switch">Instant local commands ("open notepad", "press ctrl+s")<input type="checkbox" name="instant" checked><i></i></label>
      <label class="switch">Eager execution (act while streaming)<input type="checkbox" name="eager" checked><i></i></label>
      <label class="switch">Save observation journal locally (text only)<input type="checkbox" name="journal" checked><i></i></label>
      <div class="actions">
        <button type="button" class="button" id="closeSettings">Cancel</button>
        <button type="submit" class="button accent">Save</button>
      </div>
    </form>
  </div>

  <div class="overlay" id="library" hidden>
    <div class="sheet wide">
      <div class="sheet-head"><h2>Skills &amp; Agents</h2><div class="dlg-tools" data-tools></div></div>
      <div class="segmented tabs" id="libTabs">
        <button type="button" data-kind="skill" class="on">Skills</button>
        <button type="button" data-kind="agent">Agents</button>
      </div>
      <div class="lib-list" id="libList"></div>
      <label>Install from URL (SKILL.md / AGENT.md or its folder on GitHub)
        <input id="libUrl" placeholder="https://github.com/…/SKILL.md" spellcheck="false">
      </label>
      <label>Or paste content
        <textarea id="libContent" rows="6" spellcheck="false" placeholder="---&#10;name: my-skill&#10;description: when to use it&#10;---&#10;steps…"></textarea>
      </label>
      <small class="note">Third-party content is sent to the model as instructions; preview it first. It cannot relax approvals.</small>
      <div class="actions">
        <button type="button" class="button" id="closeLibrary">Close</button>
        <button type="button" class="button" id="libPreview">Preview URL</button>
        <button type="button" class="button accent" id="libInstall">Install</button>
      </div>
    </div>
  </div>

  <div class="lightbox" id="lightbox" hidden><div class="dlg-tools floating" data-tools></div><img alt="Screenshot"></div>
  <div class="lightbox" id="liveFull" hidden><div class="dlg-tools floating" data-tools></div><img alt="Full-screen live view"></div>
  <div class="overlay log-overlay" id="logSheet" hidden>
    <div class="sheet log" role="dialog" aria-modal="true" aria-labelledby="logTitle">
      <div class="sheet-head"><h2 id="logTitle">Run log</h2><span class="chip" id="logState">Idle</span><div class="dlg-tools" data-tools></div></div>
      <div class="metrics" id="logMetrics"></div>
      <div class="log-scroll">
        <table class="log-steps"><thead><tr><th>Step</th><th>TTFT ms</th><th>First action ms</th><th>Calls</th><th>Tokens in / out</th><th>Model ms</th><th>Finish</th></tr></thead><tbody id="logSteps"></tbody></table>
        <ol class="log-timeline" id="logTimeline"></ol>
      </div>
      <div class="actions">
        <button type="button" class="button" id="closeLog">Close</button>
        <button type="button" class="button" id="exportMd">Export Markdown</button>
        <button type="button" class="button accent" id="exportJson">Export full JSON</button>
      </div>
    </div>
  </div>
  <div class="toast" id="toast" hidden role="status"></div>
  <script src="app.js"></script>
</body>
</html>
