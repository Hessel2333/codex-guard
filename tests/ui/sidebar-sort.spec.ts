import { test, expect, type Page } from '@playwright/test';
import release from '../../src/release.json' with { type: 'json' };

async function setup(page: Page, manual = false) {
  await page.addInitScript(({ version, manual }) => {
    localStorage.setItem('guard.seenRelease', version);
    localStorage.setItem('guard.autoUpdateCheck', 'false');
    const calls: string[] = [];
    const data = {
      enabled: manual, home: '/Users/demo/.codex', can_restore: false, manual, pending: true,
      interval: 30, last_change: null as number | null, pinned: 3, error: null,
      items: [{ name: 'TravelRadar', activity: 1796806156682 }, { name: 'Sample', activity: null }],
    };
    Object.assign(window, {
      isTauri: true, __GUARD_MACOS__: true, __GUARD_CAN_UPDATE__: true,
      sortCalls: calls, __TAURI_INTERNALS__: { invoke: async (cmd: string, args: any) => {
        if (cmd === 'get_desktop_config_status') return {
          home: data.home, config_path: data.home + '/config.toml', home_source: 'default', config_exists: true,
          revision: 'r1', settings: [], history: [], target: null, backup_path: '/tmp/backup',
        };
        if (cmd !== 'sidebar_sort') return null;
        calls.push(args.action);
        if (args.action === 'enable' || args.action === 'sort') {
          data.pending = false; data.can_restore = true; data.last_change = Date.now();
          if (args.action === 'enable') data.enabled = true;
        }
        if (args.action === 'restore') { data.can_restore = false; data.last_change = null; data.pending = true; }
        if (args.action === 'restore' || args.action === 'disable') data.enabled = false;
        return structuredClone(data);
      } },
    });
  }, { version: release.version, manual });
  await page.goto('/');
  await page.getByRole('button', { name: '设置', exact: true }).click();
}

test('sidebar sort is opt-in, keeps its setting and confirms restore', async ({ page }) => {
  await setup(page);
  const toggle = page.getByLabel('按最近对话活动自动排列项目');
  await expect(toggle).not.toBeChecked();
  await expect(page.getByText('有新的项目顺序待同步')).toBeVisible();
  expect(await page.evaluate(() => (window as any).sortCalls)).toEqual(['inspect']);
  await toggle.check();
  await expect(page.getByText('自动排序中')).toBeVisible();
  await page.getByText('查看活动顺序', { exact: false }).click();
  await expect(page.getByText('TravelRadar')).toBeVisible();
  await expect(page.getByText('暂无对话')).toBeVisible();
  await expect(page.getByText('3 个置顶项目不参与排序')).toBeVisible();
  await page.screenshot({ path: 'test-results/sidebar-sort.png' });
  await page.getByRole('button', { name: '关闭设置' }).click();
  await page.getByRole('button', { name: '设置', exact: true }).click();
  await expect(toggle).toBeChecked();
  await page.getByText('立即排序').click();
  await expect(page.getByText('已按最近对话活动排序。')).toBeVisible();
  await page.getByText('恢复原顺序', { exact: true }).click();
  await page.getByRole('button', { name: '取消', exact: true }).click();
  await expect(toggle).toBeChecked();
  await page.getByText('恢复原顺序', { exact: true }).click();
  await page.getByText('恢复并关闭自动排序').click();
  await expect(toggle).not.toBeChecked();
  await expect(page.getByText('已恢复原顺序并关闭自动排序。')).toBeVisible();
  expect(await page.evaluate(() => (window as any).sortCalls.filter((v: string) => v !== 'inspect'))).toEqual(['enable','sort','restore']);
});

test('manual mode pauses writes but allows disabling at minimum window size', async ({ page }) => {
  await page.setViewportSize({ width: 680, height: 580 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await setup(page, true);
  await expect(page.getByText('已暂停')).toBeVisible();
  await expect(page.getByText('立即排序')).toBeDisabled();
  const dialog = page.getByRole('dialog');
  expect(await dialog.evaluate(node => node.scrollWidth <= node.clientWidth)).toBe(true);
  await page.getByLabel('按最近对话活动自动排列项目').uncheck();
  await expect(page.getByLabel('按最近对话活动自动排列项目')).toBeDisabled();
  await expect(page.getByText('检查更新', { exact: true })).toBeEnabled();
});
