import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
const require=createRequire('D:/HVIDEO/Hvideo_server/package.json');
const {chromium}=require('playwright');
const browser=await chromium.launch({headless:true,channel:'msedge'});
try{
 const page=await browser.newPage({viewport:{width:1360,height:850}});
 let total=25,calls=0,fail=false,previewFail=false;const bodies=[];
 await page.addInitScript(()=>localStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test-admin'}))+'.test'));
 await page.route('https://**',route=>route.abort());
 await page.route('http://batch.test/**',async route=>{
  const req=route.request(),u=new URL(req.url());
  if(!u.pathname.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:renderAdmin()});
  if(u.pathname==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test-admin'}}});
  if(u.pathname==='/api/admin/server-update-records/delete-failed'){
   calls++;assert.equal(req.method(),'POST');assert.match(req.headers().authorization,/^Bearer /);
   bodies.push(req.postDataJSON());
   if(fail)return route.fulfill({status:500,json:{code:500,message:'批量删除测试失败'}});
   const deletedCount=total;total=0;return route.fulfill({json:{code:0,data:{deletedCount}}});
  }
  if(u.pathname==='/api/admin/server-update-records'){
   if(u.searchParams.get('status')==='3'){
    assert.equal(u.searchParams.get('machineCode'),'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222');
    assert.equal(u.searchParams.get('package'),'九月');
    if(previewFail)return route.fulfill({status:500,json:{code:500,message:'计数读取失败'}});
   }
   return route.fulfill({json:{code:0,data:{items:[],total,page:1,pageSize:20}}});
  }
  return route.fulfill({json:{code:0,data:{list:[],total:0}}});
 });
 await page.goto('http://batch.test/admin#server-updates');
 const button=page.getByRole('button',{name:'批量删除失败记录',exact:true});await button.waitFor();
 await page.locator('#history-machine').fill('AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222');
 await page.locator('#history-package').fill('九月');
 // Use the visible fields even if Search has not yet been pressed.
 page.once('dialog',async dialog=>{assert.match(dialog.message(),/25 条失败记录/);assert.match(dialog.message(),/包含所有分页/);assert.match(dialog.message(),/九月/);await dialog.dismiss();});
 await button.click();await page.waitForFunction(()=>!document.querySelector('#history-delete-failed').disabled);assert.equal(calls,0);
 previewFail=true;await button.click();await page.waitForFunction(()=>document.querySelector('#history-notice').textContent==='计数读取失败');assert.equal(calls,0);previewFail=false;
 fail=true;page.once('dialog',dialog=>dialog.accept());await button.click();
 await page.waitForFunction(()=>document.querySelector('#history-notice').textContent==='批量删除测试失败');assert(await button.isEnabled());
 fail=false;page.once('dialog',dialog=>dialog.accept());await button.click();
 await page.waitForFunction(()=>document.querySelector('#history-notice').textContent==='已删除 25 条失败记录');
 assert.equal(calls,2);assert.deepEqual(bodies[1],{machineCode:'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222',package:'九月'});
 assert.equal(await page.locator('#history-status').inputValue(),'3');
 await button.click();await page.waitForFunction(()=>document.querySelector('#history-notice').textContent==='当前筛选范围内没有失败记录');assert.equal(calls,2);
 await page.screenshot({path:'D:/HVIDEO/license-server-backups/history-batch-delete-20260929/batch-delete.png',fullPage:true});
 console.log('PASS batch delete scope/count/cancel/preview failure/delete failure/success/empty/authenticated request');
}finally{await browser.close();}
