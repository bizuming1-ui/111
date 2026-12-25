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
  let generation = 0; // 对话被清空时加一，丢弃在途的旧事件

  const icons = {
    click: '<path d="M8 4l11 7-5 1.2L11.5 17z"/>',
    type_text: '<path d="M5 6h14M12 6v12M9 18h6"/>',
    press_keys: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M12 10h.01M17 10h.01M8 14h8"/>',
    scroll: '<path d="M12 4v16M8 8l4-4 4 4M8 16l4 4 4-4"/>',
    open_app: '<rect x="4" y="4" width="16" height="16" rx="4"/><path d="M10 14l5-5M10 9h5v5"/>',
    run_powershell: '<path d="M5 7l5 5-5 5M13 17h6"/>',
    wait_for: '<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>',
    load_skill: '<path d="M4 7l8-4 8 4-8 4zM4 12l8 4 8-4"/>',
    zoom: '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4.5-4.5M11 8v6M8 11h6"/>',
    hover: '<path d="M8 4l11 7-5 1.2L11.5 17z"/><path d="M4 20h8"/>',
    drag: '<path d="M5 19L19 5M13 5h6v6"/>',
    recall: '<path d="M4 12a8 8 0 1 0 2.5-5.8M4 4v4h4M12 8v4l3 2"/>',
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
    if (value !== running) livePref = livePref === true ? true : null;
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
    const head = el('div', 'card-head');
    head.append(el('h3', '', isQuestion ? 'Nimbus 想问你' : '需要你的确认 · ' + e.title), dialogTools(el('div', 'dlg-tools')));
    box.append(head, el('p', '', e.text));
    const field = el('input');
    field.placeholder = isQuestion ? '输入回答…' : '可选：告诉它换个做法…';
    const actions = el('div', 'actions');
    const reply = (approved) => api('/api/reply', { id: e.id, approved, text: field.value }).then(poll).catch((err) => toast(err.message));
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

  // ── 实时画面：任务执行时自动显示，也可手动开关；点击全屏 ──
  let livePref = null; // null = 跟随任务
  let liveSeq = 0;
  let liveBusy = false;
  let liveTimes = []; // 最近 1 秒内实际收到的新画面，用于显示实测帧率
  const livePanel = $('#live');
  const liveFull = $('#liveFull');

  async function liveTick() {
    const show = livePref ?? running;
    livePanel.hidden = !show;
    $('#liveToggle').classList.toggle('on', show);
    const full = !liveFull.hidden;
    if ((show || full) && !liveBusy) {
      liveBusy = true;
      try {
        const data = await api(`/api/live?since=${liveSeq}${full ? '&full=1' : ''}`);
        const now = Date.now();
        liveTimes = liveTimes.filter((t) => now - t < 1000);
        if (data.image) {
          liveTimes.push(now);
          liveSeq = data.seq;
          const src = data.image.startsWith('data:') ? data.image : 'data:image/jpeg;base64,' + data.image;
          (full ? liveFull.querySelector('img') : $('#liveImage')).src = src;
        }
        $('#liveInfo').textContent = !data.seq ? '正在连接画面…'
          : `${data.streaming ? '● 任务中，按步发给模型' : '○ 仅本地预览'} · 已发送 ${data.frames} 张 · 变化 ${data.change ?? 0}% · ${liveTimes.length} fps`;
      } catch { /* 下次再试 */ }
      liveBusy = false;
    }
    setTimeout(liveTick, full ? 66 : show ? 33 : 500);
  }
  $('#liveToggle').onclick = () => { livePref = !(livePref ?? running); liveSeq = 0; };
  $('#liveImage').onclick = () => { liveFull.querySelector('img').src = $('#liveImage').src; liveSeq = 0; liveFull.hidden = false; };
  liveFull.onclick = (ev) => { if (ev.target.closest('.dlg-tools')) return; liveFull.hidden = true; liveSeq = 0; };

  const handlers = {
    user(e) {
      endStream();
      const row = el('div', 'user');
      row.append(el('div', '', e.text));
      append(row);
      $('#title').textContent = e.text;
    },
    status(e) { endStream(); setStatus(e.text, 'busy'); },
    perception(e) {
      const bar = $('#sense');
      bar.textContent = `👁 实时感知 ${e.latency} ms · ${e.text}`;
      bar.title = e.text;
      bar.hidden = false;
    },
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
      img.decoding = 'async';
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
    usage(e) {
      const speed = e.ttft ? ` · 首字 ${e.ttft} ms${e.lanes > 1 ? `（${e.lanes} 路竞速）` : ''}` : '';
      const cache = e.hit != null ? ` · 缓存命中 ${e.hit}%` : '';
      const rate = e.tps ? ` · ${e.tps} tok/s` : '';
      $('#meter').textContent = `第 ${e.step} 步 · ${e.seconds} 秒 · ${e.total.toLocaleString()} tokens${speed}${rate}${cache}${e.frames ? ` · ${e.frames} 张画面` : ''}`;
    },
    done(e) {
      endStream();
      $('#sense').hidden = true;
      append(result(e.success ? '' : 'bad', e.summary, e.ms != null ? `本地执行 ${e.ms} ms · 0 tokens` : `用时 ${e.seconds} 秒 · ${Number(e.tokens).toLocaleString()} tokens`));
      loadHistory();
    },
    error(e) { endStream(); append(result('error', e.text)); },
  };

  // 提交任务、回应确认后立刻取事件，不必等空闲轮询的下一拍（最长 700 ms）
  let pollTimer = 0;
  let polling = false;
  let pollAgain = false;

  async function poll() {
    clearTimeout(pollTimer);
    if (polling) { pollAgain = true; return; }
    polling = true;
    let delay = 900;
    try {
      const since = cursor;
      const mine = generation;
      const data = await api('/api/events?since=' + since);
      if (since === cursor && mine === generation) {
        // 相邻的流式文字先合并再渲染：一批几百个增量只触发一次排版
        const batch = [];
        for (const e of data.events) {
          const last = batch[batch.length - 1];
          if (last && last.type === e.type && (e.type === 'thinking' || e.type === 'text')) {
            last.text += e.text;
            last.seq = e.seq;
          } else batch.push({ ...e });
        }
        for (const e of batch) {
          cursor = e.seq;
          handlers[e.type]?.(e);
        }
        if (data.events.length) follow();
        if (data.running !== running) setRunning(data.running);
      }
      offline = 0;
      // 一批取满（服务端上限 400）说明还有积压，例如刷新页面后回放历史
      delay = data.events.length >= 400 ? 0 : running ? 50 : 700;
    } catch (err) {
      if (++offline === 5) setStatus('与本地服务断开连接', 'warn');
    }
    polling = false;
    pollTimer = setTimeout(poll, pollAgain ? 0 : delay);
    pollAgain = false;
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
      poll();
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
    for (const name of ['model', 'baseUrl', 'workspaceId', 'approval', 'speed', 'hud', 'maxSteps']) form.elements[name].value = config[name] ?? '';
    form.elements.vision.checked = config.vision;
    form.elements.eager.checked = config.eager !== false;
    form.elements.instant.checked = config.instant !== false;
    form.elements.journal.checked = config.journal !== false;
    form.elements.explicitCache.checked = config.explicitCache !== false;
    form.elements.perception.checked = config.perception !== false;
    form.elements.hires.checked = config.hires !== false;
    form.elements.realtimeModel.value = config.realtimeModel || 'qwen3.8-omni-flash-realtime';
    form.elements.race.value = config.race || 1;
    form.elements.hedgeMs.value = config.hedgeMs ?? 800;
    $('#keyState').textContent = config.keySource === 'saved' ? '✓ 已保存（留空则保持不变）'
      : config.keySource === 'env' ? '✓ 来自环境变量 DASHSCOPE_API_KEY' : '使用 Windows DPAPI 加密保存在本机';
    if (config.keyCount > 1) $('#keyState').textContent += ` · 共 ${config.keyCount} 个 Key`;
  }

  const openSettings = () => { $('#sheet').hidden = false; };
  const closeSettings = () => { $('#sheet').hidden = true; };

  function resize() {
    input.style.height = 'auto';
    input.style.height = Math.min(130, input.scrollHeight) + 'px';
    send.disabled = !running && !input.value.trim();
  }

  // ── 按住说话：录 16 kHz 单声道 PCM，交给本地服务转写 ──
  const mic = $('#mic');
  let recording = null;
  let voiceHeld = false;

  async function startVoice() {
    if (recording || voiceHeld) return;
    voiceHeld = true;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true } });
      // 授权弹窗期间已经松手：立即释放麦克风
      if (!voiceHeld) { stream.getTracks().forEach((t) => t.stop()); return; }
      const context = new AudioContext({ sampleRate: 16000 });
      const source = context.createMediaStreamSource(stream);
      const node = context.createScriptProcessor(4096, 1, 1);
      const chunks = [];
      let length = 0;
      node.onaudioprocess = (e) => {
        const data = e.inputBuffer.getChannelData(0);
        if (length < 16000 * 60) { chunks.push(new Float32Array(data)); length += data.length; }
      };
      source.connect(node);
      node.connect(context.destination);
      recording = { stream, context, node, chunks };
      mic.classList.add('on');
    } catch { voiceHeld = false; toast('无法使用麦克风，请在浏览器中允许录音权限'); }
  }

  function toBase64Pcm(chunks) {
    const total = chunks.reduce((n, c) => n + c.length, 0);
    const pcm = new Int16Array(Math.min(total, 16000 * 60));
    let at = 0;
    for (const chunk of chunks) {
      for (let i = 0; i < chunk.length && at < pcm.length; i++) pcm[at++] = Math.max(-1, Math.min(1, chunk[i])) * 0x7fff;
    }
    const bytes = new Uint8Array(pcm.buffer);
    let text = '';
    for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(text);
  }

  async function stopVoice() {
    voiceHeld = false;
    if (!recording) return;
    const { stream, context, node, chunks } = recording;
    recording = null;
    mic.classList.remove('on');
    node.disconnect();
    stream.getTracks().forEach((t) => t.stop());
    context.close();
    try {
      await api('/api/voice', { audio: toBase64Pcm(chunks) });
      for (let i = 0; i < 100; i++) {
        await new Promise((done) => setTimeout(done, 200));
        const job = await api('/api/voice');
        if (!job.done) continue;
        if (job.error) return toast(job.error);
        if (job.text) { input.value = (input.value + ' ' + job.text).trim(); resize(); input.focus(); }
        else toast('没有听清，请再说一次');
        return;
      }
      toast('语音转写超时');
    } catch (err) { toast(err.message); }
  }

  mic.addEventListener('pointerdown', (e) => { e.preventDefault(); mic.setPointerCapture(e.pointerId); startVoice(); });
  mic.addEventListener('pointerup', stopVoice);
  mic.addEventListener('pointercancel', stopVoice);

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
  function clearConversation() {
    generation++;
    cursor = 0;
    steps.clear();
    endStream();
    timeline.querySelectorAll('.entry').forEach((n) => n.remove());
    hero.hidden = false;
    pinned = true;
    $('#sense').hidden = true;
    liveSeq = 0;
    $('#liveImage').removeAttribute('src');
    $('#title').textContent = '新任务';
  }
  $('#newTask').onclick = async () => {
    try {
      await api('/api/reset', {});
      clearConversation();
      input.focus();
    } catch (err) { toast(err.message); }
  };

  // ── 每个对话框都有的两个按钮：执行日志、删除当前对话 ──
  function dialogTools(host) {
    const make = (act, label, path) => {
      const b = el('button', 'tool-btn ' + act);
      b.type = 'button';
      b.dataset.act = act;
      b.title = label;
      b.setAttribute('aria-label', label);
      b.innerHTML = '<svg viewBox="0 0 24 24">' + path + '</svg>';
      b.append(el('span', '', label));
      return b;
    };
    host.append(
      make('log', '执行日志', '<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>'),
      make('delete', '删除当前对话', '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>'),
    );
    return host;
  }
  document.querySelectorAll('[data-tools]').forEach(dialogTools);

  // 捕获阶段处理：不触发全屏图的关闭、表单提交等父级行为
  document.addEventListener('click', (ev) => {
    const b = ev.target.closest('[data-act]');
    if (!b) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (b.dataset.act === 'log') return openLog();
    // 二次点击确认，避免误删；不用系统弹窗，也就不会打断正在操作的焦点
    if (!b.classList.contains('armed')) {
      b.classList.add('armed');
      b.querySelector('span').textContent = '再点一次确认删除';
      b.disarm = setTimeout(() => disarm(b), 3000);
      return;
    }
    clearTimeout(b.disarm);
    disarm(b);
    deleteConversation();
  }, true);

  function disarm(b) {
    b.classList.remove('armed');
    b.querySelector('span').textContent = '删除当前对话';
  }

  let deleting = false;
  async function deleteConversation() {
    if (deleting) return;
    deleting = true;
    try {
      let res = await api('/api/delete', {});
      // 任务执行中：服务端先停止任务，收尾后再删
      for (let i = 0; res.stopping && i < 150; i++) {
        await new Promise((done) => setTimeout(done, 100));
        res = await api('/api/delete', {});
      }
      if (res.stopping) throw new Error('任务还在收尾，请稍后再删除');
      clearConversation();
      setRunning(false);
      for (const id of ['#sheet', '#library', '#lightbox', '#liveFull', '#logSheet']) $(id).hidden = true;
      clearTimeout(logTimer);
      loadHistory();
      poll();
      toast('当前对话已删除');
    } catch (err) { toast(err.message); }
    finally { deleting = false; }
  }

  let logData = null;
  let logTimer = 0;
  let logKey = '';
  const stateNames = { idle: '空闲', running: '执行中', waiting: '等待你的回应' };
  const show = (v, unit = '') => (v === null || v === undefined || v === '' ? '—' : v + unit);
  const percent = (part, whole) => (whole > 0 ? Math.round((part / whole) * 1000) / 10 : null);

  function modelState(log) {
    if (log.state !== 'running') return stateNames[log.state] || log.state;
    const last = log.timeline[log.timeline.length - 1];
    if (!last) return '启动中';
    if (last.type === 'thinking') return '模型思考中';
    if (last.type === 'text') return '模型回复中';
    if (last.type === 'tool') return '执行动作';
    if (last.type === 'status') return last.text;
    return '执行中';
  }

  function describe(e) {
    switch (e.type) {
      case 'observation': return `观察屏幕 ${e.ms} ms · ${e.frames} 张图 · 控件树 ${e.treeChars} 字符`;
      case 'usage': return `第 ${e.step} 步模型回复 ${e.elapsed} ms · ${e.model} · ${e.effort}`;
      case 'tool': return e.label;
      case 'tool_result': return `${e.ok ? '成功' : '失败'}${e.ms != null ? ` · ${e.ms} ms` : ''}${e.output ? ' · ' + e.output : ''}`;
      case 'thinking': case 'text': return `${e.text}（${e.chunks} 段）`;
      case 'perception': return `${e.latency} ms · ${e.text}`;
      case 'confirm': return `${e.title}：${e.text}`;
      case 'replied': return `${e.approved ? '允许' : '拒绝'} ${e.text || ''}`;
      case 'done': return `${e.success ? '成功' : '未完成'} · ${e.seconds} 秒 · ${e.summary}`;
      case 'screenshot': return '截图（图片不写入日志）';
      default: return e.text || '';
    }
  }

  const clockTime = (ms) => new Date(ms).toLocaleTimeString('zh-CN', { hour12: false }) + '.' + String(ms % 1000).padStart(3, '0');

  function renderLog(log) {
    const s = log.summary;
    $('#logState').textContent = modelState(log);
    $('#logState').className = 'chip ' + log.state;
    const metrics = $('#logMetrics');
    metrics.textContent = '';
    for (const [label, value] of [
      ['模型', log.settings.model], ['步数', s.steps], ['生成速度', show(s.avgTps, ' tok/s')], ['首字延迟', show(s.avgTtftMs, ' ms')],
      ['缓存命中率', show(s.hitPercent, '%')], ['输入 / 输出', `${s.prompt.toLocaleString()} / ${s.completion.toLocaleString()}`],
      ['动作 / 失败', `${s.tools} / ${s.failed}`], ['总时长', (s.durationMs / 1000).toFixed(1) + ' 秒'],
    ]) {
      const tile = el('div');
      tile.append(el('small', '', label), el('b', '', String(value ?? '—')));
      metrics.append(tile);
    }
    const body = $('#logSteps');
    body.textContent = '';
    for (const e of log.steps.slice(-100)) {
      const row = el('tr');
      for (const v of [e.step, show(e.ttft), show(e.tps), show(percent(e.cached, e.prompt), '%'), e.prompt, e.completion, e.elapsed, e.finish]) row.append(el('td', '', String(v)));
      body.append(row);
    }
    const list = $('#logTimeline');
    list.textContent = '';
    // 面板只取最近 300 条，导出文件包含全部
    for (const e of log.timeline) {
      const item = el('li', 'ev-' + e.type);
      item.append(el('time', '', clockTime(e.at)), el('i', '', e.type), el('span', '', describe(e)));
      list.append(item);
    }
    if (!log.timeline.length) list.append(el('li', 'empty', '当前对话还没有执行记录'));
  }

  async function refreshLog() {
    clearTimeout(logTimer);
    if ($('#logSheet').hidden) return;
    try {
      logData = await api('/api/log?tail=300');
      const last = logData.timeline[logData.timeline.length - 1];
      const key = `${logData.session}|${logData.state}|${logData.timeline.length}|${last ? last.seq : 0}|${last?.chunks || 0}`;
      if (key !== logKey) { logKey = key; renderLog(logData); }
    } catch (err) { toast(err.message); }
    logTimer = setTimeout(refreshLog, running ? 500 : 2000);
  }

  function openLog() {
    logKey = '';
    $('#logSheet').hidden = false;
    refreshLog();
  }
  const closeLog = () => { $('#logSheet').hidden = true; clearTimeout(logTimer); };
  $('#closeLog').onclick = closeLog;
  $('#logSheet').addEventListener('click', (e) => { if (e.target === $('#logSheet')) closeLog(); });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeLog(); });

  function toMarkdown(log) {
    const s = log.summary;
    const cell = (v) => String(v ?? '—').replace(/\|/g, '\\|').replace(/\r?\n/g, ' ');
    const lines = ['# Nimbus 执行日志', '', `导出时间：${log.generatedAt}　状态：${stateNames[log.state] || log.state}`, '',
      `模型 ${log.settings.model} · 步数 ${s.steps} · ${show(s.avgTps, ' tok/s')} · 首字 ${show(s.avgTtftMs, ' ms')} · 缓存命中 ${show(s.hitPercent, '%')} · 输入 ${s.prompt} / 输出 ${s.completion} · 动作 ${s.tools}（失败 ${s.failed}）`,
      '', '| 时间 | 类型 | 内容 |', '| --- | --- | --- |'];
    for (const e of log.timeline) lines.push(`| ${clockTime(e.at)} | ${e.type} | ${cell(describe(e))} |`);
    return lines.join('\n') + '\n';
  }

  async function exportLog(kind) {
    try {
      const log = await api('/api/log');
      const text = kind === 'json' ? JSON.stringify(log, null, 2) : toMarkdown(log);
      const url = URL.createObjectURL(new Blob([text], { type: kind === 'json' ? 'application/json' : 'text/markdown' }));
      const a = el('a');
      a.href = url;
      a.download = `nimbus-log-${new Date().toISOString().replace(/[:.]/g, '-')}.${kind}`;
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      toast('日志已导出');
    } catch (err) { toast(err.message); }
  }
  $('#exportJson').onclick = () => exportLog('json');
  $('#exportMd').onclick = () => exportLog('md');

  // ── 技能与 Agent ──
  let library = { skills: [], agents: [], skillCatalog: [], agentCatalog: [], disabledSkills: [], agent: 'general' };
  let libKind = 'skill';

  async function loadLibrary() {
    library = await api('/api/library');
    const select = $('#agent');
    select.textContent = '';
    for (const a of [{ name: 'general', title: '通用助手' }, ...library.agents]) {
      const option = el('option', '', a.title);
      option.value = a.name;
      select.append(option);
    }
    select.value = library.agents.some((a) => a.name === library.agent) ? library.agent : 'general';
    renderLibrary();
  }

  async function libraryAction(path, body, done) {
    try { await api(path, body); await loadLibrary(); if (done) toast(done); }
    catch (err) { toast(err.message); }
  }

  function renderLibrary() {
    const list = $('#libList');
    list.textContent = '';
    const row = (item, note, buttons) => {
      const box = el('div', 'lib-item');
      const info = el('div');
      info.append(el('b', '', item.title), el('em', '', note), el('span', '', item.description));
      box.append(info, ...buttons);
      list.append(box);
    };
    const button = (text, onclick, accent) => {
      const b = el('button', accent ? 'button accent' : 'button', text);
      b.type = 'button';
      b.onclick = onclick;
      return b;
    };
    for (const item of library[libKind + 's']) {
      const buttons = [];
      if (libKind === 'skill') {
        const off = library.disabledSkills.includes(item.name);
        buttons.push(button(off ? '启用' : '停用', () => libraryAction('/api/config', {
          disabledSkills: off ? library.disabledSkills.filter((n) => n !== item.name) : [...library.disabledSkills, item.name],
        })));
      }
      if (item.source === 'user') buttons.push(button('删除', () => libraryAction('/api/library/remove', { kind: libKind, name: item.name }, '已删除')));
      row(item, item.source === 'user' ? '已安装' : '内置', buttons);
    }
    for (const item of library[libKind + 'Catalog']) {
      row(item, '推荐', [button('安装', () => libraryAction('/api/library/install', { kind: libKind, catalog: item.name }, '已安装 ' + item.title), true)]);
    }
  }

  const openLibrary = () => { $('#library').hidden = false; loadLibrary().catch((e) => toast(e.message)); };
  const closeLibrary = () => { $('#library').hidden = true; };
  $('#openLibrary').onclick = openLibrary;
  $('#closeLibrary').onclick = closeLibrary;
  document.querySelectorAll('#libTabs button').forEach((b) => {
    b.onclick = () => {
      libKind = b.dataset.kind;
      document.querySelectorAll('#libTabs button').forEach((o) => o.classList.toggle('on', o === b));
      renderLibrary();
    };
  });
  $('#libPreview').onclick = async () => {
    const url = $('#libUrl').value.trim();
    if (!url) return toast('请先填写链接');
    try {
      const { content } = await api('/api/library/install', { kind: libKind, url, preview: true });
      $('#libContent').value = content;
      $('#libUrl').value = '';
      toast('请检查内容，确认后点安装');
    } catch (err) { toast(err.message); }
  };
  $('#libInstall').onclick = async () => {
    // 链接内容必须先预览，避免装入没看过的指令
    if ($('#libUrl').value.trim()) return $('#libPreview').click();
    const content = $('#libContent').value;
    if (!content.trim()) return toast('请先填写链接或内容');
    try {
      const { name } = await api('/api/library/install', { kind: libKind, content });
      $('#libContent').value = '';
      await loadLibrary();
      toast('已安装 ' + name);
    } catch (err) { toast(err.message); }
  };
  $('#agent').onchange = (e) => libraryAction('/api/config', { agent: e.target.value }, '下一个任务起生效');

  $('#openSettings').onclick = openSettings;
  $('#closeSettings').onclick = closeSettings;
  $('#settings').onsubmit = async (ev) => {
    ev.preventDefault();
    const f = ev.target.elements;
    try {
      await api('/api/config', {
        apiKey: f.apiKey.value, workspaceId: f.workspaceId.value, model: f.model.value, baseUrl: f.baseUrl.value, approval: f.approval.value,
        speed: f.speed.value, hud: f.hud.value, maxSteps: Number(f.maxSteps.value), vision: f.vision.checked, eager: f.eager.checked,
        extraKeys: f.extraKeys.value, race: Number(f.race.value), hedgeMs: Number(f.hedgeMs.value), instant: f.instant.checked,
        journal: f.journal.checked, explicitCache: f.explicitCache.checked,
        perception: f.perception.checked, hires: f.hires.checked, realtimeModel: f.realtimeModel.value,
      });
      f.apiKey.value = '';
      f.extraKeys.value = '';
      closeSettings();
      await loadConfig();
      toast('设置已保存');
    } catch (err) { toast(err.message); }
  };
  $('#lightbox').onclick = () => { $('#lightbox').hidden = true; };
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    closeSettings();
    closeLibrary();
    $('#lightbox').hidden = true;
    liveFull.hidden = true;
    if (running) api('/api/stop', {}).catch(() => {});
  });

  // 工具栏的设置入口（悬浮窗模式下侧边栏隐藏）
  $('.title').ondblclick = openSettings;

  resize();
  loadConfig().then(() => { if (!config.hasKey) openSettings(); }).catch((e) => toast(e.message));
  loadHistory();
  loadLibrary().catch(() => {});
  poll();
  liveTick();
})();
