import { useCallback, useEffect, useRef, useState } from 'react';
import { appError } from '../lib/api';
import { inspectActivity, stopActivity, type ActivityReport, type ActivityProcess, type DesktopSelection } from '../lib/desktop-api';
import { ConfirmDialog } from './ConfirmDialog';
import './ProcessActivity.css';

type Metric = 'cpu' | 'memory' | 'wakeups' | 'power_mw' | 'seconds';
const metrics: Record<Metric, string> = { seconds: '运行时间', cpu: 'CPU', memory: '内存', wakeups: '唤醒/秒', power_mw: '估算功率' };
const columns = Object.keys(metrics) as Metric[];
const origins = { desktop: 'Codex 桌面版', cli: 'Codex CLI', project: '仅项目匹配' };

function value(p: ActivityProcess, key: Metric) {
  return key === 'seconds' || key === 'memory' ? p[key] : p.rates?.[key] ?? null;
}

function format(key: Metric, n: number | null) {
  if (n === null) return '—';
  if (key === 'seconds') {
    const minutes = Math.floor(n / 60);
    const hours = Math.floor(minutes / 60);
    if (hours >= 24) return Math.floor(hours / 24) + '天 ' + hours % 24 + '时';
    if (hours) return hours + '时 ' + minutes % 60 + '分';
    return minutes ? minutes + '分' : n + '秒';
  }
  if (key === 'memory') return n >= 2 ** 30 ? (n / 2 ** 30).toFixed(2) + ' GiB' : Math.round(n / 2 ** 20) + ' MiB';
  if (key === 'power_mw' && n >= 1000) return (n / 1000).toFixed(2) + ' W';
  const amount = n > 0 && n < 0.1 ? '<0.1' : n.toFixed(n >= 100 ? 0 : 1);
  return amount + (key === 'cpu' ? '%' : key === 'power_mw' ? ' mW' : '');
}

function total(rows: ActivityProcess[], key: Metric) {
  const numbers = rows.map(p => value(p, key)).filter(n => n !== null);
  return format(key, numbers.length ? numbers.reduce((sum, n) => sum + n, 0) : null);
}

function SleepStatus({ sleep }: { sleep: ActivityReport['sleep'] }) {
  return <details className="sleep-status">
    <summary>全机正在阻止休眠{sleep ? ` · ${sleep.length} 个进程` : ' · 暂时无法读取'}</summary>
    {sleep?.length === 0 && <p>未发现阻止自动休眠的进程。</p>}
    {sleep?.map(s => <div key={s.pid}>
      <span>{s.name} <small>PID {s.pid}</small></span>
      <span>{s.system && s.display ? '系统和显示器' : s.system ? '系统' : '显示器'}</span>
    </div>)}
  </details>;
}

export function ProcessActivity({ selection, refreshKey, onBusyChange }: {
  selection: DesktopSelection; refreshKey: number; onBusyChange: (busy: boolean) => void;
}) {
  const [report, setReport] = useState<ActivityReport | null>(null);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const [live, setLive] = useState(false);
  const [filter, setFilter] = useState('all');
  const [query, setQuery] = useState('');
  const [order, setOrder] = useState<Metric>('power_mw');
  const [target, setTarget] = useState<ActivityProcess | null>(null);
  const [pending, setPending] = useState(false);
  const lock = useRef(false);

  const refresh = useCallback(async (stop?: ActivityProcess, background = false) => {
    if (lock.current) return;
    lock.current = true;
    if (!background) onBusyChange(true);
    setPending(true);
    setTarget(null);
    setError('');
    if (!background) setNotice('');
    try {
      if (stop?.revision) {
        await stopActivity(selection, stop.revision);
        setNotice(`${stop.name}（PID ${stop.pid}）已退出。`);
      }
      setReport(await inspectActivity(selection));
    } catch (e) {
      setLive(false);
      setError(appError(e).message);
      setReport(null);
    } finally {
      lock.current = false;
      setPending(false);
      if (!background) onBusyChange(false);
    }
  }, [selection, onBusyChange]);

  useEffect(() => {
    let active = true;
    queueMicrotask(() => { if (active) void refresh(); });
    return () => { active = false; };
  }, [refreshKey, refresh]);

  useEffect(() => {
    if (!live || target) return;
    const timer = window.setInterval(() => {
      if (!document.hidden && document.hasFocus() && !document.querySelector('dialog[open]')) void refresh(undefined, true);
    }, 5000);
    return () => window.clearInterval(timer);
  }, [live, target, refresh]);

  if (!report) return <section className="card activity-message">
    {notice && <p role="status">{notice}</p>}
    {error ? <><p className="danger" role="alert">{error}</p><button onClick={() => void refresh()}>重新检测</button></>
      : <p role="status">正在采样 CPU、内存和功率…</p>}
  </section>;

  const all = report.processes;
  const linked = all.filter(p => p.origin !== 'project');
  const projectCount = all.length - linked.length;
  const counts = new Map<string, number>();
  for (const p of all) if (p.revision) counts.set(p.name, (counts.get(p.name) ?? 0) + 1);
  const filters: Record<string, [string, (p: ActivityProcess) => boolean]> = {
    all: ['全部', () => true],
    project: ['仅项目匹配', p => p.origin === 'project'],
    long: ['运行满 1 小时', p => p.seconds >= 3600],
    repeated: ['同名工具', p => !!p.revision && (counts.get(p.name) ?? 0) > 1],
    ports: ['监听端口', p => p.ports.length > 0],
    eligible: ['可结束', p => !!p.revision],
  };
  const search = query.trim().toLowerCase();
  const rows = all.filter(p => filters[filter][1](p) &&
    [p.name, p.pid, p.directory, ...p.ports].join(' ').toLowerCase().includes(search))
    .sort((a, b) => (value(b, order) ?? -1) - (value(a, order) ?? -1) ||
      (order === 'power_mw' ? (b.rates?.cpu ?? -1) - (a.rates?.cpu ?? -1) : 0) || a.pid - b.pid);
  return <>
    <section className="card activity-summary" aria-label="Codex 资源占用">
      <div className="section-heading">
        <h2>Codex 资源占用</h2>
        <label className="live-toggle"><input type="checkbox" checked={live} onChange={e => setLive(e.target.checked)} />每 5 秒刷新</label>
      </div>
      <dl>
        <div><dt>关联进程</dt><dd>{linked.length}</dd></div>
        {(['cpu', 'memory', 'power_mw'] as const).map(key => <div key={key}><dt>{metrics[key]}</dt><dd>{total(linked, key)}</dd></div>)}
      </dl>
      <p className="activity-note">{pending ? '正在采样…' : new Date(report.checked_at).toLocaleTimeString('zh-CN', { hour12: false })} · 采样 1 秒，仅汇总可读取的 Codex 进程数据。CPU 每核为 100%。</p>
      <div className="activity-links">
        <SleepStatus sleep={report.sleep} />
        {projectCount > 0 && <button aria-pressed={filter === 'project'} onClick={() => {
          setFilter(filter === 'project' ? 'all' : 'project');
          setQuery('');
        }}>{filter === 'project' ? '显示全部进程' : `仅项目匹配 · ${projectCount} 个进程`}</button>}
      </div>
    </section>
    <section className="card activity-list" aria-label="后台进程">
      <div className="activity-toolbar">
        <input type="search" aria-label="搜索进程" placeholder="进程、目录、PID 或端口" value={query} onChange={e => setQuery(e.target.value)} />
        <select aria-label="筛选进程" value={filter} onChange={e => setFilter(e.target.value)}>
          {Object.entries(filters).map(([key, [text, match]]) => <option key={key} value={key}>{text} · {all.filter(match).length}</option>)}
        </select>
        <select aria-label="降序排列" value={order} onChange={e => setOrder(e.target.value as Metric)}>
          {columns.map(key => <option key={key} value={key}>{metrics[key]} ↓</option>)}
        </select>
      </div>
      {notice && <p role="status" className="activity-note success">{notice}</p>}
      {!report.projects_available && <p className="activity-note warning">项目目录暂时不可用，仅显示 Codex 进程树。</p>}
      {filter === 'project' && <p className="activity-note">这些进程的工作目录与 Codex 项目相同，来源未确认，未计入上方汇总。</p>}
      {filter === 'repeated' && <p className="activity-note">不同任务可以同时使用同名工具，请核对工作目录和进程号。</p>}
      {rows.length ? <div className="activity-scroll">
        <table>
          <thead><tr><th>进程 · {rows.length}</th>{columns.map(k => <th key={k}>
            <button aria-pressed={order === k} onClick={() => setOrder(k)}>{metrics[k]}{order === k && ' ↓'}</button>
          </th>)}<th>操作</th></tr></thead>
          <tbody>{rows.map(p => <tr key={p.pid}>
            <td><strong>{p.name}</strong>
              <small>PID {p.pid}{p.directory && ` · ${p.directory}`}{p.ports.map(n => ' :' + n)}</small>
              {p.origin !== 'desktop' && <small className={p.origin === 'project' ? 'warning' : ''}>{origins[p.origin]}</small>}
            </td>
            {columns.map(k => <td key={k} data-label={metrics[k]}>{format(k, value(p, k))}</td>)}
            <td>{p.revision ? <button className="stop-process" aria-label={`结束 ${p.name} PID ${p.pid}`}
              disabled={pending} onClick={() => setTarget(p)}>结束</button>
              : <span className="muted" title={p.has_children ? '仍有子进程' : '此进程不支持直接结束'}>仅查看</span>}</td>
          </tr>)}</tbody>
        </table>
      </div> : <p className="activity-empty">{all.length ? '没有符合条件的进程' : '未检测到相关进程'}</p>}
    </section>
    {target && <ConfirmDialog title={`结束 ${target.name}？`} confirmLabel="确认结束" onCancel={() => setTarget(null)} onConfirm={() => void refresh(target)}>
      <p>{origins[target.origin]} · PID {target.pid} · 父进程 {target.parent} · 已运行 {format('seconds', target.seconds)}</p>
      <p>工作目录 {target.directory ?? '/'}{target.ports.length > 0 && ` · 监听端口 ${target.ports.join('、')}`}</p>
      {target.origin === 'project' && <p className="warning">仅工作目录与 Codex 项目一致，无法确认是谁启动了该服务。</p>}
      <p>结束此进程可能中断任务或本地服务，并丢失未保存的进度。请确认已不再使用。</p>
    </ConfirmDialog>}
  </>;
}
