import { canUpdate, isMac } from './platform';
import { useCallback, useEffect, useRef, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { check, type Update } from '@tauri-apps/plugin-updater';
import release from '../release.json';

export const AUTO_KEY = 'guard.autoUpdateCheck';
export const SEEN_KEY = 'guard.seenRelease';
function read(key: string): string | null { try { return localStorage.getItem(key); } catch { return null; } }
function save(key: string, value: string) { try { localStorage.setItem(key, value); } catch { /* Session state remains usable. */ } }

type MacLocation = 'ready' | 'readOnly' | 'otherVolume' | 'unknown';
const checkLocation = () => invoke<MacLocation>('mac_update_location').catch(() => 'unknown' as const);

export function useUpdates() {
  const [location, setLocation] = useState<MacLocation | null>(isMac && canUpdate ? null : 'ready');
  useEffect(() => {
    if (!isMac || !canUpdate || !isTauri()) return;
    let active = true;
    void checkLocation().then(value => { if (active) setLocation(value); });
    return () => { active = false; };
  }, []);
  const [automatic, setAutomaticState] = useState(() => canUpdate && read(AUTO_KEY) !== 'false');
  const [showNotes, setShowNotes] = useState(() => isTauri() && read(SEEN_KEY) !== release.version);
  const [available, setAvailable] = useState<Update | null>(null);
  const [phase, setPhase] = useState<'idle' | 'checking' | 'downloading' | 'installing'>('idle');
  const [message, setMessage] = useState('');
  const [error, setError] = useState('');
  const [progress, setProgress] = useState<number | null>(null);
  const lock = useRef(false);
  const resource = useRef<Update | null>(null);
  const checkNow = useCallback(async () => {
    if (lock.current) return;
    if (!isTauri() || !canUpdate) { setError('请在支持更新的桌面应用中检查更新。'); return; }
    lock.current = true; setPhase('checking'); setError(''); setMessage('');
    try {
      const update = await check({ timeout: 20000 });
      const old = resource.current;
      resource.current = update; setAvailable(update);
      if (old) void old.close().catch(() => {});
      setMessage(update ? `发现新版本 ${update.version}` : '当前已是最新版本。');
    } catch (e) { setError(`检查更新失败，请检查网络后重试。${String(e)}`); }
    finally { lock.current = false; setPhase('idle'); }
  }, []);
  useEffect(() => {
    if (!automatic || !isTauri()) return;
    const start = window.setTimeout(() => void checkNow(), 3000);
    const interval = window.setInterval(() => void checkNow(), 6 * 60 * 60 * 1000);
    return () => { clearTimeout(start); clearInterval(interval); };
  }, [automatic, checkNow]);
  const openInstallHelp = async (version?: string) => {
    try { await invoke('open_mac_install_help', { version: version ?? null }); }
    catch (e) { setError(String(e)); }
  };
  const install = async () => {
    if (lock.current || !resource.current || location !== 'ready') return;
    lock.current = true; setPhase('downloading'); setProgress(null); setError(''); setMessage('');
    let total = 0, received = 0;
    try {
      if (isMac) {
        const current = await checkLocation();
        setLocation(current);
        if (current !== 'ready') return;
      }
      await resource.current.downloadAndInstall(event => {
        if (event.event === 'Started') { total = event.data.contentLength ?? 0; received = 0; }
        if (event.event === 'Progress') { received += event.data.chunkLength; setProgress(total ? Math.min(100, Math.round(received / total * 100)) : null); }
        if (event.event === 'Finished') setPhase('installing');
      }, { timeout: 120000 });
      if (isMac) {
        setAvailable(null);
        resource.current = null;
        setMessage('更新已安装，正在重新打开 Codex Guard。');
        await invoke('restart_guard_after_update').catch(() => {
          setMessage('更新已安装，请退出并重新打开 Codex Guard。');
        });
      } else {
        setMessage('安装程序已启动。安装完成后请重新打开 Codex Guard。');
      }
    } catch (e) {
      // A mounted volume can change state between preflight and installation.
      const detail = String(e);
      if (isMac && /read-only file system|os error 30\b|\bEROFS\b/i.test(detail)) setLocation('readOnly');
      else if (isMac && /cross-device|os error 18\b|\bEXDEV\b/i.test(detail)) setLocation('otherVolume');
      else setError(`更新未完成，可重试。${detail}`);
    }
    finally { lock.current = false; setPhase('idle'); }
  };
  return { automatic, setAutomatic: (value: boolean) => { save(AUTO_KEY, String(value)); setAutomaticState(value); },
    showNotes, closeNotes: () => { save(SEEN_KEY, release.version); setShowNotes(false); },
    openNotes: () => setShowNotes(true), location, openInstallHelp, available, phase, message, error, progress, checkNow, install,
    version: release.version, notes: release.notes };
}
export type Updates = ReturnType<typeof useUpdates>;
