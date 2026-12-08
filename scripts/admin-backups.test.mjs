import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
import {renderAdmin} from './admin-ui-fixture.mjs';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 const page=await browser.newPage(), calls=[],errors=[];
 page.on('pageerror',e=>errors.push(e.message));
 await page.clock.install();
 await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test'}))+'.test'));
 let records=[],failList=false,failRestore=false,accept=false;
 page.on('dialog',d=>accept?d.accept():d.dismiss());
 await page.route('https://**',route=>route.abort());
 await page.route('http://backups.test/**',route=>{
   const url=new URL(route.request().url()),path=url.pathname,method=route.request().method();
   if(!path.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:renderAdmin()});
   calls.push(method+' '+path);
   if(path==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test'}}});
   if(path==='/api/admin/backups'&&method==='POST'){
     records.unshift({id:'00000000-0000-0000-0000-000000000001',created_at:1791200000,source:'manual',size_bytes:2048});
     return route.fulfill({json:{code:0,data:records[0]}});
   }
   if(path==='/api/admin/backups')return route.fulfill(failList?{status:500,json:{code:500,message:'数据库读取失败'}}:{json:{code:0,list:records,total:records.length,page:1,pageSize:20}});
   if(path.endsWith('/download')||path==='/api/admin/backup')return route.fulfill({contentType:'application/sql',body:'-- test backup\n'});
   if(path.endsWith('/restore'))return route.fulfill(failRestore?{status:400,json:{code:400,message:'备份校验失败'}}:{json:{code:0,message:'还原成功，请重新登录'}});
   return route.fulfill({json:{code:0,list:[],data:{list:[],total:0}}});
 });
 await page.goto('http://backups.test/admin#backup');
 await page.getByText('暂无云端备份，请先创建备份。',{exact:true}).waitFor();
 await page.locator('#btn-create-backup').click();
 await page.locator('#backup-records tbody tr').waitFor();
 assert.equal(await page.locator('#backup-records tbody tr').count(),1);
 await page.reload();await page.locator('#backup-records tbody tr').waitFor();
 await page.locator('#backup-records').getByRole('button',{name:'在线还原'}).click();
 assert.equal(calls.filter(c=>c.endsWith('/restore')).length,0,'cancel never restores');
 const downloadPromise=page.waitForEvent('download');
 await page.locator('#backup-records').getByRole('button',{name:'下载',exact:true}).click();
 assert.match((await downloadPromise).suggestedFilename(),/license-backup-.*\.sql/);
 await page.locator('#backup-records tbody tr').waitFor();
 accept=true;failRestore=true;
 await page.locator('#backup-records').getByRole('button',{name:'在线还原'}).click();
 await page.getByText('备份校验失败',{exact:true}).waitFor();
 await page.waitForFunction(()=>!document.querySelector('#btn-create-backup').disabled);
 failList=true;await page.locator('#btn-refresh-backups').click();
 await page.getByText('读取失败：数据库读取失败',{exact:true}).waitFor();
 assert.equal(await page.locator('#backup-records tbody tr').count(),0);
 failList=false;failRestore=false;await page.locator('#btn-refresh-backups').click();
 await page.locator('#backup-records tbody tr').waitFor();
 await page.locator('#backup-records').getByRole('button',{name:'在线还原'}).click();
 await page.getByText('还原成功，请重新登录',{exact:true}).waitFor();
 assert.equal(await page.evaluate(()=>sessionStorage.getItem('token')),null);
 await page.clock.fastForward(1600);await page.waitForURL('**/auth/login');
 assert.deepEqual(errors,[]);
 console.log('PASS backups: empty state, create/list, reload, download, confirmation cancellation, failed restore, visible list errors, successful restore/login');
} finally {await browser.close();}
