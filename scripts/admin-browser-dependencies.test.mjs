import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {createServer} from 'node:http';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {renderAdmin} from './admin-ui-fixture.mjs';

const assets=new Map([
 ['crypto-js-4.1.1/crypto-js.js','text/javascript'],
 ['ffmpeg-0.12.10/ffmpeg.js','text/javascript'],
 ['ffmpeg-0.12.10/814.ffmpeg.js','text/javascript'],
 ['ffmpeg-util-0.12.1/index.js','text/javascript'],
 ['ffmpeg-core-0.12.6/ffmpeg-core.js','text/javascript'],
 ['ffmpeg-core-0.12.6/ffmpeg-core.wasm','application/wasm'],
]);
const server=createServer((req,res)=>{
 const path=new URL(req.url,'http://local').pathname;
 if(path.startsWith('/admin-assets/')){
  const key=path.slice('/admin-assets/'.length),kind=assets.get(key);
  if(!kind){res.writeHead(404).end();return;}
  res.setHeader('Content-Type',kind);
  res.end(readFileSync(new URL('../src/vendor/'+key,import.meta.url)));return;
 }
 if(path==='/admin'){
  res.setHeader('Content-Type','text/html');
  res.end(renderAdmin({withAssets:true}).replace('function calculateFileHash(file) {','window.testCalculateFileHash=calculateFileHash;\nfunction calculateFileHash(file) {'));
  return;
 }
 if(path==='/favicon.ico'){res.writeHead(204).end();return;}
 let data={list:[],total:0};
 if(path==='/api/agent/info')data={role:'admin',username:'test'};
 if(path==='/api/config/all')data={};
 res.setHeader('Content-Type','application/json');res.end(JSON.stringify({code:0,data}));
});
await new Promise(resolve=>server.listen(0,'127.0.0.1',resolve));
const origin='http://admin-http.test:'+server.address().port;
const {chromium}=createRequire(new URL('../../Hvideo_server/package.json',import.meta.url))('playwright');
const browser=await chromium.launch({channel:'msedge',headless:true,args:['--host-resolver-rules=MAP admin-http.test 127.0.0.1','--no-proxy-server']});
try{
 const page=await browser.newPage(),errors=[],requests=[],warnings=[];
 page.on('pageerror',e=>errors.push(e.message));
 page.on('request',r=>requests.push(r.url()));
 page.on('console',m=>{if(m.type()==='warning'||m.type()==='error')warnings.push(m.text());});
 await page.addInitScript(()=>sessionStorage.setItem('token','e30.'+btoa(JSON.stringify({role:'admin',sub:'test-admin'}))+'.test'));
 await page.goto(origin+'/admin#merchant-groups');
 assert.equal(await page.evaluate(()=>window.isSecureContext),false);
 const content=Buffer.from([0,1,2,255,128,97,98,99]);
 const hashes=await page.evaluate(async bytes=>window.testCalculateFileHash(new File([new Uint8Array(bytes)],'test.apk')),Array.from(content));
 assert.equal(hashes.md5,createHash('md5').update(content).digest('hex'));
 assert.equal(hashes.sha256,createHash('sha256').update(content).digest('hex'));
 const length=await page.evaluate(async()=>{
  const [a,b]=await Promise.all([fnInitFFmpeg(),fnInitFFmpeg()]);
  if(a!==b)throw new Error('Concurrent FFmpeg initialization created two instances');
  const code=await a.exec(['-f','lavfi','-i','color=c=black:s=16x16:d=0.1','-frames:v','1','-c:v','libx264','smoke.mp4']);
  if(code!==0)throw new Error('FFmpeg encoding failed: '+code);
  const bytes=await a.readFile('smoke.mp4');
  await a.deleteFile('smoke.mp4');
  a.terminate();return bytes.length;
 });
 assert(length>0);
 await page.reload();
 assert.equal(await page.locator('#panel-merchant-groups').isVisible(),true);
 assert.deepEqual(errors,[]);
 assert.equal(requests.some(url=>url.startsWith('http')&&!url.startsWith(origin+'/')),false,requests.join('\n'));
 assert.equal(warnings.some(text=>/Cross-Origin-Opener|Tracking Prevention/.test(text)),false,warnings.join('\n'));
 console.log('PASS insecure HTTP refresh, no third-party requests, real binary APK hashes, real FFmpeg worker/WASM encoding, shared initialization');
}finally{
 await browser.close();await new Promise(resolve=>server.close(resolve));
}
