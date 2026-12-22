import { test, expect } from '@playwright/test';
import { join } from 'node:path';
import release from '../../src/release.json' with { type: 'json' };

test('Mac launches with the selected config, guards edits, and checks saved proxy ports', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => {
    if (['error', 'warning'].includes(message.type())) errors.push(message.text());
  });
  await page.addInitScript(version => {
    localStorage.setItem('guard.seenRelease', version);
    localStorage.setItem('guard.autoUpdateCheck', 'false');
    const exe = '/Applications/ChatGPT.app/Contents/MacOS/ChatGPT';
    const calls: { name: string; args: any }[] = [];
    let settings = { http_proxy: 'http://127.0.0.1:7890', all_proxy: 'socks5://127.0.0.1:7890', no_proxy: 'localhost,127.0.0.1,::1', app_path: null };
    Object.assign(window, { __GUARD_MACOS__: true, __GUARD_CAN_UPDATE__: true, isTauri: true, guardCalls: calls,
      __TAURI_INTERNALS__: { invoke: async (name: string, args: any) => {
        calls.push({ name, args });
        switch (name) {
          case 'mac_update_location': return 'ready';
          case 'get_proxy_startup_intent': return null;
          case 'choose_mac_path': return args.directory ? '/Users/demo/Work Profile' : '/Applications/ChatGPT.app';
          case 'get_desktop_config_status': {
            const home = args.selection.home ?? '/Users/demo/.codex';
            return {
              home, home_source: args.selection.home ? 'selected' : 'default',
              config_path: home + '/config.toml', config_exists: true, revision: 'v1', settings: [],
              target: { executable: exe, cli_path: '/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex',
                identity: 'bundle', running_pids: [1234], unverified_processes: 0 },
              history: [], backup_path: '/Users/demo/Library/Application Support/Codex Guard/desktop-config'
            };
          }
          case 'get_proxy_status': return {
            settings, executable: exe, processes: [{ name: 'ChatGPT', pid: 1234, managed: true, path: exe, started_unix_ms: 1000 }]
          };
          case 'get_proxy_logs': return { current: '', legacy: '' };
          case 'save_proxy_settings': settings = args.settings; return settings;
          case 'check_proxy_ports': return [true, false];
          case 'launch_desktop_config': return { pid: 1235, proxy_enabled: args.request.use_proxy };
          default: throw Error('Unexpected command ' + name);
        }
      } }
    });
  }, release.version);
  await page.goto('/');
  await expect(page).toHaveTitle('Codex Guard');
  await expect(page.getByRole('heading', { name: '启动配置' })).toBeVisible();
  await expect(page.getByText('/Users/demo/.codex/config.toml')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const captures = process.env.GUARD_SCREENSHOTS;
  if (captures) await page.screenshot({ path: join(captures, 'mac-config.png'), fullPage: true });
  await page.getByText('选择其他配置目录').click();
  await page.getByRole('button', { name: '选择文件夹…' }).click();
  await expect(page.getByText('/Users/demo/Work Profile/config.toml')).toBeVisible();
  await page.getByLabel('使用已保存的代理').uncheck();
  await page.getByRole('button', { name: '代理', exact: true }).click();
  await expect(page.getByText('Codex 正在运行')).toBeVisible();
  await expect(page.getByText(/Windows|管理员启动|桌面快捷方式|\.exe/)).toHaveCount(0);
  if (captures) await page.screenshot({ path: join(captures, 'mac-proxy.png'), fullPage: true });
  await page.getByRole('button', { name: '选择应用…' }).click();
  await expect(page.getByLabel('Codex 桌面应用')).toHaveValue('/Applications/ChatGPT.app');
  await page.getByLabel('HTTP / HTTPS 代理').fill('http://127.0.0.1:7897');
  await page.getByRole('button', { name: '启动配置', exact: true }).click();
  await page.getByRole('button', { name: '取消', exact: true }).click();
  await page.getByRole('button', { name: '检查代理端口' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'HTTP 端口可连接 · ALL_PROXY 端口无法连接' })).toBeVisible();
  await expect(page.getByRole('button', { name: '使用代理启动', exact: true })).toBeDisabled();
  await page.getByRole('button', { name: '保存设置' }).click();
  await expect(page.getByText(/代理设置已保存/)).toBeVisible();
  await page.getByRole('button', { name: '重启', exact: true }).click();
  await page.getByRole('button', { name: '取消', exact: true }).click();
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await page.getByRole('button', { name: '启动配置', exact: true }).click();
  await expect(page.getByText('/Users/demo/Work Profile/config.toml')).toBeVisible();
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(0);
  await expect(page.getByLabel('使用已保存的代理')).not.toBeChecked();
  await page.getByLabel('使用已保存的代理').check();
  await page.getByRole('button', { name: '启动此配置' }).click();
  await expect(page.getByRole('dialog')).toContainText('同时使用已保存的代理');
  await page.getByRole('button', { name: '确认启动' }).click();
  await expect(page.getByText(/Codex 已使用此配置启动/)).toBeVisible();
  await page.getByRole('button', { name: '设置', exact: true }).click();
  await expect(page.getByRole('dialog')).not.toContainText(/Windows/);
  await expect(page.getByRole('heading', { name: '应用更新' })).toBeVisible();
  await expect(page.getByLabel('自动检查更新')).not.toBeChecked();
  await page.keyboard.press('Escape');
  const calls = await page.evaluate(() => (window as any).guardCalls);
  expect(calls.filter((call: any) => /launch|stop|updater|get_codex_status/.test(call.name))).toEqual([
    { name: 'launch_desktop_config', args: { request: {
      selection: { home: '/Users/demo/Work Profile' }, revision: 'v1', target_identity: 'bundle', use_proxy: true, confirmed: true
    } } }
  ]);
  expect(calls.find((call: any) => call.name === 'save_proxy_settings').args.settings.http_proxy).toBe('http://127.0.0.1:7897');
  for (const tab of ['启动配置', '代理']) {
    await page.getByRole('button', { name: tab, exact: true }).click();
    for (const width of [1100, 680, 390]) {
      await page.setViewportSize({ width, height: 780 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    }
  }
  expect(errors).toEqual([]);
});

test('Mac checks on startup, protects edits, confirms installation and restarts Guard only on success', async ({ page }) => {
  await page.clock.install();
  await page.addInitScript(version => {
    const actions: string[] = [];
    let failures = 1;
    Object.assign(window, {
      isTauri: true, __GUARD_MACOS__: true, __GUARD_CAN_UPDATE__: true, actions,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (name: string, args: any) => {
          actions.push(name);
          switch (name) {
            case 'mac_update_location': return 'ready';
            case 'get_proxy_startup_intent': return null;
            case 'get_proxy_status': return { settings: { http_proxy: 'http://127.0.0.1:7890',
              all_proxy: 'socks5://127.0.0.1:7890', no_proxy: 'localhost', app_path: null }, processes: [] };
            case 'get_proxy_logs': return { current: '', legacy: '' };
            case 'plugin:updater|check': return { rid: 10, version: '9.0.0', currentVersion: version, body: '更新说明示例', rawJson: {} };
            case 'plugin:updater|download_and_install':
              args.onEvent.onmessage({ event: 'Started', data: { contentLength: 10 } });
              args.onEvent.onmessage({ event: 'Progress', data: { chunkLength: 5 } });
              args.onEvent.onmessage({ event: 'Finished' });
              if (failures-- > 0) throw Error('signature verification failed');
              return null;
            case 'restart_guard_after_update': return null;
            case 'plugin:resources|close': return null;
            case 'get_desktop_config_status': throw { code: 'DESKTOP_HOME', message: '没有配置目录', detail: '' };
            default: throw Error(name);
          }
        }
      }
    });
  }, release.version);
  await page.goto('/');
  await page.getByRole('button', { name: '知道了' }).click();
  await page.getByRole('button', { name: '代理', exact: true }).click();
  await page.clock.fastForward(4000);
  await expect(page.getByText('Codex Guard 9.0.0 已可更新')).toBeVisible();
  await page.getByLabel('HTTP / HTTPS 代理').fill('http://127.0.0.1:7891');
  const view = page.getByRole('button', { name: '查看更新', exact: true });
  const install = page.getByRole('button', { name: '下载并安装更新' });
  await view.click();
  await expect(install).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.reload();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.clock.fastForward(4000);
  await view.click();
  await expect(page.getByLabel('自动检查更新')).toBeChecked();
  await install.click();
  await page.getByRole('button', { name: '取消', exact: true }).click();
  const calls = () => page.evaluate(() => (window as any).actions.filter((name: string) => /download|restart|launch_codex/.test(name)));
  expect(await calls()).toEqual([]);
  await install.click();
  await page.getByRole('button', { name: '安装并重启' }).click();
  await expect(page.getByRole('dialog').getByRole('alert')).toContainText('signature verification failed');
  expect(await calls()).toEqual(['plugin:updater|download_and_install']);
  await install.click();
  await page.getByRole('button', { name: '安装并重启' }).click();
  await expect(page.getByText(/更新已安装/)).toBeVisible();
  expect(await calls()).toEqual(['plugin:updater|download_and_install', 'plugin:updater|download_and_install', 'restart_guard_after_update']);
});

for (const mode of ['readOnly', 'otherVolume', 'changedBeforeDownload', 'osError30'] as const) {
  test(`Mac update offers installation help without retrying a blocked location: ${mode}`, async ({ page }) => {
    await page.addInitScript(({ version, mode }) => {
      localStorage.setItem('guard.seenRelease', version);
      localStorage.setItem('guard.autoUpdateCheck', 'false');
      const actions: string[] = [];
      let versionChecked = false;
      Object.assign(window, {
        isTauri: true, __GUARD_MACOS__: true, __GUARD_CAN_UPDATE__: true, actions,
        __TAURI_INTERNALS__: {
          transformCallback: () => 1,
          invoke: async (name: string, args: any) => {
            switch (name) {
              case 'get_proxy_startup_intent': return null;
              case 'get_desktop_config_status': throw { code: 'DESKTOP_HOME', message: '未选择配置目录', detail: '' };
              case 'mac_update_location':
                if (mode === 'changedBeforeDownload') return versionChecked ? 'readOnly' : 'ready';
                return mode === 'osError30' ? 'ready' : mode;
              case 'plugin:updater|check':
                versionChecked = true;
                return { rid: 1, version: '9.0.0', currentVersion: version, body: '更新内容', rawJson: {} };
              case 'plugin:updater|download_and_install':
                actions.push('download');
                throw Error('Read-only file system (os error 30)');
              case 'restart_guard_after_update': actions.push('restart'); return null;
              case 'open_mac_install_help': actions.push(args.version ?? 'Applications'); return null;
              default: throw Error(name);
            }
          }
        }
      });
    }, { version: release.version, mode });
    await page.goto('/');
    await page.getByRole('button', { name: '设置', exact: true }).click();
    await page.getByRole('button', { name: '检查更新' }).click();
    const install = page.getByRole('button', { name: '下载并安装更新' });
    if (mode === 'osError30' || mode === 'changedBeforeDownload') {
      await install.click();
      await page.getByRole('button', { name: '安装并重启' }).click();
    }
    const guide = page.getByRole('dialog').getByRole('alert');
    await expect(guide).toContainText(mode === 'otherVolume' ? '启动磁盘' : '当前位置只读');
    await expect(guide).not.toContainText('os error');
    await expect(install).toHaveCount(0);
    await page.getByRole('button', { name: '打开「应用程序」' }).click();
    await page.getByRole('button', { name: '前往新版下载页' }).click();
    expect(await page.evaluate(() => (window as any).actions)).toEqual([
      ...(mode === 'osError30' ? ['download'] : []), 'Applications', '9.0.0'
    ]);
    if (mode === 'readOnly') await page.screenshot({ path: 'test-results/mac-install-guide.png' });
  });
}
