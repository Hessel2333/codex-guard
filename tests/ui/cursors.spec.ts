import { expect, test, type Page } from '@playwright/test';
import { join } from 'node:path';
import release from '../../src/release.json' with { type: 'json' };

const captures = process.env.GUARD_SCREENSHOTS;

async function openDiagnostics(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('console', message => {
    if (['error', 'warning'].includes(message.type())) errors.push(message.text());
  });
  await page.addInitScript(version => {
    localStorage.setItem('guard.seenRelease', version);
    localStorage.setItem('guard.autoUpdateCheck', 'false');
    const calls: any[] = [];
    const state = { count: 2, hidden: 0, revision: 'initial', automatic: false, checked_at: Date.now(), error: null };
    Object.assign(window, {
      isTauri: true, __GUARD_MACOS__: true, calls, state,
      __TAURI_INTERNALS__: {
        invoke: async (name: string, args: any) => {
          calls.push({ name, args });
          switch (name) {
            case 'get_proxy_startup_intent': return null;
            case 'get_desktop_config_status': throw { code: 'DESKTOP_HOME', message: '没有配置目录', detail: '' };
            case 'inspect_cursors': return { ...state };
            case 'clear_cursors':
              if (args.revision !== state.revision) {
                throw { code: 'CURSOR_CHANGED', message: '指针或操控服务已变化，请刷新后重试', detail: '' };
              }
              state.count = 0; state.hidden = 0;
              return { ...state, revision: null };
            case 'set_cursor_auto_cleanup':
              state.automatic = args.enabled;
              return;
            default: throw Error('Unexpected command ' + name);
          }
        },
      },
    });
  }, release.version);
  await page.goto('/');
  await expect(page).toHaveURL('http://localhost:1420/');
  await expect(page).toHaveTitle('Codex Guard');
  await page.getByRole('button', { name: '诊断与修复' }).click();
  await expect(page.getByRole('heading', { name: '检测到 2 个虚拟指针' })).toBeVisible();
  await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  return errors;
}

const mutations = (page: Page) => page.evaluate(() => (window as any).calls.filter(
  (call: any) => !['get_proxy_startup_intent', 'get_desktop_config_status', 'inspect_cursors'].includes(call.name)));

test('Mac pointer cleanup requires confirmation, rechecks stale results and reports success', async ({ page }) => {
  const errors = await openDiagnostics(page);
  const clear = page.getByRole('button', { name: '清理残留指针' });
  const confirm = page.getByRole('button', { name: '确认清理' });
  await expect(page.getByRole('navigation').locator('[aria-current="page"]')).toHaveText('诊断与修复');
  if (captures) {
    await page.mouse.move(0, 0);
    await page.screenshot({ path: join(captures, 'cursor-mac.png'), animations: 'disabled' });
  }
  await clear.click();
  await expect(page.getByRole('dialog')).toContainText('可能中断');
  await page.keyboard.press('Escape');
  expect(await mutations(page)).toEqual([]);
  await clear.click();
  await page.evaluate(() => { (window as any).state.revision = 'changed'; });
  await confirm.click();
  await expect(page.getByRole('alert')).toContainText('已变化');
  await expect(clear).toBeDisabled();
  await page.getByRole('button', { name: '刷新' }).click();
  await clear.click();
  await confirm.click();
  await expect(page.getByText('已清理残留指针。')).toBeVisible();
  await expect(page.getByText('未发现虚拟指针')).toBeVisible();
  await expect(clear).toBeDisabled();
  expect(await mutations(page)).toEqual([
    { name: 'clear_cursors', args: { revision: 'initial', confirmed: true } },
    { name: 'clear_cursors', args: { revision: 'changed', confirmed: true } },
  ]);
  expect(errors).toEqual([]);
});

test('automatic cleanup is opt-in, and can be disabled even when identity verification fails', async ({ page }) => {
  const errors = await openDiagnostics(page);
  const toggle = page.getByLabel('退出 Codex 后自动清理残留指针');
  await expect(toggle).not.toBeChecked();
  await toggle.click();
  await page.getByRole('button', { name: '取消' }).click();
  await expect(toggle).not.toBeChecked();
  expect(await mutations(page)).toEqual([]);
  await toggle.click();
  await page.getByRole('button', { name: '开启自动清理' }).click();
  await expect(toggle).toBeChecked();
  await page.evaluate(() => { (window as any).state.error = { message: '无法验证操控服务的签名' }; });
  await page.getByRole('button', { name: '刷新' }).click();
  await expect(page.getByRole('alert')).toContainText('无法验证');
  await expect(page.getByRole('button', { name: '清理残留指针' })).toBeDisabled();
  await toggle.uncheck();
  await expect(toggle).not.toBeChecked();
  expect(await mutations(page)).toEqual([
    { name: 'set_cursor_auto_cleanup', args: { enabled: true } },
    { name: 'set_cursor_auto_cleanup', args: { enabled: false } },
  ]);
  expect(errors).toEqual([]);
});

test('Mac diagnostics handles a narrow window and refuses ambiguous cleanup', async ({ page }) => {
  const errors = await openDiagnostics(page);
  for (const width of [1100, 900, 768, 680, 390]) {
    await page.setViewportSize({ width, height: 800 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  }
  await page.setViewportSize({ width: 390, height: 900 });
  await page.mouse.move(0, 0);
  await expect(page.locator('footer')).toBeInViewport();
  if (captures) await page.screenshot({ path: join(captures, 'cursor-mobile.png'), animations: 'disabled' });
  await page.evaluate(() => { (window as any).state.revision = null; });
  await page.getByRole('button', { name: '刷新' }).click();
  await expect(page.getByText(/检测到多个操控服务/)).toBeVisible();
  await expect(page.getByRole('button', { name: '清理残留指针' })).toBeDisabled();
  expect(await mutations(page)).toEqual([]);
  expect(errors).toEqual([]);
});

test('returning from Safari detects hidden pointers and offers manual cleanup', async ({ page }) => {
  const errors = await openDiagnostics(page);
  await page.evaluate(() => {
    Object.assign((window as any).state, { count: 1, hidden: 1, revision: 'hidden' });
    window.dispatchEvent(new Event('focus'));
  });
  await expect(page.getByText('检测到 1 个隐藏的虚拟指针')).toBeVisible();
  await page.getByRole('button', { name: '清理残留指针' }).click();
  await expect(page.getByRole('dialog')).toContainText('正常使用时也可能保留隐藏窗口');
  expect(await mutations(page)).toEqual([]);
  await page.getByRole('button', { name: '确认清理' }).click();
  await expect(page.getByText('已清理残留指针。')).toBeVisible();
  expect(errors).toEqual([]);
});
