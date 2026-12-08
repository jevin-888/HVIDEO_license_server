import {createRequire} from 'node:module';
import {readFileSync, mkdtempSync, mkdirSync, writeFileSync, rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import assert from 'node:assert/strict';
const require = createRequire(new URL('../../Hvideo_server/package.json', import.meta.url));
const {chromium} = require('playwright');
const html = readFileSync(new URL('../src/admin.html', import.meta.url), 'utf8');
const panel = html.slice(html.indexOf('<div id="panel-vod-updates"'), html.indexOf('<div class="card-title">更新包列表'));
const script = html.slice(html.indexOf('  // Upload progress covers'), html.indexOf('  // 页面加载时应用角色控制'));
const dir = mkdtempSync(join(tmpdir(), 'vod-folder-test-'));
const browser = await chromium.launch({channel:'msedge', headless:true});
try {
  mkdirSync(join(dir, 'nested'));
  for (const name of ['1.hvideo', 'nested/2.MP4', 'songs.xlsx', 'photo.jpg']) writeFileSync(join(dir,name), 'test');
  const page = await browser.newPage();
  await page.setContent(panel.replace('style="display:none"', ''));
  await page.addScriptTag({content: `
    var token='test',currentVodFilePackageId=null,requests=[],registrations=[];
    function formatBytes(n){return n+' B';}
    function loadVodPackages(){} function loadVodPackageFiles(){}
    function setMsg(id,text){document.getElementById(id).textContent=text;}
    function api(path,options){registrations.push(JSON.parse(options.body));return Promise.resolve({json:async()=>({code:0})});}
    window.XMLHttpRequest=class {
      constructor(){this.upload={};}
      open(){} setRequestHeader(){}
      send(form){
        const file=form.get('file');requests.push(file.name);
        queueMicrotask(()=>{
          this.upload.onprogress({lengthComputable:true,loaded:4,total:4});this.upload.onload();
          this.status=200;this.responseText=JSON.stringify({code:0,data:{fileName:file.name,fileRole:'video',fileSize:file.size,storagePath:'/test',downloadUrl:'/test'}});this.onload();
        });
      }
    };
    ${script}
    uploadVodFile=async function(file,packageId,onProgress){requests.push(file.name);registrations.push({fileName:file.name});onProgress(1);return {skipped:false};};
  `});
  await page.locator('#vod-upload-package').evaluate(el=>{
    el.add(new Option('视频包','test'));el.value='test';el.selectedOptions[0].dataset.packageType='video';el.dispatchEvent(new Event('change'));
  });
  // Real browser folder picker includes nested files; only supported videos transfer.
  const chooserPromise=page.waitForEvent('filechooser');
  await page.locator('#btn-select-vod-folder').click();
  await (await chooserPromise).setFiles(dir);
  assert.match(await page.locator('#vod-folder-selection').textContent(), /可上传 2 个文件，忽略 2/);
  await page.locator('#btn-upload-vod-files').click();
  await page.waitForFunction(()=>!vodUploadBusy);
  assert.deepEqual((await page.evaluate(()=>requests)).sort(), ['1.hvideo','2.MP4']);
  assert.deepEqual((await page.evaluate(()=>registrations.map(r=>r.fileName))).sort(), ['1.hvideo','2.MP4']);
  assert.equal(await page.locator('#vod-update-folder').inputValue(),'');
  // Different subfolders with duplicate flat filenames are rejected before any upload.
  writeFileSync(join(dir,'nested/1.hvideo'),'different');
  await page.locator('#vod-update-folder').setInputFiles(dir);
  await page.locator('#btn-upload-vod-files').click();
  assert.match(await page.locator('#msg-vod-updates').textContent(), /同名文件/);
  assert.equal(await page.evaluate(()=>requests.length),2);
  // Choosing individual files clears the previous directory selection.
  await page.locator('#vod-update-files').setInputFiles({name:'3.mp4',mimeType:'video/mp4',buffer:Buffer.from('test')});
  assert.equal(await page.locator('#vod-update-folder').inputValue(),'');
  await page.locator('#vod-update-folder').setInputFiles(dir);
  assert.equal(await page.locator('#vod-update-files').inputValue(),'');
  await page.locator('#vod-upload-package').evaluate(el=>{el.selectedOptions[0].dataset.packageType='incremental';el.dispatchEvent(new Event('change'));});
  assert.match(await page.locator('#vod-folder-selection').textContent(), /可上传 4 个文件，忽略 1/);
  console.log('PASS native folder chooser, nested videos, filtering by package type, flat multipart filenames, registration, cleanup, duplicate-name preflight and picker switching');
} finally {
  await browser.close();
  rmSync(dir,{recursive:true,force:true});
}
