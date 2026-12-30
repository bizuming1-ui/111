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
      thinking.summary.textContent = 'Reasoning';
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
    send.classList.toggle('stop', value && !input.value.trim());
    send.title = value ? 'Stop (with text: add to the running task)' : 'Send';
    input.placeholder = value ? '任务执行中：输入补充要求，Enter 立即纠偏' : 'Describe a task…  Enter to send · Shift+Enter for new line';
    send.disabled = !value && !input.value.trim();
    // 历史记录在 running 变为 false 前才写盘，这里再刷新一次避免漏掉刚完成的任务
    if (!value) { endStream(); setStatus('Ready'); loadHistory(); }
  }

  function card(e, isQuestion) {
    const box = el('div', 'card');
    box.id = 'req-' + e.id;
    const head = el('div', 'card-head');
    head.append(el('h3', '', isQuestion ? 'Nimbus has a question' : 'Approval needed · ' + e.title), dialogTools(el('div', 'dlg-tools')));
    box.append(head, el('p', '', e.text));
    const field = el('input');
    field.placeholder = isQuestion ? 'Type your answer…' : 'Optional: suggest another way…';
    const actions = el('div', 'actions');
    const reply = (approved) => api('/api/reply', { id: e.id, approved, text: field.value }).then(poll).catch((err) => toast(err.message));
    const no = el('button', 'button', isQuestion ? 'Skip' : 'Deny');
    const yes = el('button', 'button accent', isQuestion ? 'Answer' : 'Allow');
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
    body.append(el('p', '', text || 'Done'));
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
        $('#liveInfo').textContent = !data.seq ? 'Connecting…'
          : `${data.streaming ? '● Live task' : '○ Local preview'} · ${data.change ?? 0}% change · ${liveTimes.length} fps`;
      } catch { /* 下次再试 */ }
      liveBusy = false;
    }
    setTimeout(liveTick, full ? 66 : show ? 33 : 500);
  }
  $('#liveToggle').onclick = () => { livePref = !(livePref ?? running); liveSeq = 0; };
  $('#liveImage').onclick = () => { liveFull.querySelector('img').src = $('#liveImage').src; liveSeq = 0; liveFull.hidden = false; };
  liveFull.onclick = (ev) => { if (ev.target.closest('.dlg-tools')) return; liveFull.hidden = true; liveSeq = 0; };

  const handlers = {
    steer(e) {
      endStream();
      const row = el('div', 'user');
      row.append(el('div', '', `↪ ${e.text}`));
      append(row);
    },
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
        const summary = el('summary', '', 'Thinking');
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
    tool_pending() { setStatus('Preparing action', 'busy'); },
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
      img.alt = 'Screenshot';
      img.decoding = 'async';
      img.onclick = () => { $('#lightbox img').src = img.src; $('#lightbox').hidden = false; };
      img.onload = follow;
      append(img);
    },
    confirm(e) { endStream(); pinned = true; append(card(e, false)); setStatus('Waiting for approval', 'warn'); },
    question(e) { endStream(); pinned = true; append(card(e, true)); setStatus('Waiting for your answer', 'warn'); },
    replied(e) {
      const box = document.getElementById('req-' + e.id);
      if (!box) return;
      box.classList.add('resolved');
      box.querySelector('input').remove();
      box.querySelector('.actions').textContent = (e.approved ? 'Allowed' : 'Denied') + (e.text ? ': ' + e.text : '');
      setStatus('Resuming', 'busy');
    },
    usage(e) {
      const speed = e.ttft ? ` · TTFT ${e.ttft} ms${e.firstActionMs ? ` · first action ${e.firstActionMs} ms` : ''}` : '';
      $('#meter').textContent = `Step ${e.step} · ${e.seconds}s · ${e.inputTokens || 0}+${e.outputTokens || 0} tokens${speed}${e.thinking ? ` · thinking ${e.thinking}` : ''}`;
    },
    done(e) {
      endStream();
      $('#sense').hidden = true;
      append(result(e.success ? '' : 'bad', e.summary, e.ms != null ? `Local execution ${e.ms} ms · no tokens used` : `${e.seconds}s · ${e.inputTokens || 0}+${e.outputTokens || 0} tokens (≤ $${e.costUsd || 0})`));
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
      if (++offline === 5) setStatus('Disconnected from local service', 'warn');
    }
    polling = false;
    pollTimer = setTimeout(poll, pollAgain ? 0 : delay);
    pollAgain = false;
  }

  // 执行中追加要求：冻结待发动作，下一步按新要求重新规划
  async function steer(text) {
    try {
      pinned = true;
      await api('/api/steer', { text });
      input.value = '';
      resize();
      poll();
    } catch (err) { toast(err.message); }
  }

  async function submit(text) {
    const task = (text ?? input.value).trim();
    if (!task) return;
    if (running) return steer(task);
    try {
      pinned = true;
      await api('/api/task', { task });
      input.value = '';
      resize();
      setRunning(true);
      setStatus('Starting', 'busy');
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
      if (!items.length) list.append(el('p', '', 'No tasks yet'));
      for (const item of items) {
        const b = el('button');
        b.title = `${item.time}\n${item.task}\n\n${item.summary}\n\nClick to reuse`;
        b.append(el('i', item.success ? '' : 'bad'), el('span', '', item.task));
        b.onclick = () => { input.value = item.task; resize(); input.focus(); };
        list.append(b);
      }
    } catch { /* 忽略 */ }
  }

  let config = {};
  async function loadConfig() {
    config = await api('/api/config');
    document.querySelectorAll('#quality button').forEach((b) => b.classList.toggle('on', !config.originalFrame && Number(b.dataset.width) === config.frameWidth));
    const form = $('#settings');
    for (const name of ['approval', 'speed', 'hud', 'maxSteps', 'apiUrl', 'route', 'thinking', 'clickIntervalMs', 'historyImages', 'treeChars', 'maxTokens', 'frameWidth', 'imageQuality', 'turnTimeoutSec', 'coordSpace']) form.elements[name].value = config[name] ?? '';
    for (const name of ['eager', 'instant', 'journal', 'smartWait', 'fastSettle', 'subagents', 'batch', 'fluidCursor', 'ril', 'marker', 'originalFrame', 'localOcr']) form.elements[name].checked = config[name] !== false;
    for (const name of ['grid', 'hiRes', 'guide']) form.elements[name].checked = config[name] === true;
    $('#keyState').textContent = config.keySource === 'saved' ? '✓ Saved (leave blank to keep)'
      : config.keySource === 'env' ? '✓ From env DASHSCOPE_API_KEY' : 'Stored locally on this computer';
    if (config.keyCount > 1) $('#keyState').textContent += ` · ${config.keyCount} keys`;
  }

  const openSettings = () => { $('#sheet').hidden = false; };
  const closeSettings = () => { $('#sheet').hidden = true; };

  function resize() {
    input.style.height = 'auto';
    input.style.height = Math.min(130, input.scrollHeight) + 'px';
    send.disabled = !running && !input.value.trim();
    send.classList.toggle('stop', running && !input.value.trim());
  }

  // ── 语音（Edge / Chrome 内置语音识别）：说任务即执行；执行中说话即纠偏，说“停”立即停止 ──
  const mic = $('#mic');
  const Recognition = window.SpeechRecognition || window.webkitSpeechRecognition;
  let voice = null;
  let listening = false;
  if (!Recognition) mic.hidden = true;
  mic.onclick = () => {
    if (listening) { listening = false; voice.stop(); return; }
    voice = new Recognition();
    voice.lang = navigator.language || 'zh-CN';
    voice.continuous = true;
    voice.interimResults = true;
    voice.onresult = (ev) => {
      let interim = '';
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const said = ev.results[i][0].transcript.trim();
        const stopWord = /^(停|停下|停止|别动|取消任务|stop)[。.!！]*$/i.test(said);
        // 停止口令不等整句定稿
        if (stopWord && running) { api('/api/stop', {}).catch(() => {}); continue; }
        if (!ev.results[i].isFinal) { interim += said; continue; }
        if (said && !stopWord) submit(said.replace(/[。.]$/, ''));
      }
      if (interim) {
        input.value = interim;
        resize();
        if (!running && config.hasKey && Date.now() - warmedAt > 20000) { warmedAt = Date.now(); api('/api/warm', {}).catch(() => {}); }
      }
    };
    voice.onerror = (ev) => { if (ev.error !== 'no-speech') { toast(`语音：${ev.error}`); listening = false; } };
    voice.onend = () => {
      if (listening) { try { voice.start(); return; } catch { listening = false; } }
      mic.classList.remove('on');
    };
    listening = true;
    mic.classList.add('on');
    voice.start();
  };

  // 开始打字就预热会话：回车时模型已经连上、已经在看屏幕
  let warmedAt = 0;
  input.addEventListener('input', () => {
    if (running || !config.hasKey || Date.now() - warmedAt < 20000) return;
    warmedAt = Date.now();
    api('/api/warm', {}).catch(() => {});
  });

  input.addEventListener('input', resize);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); submit(); }
  });
  send.onclick = () => (running && !input.value.trim() ? api('/api/stop', {}).catch((e) => toast(e.message)) : submit());
  document.querySelectorAll('.suggestions button').forEach((b) => { b.onclick = () => submit(b.dataset.task); });
  document.querySelectorAll('#quality button').forEach((b) => {
    b.onclick = async () => {
      try { await api('/api/config', { frameWidth: Number(b.dataset.width), originalFrame: false }); await loadConfig(); } catch (err) { toast(err.message); }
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
    $('#title').textContent = 'New task';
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
      make('log', 'Run log', '<path d="M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01"/>'),
      make('delete', 'Delete chat', '<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>'),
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
      b.querySelector('span').textContent = 'Click again to delete';
      b.disarm = setTimeout(() => disarm(b), 3000);
      return;
    }
    clearTimeout(b.disarm);
    disarm(b);
    deleteConversation();
  }, true);

  function disarm(b) {
    b.classList.remove('armed');
    b.querySelector('span').textContent = 'Delete chat';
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
      if (res.stopping) throw new Error('Task still finishing; try again shortly');
      clearConversation();
      setRunning(false);
      for (const id of ['#sheet', '#library', '#lightbox', '#liveFull', '#logSheet']) $(id).hidden = true;
      clearTimeout(logTimer);
      loadHistory();
      poll();
      toast('Chat deleted');
    } catch (err) { toast(err.message); }
    finally { deleting = false; }
  }

  let logData = null;
  let logTimer = 0;
  let logKey = '';
  const stateNames = { idle: 'Idle', running: 'Running', waiting: 'Waiting for you' };
  const show = (v, unit = '') => (v === null || v === undefined || v === '' ? '—' : v + unit);

  function modelState(log) {
    if (log.state !== 'running') return stateNames[log.state] || log.state;
    const last = log.timeline[log.timeline.length - 1];
    if (!last) return 'Starting';
    if (last.type === 'thinking') return 'Model thinking';
    if (last.type === 'text') return 'Model replying';
    if (last.type === 'tool') return 'Executing';
    if (last.type === 'status') return last.text;
    return 'Running';
  }

  function describe(e) {
    switch (e.type) {
      case 'timing': return `Step ${e.step} interval ${e.stepGapMs} ms · act ${e.actMs} · settle ${e.settleMs} · observe ${e.observeMs}`;
      case 'observation': return `Observe ${e.ms} ms · ${e.images} image(s) · tree ${e.treeChars} chars`;
      case 'usage': return `Step ${e.step} model reply ${e.elapsed} ms · first token ${e.ttft} ms${e.inputTokens != null ? ` · ${e.inputTokens}+${e.outputTokens} tokens (cached ${e.cachedTokens})` : ''} · ${e.model}`;
      case 'tool': return e.label;
      case 'subagent': return `${e.count} sub-tasks · ${e.ms} ms ${e.failed ? ` · ${e.failed} failed` : ''}`;
      case 'tool_result': return `${e.ok ? 'OK' : 'Failed'}${e.ms != null ? ` · ${e.ms} ms` : ''}${e.output ? ' · ' + e.output : ''}`;
      case 'thinking': case 'text': return `${e.text} (${e.chunks} chunks)`;
      case 'confirm': return `${e.title}: ${e.text}`;
      case 'replied': return `${e.approved ? 'Allowed' : 'Denied'} ${e.text || ''}`;
      case 'done': return `${e.success ? 'Succeeded' : 'Incomplete'} · ${e.seconds}s · ${e.summary}`;
      case 'screenshot': return 'Screenshot (images are not logged)';
      default: return e.text || '';
    }
  }

  const clockTime = (ms) => new Date(ms).toLocaleTimeString('en-GB', { hour12: false }) + '.' + String(ms % 1000).padStart(3, '0');

  function renderLog(log) {
    const s = log.summary;
    $('#logState').textContent = modelState(log);
    $('#logState').className = 'chip ' + log.state;
    const metrics = $('#logMetrics');
    metrics.textContent = '';
    for (const [label, value] of [
      ['Model', log.model], ['Steps', s.steps], ['TTFT', show(s.avgTtftMs, ' ms')],
      ['Tokens in / out', `${s.inputTokens || 0} / ${s.outputTokens || 0}`], ['Cost ≤', `$${s.costUsd || 0}`],
      ['Actions / Failed', `${s.tools} / ${s.failed}`], ['Duration', s.durationMs + ' ms'], ['Step gap avg / max', `${show(s.avgStepGapMs, ' ms')} / ${show(s.maxStepGapMs, ' ms')}`],
    ]) {
      const tile = el('div');
      tile.append(el('small', '', label), el('b', '', String(value ?? '—')));
      metrics.append(tile);
    }
    const body = $('#logSteps');
    body.textContent = '';
    for (const e of log.steps.slice(-100)) {
      const row = el('tr');
      for (const v of [e.step, show(e.ttft), show(e.firstActionMs), e.toolCalls, `${e.inputTokens || 0} / ${e.outputTokens || 0}`, e.elapsed, e.finish]) row.append(el('td', '', String(v)));
      body.append(row);
    }
    const list = $('#logTimeline');
    list.textContent = '';
    // 面板只取最近 300 条，导出文件包含全部
    for (const e of log.timeline) {
      const item = el('li', 'ev-' + e.type);
      item.append(el('time', '', clockTime(e.at)), el('em', '', `+${e.gapMs} ms`), el('i', '', e.type), el('span', '', describe(e)));
      list.append(item);
    }
    if (!log.timeline.length) list.append(el('li', 'empty', 'No run records in this chat yet'));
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
    const lines = ['# Nimbus run log', '', `Exported: ${log.generatedAt}  State: ${stateNames[log.state] || log.state}`, '',
      `Model ${log.model} · steps ${s.steps} · TTFT ${show(s.avgTtftMs, ' ms')} · tokens ${s.inputTokens || 0}/${s.outputTokens || 0} · actions ${s.tools} (failed ${s.failed})`,
      `Step gap avg ${show(s.avgStepGapMs, ' ms')} · max ${show(s.maxStepGapMs, ' ms')} · total ${s.durationMs} ms`,
      '', '| Time | Gap ms | Since task start ms | Type | Content |', '| --- | ---: | ---: | --- | --- |'];
    for (const e of log.timeline) lines.push(`| ${clockTime(e.at)} | +${e.gapMs} | ${e.taskMs} | ${e.type} | ${cell(describe(e))} |`);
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
      toast('Log exported');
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
    for (const a of [{ name: 'general', title: 'General assistant' }, ...library.agents]) {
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
        buttons.push(button(off ? 'Enable' : 'Disable', () => libraryAction('/api/config', {
          disabledSkills: off ? library.disabledSkills.filter((n) => n !== item.name) : [...library.disabledSkills, item.name],
        })));
      }
      if (item.source === 'user') buttons.push(button('Remove', () => libraryAction('/api/library/remove', { kind: libKind, name: item.name }, 'Removed')));
      row(item, item.source === 'user' ? 'Installed' : 'Built-in', buttons);
    }
    for (const item of library[libKind + 'Catalog']) {
      row(item, 'Suggested', [button('Install', () => libraryAction('/api/library/install', { kind: libKind, catalog: item.name }, 'Installed ' + item.title), true)]);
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
    if (!url) return toast('Enter a URL first');
    try {
      const { content } = await api('/api/library/install', { kind: libKind, url, preview: true });
      $('#libContent').value = content;
      $('#libUrl').value = '';
      toast('Review the content, then click Install');
    } catch (err) { toast(err.message); }
  };
  $('#libInstall').onclick = async () => {
    // 链接内容必须先预览，避免装入没看过的指令
    if ($('#libUrl').value.trim()) return $('#libPreview').click();
    const content = $('#libContent').value;
    if (!content.trim()) return toast('Enter a URL or content first');
    try {
      const { name } = await api('/api/library/install', { kind: libKind, content });
      $('#libContent').value = '';
      await loadLibrary();
      toast('Installed ' + name);
    } catch (err) { toast(err.message); }
  };
  $('#agent').onchange = (e) => libraryAction('/api/config', { agent: e.target.value }, 'Applies from the next task');

  $('#openSettings').onclick = openSettings;
  $('#closeSettings').onclick = closeSettings;
  $('#settings').onsubmit = async (ev) => {
    ev.preventDefault();
    const f = ev.target.elements;
    try {
      await api('/api/config', {
        apiKey: f.apiKey.value.trim(), extraKeys: f.extraKeys.value, apiUrl: f.apiUrl.value, route: f.route.value, thinking: f.thinking.value, clickIntervalMs: Number(f.clickIntervalMs.value), historyImages: Number(f.historyImages.value), treeChars: Number(f.treeChars.value), maxTokens: Number(f.maxTokens.value), hiRes: f.hiRes.checked, frameWidth: Number(f.frameWidth.value),
        imageQuality: Number(f.imageQuality.value), turnTimeoutSec: Number(f.turnTimeoutSec.value), approval: f.approval.value, speed: f.speed.value, hud: f.hud.value,
        maxSteps: Number(f.maxSteps.value), instant: f.instant.checked, eager: f.eager.checked, journal: f.journal.checked, smartWait: f.smartWait.checked,
        fastSettle: f.fastSettle.checked, subagents: f.subagents.checked, batch: f.batch.checked, fluidCursor: f.fluidCursor.checked, ril: f.ril.checked, grid: f.grid.checked, guide: f.guide.checked, marker: f.marker.checked,
        coordSpace: f.coordSpace.value, originalFrame: f.originalFrame.checked, localOcr: f.localOcr.checked,
      });
      f.apiKey.value = '';
      f.extraKeys.value = '';
      closeSettings();
      await loadConfig();
      toast('Settings saved');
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

  // ── 模型请求状态 ──
  async function modelTick() {
    let delay = 2000;
    try {
      const m = await api('/api/model');
      const bar = $('#modelBar');
      bar.hidden = m.state === 'off' && !m.error;
      if (!bar.hidden) {
        const state = { requesting: '… 请求中', streaming: '● 模型输出中', ready: '✓ 就绪' }[m.state] || '未连接';
        bar.textContent = `${state} · ${m.model} · ${m.capture} · 首字 ${m.ttftMs} ms · 整步 ${m.elapsedMs} ms · 上传 ${m.uploadKb} KB · Token ${m.inputTokens || 0}+${m.outputTokens || 0} · 线路 ${m.route}${m.error ? ` · ${m.error}` : ''}`;
        delay = 700;
      }
    } catch { /* 服务退出中 */ }
    setTimeout(modelTick, delay);
  }
  modelTick();
  loadConfig().then(() => { if (!config.hasKey) openSettings(); }).catch((e) => toast(e.message));
  loadHistory();
  loadLibrary().catch(() => {});
  poll();
  liveTick();
})();
