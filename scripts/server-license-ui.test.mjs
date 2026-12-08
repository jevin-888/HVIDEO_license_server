import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import {mkdirSync,readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const require=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url));
const {chromium}=require('playwright');
const root=new URL('../',import.meta.url);
const adminHtml=process.env.ADMIN_UI_HTML ? readFileSync(process.env.ADMIN_UI_HTML,'utf8') : renderAdmin();
const browser=await chromium.launch({channel:'msedge',headless:true});
try{
 const page=await browser.newPage({viewport:{width:1440,height:1000},acceptDownloads:true});let attempts=[],records=[],failOnce=true,downloads=0;
 const machine='AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222';
 let registrations=[{machineCode:machine,firstSeen:Math.floor(Date.now()/1000),lastSeen:Math.floor(Date.now()/1000),online:true}];
 page.on('download',()=>downloads++);
 await page.clock.install();
 const testToken='e30.'+Buffer.from(JSON.stringify({role:'admin',sub:'test-admin'})).toString('base64url')+'.test';
 await page.addInitScript(token=>sessionStorage.setItem('token',token),testToken);
 await page.route('**/*',async route=>{
  if(new URL(route.request().url()).origin!=='http://license-ui.test')return route.abort();
  const req=route.request(),path=new URL(req.url()).pathname;
  if(path.startsWith('/api/')){
   assert.equal(req.headers().authorization,'Bearer '+testToken);
   if(path==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test-admin'}}});
   if(path==='/api/admin/agents')return route.fulfill({json:{code:0,data:{list:[],total:0}}});
   if(path==='/api/admin/server-update-records')return route.fulfill({json:{code:0,data:{items:[],total:0,page:1,pageSize:20}}});
   if(path==='/api/admin/server-registrations')return route.fulfill({json:{code:0,data:registrations}});
   if(req.method()==='POST'){
    const body=req.postDataJSON();attempts.push(body);
    if(failOnce){failOnce=false;return route.abort('failed');}
    const licenseId='ui-test-'+attempts.length;records.unshift({...body.input,sequence:attempts.length,licenseId,archivedAt:body.input.issuedAt,filePath:'云端档案 / server.lic'});
    return route.fulfill({json:{code:0,data:{licenseId,content:'isolated-ui-proof',fileName:'server.lic'}}});
   }
   return route.fulfill({json:{code:0,data:path.endsWith('/file')?{content:'isolated-ui-proof',fileName:'server.lic'}:records}});
  }
  return route.fulfill({contentType:'text/html',body:adminHtml});
 });
 await page.goto('http://license-ui.test/admin#server-licenses');
 assert.equal(await page.locator('#input-channel-count').inputValue(),'1');
 assert.deepEqual(await page.locator('#license-modules input:checked').evaluateAll(nodes=>nodes.map(n=>n.value)),['TV','投屏','霸屏','effects','scene']);
 const optionalModules=['scene','cave','stage','vod'];
 assert.deepEqual(await page.locator('#license-modules input').evaluateAll(nodes=>nodes.map(n=>n.value)),['TV','投屏','霸屏','fusion','effects',...optionalModules]);
 for(const module of optionalModules)assert.equal(await page.locator(`#license-modules input[value="${module}"]`).isChecked(),module==='scene');
 assert.equal(await page.locator('#license-layers input:checked').count(),5);
 assert.equal(await page.locator('#generate-button').isDisabled(),true);
 assert.equal(await page.locator('#machine-code').getAttribute('readonly'),'');
 await page.locator('[data-archive-filter="pending"]').click();
 await page.locator('.archive-item.pending').click();
 assert.equal(await page.locator('#machine-code').inputValue(),machine);
 for(const [id,value] of Object.entries({'venue-name':'<img src=x onerror=alert(1)> 测试场所','contact':'测试','phone':'000','address':'隔离测试地址'}))await page.locator('#'+id).fill(value);
 await page.clock.fastForward(16000);
 assert.equal(await page.locator('#venue-name').inputValue(),'<img src=x onerror=alert(1)> 测试场所');
 assert.equal(await page.locator('#machine-code').inputValue(),machine);
 await page.locator('[data-archive-filter="all"]').click();
 for(const module of optionalModules)await page.locator(`#license-modules input[value="${module}"]`).check();
 // The player-license panel is mounted in the same admin document. Its
 // similarly named inputs must never leak into a server-license request.
 await page.locator('#player-modules input[value="TV"]').check();
 await page.locator('#player-layers input[value="1"]').check();
 const playerModulesBefore=await page.locator('#player-modules input:checked').evaluateAll(nodes=>nodes.map(node=>node.value));
 await page.locator('#cloud-update-enabled').check();await page.locator('[data-cloud-months="1"]').click();
 const expiry=await page.locator('#cloud-update-expires').inputValue();assert(expiry);
 await page.locator('#generate-button').click();await page.waitForFunction(()=>document.getElementById('message').textContent.includes('Failed to fetch'));
 await page.locator('#generate-button').click();await page.waitForFunction(()=>document.getElementById('message').textContent.includes('云端授权已发布'));
 await page.waitForFunction(()=>!document.querySelector('.archive-item.pending'));
 assert.equal(downloads,0);
 await page.waitForFunction(()=>document.getElementById('archive-count').textContent==='1 台服务器');
 assert.equal(attempts.length,2);assert.deepEqual(attempts[0],attempts[1]);assert.equal(attempts[1].input.cloudUpdate.enabled,true);
 assert.deepEqual(attempts[1].input.license.modules,['TV','投屏','霸屏','effects',...optionalModules]);
 assert.deepEqual(attempts[1].input.license.enabled_layers,[1,21,41,60,71]);
 await page.locator('.archive-item').click();assert.equal(await page.locator('#detail-venue img').count(),0);
 assert.match(await page.locator('#detail-cloud-update').textContent(),new RegExp(expiry.slice(0,4)));
 const exported=page.waitForEvent('download');await page.locator('#download-license-button').click();assert.equal((await exported).suggestedFilename(),'server.lic');
 await page.locator('#renew-license-button').click();assert.equal(await page.locator('#cloud-update-expires').inputValue(),expiry);
 assert.deepEqual(await page.locator('#player-modules input:checked').evaluateAll(nodes=>nodes.map(node=>node.value)),playerModulesBefore);
 for(const module of optionalModules)assert.equal(await page.locator(`#license-modules input[value="${module}"]`).isChecked(),true);
 await page.locator('#license-modules input[value="vod"]').uncheck();
 await page.locator('#terminal-limit').fill('30');await page.locator('#cloud-update-enabled').uncheck();
 await page.locator('#generate-button').click();await page.waitForFunction(()=>document.querySelector('.archive-item-history-count')?.textContent==='授权 2 次');
 assert.notEqual(attempts[2].requestId,attempts[1].requestId);assert.equal(attempts[2].input.cloudUpdate,null);
 assert.deepEqual(attempts[2].input.license,{...attempts[1].input.license,modules:attempts[1].input.license.modules.filter(module=>module!=='vod')});
 await page.locator('.archive-item').click();assert.equal(await page.locator('.archive-history-item').count(),2);assert.match(await page.locator('#detail-limit').textContent(),/30/);
 assert.equal((await page.locator('#detail-player-license').textContent()).includes('vod'),false);
 await page.locator('.archive-history-item').last().click();
 assert.equal((await page.locator('#detail-player-license').textContent()).includes('vod'),true);
 await page.locator('[data-close-archive-modal]').last().click();
 // A historical grant without scene must not gain it merely by loading renewal.
 records[0].license.modules=records[0].license.modules.filter(m=>m!=='scene');
 await page.clock.fastForward(16000);
 await page.locator('.archive-item').click();
 await page.locator('#renew-license-button').click();
 assert.equal(await page.locator('#license-modules input[value="scene"]').isChecked(),false);
 registrations.push({machineCode:'1111-2222-3333-4444-5555-6666-7777-8888',firstSeen:Math.floor(Date.now()/1000),lastSeen:Math.floor(Date.now()/1000),online:false});
 await page.clock.fastForward(16000);
 await page.waitForFunction(()=>document.querySelectorAll('.archive-item').length===2);
 assert.equal(await page.locator('#terminal-limit').inputValue(),'30');
 await page.locator('[data-archive-filter="pending"]').click();assert.equal(await page.locator('.archive-item').count(),1);
 await page.locator('.archive-item.pending').click();
 assert.equal(await page.locator('#license-modules input[value="scene"]').isChecked(),true);
 await page.locator('[data-archive-filter="active"]').click();assert.equal(await page.locator('.archive-item').count(),1);
 await page.locator('[data-archive-filter="all"]').click();
 for(const width of [1440,900,390]){await page.setViewportSize({width,height:1000});assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);}
 await page.setViewportSize({width:1440,height:1000});await page.evaluate(()=>scrollTo(0,0));await page.waitForTimeout(400);
 mkdirSync(new URL('docs/verification/',root),{recursive:true});await page.screenshot({path:new URL('docs/verification/server-licenses-20260924.png',root).pathname.replace(/^\/(\w:)/,'$1'),fullPage:true});
 await page.locator('#tab-server-updates').click();
 assert.equal(new URL(page.url()).pathname,'/admin');
 assert.equal(await page.locator('#panel-server-updates').isVisible(),true);
 assert.equal(await page.locator('#panel-server-licenses').isVisible(),false);
 await page.locator('#tab-server-licenses').click();
 await page.locator('#archive-list a').first().click();
 assert.equal(new URL(page.url()).pathname,'/admin');
 assert.equal(await page.locator('#history-machine').inputValue(),await page.locator('#archive-list .server-id').first().textContent());
 await page.locator('#tab-devices').click();
 assert.equal(await page.locator('#panel-devices').isVisible(),true);
 console.log('PASS optional module defaults, VOD publish/renew/revoke/history, automatic reporting list, pending selection, automatic refresh preserving edits, no forced download, cloud issuer defaults, complete fields, cloud quick dates, idempotent retry, publish/export, renewal/history, same-second latest record, XSS escaping and 390/900/1440px layout');
}finally{await browser.close();}
