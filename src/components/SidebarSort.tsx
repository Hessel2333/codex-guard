import { useCallback, useEffect, useRef, useState } from 'react';
import { appError } from '../lib/api';
import { sidebarSort, type DesktopSelection, type SidebarAction, type SidebarStatus } from '../lib/desktop-api';
import { ConfirmDialog } from './ConfirmDialog';

function date(timestamp: number) {
  const then = new Date(timestamp);
  return then.toLocaleString('zh-CN', {
    year: then.getFullYear() !== new Date().getFullYear() ? 'numeric' : undefined,
    month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false,
  });
}

export function SidebarSort({ selection, installing }: { selection: DesktopSelection; installing: boolean }) {
  const [state, setState] = useState<SidebarStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const [confirm, setConfirm] = useState(false);
  const request = useRef(0);
  const refresh = useCallback(async (action: SidebarAction) => {
    const id = ++request.current;
    if (action !== 'inspect') { setBusy(true); setMessage(''); }
    try {
      const next = await sidebarSort(selection, action);
      if (request.current !== id) return;
      if (!Array.isArray(next?.items)) { setError('暂时无法读取项目列表'); return; }
      setState(next);
      setError('');
      if (action === 'restore') setMessage('已恢复原顺序并关闭自动排序。');
      if (action === 'sort') setMessage('已按最近对话活动排序。');
    } catch (e) {
      if (request.current === id) setError(appError(e).message);
    } finally {
      if (request.current === id) setBusy(false);
    }
  }, [selection]);
  useEffect(() => {
    let active = true;
    queueMicrotask(() => { if (active) void refresh('inspect'); });
    return () => { active = false; ++request.current; };
  }, [refresh]);
  useEffect(() => {
    if (!state?.enabled || busy || confirm) return;
    const timer = window.setInterval(() => void refresh('inspect'), 10000);
    return () => window.clearInterval(timer);
  }, [state?.enabled, busy, confirm, refresh]);

  const problem = error || state?.error?.message;
  const blocked = busy || installing;
  const paused = state?.manual || Boolean(problem);
  return <section className="update-settings sidebar-sort" aria-labelledby="sidebar-sort-title">
    <div className="section-heading">
      <h3 id="sidebar-sort-title">Codex 侧边栏</h3>
      {state?.enabled && <span className={paused ? 'muted' : 'sort-on'}>{paused ? '已暂停' : '自动排序中'}</span>}
    </div>
    <label className="update-toggle">
      <input type="checkbox" checked={state?.enabled ?? false}
        disabled={blocked || !state || (!state.enabled && Boolean(state.error || state.manual))}
        onChange={e => void refresh(e.target.checked ? 'enable' : 'disable')} />
      按最近对话活动自动排列项目
    </label>
    <p className="settings-note">Guard 运行时每 {state?.interval ?? 30} 秒检查一次，只调整未置顶的本地项目。自定义分区保持原样。</p>
    {state && !state.error && <>
      <details>
        <summary>查看活动顺序 · {state.items.length} 个项目</summary>
        <div className="sort-preview">
          <ol aria-label="最近对话活动">{state.items.map(({ name, activity }, i) => <li key={i}>
            <span title={name}>{name}</span>
            {activity ? <time dateTime={new Date(activity).toISOString()}>{date(activity)}</time> : <span>暂无对话</span>}
          </li>)}</ol>
          <p className="settings-note">{state.pinned} 个置顶项目不参与排序</p>
        </div>
      </details>
    </>}
    {state && <p className="sort-home" title={state.home}>{state.home}</p>}
    {problem ? <p className="update-error" role="status">{problem} <button disabled={blocked} onClick={() => void refresh('inspect')}>重试</button></p>
      : state?.manual ? <p className="settings-note">Codex 目前使用手动排序。选择“按最新更新”后即可自动排列。</p>
      : <p className="settings-note" role="status">{message || (state?.pending ? '有新的项目顺序待同步' : state?.last_change ? '上次调整于 ' + date(state.last_change) : '')}</p>}
    <div className="card-actions">
      {state?.can_restore && <button disabled={blocked} onClick={() => setConfirm(true)}>恢复原顺序</button>}
      <button disabled={blocked || !state || state.manual || Boolean(state.error)} onClick={() => void refresh('sort')}>
        {busy ? '处理中…' : '立即排序'}
      </button>
    </div>
    {(state?.enabled || state?.can_restore) && <p className="settings-note">若 Codex 仍显示旧顺序，请在会话结束后重新打开 Codex。</p>}
    {confirm && <ConfirmDialog title="恢复原来的项目顺序？" confirmLabel="恢复并关闭自动排序"
      onCancel={() => setConfirm(false)} onConfirm={() => { setConfirm(false); void refresh('restore'); }}>
      <p>恢复备份中的项目顺序，保留新加入的项目、当前置顶区和自定义分区。</p>
    </ConfirmDialog>}
  </section>;
}
