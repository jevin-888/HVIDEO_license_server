import {createRequire} from 'node:module';
import {readFileSync,writeFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
const {chromium}=createRequire(new URL('../../../Hvideo_server/package.json',import.meta.url))('playwright');
const auth=JSON.parse(readFileSync(new URL('./ui-auth.json',import.meta.url),'utf8').replace(/^\uFEFF/,''));
const browser=await chromium.launch({channel:'msedge',headless:true,args:['--no-proxy-server']});
try {
 const page=await browser.newPage({viewport:{width:1600,height:1100},timezoneId:'Asia/Shanghai',acceptDownloads:true});
 const errors=[];
 page.on('pageerror',error=>errors.push(error.message));
 await page.addInitScript(token=>sessionStorage.setItem('token',token),auth.token);
 await page.goto('http://60.205.127.117:8080/admin?serial='+auth.serial+'#player-licenses',{waitUntil:'domcontentloaded'});
 await page.waitForFunction(()=>document.querySelector('#player-expiry')?.value==='2030-12-31',null,{timeout:30000});
 const row=page.locator('#player-license-records tr').filter({hasText:'当前云端授权'});
 assert.equal(await row.count(),1);
 assert.match(await row.textContent(),/设备导入/);
 assert.match(await row.textContent(),/vod/);
 assert.equal(await page.locator('#player-modules input[value="vod"]').isChecked(),true);
 const result=await page.evaluate(()=>({serial:document.querySelector('#player-device').selectedOptions[0].textContent,
   expiry:document.querySelector('#player-expiry').value,customer:document.querySelector('#player-customer').value,
   modules:[...document.querySelectorAll('#player-modules input:checked')].map(input=>input.value),
   historyRows:document.querySelectorAll('#player-license-records tr').length,
   currentRow:[...document.querySelectorAll('#player-license-records tr')].find(row=>row.textContent.includes('当前云端授权')).textContent}));
 assert.deepEqual(errors,[]);
 await page.screenshot({path:fileURLToPath(new URL('./cloud-authorization.png',import.meta.url)),fullPage:true});
 writeFileSync(new URL('./live-ui.json',import.meta.url),JSON.stringify({...result,pageErrors:errors},null,2)+'\n');
 console.log('PASS live authorization page: latest local import, 2030-12-31, VOD enabled, single current row, no JavaScript errors');
} finally {await browser.close();}
