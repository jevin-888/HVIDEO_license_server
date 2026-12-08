import {readFileSync} from 'node:fs';
const root=new URL('../src/',import.meta.url),read=path=>readFileSync(new URL(path,root),'utf8');
export async function serveAdminAssets(page){
 const scripts=new Set(['crypto-js-4.1.1/crypto-js.js','ffmpeg-0.12.10/ffmpeg.js','ffmpeg-util-0.12.1/index.js','fflate-0.8.2/fflate.js']);
 await page.route('**/admin-assets/**',route=>{
  const key=new URL(route.request().url()).pathname.slice('/admin-assets/'.length);
  if(!scripts.has(key))return route.fulfill({status:404,body:''});
  return route.fulfill({contentType:'text/javascript',body:read('vendor/'+key)});
 });
}
export function renderAdmin({withAssets=false}={}){
 const html=read('admin.html');
 // Existing fixture tests intentionally run without optional browser libraries (previously blocked CDNs).
 return (withAssets?html:html.replace(/<script src="\/admin-assets\/[^\"]+"><\/script>/g,''))
 .replace('/* VOD_SHA256 */',read('vendor/sha256-0.11.1.min.js'))
 .replace('<!-- SERVER_LICENSE_PANEL -->',read('server-license-ui/panel.html'))
 .replace('<!-- PLAYER_LICENSE_PANEL -->',read('player-license-ui/panel.html'))
 .replace('<!-- MATRIX_NODE_LICENSE_PANEL -->',read('matrix-node-license-ui/panel.html'))
 .replace('<!-- H265_PANEL -->',read('h265-ui/panel.html'))
 .replace('<!-- SERVER_UPDATE_PANEL -->',read('server-update-ui/panel.html'))
 .replace('/* SERVER_PANEL_STYLES */',read('server-license-ui/main.css')+'\n'+read('player-license-ui/main.css')+'\n'+read('server-update-ui/main.css'))
 .replace('/* SERVER_PANEL_SCRIPTS */',read('server-license-ui/app.js')+'\n'+read('player-license-ui/downloads.js')+'\n'+read('player-license-ui/batch.js')+'\n'+read('player-license-ui/app.js')+'\n'+read('server-update-ui/app.js')+'\n'+read('h265-ui/app.js')+'\n'+read('matrix-node-license-ui/app.js'));
}
