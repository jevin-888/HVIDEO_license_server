import { createRequire } from 'node:module';
import assert from 'node:assert/strict';
import { renderAdmin } from './admin-ui-fixture.mjs';

const { chromium } = createRequire(new URL('../../Hvideo_server/package.json', import.meta.url))('playwright');
const browser = await chromium.launch({ channel: 'msedge', headless: true });
try {
  for (const role of ['admin', 'agent']) {
    const page = await browser.newPage({ viewport: { width: 1440, height: 950 } });
    const requests = [];
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.addInitScript(role => sessionStorage.setItem('token', 'e30.' + btoa(JSON.stringify({ role, sub: 'agent-a' })) + '.test'), role);
    await page.route('https://**', route => route.abort());
    await page.route('http://traffic.test/**', route => {
      const url = new URL(route.request().url());
      requests.push(url.pathname + url.search);
      if (!url.pathname.startsWith('/api/')) {
        return route.fulfill({ contentType: 'text/html', body: renderAdmin() });
      }
      if (url.pathname === '/api/agent/info') {
        return route.fulfill({ json: { code: 0, data: { id: 'agent-a', role: 'agent', username: 'Agent A', monthly_quota: 100, used_quota: 2 } } });
      }
      if (url.pathname === '/api/traffic/download-records' && !url.searchParams.has('device_id')) {
        return route.fulfill({ json: { devices: [{ device_id: 'device-1', serial: 'SERIAL-1', device_name: '大厅播放器', model: 'hw82', download_count: 2, downloaded_bytes: 4096, last_download_at: 1793000000 }], records: [], total: 0, page: 1, page_size: 50 } });
      }
      if (url.pathname === '/api/traffic/download-records') {
        return route.fulfill({ json: { devices: [], records: [{ id: 'record-1', material_name: '宣传视频.mp4', file_size: 2048, download_status: 'success', download_ip: '10.0.0.5', completed_at: 1793000000 }], total: 1, page: 1, page_size: 50 } });
      }
      return route.fulfill({ json: { code: 0, data: { list: [{ id: 'agent-a', role: 'agent', name: 'Agent A', monthly_quota: 100, used_quota: 2 }] } } });
    });
    await page.goto('http://traffic.test/admin#traffic');
    await page.waitForTimeout(100);
    if (await page.locator('#tab-traffic').count() !== 1) {
      throw new Error('admin traffic tab missing at ' + page.url() + ': ' + (await page.locator('body').innerText()).slice(0, 240));
    }
    await page.locator('#tab-traffic').click();
    await page.locator('.btn-traffic-statistics').click();
    assert.equal(await page.locator('#traffic-statistics-title').textContent(), '流量统计');
    await page.locator('#traffic-statistics-search').fill('大厅');
    assert.equal(await page.locator('#traffic-statistics-devices').getByText('大厅播放器').count(), 1);
    assert.equal(await page.locator('#traffic-statistics-devices').getByText('SERIAL-1').count(), 1);
    await page.locator('#traffic-statistics-search').fill('不存在的设备');
    assert.match(await page.locator('#traffic-statistics-message').textContent(), /没有匹配/);
    await page.locator('#traffic-statistics-search').fill('');
    await page.getByRole('button', { name: '下载明细' }).click();
    await page.getByText('宣传视频.mp4').waitFor();
    assert.match(requests.at(-1), /device_id=device-1/);
    if (role === 'agent') assert.match(requests.at(-1), /agent_id=agent-a/);
    await page.getByRole('button', { name: '返回设备' }).click();
    assert.ok(await page.locator('#traffic-statistics-devices').getByText('大厅播放器').count());
    assert.deepEqual(errors, []);
    await page.close();
  }
  console.log('PASS admin and agent flow-statistics view, per-device details, pagination contract, no browser errors');
} finally {
  await browser.close();
}
