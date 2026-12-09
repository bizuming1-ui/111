import { useCallback, useEffect, useRef, useState } from 'react';
import SimWorker from './worker?worker&inline';
import { buildMirror } from './mirror';

export interface LogLine {
  k: 'out' | 'err' | 'sys';
  t: string;
}
export interface Game {
  url: string;
  name: string;
  size: number;
}
export interface Result {
  ok: boolean;
  ms: number;
  error: string;
}

/** owns the Web Worker that hosts Pyodide; batches console output so a chatty notebook cannot freeze the page */
export function useSim() {
  const [status, setStatus] = useState('正在准备运行环境…');
  const [ready, setReady] = useState(false);
  const [running, setRunning] = useState(false);
  const [logs, setLogs] = useState<LogLine[]>([]);
  const [displays, setDisplays] = useState<string[]>([]);
  const [game, setGame] = useState<Game | null>(null);
  const [files, setFiles] = useState<[string, number][]>([]);
  const [result, setResult] = useState<Result | null>(null);
  const [epoch, setEpoch] = useState(0);
  const worker = useRef<Worker | null>(null);
  const buf = useRef<LogLine[]>([]);
  const waiters = useRef(new Map<string, (b: ArrayBuffer) => void>());
  const gameUrl = useRef<string | null>(null);

  useEffect(() => {
    const flush = setInterval(() => {
      if (!buf.current.length) return;
      const add = buf.current.splice(0);
      setLogs((l) => (l.length + add.length > 4000 ? l.concat(add).slice(-3000) : l.concat(add)));
    }, 80);
    return () => clearInterval(flush);
  }, []);

  useEffect(() => {
    const w = new SimWorker();
    worker.current = w;
    let alive = true;
    w.onmessage = (ev: MessageEvent) => {
      const m = ev.data;
      switch (m.type) {
        case 'ready':
          setReady(true);
          setStatus('就绪 · 粘贴 Kaggle 代码后点击「运行」');
          break;
        case 'status':
          setStatus(m.text);
          break;
        case 'out':
          buf.current.push({ k: 'out', t: String(m.text) });
          break;
        case 'err':
          buf.current.push({ k: 'err', t: String(m.text) });
          break;
        case 'display':
          setDisplays((d) => d.concat(String(m.html)).slice(-20));
          break;
        case 'clear':
          setDisplays([]);
          break;
        case 'game': {
          if (gameUrl.current) URL.revokeObjectURL(gameUrl.current);
          const blob = new Blob([m.data], { type: 'text/html' });
          gameUrl.current = URL.createObjectURL(blob);
          setGame({ url: gameUrl.current, name: m.name, size: blob.size });
          break;
        }
        case 'files':
          setFiles(m.list);
          break;
        case 'filedata': {
          const f = waiters.current.get(m.path);
          if (f) {
            waiters.current.delete(m.path);
            f(m.data);
          }
          break;
        }
        case 'done':
          setRunning(false);
          setResult({ ok: m.ok, ms: m.ms, error: m.error });
          setStatus(m.ok ? '运行完成' : '运行出错(见控制台)');
          if (!m.ok && m.error) buf.current.push({ k: 'err', t: String(m.error) });
          break;
      }
    };
    void buildMirror().then((mir) => {
      if (!alive) return;
      w.postMessage({ type: 'init', texts: mir.texts, bins: mir.bins }, Object.values(mir.bins));
    });
    return () => {
      alive = false;
      w.terminate();
    };
  }, [epoch]);

  const run = useCallback((code: string) => {
    if (!worker.current) return;
    setRunning(true);
    setResult(null);
    setDisplays([]);
    setLogs([]);
    buf.current = [];
    setStatus('启动中…');
    worker.current.postMessage({ type: 'run', code, env: {} });
  }, []);

  const reset = useCallback(() => {
    setReady(false);
    setRunning(false);
    setResult(null);
    setFiles([]);
    setStatus('正在重启运行环境…');
    setEpoch((e) => e + 1);
  }, []);

  const upload = useCallback(async (file: File) => {
    const data = await file.arrayBuffer();
    worker.current?.postMessage({ type: 'upload', name: file.name, data }, [data]);
    buf.current.push({ k: 'sys', t: '[simulator] 已上传 /kaggle/input/' + file.name + ' (' + Math.round(file.size / 1024) + ' KB)' });
  }, []);

  const fetchFile = useCallback((path: string) => {
    return new Promise<ArrayBuffer>((res) => {
      waiters.current.set(path, res);
      worker.current?.postMessage({ type: 'file', path });
    });
  }, []);

  return { status, ready, running, logs, displays, game, files, result, run, reset, upload, fetchFile, clearLogs: () => setLogs([]) };
}
