import { invoke } from '@tauri-apps/api/core';

// The native host sets this before the webview loads, including during development.
export const isMac = (window as Window & { __GUARD_MACOS__?: boolean }).__GUARD_MACOS__ === true;
export const canUpdate = !isMac || (window as Window & { __GUARD_CAN_UPDATE__?: boolean }).__GUARD_CAN_UPDATE__ === true;
export const configTitle = isMac ? '启动配置' : '桌面配置';
export const proxyTitle = isMac ? '代理' : '代理启动器';
export const chooseMacPath = (directory: boolean) => invoke<string | null>('choose_mac_path', { directory });
