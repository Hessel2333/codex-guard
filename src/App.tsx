import { isMac, configTitle, proxyTitle } from './lib/platform';
import type { DesktopSelection } from './lib/desktop-api';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { AppError, CodexStatus } from './types';
import { appError, detect, repairPath } from './lib/api';
import { ConfirmDialog } from './components/ConfirmDialog';
import { ReleaseNotes } from './components/ReleaseNotes';
import { useUpdates } from './lib/useUpdates';
import { Icon } from './components/Icon';
import { Overview } from './components/Overview';
import { ProcessActivity } from './components/ProcessActivity';
import { CursorDiagnostics } from './components/CursorDiagnostics';
import { Diagnostics } from './components/Diagnostics';
import { ProxyLauncher } from './components/ProxyLauncher';
import { DesktopConfig } from './components/DesktopConfig';
import { proxyStartupIntent } from './lib/proxy-api';
import { Settings, type Theme } from './components/Settings';
import './App.css';

function initialTheme(): Theme {
  try { const value = localStorage.getItem('theme'); return value === 'light' || value === 'dark' ? value : 'system'; }
  catch { return 'system'; }
}

export default function App() {
  const updates = useUpdates();
  const [status, setStatus] = useState<CodexStatus | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);
  const [repairTarget, setRepairTarget] = useState<CodexStatus | null>(null);
  const [repairing, setRepairing] = useState(false);
  const [repairError, setRepairError] = useState<AppError | null>(null);
  const [repairNotice, setRepairNotice] = useState('');
  const [tab, setTab] = useState<'overview' | 'diagnostics' | 'proxy' | 'desktop'>(isMac ? 'desktop' : 'overview');
  const [proxyRefresh, setProxyRefresh] = useState(0);
  const [selection, setSelection] = useState<DesktopSelection>({ home: null });
  const [useProxy, setUseProxy] = useState(true);
  const [proxyDirty, setProxyDirty] = useState(false);
  const [proxyBusy, setProxyBusy] = useState(false);
  const [desktopRefresh, setDesktopRefresh] = useState(0);
  const [desktopBusy, setDesktopBusy] = useState(false);
  const [desktopDirty, setDesktopDirty] = useState(false);
  const [nextTab, setNextTab] = useState<typeof tab | null>(null);
  const [diagnosticRefresh, setDiagnosticRefresh] = useState(0);
  const [diagnosticBusy, setDiagnosticBusy] = useState(false);
  const [activity, setActivity] = useState(false);
  const macDiagnostics = isMac && tab === 'diagnostics';
  const healthTab = !isMac && (tab === 'overview' || tab === 'diagnostics');
  const pageBusy = desktopBusy || proxyBusy || diagnosticBusy;
  const working = busy || pageBusy;
  const navigate = (next: typeof tab) => { if ((desktopDirty || proxyDirty) && next !== tab) setNextTab(next); else setTab(next); };
  const [startupIntent, setStartupIntent] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [theme, setTheme] = useState<Theme>(initialTheme);
  const pending = useRef(false);
  const refresh = useCallback(async () => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    setError(null);
    setRepairError(null);
    setRepairNotice('');
    try { setStatus(await detect()); }
    catch (e) { setError(appError(e)); setStatus(null); }
    finally { pending.current = false; setBusy(false); }
  }, []);
  const runRepair = async () => {
    if (pending.current || !repairTarget) return;
    const target = repairTarget;
    setRepairTarget(null);
    pending.current = true; setBusy(true); setRepairing(true); setRepairError(null); setRepairNotice('');
    try {
      const result = await repairPath(target);
      setStatus(result.status);
      setRepairNotice(result.changed
        ? `启动路径已修复并核验。请重新启动 Codex；已运行的终端需重新打开，必要时注销后登录。${result.notification_sent ? '' : ' Windows 环境变更通知未完成，但路径已保存。'}`
        : '路径已经一致，无需修改。');
    } catch (e) {
      setRepairError(appError(e));
      try { setStatus(await detect()); } catch { setStatus(null); }
    } finally { pending.current = false; setBusy(false); setRepairing(false); }
  };
  useEffect(() => { if (!isMac) void refresh(); }, [refresh]);
  useEffect(() => { window.scrollTo(0, 0); }, [tab]);
  useEffect(() => { void proxyStartupIntent().then(intent => {
    if (intent === 'normal' || intent === 'admin') { setStartupIntent(intent); setTab('proxy'); }
  }).catch(() => { /* Desktop-required errors are displayed by the active page. */ }); }, []);
  useEffect(() => {
    const query = matchMedia('(prefers-color-scheme: dark)');
    const apply = () => { document.documentElement.dataset.theme = theme === 'system' ? query.matches ? 'dark' : 'light' : theme; };
    apply();
    query.addEventListener('change', apply);
    try { localStorage.setItem('theme', theme); } catch { /* Theme still applies if storage is unavailable. */ }
    return () => query.removeEventListener('change', apply);
  }, [theme]);
  const page = {
    desktop: { title: configTitle, description: '选择配置目录，管理指令和运行偏好。', refresh: () => setDesktopRefresh(n => n + 1) },
    proxy: { title: isMac ? proxyTitle : '代理启动', description: '管理代理设置、进程与启动日志。', refresh: () => setProxyRefresh(n => n + 1) },
    overview: { title: '运行概览', description: '安装状态与启动路径，在一个地方掌握。', refresh },
    diagnostics: isMac
      ? { title: '诊断与修复', description: '检查操控指针、后台进程和能耗。', refresh: () => setDiagnosticRefresh(n => n + 1) }
      : { title: '安装诊断', description: '查看当前用户的 Codex 安装与 CLI 信息。', refresh },
  }[tab];
  const configButton = <button disabled={pageBusy} aria-current={tab === 'desktop' ? 'page' : undefined} onClick={() => navigate('desktop')}><Icon name={isMac ? 'sliders' : 'settings'} />{configTitle}</button>;
  return <div className={isMac ? 'app-shell mac' : 'app-shell'}>
    <aside className="sidebar">
      <div className="brand"><img src="/guard.png" alt="" /><div><h1>Codex Guard</h1><p>桌面工作台</p></div></div>
      <p className="nav-label">工作空间</p>
    <nav className="tabs" aria-label="主导航">
      {isMac ? configButton : <>
        <button disabled={pageBusy} aria-current={tab === 'overview' ? 'page' : undefined} onClick={() => navigate('overview')}><Icon name="shield" />运行概览</button>
        <button disabled={pageBusy} aria-current={tab === 'diagnostics' ? 'page' : undefined} onClick={() => navigate('diagnostics')}><Icon name="check" />安装诊断</button>
      </>}
      <button disabled={pageBusy} aria-current={tab === 'proxy' ? 'page' : undefined} onClick={() => navigate('proxy')}><Icon name={isMac ? 'network' : 'chevron'} />{proxyTitle}</button>
      {isMac ? <button disabled={pageBusy} aria-current={macDiagnostics ? 'page' : undefined} onClick={() => navigate('diagnostics')}><Icon name="cursor" />诊断与修复</button> : configButton}
    </nav>
    <div className="sidebar-bottom"><p><span className="local-dot" />本地工作空间</p><small>{isMac ? '启动配置与代理管理' : '启动检查与代理管理'}</small><button onClick={() => setSettingsOpen(true)}><Icon name="settings" />设置</button></div>
    </aside>
    <div className="workspace">
    <header className="app-header">
      <div><h2>{page.title}</h2><p>{page.description}</p></div>
      <button disabled={working} onClick={page.refresh}>
        <Icon name="refresh" className={working ? 'spinning' : ''} />{working ? diagnosticBusy ? '正在处理…' : '正在检查…' : '刷新'}
      </button>
    </header>
    <main aria-busy={busy || diagnosticBusy}>
      {updates.available && <section className="card update-banner"><span>Codex Guard {updates.available.version} 已可更新</span><button onClick={() => setSettingsOpen(true)}>查看更新</button></section>}
      {healthTab && repairing && <section className="card" role="status">正在修复并核验启动路径…</section>}
      {healthTab && repairNotice && <section className="card" role="status">{repairNotice}</section>}
      {healthTab && repairError && <section className="card error-card" role="alert"><h2>{repairError.message}</h2><p>{repairError.detail}</p><code>{repairError.code}</code><div className="card-actions"><button disabled={busy} onClick={() => void refresh()}>重新检测</button></div></section>}
      <div className="sr-only" role="status">{busy ? '正在检查 Codex 启动状态' : error ? error.message : status ? `检查完成： ${status.health.replace(/_/g, ' ')}` : ''}</div>
      {healthTab && error && <section className="card error-card" role="alert"><p className="section-label">暂时无法检测</p><h2><span className="status-dot danger" />{error.message}</h2><p>{error.detail}</p><code>{error.code}</code><div className="card-actions"><button onClick={() => void refresh()} disabled={busy}>重试</button></div></section>}
      {healthTab && !status && !error && !repairError && <section className="card health-card loading"><p className="section-label">Codex 启动状态</p><h2><span className="status-dot neutral" />正在检查安装…</h2><p className="health-description">正在读取当前 Windows 用户的应用包和 CLI 路径。</p></section>}
      {healthTab && status && (tab === 'overview' ? <Overview status={status} busy={busy} onRepair={() => setRepairTarget(status)} showDiagnostics={() => setTab('diagnostics')} /> : <Diagnostics status={status} />)}
      {macDiagnostics && <>
        <div className="diagnostic-switch" role="group" aria-label="诊断项目">
          <button disabled={diagnosticBusy} aria-pressed={!activity} onClick={() => setActivity(false)}>操控指针</button>
          <button disabled={diagnosticBusy} aria-pressed={activity} onClick={() => setActivity(true)}>后台进程与能耗</button>
        </div>
        {activity ? <ProcessActivity selection={selection} refreshKey={diagnosticRefresh} onBusyChange={setDiagnosticBusy} />
          : <CursorDiagnostics refreshKey={diagnosticRefresh} onBusyChange={setDiagnosticBusy} />}
      </>}
      {tab === 'proxy' && <ProxyLauncher onBusyChange={setProxyBusy} onDirtyChange={setProxyDirty} refreshKey={proxyRefresh} startupIntent={startupIntent} onIntentHandled={() => setStartupIntent(null)} />}
      {tab === 'desktop' && <DesktopConfig selection={selection} setSelection={setSelection} useProxy={useProxy} setUseProxy={setUseProxy} refreshKey={desktopRefresh} onBusyChange={setDesktopBusy} onDirtyChange={setDesktopDirty} />}
    </main>
    <footer>{macDiagnostics ? <>
      <span>{activity ? '仅可结束当前用户的指定进程' : '仅检查当前用户的操控指针'}</span>
      <span>{activity ? '不会自动结束进程' : '不读取屏幕内容'}</span>
    </> : <>
      <span>{working ? '正在处理…' : tab === 'desktop' ? '配置修改前自动备份' : tab === 'proxy' ? '系统代理保持不变' : status ? `上次检查： ${new Date(status.checked_at_unix_ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}` : '尚未完成检查'}</span>
      <span>{tab === 'proxy' ? '仅对启动的进程设置代理' : tab === 'desktop' ? '不修改桌面安装包' : '检测与用户级路径修复'}</span>
    </>}</footer>
    </div>
    {settingsOpen && <Settings selection={selection} theme={theme} setTheme={setTheme} close={() => setSettingsOpen(false)} updates={updates}
      installBlocked={desktopDirty || proxyDirty || pageBusy || repairing} />}
    {updates.showNotes && !settingsOpen && !repairTarget && <ReleaseNotes version={updates.version} notes={updates.notes} close={updates.closeNotes} />}
    {nextTab && <ConfirmDialog title={'离开' + (tab === 'proxy' ? proxyTitle : configTitle)} confirmLabel="放弃修改并离开" onCancel={() => setNextTab(null)} onConfirm={() => { setDesktopDirty(false); setProxyDirty(false); setTab(nextTab); setNextTab(null); }}><p>当前有未保存的修改。离开此页面会放弃这些修改，已保存的文件不会改变。</p></ConfirmDialog>}
    {repairTarget && <ConfirmDialog title="修复启动路径" confirmLabel="确认修复" onConfirm={() => void runRepair()} onCancel={() => setRepairTarget(null)}>
      <p>将当前 Windows 用户的 CODEX_CLI_PATH 保存为当前 Codex 内置 CLI 路径，无需管理员权限。</p>
      <dl className="path-list"><div><dt>当前路径</dt><dd><code>{repairTarget.current_cli_path || '未设置'}</code></dd></div><div><dt>修复为</dt><dd><code>{repairTarget.expected_cli_path}</code></dd></div></dl>
      <p>已运行的 Codex 和终端需要重新打开；本次操作不会结束进程。</p>
    </ConfirmDialog>}
  </div>;
}

