import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const require=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url));
const {chromium}=require('playwright');
const html=readFileSync(process.env.ADMIN_UI_HTML || new URL('../src/admin.html',import.meta.url),'utf8');
const modal=html.slice(html.indexOf('<div class="modal-bg" id="modal-vod-package">'),html.indexOf('<div class="modal-bg"',html.indexOf('<div class="modal-bg" id="modal-vod-package">')+1));
const start=html.indexOf('  var vodTargetSelected');
const code=html.slice(start,html.indexOf("  document.getElementById('btn-refresh-vod-packages').onclick",start));
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
  const page=await browser.newPage();
  const styles=html.slice(html.indexOf('<style>'),html.indexOf('</style>')+8);
  await page.setContent(styles+'<button id="btn-add-vod-package">新建</button>'+modal);
  await page.addScriptTag({content:`
    var vodPackages=[{id:'test-id',package_name:'旧名称',package_type:'incremental',version_code:12,description:'说明'}];
    var requests=[],fail=false,refreshes=0,vodUploadBusy=false;
    var machines=['AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-1111-2222','AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-3333-4444'];
    function setMsg(id,text){document.getElementById(id).textContent=text;}
    function showToast(){} function loadVodPackages(){refreshes++;}
    function api(url,options){
      if(url==='/api/admin/server-registrations')return Promise.resolve(new Response(JSON.stringify({code:0,data:machines.map(machineCode=>({machineCode}))})));
      if(url==='/api/admin/server-licenses')return Promise.resolve(new Response(JSON.stringify({code:0,data:[{machineCode:machines[0],venueName:'客户甲<script>bad</script>',sequence:2},{machineCode:machines[0],venueName:'旧名称',sequence:1},{machineCode:machines[1],venueName:'客户乙',sequence:3}]})));
      requests.push({url,...options});return Promise.resolve(new Response(fail?'请先移除源数据库文件':JSON.stringify({code:0,data:'test-id'}),{status:fail?400:200}));}
    ${code}
  `});
  await page.evaluate(()=>editVodPackage('test-id'));
  assert.equal(await page.locator('#vod-package-name').inputValue(),'旧名称');
  assert.equal(await page.locator('#vod-package-version').inputValue(),'12');
  await page.locator('#vod-package-type').selectOption('video');
  await page.locator('#btn-save-vod-package').click();
  await page.waitForFunction(()=>!document.getElementById('btn-save-vod-package').disabled);
  const sent=await page.evaluate(()=>requests[0]);
  assert.equal(sent.url,'/api/admin/vod-updates/test-id');assert.equal(sent.method,'PATCH');
  assert.equal(JSON.parse(sent.body).package_type,'video');
  await page.evaluate(()=>{editVodPackage('test-id');fail=true;});
  await page.locator('#btn-save-vod-package').click();
  await page.waitForFunction(()=>!document.getElementById('btn-save-vod-package').disabled);
  assert.match(await page.locator('#msg-vod-package').textContent(),/请先移除源数据库文件/);
  assert.match(await page.locator('#modal-vod-package').getAttribute('class'),/open/);
  await page.evaluate(()=>{fail=false;document.getElementById('btn-add-vod-package').onclick();});
  assert.equal(await page.locator('#vod-package-edit-id').inputValue(),'');
  await page.locator('#vod-package-name').fill('新包');
  await page.locator('#vod-package-version').fill('13');
  await page.locator('#btn-save-vod-package').click();
  await page.waitForFunction(()=>!document.getElementById('btn-save-vod-package').disabled);
  assert.equal(await page.evaluate(()=>requests.at(-1).method),'POST');
  assert.equal(await page.evaluate(()=>requests.at(-1).url),'/api/admin/vod-updates');
  assert.equal(await page.locator('#vod-target-scope').inputValue(),'all');
  await page.evaluate(()=>document.getElementById('btn-add-vod-package').onclick());
  await page.locator('#vod-package-name').fill('限定更新');
  await page.locator('#vod-package-version').fill('14');
  await page.locator('#vod-target-scope').selectOption('servers');
  await page.waitForFunction(()=>!vodTargetLoading);
  const before=await page.evaluate(()=>requests.length);
  await page.locator('#btn-save-vod-package').click();
  assert.equal(await page.evaluate(()=>requests.length),before);
  assert.match(await page.locator('#msg-vod-package').textContent(),/请选择/);
  await page.locator('#vod-target-search').fill('客户甲');
  assert.equal(await page.locator('#vod-target-list input').count(),1);
  assert.equal(await page.locator('#vod-target-list script').count(),0);
  await page.locator('#vod-target-list input').check();
  await page.locator('#vod-target-search').fill('3333');
  await page.locator('#vod-target-list input').check();
  assert.match(await page.locator('#vod-target-summary').textContent(),/已选 2 台/);
  await page.locator('#btn-save-vod-package').click();
  await page.waitForFunction(()=>!document.getElementById('btn-save-vod-package').disabled);
  const targeted=await page.evaluate(()=>JSON.parse(requests.at(-1).body));
  assert.equal(targeted.target_scope,'servers');
  assert.deepEqual(targeted.target_machines,await page.evaluate(()=>machines));
  await page.evaluate(()=>{vodPackages[0].target_scope='servers';vodPackages[0].target_machines=machines;editVodPackage('test-id');});
  await page.waitForFunction(()=>!vodTargetLoading);
  assert.equal(await page.locator('#vod-target-list input:checked').count(),2);
  await page.locator('#vod-target-reload').click();await page.waitForFunction(()=>!vodTargetLoading);
  assert.equal(await page.locator('#vod-target-list input:checked').count(),2);
  await page.locator('#vod-target-scope').selectOption('all');
  await page.locator('#btn-save-vod-package').click();
  await page.waitForFunction(()=>!document.getElementById('btn-save-vod-package').disabled);
  const all=await page.evaluate(()=>JSON.parse(requests.at(-1).body));
  assert.equal(all.target_scope,'all');assert.deepEqual(all.target_machines,[]);
  await page.evaluate(()=>document.getElementById('btn-add-vod-package').onclick());
  await page.locator('#vod-target-scope').selectOption('servers');await page.waitForFunction(()=>!vodTargetLoading);
  assert.equal(await page.locator('#vod-target-list input:checked').count(),0);
  for(const width of [390,900,1440]){
    await page.setViewportSize({width,height:900});
    await page.waitForTimeout(30);
    const layout=await page.locator('#modal-vod-package .modal').evaluate(node=>{const rect=node.getBoundingClientRect();return {left:rect.left,right:rect.right,bottom:rect.bottom,scrollWidth:node.scrollWidth,clientWidth:node.clientWidth};});
    assert(layout.left>=0 && layout.right<=width && layout.bottom<=900,JSON.stringify(layout));
    assert(layout.scrollWidth<=layout.clientWidth);
  }
  console.log('PASS package create/edit, errors, defaults, audience search/multiselect/preservation/reset, safe names, explicit all and PATCH');
} finally {await browser.close();}
