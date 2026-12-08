import {createRequire} from 'node:module';
import assert from 'node:assert/strict';
import {renderAdmin} from './admin-ui-fixture.mjs';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 const page=await browser.newPage(),errors=[],calls=[];
 page.on('pageerror',e=>errors.push(e.message));
 await page.clock.install();
 await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test'}))+'.test'));
 let failList=false,passwordFailure=true;
 await page.route('https://**',r=>r.abort());
 await page.route('http://security.test/**',route=>{
  const request=route.request(),url=new URL(request.url()),path=url.pathname;
  if(path==='/admin'||path==='/auth/login')return route.fulfill({contentType:'text/html',body:renderAdmin()});
  if(path==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test'}}});
  if(path==='/api/admin/login-records'){
   calls.push(url.searchParams);
   const page=Number(url.searchParams.get('page'));
   return route.fulfill(failList?{status:500,json:{code:500,message:'审计查询失败'}}:{json:{code:0,data:{total:21,list:page===2?[]:[{username:'<img src=x onerror=alert(1)>',role:'admin',ip:'1.2.3.4',region:'中国 / 浙江 / 杭州',outcome:'success',user_agent:'<script>alert(1)</script>',created_at:1794000000}]}}});
  }
  if(path==='/auth/change-password'){
   assert.deepEqual(request.postDataJSON(),{current_password:'old-password',new_password:'new-password'});
   return route.fulfill(passwordFailure?{status:400,json:{code:400,message:'原密码错误'}}:{json:{code:0,message:'密码修改成功，请重新登录'}});
  }
  return route.fulfill({json:{code:0,data:{list:[]},list:[],total:0,versions:[],devices:[]}});
 });
 await page.goto('http://security.test/admin#login-records');
 await page.getByText('中国 / 浙江 / 杭州',{exact:true}).waitFor();
 assert.equal(await page.locator('#login-record-list img, #login-record-list script').count(),0);
 assert.match(await page.locator('#login-record-list').innerText(),/<img/);
 await page.locator('#login-record-next').click();
 await page.getByText('暂无登录记录',{exact:true}).waitFor();
 assert.equal(calls.at(-1).get('page'),'2');
 await page.locator('#login-record-username').fill('test');
 await page.locator('#login-record-ip').fill('1.2.3.4');
 await page.locator('#login-record-outcome').selectOption('success');
 await page.locator('#login-record-filter button').click();
 await page.getByText('中国 / 浙江 / 杭州',{exact:true}).waitFor();
 assert.equal(calls.at(-1).get('page'),'1');assert.equal(calls.at(-1).get('username'),'test');
 assert.equal(calls.at(-1).get('ip'),'1.2.3.4');assert.equal(calls.at(-1).get('outcome'),'success');
 failList=true;await page.locator('#login-record-filter button').click();
 await page.getByText('审计查询失败',{exact:true}).waitFor();
 assert.equal(await page.locator('#login-record-list tr').count(),0);
 await page.locator('#change-password-btn').click();
 await page.locator('#change-password-current').fill('old-password');
 await page.locator('#change-password-new').fill('new-password');
 await page.locator('#change-password-confirm').fill('different');
 await page.locator('#change-password-save').click();
 await page.getByText('两次输入的新密码不一致',{exact:true}).waitFor();
 await page.locator('#change-password-confirm').fill('new-password');
 await page.locator('#change-password-save').click();
 await page.getByText('原密码错误',{exact:true}).waitFor();
 passwordFailure=false;await page.locator('#change-password-save').click();
 await page.getByText('密码修改成功，请重新登录',{exact:true}).waitFor();
 assert.equal(await page.evaluate(()=>sessionStorage.getItem('token')),null);
 await page.clock.fastForward(1300);await page.waitForURL('**/auth/login');
 assert.deepEqual(errors,[]);
 const agent=await browser.newPage();
 await agent.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'agent',sub:'agent'}))+'.test'));
 await agent.route('http://security.test/**',route=>route.request().url().includes('/admin')?route.fulfill({contentType:'text/html',body:renderAdmin()}):route.fulfill({json:{code:0,data:{role:'agent',username:'agent',list:[]},devices:[],list:[],total:0}}));
 await agent.goto('http://security.test/admin#login-records');
 await agent.locator('#panel-devices').waitFor();assert.equal(await agent.locator('#tab-login-records').isVisible(),false);
 await agent.close();
 console.log('PASS account security UI: audit filters/pagination/errors/XSS, password validation/failure/success/logout, agent visibility');
} finally {await browser.close();}
