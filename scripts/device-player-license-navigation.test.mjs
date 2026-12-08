import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
  const page=await browser.newPage({viewport:{width:1440,height:1000}});
  const token='e30.'+Buffer.from(JSON.stringify({role:'admin',sub:'test-admin'})).toString('base64url')+'.test';
  await page.addInitScript(t=>sessionStorage.setItem('token',t),token);
  await page.route('https://**',r=>r.abort());
  await page.route('http://device-ui.test/**',async r=>{
    const req=r.request(),path=new URL(req.url()).pathname;
    if(!path.startsWith('/api/'))return r.fulfill({contentType:'text/html',body:renderAdmin()});
    let data=[];
    if(path==='/api/agent/info')data={role:'admin',username:'test-admin'};
    else if(path==='/api/admin/devices')data={list:[{id:'d1',serial:'SN-1001',fingerprint:'fp-1001',agent_name:'代理商甲',status:'active',is_online:1}],total:1};
    else if(path==='/api/admin/player-licenses')data=[];
    else if(path==='/api/admin/agents')data={list:[],total:0};
    else if(path==='/api/admin/server-update-records')data={items:[],total:0,page:1,pageSize:20};
    return r.fulfill({json:{code:0,data}});
  });
  await page.goto('http://device-ui.test/admin#devices',{waitUntil:'domcontentloaded'});
  await page.waitForSelector('.btn-player-license');
  await page.locator('.btn-player-license').click();
  assert.equal(new URL(page.url()).hash,'#player-licenses');
  assert.equal(new URL(page.url()).searchParams.get('serial'),'SN-1001');
  assert.equal(new URL(page.url()).searchParams.get('supplier'),'代理商甲');
  await page.waitForFunction(()=>document.querySelector('#player-device-serial')?.value==='SN-1001');
  await page.waitForFunction(()=>document.querySelector('#player-supplier')?.value==='代理商甲');
  console.log('PASS device list authorization jump carries serial and agent supplier');
} finally { await browser.close(); }
