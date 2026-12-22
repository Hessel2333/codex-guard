import { useCallback, useEffect, useRef, useState } from 'react';
import { appError } from '../lib/api';
import { clearCursors, inspectCursors, setCursorAutoCleanup, type CursorStatus } from '../lib/desktop-api';
import { ConfirmDialog } from './ConfirmDialog';
import { Icon } from './Icon';

type Action = 'inspect' | 'clear' | 'enable' | 'disable';

export function CursorDiagnostics({ refreshKey, onBusyChange }: {
  refreshKey: number; onBusyChange: (busy: boolean) => void;
}) {
  const [status, setStatus] = useState<CursorStatus | null>(null);
  const [busy, setBusy] = useState<Action | null>(null);
  const [confirm, setConfirm] = useState<'clear' | 'enable' | null>(null);
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const pending = useRef(false);
  const run = useCallback(async (action: Action, revision?: string) => {
    if (pending.current || (action === 'clear' && !revision)) return;
    pending.current = true;
    onBusyChange(true);
    setBusy(action);
    setConfirm(null);
    setError('');
    setNotice('');
    try {
      if (action === 'enable' || action === 'disable') {
        const enabled = action === 'enable';
        await setCursorAutoCleanup(enabled);
        setStatus(current => current && { ...current, automatic: enabled });
      } else {
        const next = revision ? await clearCursors(revision) : await inspectCursors();
        setStatus(next);
        if (action === 'clear' && !next.error) {
          setNotice(next.count ? '操控服务已退出，仍检测到指针窗口。请检查是否有新任务。' : '已清理残留指针。');
        }
      }
    } catch (e) {
      setError(appError(e).message);
      if (action === 'clear' || action === 'inspect') setStatus(null);
    } finally {
      pending.current = false;
      setBusy(null);
      onBusyChange(false);
    }
  }, [onBusyChange]);

  useEffect(() => {
    let mounted = true;
    queueMicrotask(() => { if (mounted) void run('inspect'); });
    return () => { mounted = false; };
  }, [run, refreshKey]);

  useEffect(() => {
    if (confirm) return;
    const refresh = () => { void run('inspect'); };
    window.addEventListener('focus', refresh);
    return () => window.removeEventListener('focus', refresh);
  }, [confirm, run]);

  const problem = error || status?.error?.message;
  const available = status && !status.error;
  const count = available ? status.count : 0;
  const hidden = available ? status.hidden : 0;
  const revision = available && count > 0 ? status.revision : null;
  const title = busy === 'inspect' ? '正在检查指针…' : busy === 'clear' ? '正在清理指针…'
    : !available ? '暂时无法确认指针状态' : count && count === hidden ? `检测到 ${count} 个隐藏的虚拟指针`
    : count ? `检测到 ${count} 个虚拟指针` : '未发现虚拟指针';

  return <>
    <section className="card cursor-check" aria-labelledby="cursor-title">
      <div className="section-heading">
        <h2 id="cursor-title">电脑操控指针</h2>
        {status && <span className="muted">上次检查 {new Date(status.checked_at).toLocaleTimeString('zh-CN', { hour12: false })}</span>}
      </div>
      <div className="cursor-result">
        <span className="cursor-symbol"><Icon name="cursor" /></span>
        <div role="status">
          <h3>{title}</h3>
          {available && <p className="session-detail">{count && !revision
            ? '检测到多个操控服务。请在任务结束后退出多余的 Codex 实例，再刷新。'
            : hidden ? `其中 ${hidden} 个指针窗口当前隐藏，切回 Safari 等应用时可能重新出现。仅在任务结束后仍看到指针时清理。`
            : count ? '任务进行时也会显示指针。请先确认所有电脑和浏览器操控任务都已结束。'
            : '如果任务结束后屏幕上还留有指针，可以刷新再检查。'}</p>}
        </div>
        <button disabled={!!busy || !revision} className={revision ? 'primary-button' : ''}
          onClick={() => setConfirm('clear')}>清理残留指针</button>
      </div>
      {notice && <p className="session-detail" role="status">{notice}</p>}
      {problem && <p className="cursor-error" role="alert">{problem}</p>}
    </section>
    <section className="card cursor-auto" aria-labelledby="cursor-auto-title">
      <div className="section-heading"><h2 id="cursor-auto-title">自动清理</h2></div>
      <label className="update-toggle"><input type="checkbox" disabled={!status || !!busy || (!!status.error && !status.automatic)}
        checked={status?.automatic ?? false} onChange={e => e.target.checked ? setConfirm('enable') : void run('disable')} />
        退出 Codex 后自动清理残留指针
      </label>
      <p className="session-detail">Guard 每 30 秒检查一次。仅在 Codex 及相关工具退出后，连续两次发现指针可见且停在原位时清理。</p>
    </section>
    {confirm === 'clear' && revision && <ConfirmDialog title={`清理 ${count} 个虚拟指针？`} confirmLabel="确认清理"
      onCancel={() => setConfirm(null)} onConfirm={() => void run('clear', revision)}>
      {!!hidden && <p>包含 {hidden} 个隐藏的指针窗口。正常使用时也可能保留隐藏窗口。</p>}
      <p>清理会退出电脑操控服务，可能中断正在进行的电脑或浏览器操作。请确认所有操控任务都已结束。</p>
      <p>Codex 和浏览器会保持打开，下次操控时可重新启动服务。</p>
    </ConfirmDialog>}
    {confirm === 'enable' && <ConfirmDialog title="开启自动清理？" confirmLabel="开启自动清理"
      onCancel={() => setConfirm(null)} onConfirm={() => void run('enable')}>
      <p>退出 Codex 后，如果仍有残留指针，Guard 会在检查通过后自动退出对应的操控服务。</p>
      <p>如果还有其他工具在使用这项服务，操作可能中断。</p>
    </ConfirmDialog>}
  </>;
}
