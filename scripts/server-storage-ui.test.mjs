import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
const require=createRequire('D:/HVIDEO/Hvideo_server/package.json');const {chromium}=require('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try{
 const page=await browser.newPage({viewport:{width:1550,height:1000}});
 const machine='AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222',now=Math.floor(Date.now()/1000),GB=1073741824;
 let row={machineCode:machine,firstSeen:now,lastSeen:now,online:true,storageReportedAt:now,storage:{updateDirectory:'D:/歌曲更新',updateAvailableBytes:8*GB,disks:[{mountPoint:'C:/',totalBytes:500*GB,availableBytes:120*GB},{mountPoint:'D:/',totalBytes:2048*GB,availableBytes:8*GB}]}};
 await page.clock.install();
 await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test'}))+'.test'));
 await page.route('https://**',r=>r.abort());
 await page.route('http://storage.test/**',r=>{
  const path=new URL(r.request().url()).pathname;
  if(!path.startsWith('/api/'))return r.fulfill({contentType:'text/html',body:renderAdmin()});
  if(path==='/api/agent/info')return r.fulfill({json:{code:0,data:{role:'admin'}}});
  if(path==='/api/admin/server-registrations')return r.fulfill({json:{code:0,data:[row,{machineCode:'1111-2222-3333-4444-5555-6666-7777-8888',online:false,storage:null}]}});
  return r.fulfill({json:{code:0,data:[]}});
 });
 await page.goto('http://storage.test/admin#server-licenses');await page.locator('.server-storage').first().waitFor();
 assert.match(await page.locator('.server-storage').first().innerText(),/D:\/歌曲更新/);
 assert.match(await page.locator('.server-storage').first().innerText(),/不足 10GB/);
 assert.equal(await page.locator('.server-storage').last().innerText(),'尚未上报');
 await page.locator('.server-storage summary').click();assert.equal(await page.locator('#machine-code').inputValue(),'');
 assert.match(await page.locator('.server-storage').first().innerText(),/总计 2.00 TB/);
 assert.match(await page.locator('.server-storage').first().innerText(),/120.0 GB/);
 row={...row,online:false,storageReportedAt:now-600,storage:{...row.storage,updateDirectory:'<img src=x onerror=alert(1)>',updateAvailableBytes:100*GB}};
 await page.clock.fastForward(16000);
 await page.waitForFunction(()=>document.querySelector('.server-storage').textContent.includes('上次上报'));
 assert.equal(await page.locator('.server-storage img').count(),0);
 assert.equal(await page.locator('.server-storage details').getAttribute('open'),'');
 assert.doesNotMatch(await page.locator('.server-storage').first().innerText(),/目录可用：.*不足 10GB/);
 await page.screenshot({path:'D:/HVIDEO/license-server-backups/disk-report-20261001/storage-page.png',fullPage:true});
 for(const width of [900,390]){await page.setViewportSize({width,height:1000});assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));}
 console.log('PASS disk capacity/low space/old client/offline snapshot/refresh/expand state/XSS/narrow layout');
}finally{await browser.close();}
