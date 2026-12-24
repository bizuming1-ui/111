(() => {
  'use strict';
  const $ = (s) => document.querySelector(s);
  const timeline = $('#timeline');
  const hero = $('#hero');
  const input = $('#input');
  const send = $('#send');

  // 令牌放在 URL 片段中，不会发送到任何服务器
  let token = '';
  try {
    token = new URLSearchParams(location.hash.slice(1)).get('t') || sessionStorage.getItem('nimbus-token') || '';
    if (token) sessionStorage.setItem('nimbus-token', token);
    if (location.hash) history.replaceState(null, '', location.pathname);
  } catch { /* 模拟器沙箱中不可用 */ }

  async function realApi(path, body) {
    const res = await fetch(path, {
      method: body ? 'POST' : 'GET',
      headers: { 'X-Nimbus-Token': token, 'Content-Type': 'application/json' },
      body: body ? JSON.stringify(body) : undefined,
    });
    const data = await res.json();
    if (!res.ok) throw new Error(data.error || res.statusText);
    return data;
  }
  const api = window.NIMBUS_MOCK || realApi;

  let cursor = 0;
  let running = false;
  let thinking = null;
  let answer = null;
  const steps = new Map();
  let offline = 0;

  const icons = {
    click: '<path d="M8 4l11 7-5 1.2L11.5 17z"/>',
    type_text: '<path d="M5 6h14M12 6v12M9 18h6"/>',
    press_keys: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M12 10h.01M17 10h.01M8 14h8"/>',
    scroll: '<path d="M12 4v16M8 8l4-4 4 4M8 16l4 4 4-4"/>',
    open_app: '<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M10 14l5-5M10 9h5v5"/>',
    run_powershell: '<path d="M5 7l5 5-5 5M13 17h6"/>',
    default: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2"/>',
  };

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function toast(text) {
    const t = $('#toast');
    t.textContent = text;
    t.hidden = false;
    clearTimeout(toast.timer);
    toast.timer = setTimeout(() => { t.hidden = true; }, 3200);
  }

  // 用户停留在底部时自动跟随；向上翻阅时不打扰
  let pinned = true;
  const follow = () => { if (pinned) timeline.scrollTop = timeline.scrollHeight; };
  timeline.addEventListener('scroll', () => {
    pinned = timeline.scrollHeight - timeline.scrollTop - timeline.clientHeight < 80;
  });

  function append(node) {
    hero.hidden = true;
    node.classList.add('entry');
    timeline.appendChild(node);
  }

  function endStream() {
    if (thinking) {
      thinking.box.classList.remove('live');
      thinking.summary.textContent = '思考过程';
      thinking.box.open = false;
    }
    thinking = null;
    answer = null;
  }

  function setStatus(text, kind = '') {
    $('#statusText').textContent = text;
    $('#status').className = 'status ' + kind;
  }

  function setRunning(value) {
    running = value;
    send.classList.toggle('stop', value);
    send.title = value ? '停止' : '发送';
    send.disabled = !value && !input.value.trim();
    // 历史记录在 running 变为 false 前才写盘，这里再刷新一次避免漏掉刚完成的任务
    if (!value) { endStream(); setStatus('就绪'); loadHistory(); }
  }

  function card(e, isQuestion) {
    const box = el('div', 'card');
    box.id = 'req-' + e.id;
    box.append(el('h3', '', isQuestion ? 'Nimbus 想问你' : '需要你的确认 · ' + e.title), el('p', '', e.text));
    const field = el('input');
    field.placeholder = isQuestion ? '输入回答…' : '可选：告诉它换个做法…';
    const actions = el('div', 'actions');
    const reply = (approved) => api('/api/reply', { id: e.id, approved, text: field.value }).catch((err) => toast(err.message));
    const no = el('button', 'button', isQuestion ? '跳过' : '拒绝');
    const yes = el('button', 'button accent', isQuestion ? '回答' : '允许');
    no.onclick = () => reply(false);
    yes.onclick = () => reply(true);
    field.onkeydown = (ev) => { if (ev.key === 'Enter' && !ev.isComposing) reply(true); };
    actions.append(no, yes);
    box.append(field, actions);
    return box;
  }

  function result(kind, text, meta) {
    const box = el('div', 'result ' + kind);
    const body = el('div');
    body.append(el('p', '', text || '完成'));
    if (meta) body.append(el('small', '', meta));
    box.append(el('span', '', kind === 'error' ? '⚠️' : kind === 'bad' ? '◐' : '✅'), body);
    return box;
  }

  const handlers = {
    user(e) {
      endStream();
      const row = el('div', 'user');
      row.append(el('div', '', e.text));
      append(row);
      $('#title').textContent = e.text;
    },
    status(e) { endStream(); setStatus(e.text, 'busy'); },
    thinking(e) {
      if (!thinking) {
        const box = el('details', 'thinking live');
        box.open = true;
        const summary = el('summary', '', '正在思考');
        const body = el('div');
        box.append(summary, body);
        append(box);
        thinking = { box, summary, body };
      }
      thinking.body.append(e.text);
      thinking.body.scrollTop = thinking.body.scrollHeight;
    },
    text(e) {
      if (!answer) {
        if (thinking) { const keep = thinking; endStream(); keep.box.open = false; }
        answer = el('div', 'answer');
        append(answer);
      }
      answer.append(e.text);
    },
    tool_pending() { setStatus('正在准备动作', 'busy'); },
    tool(e) {
      endStream();
      setStatus(e.label, 'busy');
      const row = el('div', 'step');
      const icon = el('div', 'icon');
      icon.innerHTML = '<svg viewBox="0 0 24 24">' + (icons[e.name] || icons.default) + '</svg>';
      const label = el('div', 'label', e.label);
      const state = el('div', 'state', '···');
      row.append(icon, label, state);
      steps.set(e.callId, { row, label, state });
      append(row);
    },
    tool_result(e) {
      const step = steps.get(e.callId);
      if (!step) { if (!e.ok) append(result('bad', e.output)); return; }
      step.row.classList.add(e.ok ? 'ok' : 'fail');
      step.state.textContent = e.ok ? '✓' : '✕';
      if (e.output) step.label.append(el('pre', '', e.output));
    },
    screenshot(e) {
      const img = el('img', 'shot');
      img.src = e.image.startsWith('data:') ? e.image : 'data:image/jpeg;base64,' + e.image;
      img.alt = '屏幕截图';
      img.onclick = () => { $('#lightbox img').src = img.src; $('#lightbox').hidden = false; };
      img.onload = follow;
      append(img);
    },
    confirm(e) { endStream(); pinned = true; append(card(e, false)); setStatus('等待你的确认', 'warn'); },
    question(e) { endStream(); pinned = true; append(card(e, true)); setStatus('等待你的回答', 'warn'); },
    replied(e) {
      const box = document.getElementById('req-' + e.id);
      if (!box) return;
      box.classList.add('resolved');
      box.querySelector('input').remove();
      box.querySelector('.actions').textContent = (e.approved ? '已允许' : '已拒绝') + (e.text ? '：' + e.text : '');
      setStatus('继续执行', 'busy');
    },
    usage(e) { $('#meter').textContent = `第 ${e.step} 步 · ${e.seconds} 秒 · ${e.total.toLocaleString()} tokens`; },
    done(e) {
      endStream();
      append(result(e.success ? '' : 'bad', e.summary, `用时 ${e.seconds} 秒 · ${Number(e.tokens).toLocaleString()} tokens`));
      loadHistory();
    },
    error(e) { endStream(); append(result('error', e.text)); },
  };

  async function poll() {
    let delay = running ? 90 : 700;
    try {
      const since = cursor;
      const data = await api('/api/events?since=' + since);
      if (since === cursor) {
        for (const e of data.events) {
          cursor = e.seq;
          handlers[e.type]?.(e);
        }
        if (data.events.length) follow();
        if (data.running !== running) setRunning(data.running);
      }
      offline = 0;
    } catch (err) {
      if (++offline === 5) setStatus('与本地服务断开连接', 'warn');
      delay = 900;
    }
    setTimeout(poll, delay);
  }

  async function submit(text) {
    const task = (text ?? input.value).trim();
    if (!task || running) return;
    try {
      pinned = true;
      await api('/api/task', { task });
      input.value = '';
      resize();
      setRunning(true);
      setStatus('启动中', 'busy');
    } catch (err) {
      toast(err.message);
      if (err.message.includes('API Key')) openSettings();
    }
  }

  async function loadHistory() {
    try {
      const { items } = await api('/api/history');
      const list = $('#history');
      list.textContent = '';
      if (!items.length) list.append(el('p', '', '还没有任务'));
      for (const item of items) {
        const b = el('button');
        b.title = `${item.time}\n${item.task}\n\n${item.summary}\n\n点击填入输入框`;
        b.append(el('i', item.success ? '' : 'bad'), el('span', '', item.task));
        b.onclick = () => { input.value = item.task; resize(); input.focus(); };
        list.append(b);
      }
    } catch { /* 忽略 */ }
  }

  let config = {};
  async function loadConfig() {
    config = await api('/api/config');
    document.querySelectorAll('#effort button').forEach((b) => b.classList.toggle('on', b.dataset.value === config.effort));
    const form = $('#settings');
    for (const name of ['model', 'baseUrl', 'approval', 'speed', 'hud', 'maxSteps']) form.elements[name].value = config[name];
    form.elements.vision.checked = config.vision;
    $('#keyState').textContent = config.keySource === 'saved' ? '✓ 已保存（留空则保持不变）'
      : config.keySource === 'env' ? '✓ 来自环境变量 DEEPSEEK_API_KEY' : '使用 Windows DPAPI 加密保存在本机';
  }

  const openSettings = () => { $('#sheet').hidden = false; };
  const closeSettings = () => { $('#sheet').hidden = true; };

  function resize() {
    input.style.height = 'auto';
    input.style.height = Math.min(130, input.scrollHeight) + 'px';
    send.disabled = !running && !input.value.trim();
  }

  input.addEventListener('input', resize);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); submit(); }
  });
  send.onclick = () => (running ? api('/api/stop', {}).catch((e) => toast(e.message)) : submit());
  document.querySelectorAll('.suggestions button').forEach((b) => { b.onclick = () => submit(b.dataset.task); });
  document.querySelectorAll('#effort button').forEach((b) => {
    b.onclick = async () => {
      try { await api('/api/config', { effort: b.dataset.value }); await loadConfig(); } catch (err) { toast(err.message); }
    };
  });
  document.querySelectorAll('[data-window]').forEach((b) => {
    b.onclick = async () => {
      await api('/api/window', { action: b.dataset.window }).catch(() => {});
      if (b.dataset.window === 'close') window.close();
    };
  });
  $('#newTask').onclick = async () => {
    try {
      await api('/api/reset', {});
      cursor = 0;
      steps.clear();
      endStream();
      timeline.querySelectorAll('.entry').forEach((n) => n.remove());
      hero.hidden = false;
      $('#title').textContent = '新任务';
      input.focus();
    } catch (err) { toast(err.message); }
  };
  $('#openSettings').onclick = openSettings;
  $('#closeSettings').onclick = closeSettings;
  $('#settings').onsubmit = async (ev) => {
    ev.preventDefault();
    const f = ev.target.elements;
    try {
      await api('/api/config', {
        apiKey: f.apiKey.value, model: f.model.value, baseUrl: f.baseUrl.value, approval: f.approval.value,
        speed: f.speed.value, hud: f.hud.value, maxSteps: Number(f.maxSteps.value), vision: f.vision.checked,
      });
      f.apiKey.value = '';
      closeSettings();
      await loadConfig();
      toast('设置已保存');
    } catch (err) { toast(err.message); }
  };
  $('#lightbox').onclick = () => { $('#lightbox').hidden = true; };
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    closeSettings();
    $('#lightbox').hidden = true;
    if (running) api('/api/stop', {}).catch(() => {});
  });

  // 工具栏的设置入口（悬浮窗模式下侧边栏隐藏）
  $('.title').ondblclick = openSettings;

  resize();
  loadConfig().then(() => { if (!config.hasKey) openSettings(); }).catch((e) => toast(e.message));
  loadHistory();
  poll();
})();
