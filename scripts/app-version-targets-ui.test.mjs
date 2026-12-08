import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {readFileSync,mkdirSync} from 'node:fs';
import {join} from 'node:path';
import {renderAdmin} from './admin-ui-fixture.mjs';

const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const html=process.env.ADMIN_UI_URL?await (await fetch(process.env.ADMIN_UI_URL)).text():process.env.ADMIN_UI_HTML?readFileSync(process.env.ADMIN_UI_HTML,'utf8'):renderAdmin({withAssets:true});
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
  const page=await browser.newPage({viewport:{width:1440,height:1000}}),errors=[],saved=[],devicePages=[];
  let failNextUpload=false;
  const screenshotDir=process.env.APP_VERSION_SCREENSHOTS;
  if(screenshotDir)mkdirSync(screenshotDir,{recursive:true});
  const devices=Array.from({length:500},(_,i)=>({id:'device-'+i,serial:'H'+i,model:'H6_POR'}));
  const metadata={success:true,download_url:'/downloads/abc/hsvj-engine-3.7.6-hw82.apk',file_size:82447782,md5:'test-md5',sha256:'test-sha256',version_name:'3.7.6',version_code:2665,hardware:'hw82'};
  const existing={id:'v1',version_name:'3.7.5',version_code:2664,hardware:'hw81',target_scope:'all',device_model:'retired-model',download_url:'/downloads/old.apk',md5:'old-md5',file_size:82447782,status:'draft',created_at:Date.parse('2026-11-07T15:15:00+08:00')};
  async function screenshot(name){await page.locator('#toast-container').evaluate(el=>el.replaceChildren());await page.screenshot({path:join(screenshotDir,name)});}
  page.on('pageerror',e=>errors.push(e.message));
  await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'admin'}))+'.test'));
  await page.route('**/*',async route=>{
    const req=route.request(),url=new URL(req.url()),path=url.pathname;
    if(url.origin!=='http://app-versions.test')return route.abort();
    if(path.startsWith('/admin-assets/')){
      const body=path.includes('crypto-js')?readFileSync(new URL('../src/vendor/crypto-js-4.1.1/crypto-js.js',import.meta.url),'utf8'):'';
      return route.fulfill({contentType:'text/javascript',body});
    }
    if(!path.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:html});
    let json={code:0,data:{list:[],total:0},list:[],total:0};
    if(path==='/api/agent/info')json={code:0,data:{id:'admin',role:'admin',username:'test'}};
    if(path==='/api/admin/agents')json={code:0,data:{list:[{id:'a1',name:'代理商甲'}],total:1}};
    if(path==='/api/merchant-groups')json={code:0,list:[{id:'g1',group_name:'大厅',agent_name:'代理商甲'}],total:1};
    if(path==='/api/admin/devices'){
      const p=Number(url.searchParams.get('page'));devicePages.push(p);
      json={code:0,data:{list:p===1?devices:[{id:'last-device',serial:'H9999',model:'rk3566_r'}],total:501}};
    }
    if(path==='/api/config/all')json={code:0,data:{device_models:[{model_code:'H6_POR'},{model_code:'rk3566_r'}]}};
    if(path==='/api/admin/versions/statistics')json={total:1,published:0,draft:1};
    if(path==='/api/admin/apk-upload'){
      assert.match(req.postDataBuffer().toString(),/hsvj-engine-3\.7\.6-hw82\.apk/);
      if(failNextUpload){failNextUpload=false;return route.fulfill({status:400,json:{success:false,message:'文件名版本与 APK 内实际版本不一致'}});}
      json=metadata;
    }
    if(path==='/api/admin/versions'){
      if(req.method()==='POST'){saved.push(req.postDataJSON());json={success:true};}
      else json={versions:[existing],total:1};
    }
    if(path==='/api/admin/versions/v1'&&req.method()==='PATCH'){saved.push(req.postDataJSON());json={success:true};}
    return route.fulfill({json});
  });
  await page.goto('http://app-versions.test/admin#app-versions');
  await page.waitForFunction(()=>window.currentUser?.id==='admin');
  const modal=page.locator('#modal-app-version'),scope=page.locator('#app-version-target-scope'),target=page.locator('#app-version-target-id'),model=page.locator('#app-version-device-model');
  for(const [kind,id] of [['all',null],['agent','a1'],['group','g1'],['device','last-device']]){
    await page.evaluate(()=>showAddVersionDialog());
    await page.waitForFunction(()=>document.querySelector('#app-version-device-model option[value="rk3566_r"]'));
    if(kind==='all')assert.equal(await target.isVisible(),false);
    await page.locator('input[name="av-target-scope"][value="'+kind+'"]').check();
    assert.equal(await scope.inputValue(),kind);
    await model.selectOption('rk3566_r');
    if(kind==='device'){
      await page.locator('#av-device-list input[value="last-device"]').waitFor();
      assert.equal(await page.locator('#av-device-list input').count(),1);
      await page.locator('#av-device-list input[value="last-device"]').check();
      await model.selectOption('');
      await page.locator('#av-device-search').fill('H0');
      await page.locator('#av-device-select-results').click();
      await page.locator('#av-device-search').fill('H9999');
      assert.equal(await page.locator('#av-device-list input:checked').count(),1);
      assert.match(await page.locator('#av-device-selection-count').innerText(),/已选 2 台/);
      await page.locator('#av-device-search').fill('找不到的序列号');
      assert.equal(await page.locator('#av-device-select-results').isDisabled(),true);
      assert.equal(await page.locator('.av-device-empty').innerText(),'没有匹配的设备');
      await page.locator('#av-device-search').fill('');
      await model.selectOption('rk3566_r');
      assert.match(await page.locator('#av-device-selection-count').innerText(),/已选 2 台 · 当前型号匹配 1 台/);
    }
    if(id&&kind!=='device')await target.selectOption(id);
    await page.locator('#app-version-apk-file').setInputFiles({name:'hsvj-engine-3.7.6-hw82.apk',mimeType:'application/vnd.android.package-archive',buffer:Buffer.from('fixture APK')});
    await page.waitForFunction(()=>document.querySelector('#app-version-code').value==='2665');
    assert.equal(await page.locator('#app-version-name').inputValue(),'3.7.6');
    assert.equal(await page.locator('#app-version-hardware').inputValue(),'hw82');
    assert.equal(await page.locator('#app-version-md5').inputValue(),metadata.md5);
    await page.waitForFunction(()=>!document.querySelector('#btn-save-app-version').disabled);
    assert.equal(await page.locator('#av-advanced-settings').getAttribute('open'),null);
    const footer=await page.locator('.av-dialog-footer').boundingBox();
    assert(footer.y>=0 && footer.y+footer.height<=1000,'Dialog footer must be in viewport');
    if((kind==='group'||kind==='device')&&screenshotDir){await page.locator('#app-version-release-notes').fill('1. 优化播放器更新体验\n2. 提升播放稳定性');await screenshot(kind==='device'?'app-version-multiple-devices.png':'app-version-dialog-desktop.png');}
    await page.locator('#btn-save-app-version').click();
    await modal.waitFor({state:'hidden'});
    const data=saved.at(-1);
    assert.equal(data.target_scope,kind);assert.equal(data.target_id,kind==='device'?null:id);
    assert.deepEqual(data.target_ids,kind==='device'?['last-device','device-0']:null);
    assert.equal(data.device_model,'rk3566_r');assert.equal(data.version_code,2665);
    assert.equal(data.hardware,'hw82');assert.equal(data.sha256,metadata.sha256);
  }
  assert(devicePages.includes(2),'Must include devices after the first 500');
  await page.evaluate(()=>editVersion('v1'));
  await page.waitForFunction(()=>document.querySelector('#app-version-device-model').value==='retired-model');
  await page.locator('#btn-save-app-version').click();
  await modal.waitFor({state:'hidden'});
  assert.equal(saved.at(-1).device_model,'retired-model');
  existing.target_scope='device';existing.target_id='H0';existing.device_model='';
  await page.evaluate(()=>editVersion('v1'));
  await page.waitForFunction(()=>document.querySelector('#av-device-list input[value="device-0"]')?.checked);
  assert.match(await page.locator('#av-device-selection-count').innerText(),/已选 1 台/);
  await page.locator('#btn-save-app-version').click();await modal.waitFor({state:'hidden'});
  assert.deepEqual(saved.at(-1).target_ids,['device-0']);
  existing.target_id=null;existing.target_ids=['device-0','last-device'];
  await page.evaluate(()=>editVersion('v1'));
  await page.waitForFunction(()=>document.querySelector('#av-device-selection-count').textContent==='已选 2 台');
  assert.equal(await page.locator('#av-device-list input:checked').count(),2);
  const beforeClear=saved.length;
  await page.locator('#av-device-clear').click();
  await page.locator('#btn-save-app-version').click();
  assert.equal(saved.length,beforeClear);assert.match(await page.locator('#msg-app-version').innerText(),/请勾选/);
  await page.locator('input[name="av-target-scope"][value="group"]').check();await target.selectOption('g1');
  await page.locator('#btn-save-app-version').click();await modal.waitFor({state:'hidden'});
  assert.equal(saved.at(-1).target_id,'g1');assert.equal(saved.at(-1).target_ids,null);
  if(screenshotDir)await screenshot('app-version-list-desktop.png');
  await page.locator('#btn-add-version').click();
  failNextUpload=true;
  await page.locator('#app-version-apk-file').setInputFiles({name:'hsvj-engine-3.7.6-hw82.apk',mimeType:'application/vnd.android.package-archive',buffer:Buffer.from('fixture APK')});
  await page.waitForFunction(()=>document.querySelector('#av-apk-status').dataset.state==='error'&&!document.querySelector('#btn-save-app-version').disabled);
  assert.match(await page.locator('#msg-app-version').innerText(),/文件名版本/);
  assert.equal(await page.locator('#app-version-download-url').inputValue(),'');
  const count=saved.length;
  await page.locator('#btn-save-app-version').click();
  assert.equal(saved.length,count);
  assert.match(await page.locator('#msg-app-version').innerText(),/请先上传/);
  await page.locator('#btn-save-app-version').focus();await page.keyboard.press('Tab');
  assert.equal(await page.locator('#btn-close-app-version').evaluate(el=>el===document.activeElement),true);
  await page.keyboard.press('Escape');await modal.waitFor({state:'hidden'});
  assert.equal(await page.locator('#btn-add-version').evaluate(el=>el===document.activeElement),true);
  await page.setViewportSize({width:1280,height:720});
  await page.locator('#btn-add-version').click();
  await page.locator('#av-apk-dropzone').evaluate(el=>{
    const transfer=new DataTransfer();
    transfer.items.add(new File(['fixture APK'],'hsvj-engine-3.7.6-hw82.apk',{type:'application/vnd.android.package-archive'}));
    el.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:transfer}));
  });
  await page.waitForFunction(()=>document.querySelector('#av-apk-status').dataset.state==='ready'&&!document.querySelector('#btn-save-app-version').disabled);
  assert.equal(await page.locator('#app-version-code').inputValue(),'2665');
  await page.locator('#av-advanced-settings summary').click();
  await page.locator('.av-dialog-body').evaluate(el=>{el.scrollTop=el.scrollHeight;});
  const shortFooter=await page.locator('.av-dialog-footer').boundingBox();
  assert(shortFooter.y+shortFooter.height<=720);
  await page.keyboard.press('Escape');await modal.waitFor({state:'hidden'});
  await page.setViewportSize({width:390,height:844});
  await page.locator('#btn-add-version').click();
  const mobileBox=await modal.locator('.av-dialog').boundingBox();
  assert(mobileBox.x>=0 && mobileBox.x+mobileBox.width<=390);
  assert(mobileBox.y>=0 && mobileBox.y+mobileBox.height<=844);
  await page.locator('.av-dialog-body').evaluate(el=>{el.scrollTop=el.scrollHeight;});
  const mobileFooter=await page.locator('.av-dialog-footer').boundingBox();
  assert(mobileFooter.y+mobileFooter.height<=844);
  assert.equal(await page.locator('.av-dialog-body').evaluate(el=>el.scrollWidth<=el.clientWidth),true);
  await page.locator('input[name="av-target-scope"][value="device"]').check();
  await model.selectOption('rk3566_r');await page.locator('#av-device-list input[value="last-device"]').check();
  await page.locator('.av-dialog-body').evaluate(el=>{el.scrollTop=0;});
  if(screenshotDir)await screenshot('app-version-dialog-mobile.png');
  await page.keyboard.press('Escape');await modal.waitFor({state:'hidden'});
  assert.equal(await page.evaluate(()=>document.body.classList.contains('av-dialog-open')),false);
  await page.setViewportSize({width:1440,height:1000});
  await page.route('**/api/admin/versions?*',route=>route.fulfill({json:{versions:[],total:0}}));
  await page.locator('#btn-refresh-versions').click();
  await page.locator('.av-empty strong').waitFor();
  assert.equal(await page.locator('.av-empty strong').innerText(),'还没有 App 版本');
  if(screenshotDir)await screenshot('app-version-empty-desktop.png');
  assert.deepEqual(errors,[]);
  console.log('PASS multiple serials, search/select-results, retained selections, model intersection, legacy/multiple edit, clear validation, scope reset, upload, focus and responsive layout');
} finally {await browser.close();}
