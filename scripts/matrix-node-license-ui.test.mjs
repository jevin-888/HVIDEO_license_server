import {renderAdmin} from './admin-ui-fixture.mjs';
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';

const adminHtml=process.env.ADMIN_UI_HTML ? readFileSync(process.env.ADMIN_UI_HTML,'utf8') : renderAdmin();
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 const page=await browser.newPage({viewport:{width:1440,height:900},timezoneId:'Asia/Shanghai'});
 const errors=[],issued=[];page.on('pageerror',error=>errors.push(error.message));
 await page.clock.install({time:new Date('2028-01-31T12:00:00+08:00')});
 const token='e30.'+Buffer.from(JSON.stringify({role:'admin',sub:'test-admin'})).toString('base64url')+'.test';
 await page.addInitScript(value=>sessionStorage.setItem('token',value),token);
 await page.route('**/*',async route=>{
  if(new URL(route.request().url()).origin!=='http://matrix-license-ui.test')return route.abort();
  const request=route.request(),path=new URL(request.url()).pathname;
  if(!path.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:adminHtml});
  assert.equal(request.headers().authorization,'Bearer '+token);
  if(path==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test-admin'}}});
  if(path==='/api/admin/matrix-node-licenses'&&request.method()==='GET')return route.fulfill({json:{code:0,data:[{serialNumber:'matrix-node-01',online:true,firstSeen:1800000000,lastSeen:1800000100,licensed:false}]}});
  if(path==='/api/admin/matrix-node-licenses'&&request.method()==='POST'){
   issued.push(request.postDataJSON());
   return route.fulfill({json:{code:0,data:{licenseId:'test-license',expiresAt:issued.at(-1).expiresAt}}});
  }
  return route.fulfill({json:{code:0,data:[]}});
 });
 await page.goto('http://matrix-license-ui.test/admin#matrix-node-licenses');
 await page.waitForFunction(()=>document.querySelectorAll('#matrix-node-license-rows tr').length===1);
 const row=page.locator('#matrix-node-license-rows tr').first();
 const expiry=row.locator('input[type=date]'),quick=row.locator('.matrix-node-license-quick-dates');
 assert.deepEqual(await quick.locator('button').allTextContents(),['1 个月','3 个月','6 个月','1 年','3 年','永久']);
 for(const [label,value] of [['1 个月','2028-02-29'],['3 个月','2028-04-30'],['6 个月','2028-07-31'],['1 年','2029-01-31'],['3 年','2031-01-31'],['永久','2128-01-31']]){
  await quick.getByRole('button',{name:label,exact:true}).click();
  assert.equal(await expiry.inputValue(),value);
  assert.equal(await quick.locator('button[aria-pressed=true]').textContent(),label);
 }
 await expiry.fill('2029-02-03');
 assert.equal(await quick.locator('button.active').count(),0);
 await quick.getByRole('button',{name:'1 个月',exact:true}).click();
 const issueResponse=page.waitForResponse(response=>new URL(response.url()).pathname==='/api/admin/matrix-node-licenses'&&response.request().method()==='POST');
 await row.getByRole('button',{name:'签发'}).click();
 await issueResponse;
 assert.equal(issued.length,1);
 assert.equal(issued[0].serialNumber,'matrix-node-01');
 assert.equal(issued[0].expiresAt,Math.floor(new Date('2028-02-29T23:59:59+08:00').getTime()/1000));
 assert.deepEqual(errors,[]);
 console.log('PASS matrix node quick dates, calendar month-end behavior, manual date reset and local end-of-day issue timestamp');
} finally {await browser.close();}
