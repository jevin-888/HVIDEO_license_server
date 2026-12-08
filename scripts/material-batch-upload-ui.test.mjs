import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {renderAdmin} from './admin-ui-fixture.mjs';

const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true});
try{
  const page=await browser.newPage({viewport:{width:1440,height:1000}});
  const created=[],failedOnce=new Set();
  await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test-admin'}))+'.test'));
  await page.route('https://**',route=>route.abort());
  await page.route('http://materials.test/**',async route=>{
    const request=route.request();
    const url=new URL(request.url());
    if(!url.pathname.startsWith('/api/'))return route.fulfill({contentType:'text/html',body:renderAdmin()});
    if(url.pathname==='/api/agent/info')return route.fulfill({json:{code:0,data:{role:'admin',username:'test-admin'}}});
    if(url.pathname==='/api/config/all')return route.fulfill({json:{code:0,data:{material_categories:[{id:'cat-1',category_name:'通用素材'}],device_models:[],industry_categories:[],layer_types:[]}}});
    if(url.pathname==='/api/materials/upload')return route.fulfill({json:{code:0,data:{upload_token:'upload-token',file_size:request.postDataBuffer()?.length||1,md5:'m',sha256:'s'}}});
    if(url.pathname==='/api/materials'&&request.method()==='POST'){
      const item=request.postDataJSON();
      if(item.name==='第二首'&&!failedOnce.has(item.name)){
        failedOnce.add(item.name);
        return route.fulfill({status:500,json:{code:500,message:'模拟登记失败'}});
      }
      created.push(item);
      return route.fulfill({status:201,json:{code:0,data:{id:'material-'+created.length}}});
    }
    if(url.pathname==='/api/materials/statistics')return route.fulfill({json:{code:0,data:{total_count:0,video_count:0,image_count:0,audio_count:0,total_size:0,video_size:0,image_size:0,audio_size:0,approved_count:0,pending_count:0}}});
    if(url.pathname==='/api/materials')return route.fulfill({json:{code:0,data:{list:[],total:0,page:1,page_size:20}}});
    return route.fulfill({json:{code:0,data:[]}});
  });
  await page.goto('http://materials.test/admin#materials',{waitUntil:'domcontentloaded'});
  await page.locator('#btn-open-upload-modal').click();
  await page.locator('#material-category-id').selectOption('cat-1');
  await page.locator('#material-file').setInputFiles({name:'第一首.mp4',mimeType:'video/mp4',buffer:Buffer.from('one')});
  assert.equal(await page.locator('#material-name').inputValue(),'第一首');
  await page.locator('#material-file').setInputFiles([
    {name:'第一首.mp4',mimeType:'video/mp4',buffer:Buffer.from('one')},
    {name:'第二首.mp4',mimeType:'video/mp4',buffer:Buffer.from('two')},
    {name:'第三首.mp4',mimeType:'video/mp4',buffer:Buffer.from('three')}
  ]);
  assert.equal(await page.locator('#material-name').inputValue(),'');
  assert.equal(await page.locator('#material-name').isDisabled(),true);
  assert.match(await page.locator('#material-file-summary').innerText(),/已选择 3 个文件/);
  await page.locator('#btn-upload-material').click();
  await page.waitForFunction(()=>document.querySelector('#msg-material-upload').textContent.includes('失败 1 个'));
  assert.deepEqual(created.map(item=>item.name),['第一首','第三首']);
  assert.deepEqual(await page.locator('#material-file').evaluate(input=>Array.from(input.files,file=>file.name)),['第二首.mp4']);
  await page.locator('#btn-upload-material').click();
  await page.waitForFunction(()=>document.querySelector('#msg-material-upload').textContent.includes('本批上传完成'));
  assert.deepEqual(created.map(item=>item.name),['第一首','第三首','第二首']);
  console.log('PASS material batch names, continue-after-failure, retry-failed-only, metadata registration');
}finally{await browser.close();}
