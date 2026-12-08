import {renderAdmin,serveAdminAssets} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const html=process.env.ADMIN_UI_HTML?readFileSync(process.env.ADMIN_UI_HTML,'utf8'):renderAdmin();
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 for(const mode of ['admin','agent-disabled','agent-enabled','remote']){
  const role=mode.startsWith('agent')?'agent':mode;
  const permission={enabled:mode==='agent-enabled'};
  const page=await browser.newPage({viewport:{width:1440,height:1000}}),errors=[],posts=[],paths=[],deviceRequests=[];
  page.on('pageerror',e=>errors.push(e.message));
  const token='e30.'+Buffer.from(JSON.stringify({role,sub:role==='admin'?'test-admin':'agent-a'})).toString('base64url')+'.test';
  await page.addInitScript(t=>sessionStorage.setItem('token',t),token);
  await page.route('**/*',async r=>{
   if(new URL(r.request().url()).origin!=='http://permission-ui.test')return r.abort();
   const req=r.request(),requestUrl=new URL(req.url()),path=requestUrl.pathname;paths.push(path);
   if(path.endsWith('/devices'))deviceRequests.push(requestUrl);
   if(!path.startsWith('/api/'))return r.fulfill({contentType:'text/html',body:html});
   let data={list:[],total:0};
   if(path==='/api/agent/info')data={id:'agent-a',role,username:'agent-a',name:'代理商甲',player_license_permission:permission};
   if(path==='/api/admin/agents')data={list:[{id:'agent-a',username:'agent-a',role:'agent',status:'active',player_license_permission:permission}],total:1};
   if(path.endsWith('/devices'))data={list:[{id:'d1',device_id:'d1',serial:'SN-1001',fingerprint:'fp-1001',agent_name:'代理商甲',status:'active',is_online:1}],total:1};
   if(path==='/api/admin/player-licenses')data=[];
   if(path==='/api/admin/server-update-records')data={items:[],total:0};
   if(req.method()==='PATCH'||req.method()==='POST'){posts.push({path,body:req.postDataJSON()});}
   return r.fulfill({json:{code:0,data}});
  });
  await serveAdminAssets(page);
  await page.goto('http://permission-ui.test/admin'+(role==='admin'?'#agents':'?serial=SN-1001#player-licenses'),{waitUntil:'domcontentloaded',timeout:60000});
  await page.waitForFunction(()=>window.currentUser?.player_license_permission!==undefined);
  if(mode==='admin'){
   await page.locator('.btn-edit-agent').click();
   assert.equal(await page.locator('#edit-agent-player-permissions legend').textContent(),'播放器授权');
   assert.equal(await page.locator('#edit-agent-player-modules').count(),0);
   for(const width of [390,1440]){
    await page.setViewportSize({width,height:1000});
    for(const id of ['edit-agent-player-enabled','edit-agent-remote-access']){
     const box=await page.locator('#'+id).boundingBox();
     assert.equal(box.width,16);assert.equal(box.height,16);
    }
   }
   if(process.env.AGENT_DISPLAY_SCREENSHOT)await page.locator('#modal-edit-agent .modal').screenshot({path:process.env.AGENT_DISPLAY_SCREENSHOT});
   await page.locator('#edit-agent-player-enabled').check();
   await page.locator('#btn-confirm-edit-agent').click();
   await page.waitForFunction(()=>document.querySelector('#msg-edit-agent').textContent==='保存成功');
   assert.deepEqual(posts.at(-1).body.player_license_permission,{enabled:true});
   await page.locator('#edit-agent-player-enabled').uncheck();
   await page.locator('#btn-confirm-edit-agent').click();
   await page.waitForFunction(()=>document.querySelector('#msg-edit-agent').textContent==='保存成功');
   await page.waitForTimeout(100);
   assert.deepEqual(posts.at(-1).body.player_license_permission,{enabled:false});
  } else if(mode==='agent-enabled'){
   await page.waitForFunction(()=>document.querySelector('#panel-player-licenses').style.display!=='none' && document.querySelector('#player-device').value==='fp-1001');
   assert.equal(await page.locator('#tab-player-licenses').isVisible(),true);
   assert.equal(await page.locator('#tab-server-licenses').isVisible(),false);
   assert.deepEqual(await page.locator('#player-modules input:checked').evaluateAll(ns=>ns.map(n=>n.value)),['TV','霸屏','fusion','scene']);
   assert.equal(await page.locator('#player-modules input:disabled').count(),0);
   await page.locator('#player-customer').fill('测试客户');
   await page.locator('#player-quick-dates').getByRole('button',{name:'1 年',exact:true}).click();
   await page.locator('#player-license-issue').click();
   await page.waitForFunction(()=>document.querySelector('#player-license-message').textContent.includes('已发布'));
   assert.deepEqual(posts.at(-1).body.modules,['TV','霸屏','fusion','scene']);
   await page.locator('#tab-devices').click();
   await page.locator('.btn-player-license').click();
   assert.equal(new URL(page.url()).hash,'#player-licenses');
   await page.locator('#player-mode-batch').click();
   await page.waitForFunction(()=>document.querySelector('#player-batch-selection-status').textContent.includes('匹配 1 台'));
   assert.equal(await page.locator('#player-batch-agent-label').isVisible(),false);
   await page.locator('#player-batch-select-all').click();
   await page.locator('#player-license-issue').click();
   await page.locator('#player-batch-dialog').waitFor({state:'visible'});
   assert.match(await page.locator('#player-batch-preview').textContent(),/SN-1001/);
   await page.locator('#player-batch-close').click();
   assert.equal(paths.includes('/api/admin/devices'),false);
  } else if(mode==='agent-disabled'){
   await page.locator('#tab-devices').click();
   assert.equal(await page.locator('#dev-search-serial').isVisible(),true);
   assert.equal(await page.locator('#dev-search-fp').isVisible(),false);
   assert.equal(await page.locator('#dev-filter-agent').isVisible(),false);
   await page.locator('#dev-search-serial').fill('H202609171001');
   await page.locator('#btn-dev-search').click();
   await page.waitForTimeout(100);
   const searchRequest=deviceRequests.at(-1);
   assert.equal(searchRequest.pathname,'/api/agent/devices');
   assert.equal(searchRequest.searchParams.get('serial'),'H202609171001');
   assert.equal(searchRequest.searchParams.has('fingerprint'),false);
   assert.equal(searchRequest.searchParams.has('agent_id'),false);
   assert.equal(await page.locator('#devices-table tbody').getByText('SN-1001').count(),1);
  } else {
   assert.equal(await page.locator('#tab-player-licenses').isVisible(),false);
   assert.equal(await page.locator('#panel-player-licenses').isVisible(),false);
   assert.equal(paths.includes('/api/admin/player-licenses'),false);
  }
  assert.deepEqual(errors,[]);await page.close();
 }
 console.log('PASS permission editor, default deny, delegated agent navigation/issue/modules/device lookup, remote role denied');
}finally{await browser.close();}
