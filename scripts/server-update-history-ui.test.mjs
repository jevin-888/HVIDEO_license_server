import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const require=createRequire('D:/HVIDEO/Hvideo_server/package.json');
const {chromium}=require('playwright');
const localHtml=readFileSync('D:/HVIDEO/Hvideo_server/static/admin/update-history.html','utf8');
const browser=await chromium.launch({headless:true,channel:'msedge'});
try{
 for(const local of [false,true]){
  const page=await browser.newPage({viewport:{width:1360,height:850}});const requests=[];
  let deleted=false,deleteCalls=0,failDelete=false,missingDetails=false;
  const id=value=>'#'+(local?'':'history-')+value;
  await page.route('https://**',route=>route.abort());
  await page.addInitScript(()=>{localStorage.setItem('admin_token','test');localStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test-admin'}))+'.test');});
  await page.route('http://history.test/**',async route=>{
   const u=new URL(route.request().url());
   if(!u.pathname.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:local?localHtml:renderAdmin()});
   if(u.pathname==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test-admin'}}});
   if(route.request().method()==='DELETE'){
    deleteCalls++;
    assert.equal(u.pathname,local?'/api/v1/cloud/update-history/abc-attempt':'/api/admin/server-update-records/AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222/abc-attempt');
    assert.match(route.request().headers().authorization,/^Bearer /);
    if(failDelete)return route.fulfill({status:409,json:{code:409,message:'测试删除失败'}});
    deleted=true;return route.fulfill({json:{code:0,data:{pendingSync:true}}});
   }
   if(u.pathname.endsWith('/songs')){
    assert.equal(route.request().method(),'GET');assert.equal(route.request().headers().authorization,'Bearer test');
    if(missingDetails)return route.fulfill({status:404,json:{code:404}});
    const second=u.searchParams.get('page')==='2';
    return route.fulfill({json:{code:0,data:{total:51,items:[{songNo:second?'80000102':'80000101',songName:'测试歌曲 <script>window.pwned=1</script>',singer:'歌星甲 / 歌星乙',fileName:'80000101.mp4',status:second?'failed':'completed',message:second?'磁盘已满':''}]}}});
   }
   if(u.pathname!=='/api/admin/server-update-records'  && u.pathname!=='/api/v1/cloud/update-history')return route.fulfill({json:{code:0,data:{list:[],total:0}}});
   requests.push(u);const n=Number(u.searchParams.get('page')||1);
   const record={id:'abc-attempt',taskId:'task',packageId:'pkg',packageName:'九月视频 <script>window.pwned=1</script>',packageType:'video',versionCode:2,packageRevision:'revision',videoCount:2,importedCount:n===2?null:2,fileSize:100,downloadedSize:100,status:n===2?3:2,localPath:'D:/视频',message:n===2?'磁盘空间不足':'更新完成',startedAt:'2026-09-25T00:00:00Z',finishedAt:'2026-09-25T00:01:00Z',sequence:3,machineCode:'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222',cloudSynced:false};
   return route.fulfill({json:{code:0,data:{items:deleted?[]:[record],page:n,pageSize:20,total:deleted?0:21,pendingDeletes:deleted?1:0}}});
  });
  await page.goto('http://history.test'+(local?'/static/admin/update-history.html':'/admin?machineCode=AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222#server-updates'));
  await page.locator(id('rows')+' tr').waitFor();
  assert.equal(await page.evaluate(()=>window.pwned),undefined);
  assert.match(await page.locator(id('rows')).innerText(),/2 \/ 2/);
  assert.equal(await page.locator(id('machine')).isVisible(),!local);
  assert.doesNotMatch(await page.locator('body').innerText(),/待客户服务器确认删除|待同步删除/);
  if(local)assert.match(await page.locator(id('rows')).innerText(),/待补报云端/);
  else assert.equal(requests[0].searchParams.get('machineCode'),'AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222');
  await page.locator(id('rows')+' summary').click();assert.match(await page.locator(id('rows')+' .detail').innerText(),/D:\/视频/);
  await page.screenshot({path:'D:/HVIDEO/Hvideo_server-backups/update-history-20260925/'+(local?'local':'cloud')+'-history.png',fullPage:true});
  await page.locator(id('next')).click();await page.waitForFunction(selector=>document.querySelector(selector).textContent.startsWith('2 /'),id('summary'));
  assert.match(await page.locator(id('rows')).innerText(),/失败/);
  await page.locator(id('package')).fill('九月');await page.locator(id('status')).selectOption('3');
  await page.locator(id('filters')+' button[type=submit]').click();await page.waitForFunction(selector=>document.querySelector(selector).textContent.startsWith('1 /'),id('summary'));
  assert.equal(requests.at(-1).searchParams.get('package'),'九月');assert.equal(requests.at(-1).searchParams.get('status'),'3');
  if(local){
   assert.equal(await page.getByRole('button',{name:'删除',exact:true}).count(),0);
   await page.getByRole('button',{name:'更新明细',exact:true}).click();
   await page.locator('#song-rows tr').waitFor();
   const text=await page.locator('#song-rows').innerText();
   assert.match(text,/80000101/);assert.match(text,/测试歌曲/);assert.match(text,/歌星甲 \/ 歌星乙/);assert.match(text,/已入库/);
   assert.equal(await page.evaluate(()=>window.pwned),undefined);
   await page.locator('#song-next').click();await page.waitForFunction(()=>document.querySelector('#song-summary').textContent.startsWith('2 /'));
   assert.match(await page.locator('#song-rows').innerText(),/磁盘已满/);
   await page.setViewportSize({width:390,height:844});assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);
   const closeRect=await page.locator('#song-close').boundingBox();assert(closeRect.x+closeRect.width<=390);
   await page.screenshot({path:'D:/HVIDEO/Hvideo_server-backups/history-song-details-20260929/song-details-mobile.png',fullPage:true});
   await page.setViewportSize({width:1360,height:850});
   await page.locator('#song-prev').click();await page.waitForFunction(()=>document.querySelector('#song-summary').textContent.startsWith('1 /'));
   await page.screenshot({path:'D:/HVIDEO/Hvideo_server-backups/history-song-details-20260929/song-details.png',fullPage:true});
   await page.getByRole('button',{name:'关闭',exact:true}).click();
   missingDetails=true;await page.getByRole('button',{name:'更新明细',exact:true}).click();
   await page.waitForFunction(()=>document.querySelector('#song-notice').textContent.includes('记录已被云端删除'));
   assert.equal(await page.locator('#song-rows tr').count(),0);
   await page.getByRole('button',{name:'关闭',exact:true}).click();assert.equal(deleteCalls,0);
  }else{
  page.once('dialog',dialog=>dialog.dismiss());
  await page.getByRole('button',{name:'删除',exact:true}).click();assert.equal(deleteCalls,0);
  failDelete=true;page.once('dialog',dialog=>dialog.accept());
  await page.getByRole('button',{name:'删除',exact:true}).click();
  await page.waitForFunction(selector=>document.querySelector(selector).textContent.includes('测试删除失败'),id('notice'));
  assert(await page.getByRole('button',{name:'删除',exact:true}).isEnabled());
  failDelete=false;page.once('dialog',dialog=>dialog.accept());
  await page.getByRole('button',{name:'删除',exact:true}).click();
  await page.waitForFunction(selector=>document.querySelector(selector).textContent.includes('暂无更新记录'),id('rows'));
  assert.equal(await page.locator(id('notice')).textContent(),'');assert.equal(deleteCalls,2);
  }
  if(local){await page.evaluate(()=>localStorage.setItem('hvideo_admin_language','en'));await page.reload();await page.locator(id('rows')+' tr').waitFor();assert.equal(await page.locator('h1').innerText(),'Update history');}
  await page.setViewportSize({width:390,height:844});if(local)assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),true);
  await page.close();
 }
 console.log('PASS cloud/local history, safe rendering, details, filters, pagination, sync status, translation, cloud delete, read-only client song details, detail pagination/status/missing record and narrow layout');
}finally{await browser.close();}
