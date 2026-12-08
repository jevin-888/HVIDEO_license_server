import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import {createHash,randomBytes} from 'node:crypto';
import assert from 'node:assert/strict';
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const html=readFileSync(new URL('../src/admin.html',import.meta.url),'utf8');
assert.match(html,/正在审核视频\.\.\./);
assert.doesNotMatch(html,/正在为 RK3566 优化视频格式/);
const vendor=readFileSync(new URL('../src/vendor/sha256-0.11.1.min.js',import.meta.url),'utf8');
const panel=html.slice(html.indexOf('<div id="panel-vod-updates"'),html.indexOf('<div class="card-title">更新包列表'));
const script=html.slice(html.indexOf('  // Upload progress covers'),html.indexOf('  // 页面加载时应用角色控制')).replace('/* VOD_SHA256 */',vendor);
const browser=await chromium.launch({channel:'msedge',headless:true});
try {
 const page=await browser.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));
 const data=Buffer.alloc(10*1024*1024,73),hash=createHash('sha256').update(data).digest('hex');
 let state={offset:4*1024*1024,complete:false},starts=[],chunks=[],completions=0,loseResponse=true,failLater=false;
 await page.route('http://upload.test/**',async route=>{
  const request=route.request(),url=new URL(request.url());
  if(url.pathname==='/admin')return route.fulfill({contentType:'text/html',body:panel.replace('style="display:none"','')});
  assert.equal(request.headers().authorization,'Bearer test');
  if(url.pathname==='/api/admin/vod-upload-sessions'){
   const b=request.postDataJSON();starts.push(b);
   if(b.fileName==='conflict.mp4')return route.fulfill({status:409,json:{code:409,message:'同名文件内容不同'}});
   if(b.fileName==='done.mp4')return route.fulfill({json:{code:0,data:{skipped:true,offset:b.fileSize}}});
   return route.fulfill({json:{code:0,data:{skipped:state.complete,uploadId:'session',offset:state.offset,chunkSize:4*1024*1024}}});
  }
  if(url.pathname.endsWith('/chunk')){
   const offset=Number(url.searchParams.get('offset')),bytes=request.postDataBuffer();
   chunks.push({offset,size:bytes.length});assert.equal(offset,state.offset);
   if(failLater)return route.abort('failed');
   assert(bytes.equals(data.subarray(offset,offset+bytes.length)));state.offset+=bytes.length;
   if(loseResponse){loseResponse=false;return route.abort('failed');}
   return route.fulfill({json:{code:0,data:{offset:state.offset}}});
  }
  if(url.pathname.endsWith('/complete')){completions++;state.complete=true;return route.abort('failed');}
  throw Error(url.pathname);
 });
 async function setup(){
  await page.goto('http://upload.test/admin');
  await page.addScriptTag({content:`var token='test',currentVodFilePackageId=null;
   function formatBytes(n){return n+' B';}function loadVodPackages(){}function loadVodPackageFiles(){}
   function setMsg(id,text){document.getElementById(id).textContent=text;}
   function api(path,opts){return fetch(path,{...opts,headers:{Authorization:'Bearer '+token,...opts?.headers}}).then(async r=>{if(!r.ok)throw Error((await r.json()).message);return r;});}
   ${script}`});
  await page.locator('#vod-upload-package').evaluate(el=>{const o=new Option('视频包','package');o.dataset.packageType='video';el.add(o);el.value='package';el.dispatchEvent(new Event('change'));});
 }
 await setup();
 for(const size of [0,1,55,56,63,64,65,129,1025]){
  const bytes=randomBytes(size);
  const actual=await page.evaluate(async bytes=>vodFileHash(new File([new Uint8Array(bytes)],'test'),()=>{}),[...bytes]);
  assert.equal(actual,createHash('sha256').update(bytes).digest('hex'));
 }
 const files=[{name:'done.mp4',buffer:Buffer.from('already'),mimeType:'video/mp4'},
  {name:'conflict.mp4',buffer:Buffer.from('different'),mimeType:'video/mp4'},
  {name:'resume.mp4',buffer:data,mimeType:'video/mp4'}];
 await page.locator('#vod-update-files').setInputFiles(files);await page.locator('#btn-upload-vod-files').click();
 await page.waitForFunction(()=>!vodUploadBusy,{},{timeout:30000});
 assert.deepEqual(chunks,[{offset:4194304,size:4194304},{offset:8388608,size:2097152}]);assert.equal(completions,1);
 assert(starts.filter(s=>s.fileName==='resume.mp4').every(s=>s.sha256===hash));
 assert.match(await page.locator('#msg-vod-updates').textContent(),/已存在跳过 2.*失败 1/);
 assert.match(await page.locator('#msg-vod-updates').textContent(),/conflict.mp4/);
 assert.notEqual(await page.locator('#vod-update-files').inputValue(),'');
 await setup();chunks=[];
 await page.locator('#vod-update-files').setInputFiles([files[0],files[2]]);
 await page.locator('#btn-upload-vod-files').click();await page.waitForFunction(()=>!vodUploadBusy);
 assert.deepEqual(chunks,[]);assert.equal(await page.locator('#vod-update-files').inputValue(),'');
 assert.equal(await page.locator('#vod-upload-stage').textContent(),'上传并登记完成');
 state={offset:4194304,complete:false};failLater=true;chunks=[];
 await page.locator('#vod-update-files').setInputFiles(files[2]);
 await page.locator('#btn-upload-vod-files').click();await page.waitForFunction(()=>!vodUploadBusy);
 assert.equal(chunks.length,3);assert(chunks.every(c=>c.offset===4194304));
 assert.match(await page.locator('#vod-upload-stage').textContent(),/未完成/);
 assert(await page.locator('#btn-upload-vod-files').isEnabled());assert.deepEqual(errors,[]);
 console.log('PASS HTTP SHA256, skip, conflicting file continues batch, chunk resume, lost chunk/completion responses, reload, bounded retries and retained selection');
}finally{await browser.close();}
