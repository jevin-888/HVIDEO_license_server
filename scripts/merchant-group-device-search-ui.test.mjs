import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
import {renderAdmin} from './admin-ui-fixture.mjs';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const html=process.env.ADMIN_UI_HTML?readFileSync(process.env.ADMIN_UI_HTML,'utf8'):renderAdmin();
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 for(const role of ['admin','agent']){
  const page=await browser.newPage({viewport:{width:1440,height:1000}}),errors=[],posts=[];
  page.on('pageerror',e=>errors.push(e.message));
  page.on('dialog',d=>d.accept());
  await page.addInitScript(role=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role,sub:'agent-a'}))+'.test'),role);
  await page.route('**/*',async route=>{
   const req=route.request(),url=new URL(req.url());
   if(url.origin!=='http://group-search.test')return route.abort();
   // Group binding does not use the optional upload/encoding libraries.
   if(url.pathname.startsWith('/admin-assets/'))return route.fulfill({contentType:'text/javascript',body:''});
   if(!url.pathname.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:html});
   if(url.pathname==='/api/agent/info')return route.fulfill({json:{code:0,data:{id:'agent-a',role,username:'代理商甲'}}});
   if(url.pathname==='/api/merchant-groups/unbound')return route.fulfill({json:{code:0,list:[
    {id:'d1',serial:'H202609171001',model:'H6_POR',remark:'大厅'},
    {id:'d2',serial:'JK20002',model:'rk3566_r',remark:'包房'},
    {id:'d3',serial:'JK30003',model:'H6_POR',remark:'<img src=x onerror=alert(1)>'}
   ]}});
   if(url.pathname==='/api/merchant-groups/group-a/devices' && req.method()==='POST')posts.push(req.postDataJSON());
   return route.fulfill({json:{code:0,success:true,list:[],groups:[],data:{list:[],total:0}}});
  });
  await page.goto('http://group-search.test/admin#merchant-groups');
  await page.waitForFunction(()=>window.currentUser?.id==='agent-a');
  await page.evaluate(()=>bindDevicesToGroup('group-a','测试分组'));
  const modal=page.locator('#modal-add-group-devices'),search=page.locator('#unbound-device-search');
  await modal.locator('.unbound-device-cb').last().waitFor();
  assert.equal(await modal.locator('tbody img').count(),0);
  await search.fill('71001');
  assert.equal(await modal.locator('tbody tr[data-search]:visible').count(),1);
  await page.locator('#unbound-device-select-all').check();
  assert.equal(await modal.locator('.unbound-device-cb:checked').count(),1);
  await search.fill('RK3566');
  assert.equal((await modal.locator('tbody tr[data-search]:visible').innerText()).trim(),'JK20002\trk3566_r\t包房');
  assert.equal(await page.locator('#unbound-device-select-all').isChecked(),false);
  await page.locator('#unbound-device-select-all').check();
  await search.fill('大厅');
  assert.equal(await modal.locator('tbody tr[data-search]:visible').count(),1);
  assert.match(await page.locator('#unbound-device-summary').innerText(),/已选 2 台/);
  await search.fill('找不到');
  assert.equal(await page.locator('#unbound-device-no-match').isVisible(),true);
  assert.equal(await page.locator('#unbound-device-select-all').isDisabled(),true);
  await search.fill('');
  assert.equal(await modal.locator('tbody tr[data-search]:visible').count(),3);
  assert.equal(await page.locator('#unbound-device-select-all').evaluate(el=>el.indeterminate),true);
  await page.locator('#btn-confirm-add-group-devices').click();
  await modal.waitFor({state:'hidden'});
  assert.deepEqual(posts,[{device_ids:['d1','d2']}]);
  await page.evaluate(()=>bindDevicesToGroup('group-a','测试分组'));
  await modal.locator('.unbound-device-cb').last().waitFor();
  assert.equal(await search.inputValue(),'');
  assert.equal(await modal.locator('.unbound-device-cb:checked').count(),0);
  assert.deepEqual(errors,[]);
  await page.close();
 }
 console.log('PASS admin/agent group binding: serial/model/remark search, visible select-all, retained selection, empty results, exact binding IDs and reopen reset');
}finally{await browser.close();}
