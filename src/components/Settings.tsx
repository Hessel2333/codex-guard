import type { DesktopSelection } from '../lib/desktop-api';
import { SidebarSort } from './SidebarSort';
import { canUpdate, isMac } from '../lib/platform';
import { useEffect, useRef, useState } from 'react';
import { ConfirmDialog } from './ConfirmDialog';
import { Icon } from './Icon';
import type { Updates } from '../lib/useUpdates';
export type Theme = 'system' | 'light' | 'dark';

export function Settings({ theme, setTheme, close, updates, installBlocked, selection }: {
  selection: DesktopSelection;
  theme: Theme; setTheme: (theme: Theme) => void; close: () => void; updates: Updates; installBlocked: boolean;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [confirmVersion, setConfirmVersion] = useState<string | null>(null);
  const needsMove = updates.location !== null && updates.location !== 'ready';
  const installing = updates.phase === 'downloading' || updates.phase === 'installing';
  useEffect(() => { dialog.current?.showModal(); }, []);
  return <dialog ref={dialog} onClose={close} onCancel={e => { if (installing) e.preventDefault(); }}
    onClick={e => { if (!installing && e.target === e.currentTarget) dialog.current?.close(); }} aria-labelledby="settings-title">
    <div className="dialog-heading"><h2 id="settings-title">设置</h2><button disabled={installing} aria-label="关闭设置" onClick={() => dialog.current?.close()}><Icon name="close" /></button></div>
    <label className="theme-setting">外观<select value={theme} onChange={e => setTheme(e.target.value as Theme)}><option value="system">{isMac ? '跟随系统' : '跟随 Windows'}</option><option value="light">浅色</option><option value="dark">深色</option></select></label>
    <SidebarSort selection={selection} installing={installing} />
    <section className="update-settings" aria-labelledby="update-title">
      <div className="section-heading"><h3 id="update-title">应用更新</h3><span className="muted">当前版本 {updates.version}</span></div>
      {canUpdate ? <>
        <label className="update-toggle"><input type="checkbox" checked={updates.automatic} onChange={e => updates.setAutomatic(e.target.checked)} />自动检查更新</label>
        <p className="settings-note">启动时及每 6 小时检查一次。确认后才会下载并安装更新。</p>
        {needsMove && <div className="install-guide" role="alert">
          <strong>{updates.location === 'readOnly' ? '当前位置只读，无法直接更新' :
            updates.location === 'otherVolume' ? '请将应用移到启动磁盘' : '无法确认应用的安装位置'}</strong>
          <p>退出 Codex Guard，在访达中把下载或解压得到的 Codex Guard.app 拖入「应用程序」。从那里重新打开，再检查更新。已保存的配置会保留。</p>
          <div className="card-actions">
            <button onClick={() => void updates.openInstallHelp()}>打开「应用程序」</button>
            {updates.available && <button onClick={() => void updates.openInstallHelp(updates.available!.version)}>前往新版下载页</button>}
          </div>
        </div>}
      </> : <p className="settings-note">请使用 Apple 芯片版 Codex Guard.app 检查和安装更新。</p>}
      <div className="card-actions">
        {canUpdate && <button disabled={updates.phase !== 'idle'} onClick={() => void updates.checkNow()}>检查更新</button>}
        <button disabled={installing} onClick={() => { close(); updates.openNotes(); }}>查看本次更新内容</button>
      </div>
      {updates.phase !== 'idle' && <p role="status">{updates.phase === 'checking' ? '正在检查更新…' : updates.phase === 'installing' ? '正在验证签名并安装更新…' : `正在下载更新…${updates.progress === null ? '' : ` ${updates.progress}%`}`}</p>}
      {updates.phase === 'downloading' && <progress max={100} value={updates.progress ?? undefined} aria-label="更新下载进度" />}
      {updates.message && <p role="status">{updates.message}</p>}
      {updates.error && <p className="update-error" role="alert">{updates.error}</p>}
      {updates.available && <div className="update-available">
        <h4>新版本 {updates.available.version}</h4>
        <div className="release-notes">{updates.available.body || '此版本未提供更新说明。'}</div>
        {!needsMove && installBlocked && <p className="settings-note">请先完成当前操作并保存修改，再安装更新。</p>}
        {updates.location === 'ready' && <button className="primary-button" disabled={installBlocked || updates.phase !== 'idle'}
          onClick={() => { if (isMac) setConfirmVersion(updates.available!.version); else void updates.install(); }}>下载并安装更新</button>}
      </div>}
    </section>
    <p className="settings-note">Codex Guard · {isMac ? '启动配置与代理管理' : '启动诊断与代理启动器'}</p>
    {confirmVersion && confirmVersion === updates.available?.version && <ConfirmDialog
      title={`安装 Codex Guard ${confirmVersion}？`} confirmLabel="安装并重启" onCancel={() => setConfirmVersion(null)}
      onConfirm={() => { setConfirmVersion(null); if (!installBlocked) void updates.install(); }}>
      <p>更新完成后会重新打开 Codex Guard。正在运行的 Codex 会话不受影响。</p>
    </ConfirmDialog>}
  </dialog>;
}
