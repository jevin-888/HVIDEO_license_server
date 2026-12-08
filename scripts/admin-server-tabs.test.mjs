import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
import {renderAdmin} from './admin-ui-fixture.mjs';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 for(const role of ['admin','agent']) {
  const page=await browser.newPage({viewport:{width:1440,height:950}}),calls=[];
  const errors=[];page.on('pageerror',e=>errors.push(e.message));
  await page.clock.install();
  await page.addInitScript(role=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role,sub:'test-user'}))+'.test'),role);
  await page.route('https://**',route=>route.abort());
  await page.route('http://tabs.test/**',route=>{
   const path=new URL(route.request().url()).pathname;
   if(!path.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:renderAdmin()});
   calls.push(path);let data={list:[],total:0};
   if(path==='/api/agent/info')data={role,username:'test-user'};
   if(path==='/api/admin/server-registrations'||path==='/api/admin/server-licenses')data=[];
   if(path==='/api/admin/server-update-records')data={items:[],total:0,page:1,pageSize:20};
   return route.fulfill({json:{code:0,data}});
  });
  await page.goto('http://tabs.test/admin#devices');
  await page.clock.fastForward(31000);
  assert.equal(calls.some(p=>p.startsWith('/api/admin/server-')),false);
  const unique=await page.evaluate(()=>{const ids=[...document.querySelectorAll('[id]')].map(e=>e.id);return ids.length===new Set(ids).size;});
  assert.equal(unique,true);
  assert.equal(await page.locator('#panel-server-licenses').evaluate(e=>e.parentElement.className),'main');
  assert.equal(await page.locator('#panel-server-updates').evaluate(e=>e.parentElement.className),'main');
  if(role==='admin') {
   await page.locator('#tab-server-licenses').click();await page.waitForFunction(()=>document.querySelector('#registry-refresh-status').textContent.includes('每 15 秒'));
   await page.locator('#venue-name').fill('保留输入');
   await page.locator('#tab-server-updates').click();await page.waitForFunction(()=>document.querySelector('#history-summary').textContent.includes('0 记录'));
   const licenses=calls.filter(p=>p==='/api/admin/server-licenses').length;
   await page.clock.fastForward(31000);
   assert.equal(calls.filter(p=>p==='/api/admin/server-licenses').length,licenses);
   await page.locator('#tab-server-licenses').click();assert.equal(await page.locator('#venue-name').inputValue(),'保留输入');
   await page.locator('#tab-devices').click();const count=calls.filter(p=>p.startsWith('/api/admin/server-')).length;
   await page.clock.fastForward(31000);assert.equal(calls.filter(p=>p.startsWith('/api/admin/server-')).length,count);
   assert.equal(await page.locator('#device-serial').evaluate(e=>getComputedStyle(e).width),'160px');
   assert.equal(new URL(page.url()).pathname,'/admin');assert.equal(await page.locator('iframe').count(),0);
  } else {
   await page.evaluate(()=>location.hash='server-updates');
   await page.waitForFunction(()=>location.hash==='#devices');
   assert.equal(await page.locator('#tab-server-updates').isVisible(),false);
   assert.equal(calls.some(p=>p.startsWith('/api/admin/server-')),false);
  }
  assert.deepEqual(errors,[]);await page.close();
 }
 console.log('PASS integrated navigation, unique IDs, panel ownership, draft preservation, off-tab polling paused, isolated styles and agent restrictions');
}finally{await browser.close();}
