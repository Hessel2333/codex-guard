import { invoke, isTauri } from '@tauri-apps/api/core';
import type { AppError, LaunchReceipt } from '../types';

export const desktopKeys = ['developer_instructions', 'model_reasoning_effort', 'approval_policy', 'sandbox_mode'] as const;
export type DesktopKey = typeof desktopKeys[number];
export interface DesktopSelection { home: string | null }
export interface DesktopEdit { key: DesktopKey; value: string | null }
export interface DesktopTarget {
  executable: string; cli_path: string; desktop_version: string | null; identity: string; source: 'manual' | 'discovered';
  running_pids: number[]; unverified_processes: number;
}
export interface DesktopSetting { key: DesktopKey; value: string | null; advanced: boolean }
export interface DesktopHistory {
  id: string; created_at: number; operation: string; state: string; can_restore: boolean; note: string;
}
export interface DesktopStatus {
  home: string; home_source: 'selected' | 'environment' | 'default'; home_runtime_verified: boolean;
  config_path: string; config_exists: boolean; revision: string | null; settings: DesktopSetting[];
  config_error: AppError | null; external_manager: boolean; target: DesktopTarget | null;
  target_error: AppError | null; history: DesktopHistory[]; history_error: AppError | null;
  backup_path: string; checked_at: number;
}
export interface DesktopChange { key: DesktopKey; before: string | null; after: string | null }
export interface DesktopPreview {
  home: string; revision: string; target_identity: string; after_revision: string;
  changes: DesktopChange[]; operation: 'apply' | 'restore'; snapshot_id: string | null;
}
export interface DesktopProbe {
  home: string; revision: string; target_identity: string;
  evidence: { cli_version: string; checked_at: number; verified_keys: string[]; scope: string; active_session_verified: boolean };
}
export interface DesktopResult {
  receipt: { changed: boolean; snapshot_id: string | null; revision: string };
  verification: DesktopProbe;
}
function call<T>(name: string, args: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return Promise.reject({ code: 'DESKTOP_REQUIRED', message: '请打开 Codex Guard 桌面应用', detail: '此页面需要访问本机 Codex 安装和配置。' } satisfies AppError);
  return invoke<T>(name, args);
}
export const desktopStatus = (selection: DesktopSelection) => call<DesktopStatus>('get_desktop_config_status', { selection });
export interface SessionReport {
  checked_at: number;
  candidates: { id: string; project: string; modified: number; open: boolean }[];
  selected: string | null;
  source: 'environment' | 'only_open' | 'selected' | 'choose';
  turn: {
    timestamp: string;
    instruction: 'turn' | 'message' | 'context' | 'different' | 'historical' | 'unknown' | 'unset';
    effort: string | null; approval: string | null; sandbox: string | null;
  } | null;
}
export const inspectSession = (status: DesktopStatus, threadId: string | null) =>
  call<SessionReport>('inspect_desktop_session', {
    selection: { home: status.home }, revision: status.revision, targetIdentity: status.target?.identity, threadId,
  });
export interface DesktopLaunchRequest { selection: DesktopSelection; revision: string; target_identity: string; use_proxy: boolean; confirmed: boolean }
export const launchDesktop = (request: DesktopLaunchRequest) => call<LaunchReceipt>('launch_desktop_config', { request });
export const previewDesktop = (selection: DesktopSelection, status: DesktopStatus, edits: DesktopEdit[]) => call<DesktopPreview>('preview_desktop_config', { selection, revision: status.revision, targetIdentity: status.target?.identity, edits });
export const previewDesktopRestore = (selection: DesktopSelection, status: DesktopStatus, snapshotId: string) => call<DesktopPreview>('preview_desktop_restore', { selection, revision: status.revision, targetIdentity: status.target?.identity, snapshotId });
export const verifyDesktop = (selection: DesktopSelection, status: DesktopStatus) => call<DesktopProbe>('verify_desktop_config', { selection, revision: status.revision, targetIdentity: status.target?.identity });
export const applyDesktop = (selection: DesktopSelection, preview: DesktopPreview, edits: DesktopEdit[]) => call<DesktopResult>('apply_desktop_config', { request: { selection, revision: preview.revision, target_identity: preview.target_identity, edits, confirmed: true } });
export const restoreDesktop = (selection: DesktopSelection, preview: DesktopPreview) => call<DesktopResult>('restore_desktop_config', { request: { selection, revision: preview.revision, target_identity: preview.target_identity, snapshot_id: preview.snapshot_id, confirmed: true } });

export type SidebarAction = 'inspect' | 'enable' | 'disable' | 'sort' | 'restore';
export interface SidebarStatus {
  enabled: boolean; home: string; interval: number; can_restore: boolean; manual: boolean;
  pending: boolean; last_change: number | null; pinned: number; error: AppError | null;
  items: { name: string; activity: number | null }[];
}
export const sidebarSort = (selection: DesktopSelection, action: SidebarAction) =>
  call<SidebarStatus>('sidebar_sort', { selection, action });

export interface CursorStatus {
  count: number; hidden: number; revision: string | null; automatic: boolean; checked_at: number; error: AppError | null;
}
export const inspectCursors = () => call<CursorStatus>('inspect_cursors', {});
export const clearCursors = (revision: string) => call<CursorStatus>('clear_cursors', { revision, confirmed: true });
export const setCursorAutoCleanup = (enabled: boolean) => call<void>('set_cursor_auto_cleanup', { enabled });

export interface ActivityProcess {
  pid: number; parent: number; name: string; origin: 'desktop' | 'cli' | 'project';
  directory: string | null; seconds: number; ports: number[]; memory: number | null;
  rates: { cpu: number; wakeups: number; power_mw: number | null } | null;
  revision: string | null; has_children: boolean;
}
export interface ActivityReport {
  checked_at: number; projects_available: boolean; processes: ActivityProcess[];
  sleep: { pid: number; name: string; system: boolean; display: boolean }[] | null;
}
export const inspectActivity = (selection: DesktopSelection) => call<ActivityReport>('inspect_activity', { selection });
export const stopActivity = (selection: DesktopSelection, revision: string) =>
  call<void>('stop_activity', { selection, revision, confirmed: true });
