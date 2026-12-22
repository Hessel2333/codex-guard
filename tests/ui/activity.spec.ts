import { expect, test, type Page } from '@playwright/test';
import { join } from 'node:path';
import release from '../../src/release.json' with { type: 'json' };

const captures = process.env.GUARD_SCREENSHOTS;
async function openActivity(page: Page) {
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('console', msg => { if (['warning', 'error'].includes(msg.type())) errors.push(msg.text()); });
  await page.addInitScript(version => {
    localStorage.setItem('guard.seenRelease', version);
    localStorage.setItem('guard.autoUpdateCheck', 'false');
    const tool = { pid: 315, parent: 312, name: 'XcodeBuildMCP', directory: 'garden',
      origin: 'desktop', ports: [] as number[], seconds: 270, memory: 105 * 2 ** 20,
      rates: { cpu: 0.5, wakeups: 1, power_mw: 8 }, revision: 'one', has_children: false };
    const report = {
      checked_at: Date.now(), projects_available: true,
      sleep: [{ pid: 520, name: 'Music', display: false, system: true }],
      processes: [
        tool, { ...tool, pid: 316, revision: 'two', seconds: 4800, origin: 'cli' },
        { ...tool, pid: 317, name: 'Node.js', directory: 'aevum', origin: 'project', ports: [4173], revision: 'project',
          seconds: 339000, rates: { cpu: 1, wakeups: 37, power_mw: 90 } },
        { ...tool, pid: 312, name: 'Codex CLI', parent: 306, directory: null, has_children: true,
          revision: null, rates: { cpu: 4.3, wakeups: 22, power_mw: 135 } },
        { ...tool, pid: 306, name: 'ChatGPT', parent: 1, directory: null, revision: null, rates: null, memory: null },
      ],
    };
    const state = { stale: false, reads: 0, stops: [] as unknown[], report };
    Object.assign(window, {
      isTauri: true, __GUARD_MACOS__: true, state,
      __TAURI_INTERNALS__: { invoke: async (name: string, args: any) => {
        switch (name) {
          case 'get_proxy_startup_intent': return null;
          case 'get_desktop_config_status': throw { code: 'DESKTOP_HOME', message: '没有配置目录', detail: '' };
          case 'inspect_cursors': return { count: 0, hidden: 0, revision: null, automatic: false, checked_at: Date.now(), error: null };
          case 'inspect_activity': state.reads++; return structuredClone(report);
          case 'stop_activity':
            state.stops.push(args);
            if (state.stale) throw { code: 'ACTIVITY_STALE', message: '进程或监听端口已变化，请刷新后重新确认', detail: '' };
            report.processes = report.processes.filter(p => p.revision !== args.revision);
            return;
          default: throw Error('Unexpected command ' + name);
        }
      }},
    });
  }, release.version);
  await page.goto('/');
  await expect(page).toHaveURL('http://localhost:1420/');
  await expect(page).toHaveTitle('Codex Guard');
  await page.getByRole('button', { name: '诊断与修复' }).click();
  await page.getByRole('button', { name: '后台进程与能耗' }).click();
  await expect(page.getByRole('heading', { name: 'Codex 资源占用' })).toBeVisible();
  await expect(page.locator('vite-error-overlay')).toHaveCount(0);
  return errors;
}

test('resource totals exclude project hints, supports sorting, filtering and sleep assertions', async ({ page }) => {
  const errors = await openActivity(page);
  const totals = page.locator('.activity-summary dd');
  await expect(totals).toHaveText(['4', '5.3%', '315 MiB', '151 mW']);
  const list = page.locator('.activity-list tbody tr');
  await expect(list.first()).toContainText('Codex CLI');
  await expect(list.last()).toContainText('—');
  await expect(page.locator('.stop-process')).toHaveCount(3);
  await page.getByText(/正在阻止休眠/).click();
  await expect(page.locator('.sleep-status')).toContainText('Music');
  await page.getByRole('button', { name: '运行时间' }).click();
  await expect(list.first()).toContainText('aevum');
  const filter = page.getByLabel('筛选进程');
  await page.getByRole('button', { name: /仅项目匹配/ }).click();
  await expect(list).toHaveCount(1);
  await expect(page.getByText(/来源未确认/)).toBeVisible();
  await filter.selectOption('repeated');
  await expect(list).toHaveCount(2);
  await filter.selectOption('long');
  await expect(list).toHaveCount(2);
  await filter.selectOption('ports');
  await expect(list).toHaveCount(1);
  await page.getByLabel('搜索进程').fill('garden');
  await expect(page.getByText('没有符合条件的进程')).toBeVisible();
  expect(errors).toEqual([]);
});

test('cancel, stale result, reconfirm and rescan a single project listener', async ({ page }) => {
  const errors = await openActivity(page);
  await page.getByLabel('搜索进程').fill('4173');
  const stop = page.getByRole('button', { name: '结束 Node.js PID 317' });
  const confirm = page.getByRole('button', { name: '确认结束' });
  await stop.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('无法确认');
  await expect(dialog).toContainText('监听端口 4173');
  await page.keyboard.press('Escape');
  expect(await page.evaluate(() => (window as any).state.stops)).toEqual([]);
  await stop.click();
  await page.evaluate(() => { (window as any).state.stale = true; });
  await confirm.click();
  await expect(page.getByRole('alert')).toContainText('已变化');
  await expect(stop).toHaveCount(0);
  await page.evaluate(() => { (window as any).state.stale = false; });
  await page.getByText('重新检测').click();
  await stop.click();
  await confirm.click();
  await expect(page.getByText('Node.js（PID 317）已退出。')).toBeVisible();
  await expect(stop).toHaveCount(0);
  const call = { selection: { home: null }, revision: 'project', confirmed: true };
  expect(await page.evaluate(() => (window as any).state.stops)).toEqual([call, call]);
  expect(errors).toEqual([]);
});

test('sampling is opt-in and pauses during confirmation and after leaving', async ({ page }) => {
  await page.clock.install();
  const errors = await openActivity(page);
  const reads = () => page.evaluate(() => (window as any).state.reads);
  await page.clock.fastForward(6000);
  expect(await reads()).toBe(1);
  await page.getByLabel('每 5 秒刷新').check();
  await page.clock.fastForward(5000);
  await expect.poll(reads).toBe(2);
  await page.getByRole('button', { name: '结束 Node.js PID 317' }).click();
  await page.clock.fastForward(6000);
  expect(await reads()).toBe(2);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: '操控指针', exact: true }).click();
  await page.clock.fastForward(6000);
  expect(await reads()).toBe(2);
  expect(errors).toEqual([]);
});

for (const width of [1100, 981, 680, 390]) {
  test('process list fits ' + width, async ({ page }) => {
    await page.setViewportSize({ width, height: 780 });
    await page.emulateMedia({ colorScheme: width === 680 ? 'dark' : 'light' });
    const errors = await openActivity(page);
    await page.mouse.move(0, 0);
    if (captures) await page.screenshot({ path: join(captures, 'activity-' + width + '.png'), animations: 'disabled' });
    for (const selector of ['html', 'main', '.activity-scroll']) {
      expect(await page.locator(selector).evaluate(el => el.scrollWidth - el.clientWidth), selector).toBeLessThanOrEqual(1);
    }
    expect(errors).toEqual([]);
  });
}
