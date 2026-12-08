(()=>{'use strict';
const panel=document.getElementById('panel-server-updates');
const $=id=>document.getElementById('history-'+id),machine=$('machine');
machine.value=new URLSearchParams(location.search).get('machineCode')||'';
let page=1,total=0,generation=0;
let active={machine:machine.value.trim(),package:'',status:'-1'};
function node(tag,text,cls){const e=document.createElement(tag);if(text!==undefined)e.textContent=text;if(cls)e.className=cls;return e;}
function date(value){if(!value)return '—';if(!value.includes('T'))return value;const d=new Date(value);return Number.isNaN(d.valueOf())?value:d.toLocaleString();}
async function load(){
 const own=++generation;
 const q=new URLSearchParams({page:String(page),status:active.status,package:active.package});
 q.set('machineCode',active.machine);
 const token=sessionStorage.getItem('token')||localStorage.getItem('token');
 try{
  const response=await fetch('/api/admin/server-update-records'+'?'+q,{headers:{Authorization:'Bearer '+(token||'')}});
  if(!response.ok)throw new Error(response.status===401||response.status===403?'请先登录管理员账号':'加载失败，将自动重试');
  const body=await response.json();if(body.code!==0)throw new Error('加载失败，将自动重试');
  if(own!==generation)return;
  const data=body.data;total=data.total;
  if(page>1&&(page-1)*20>=total){page=Math.max(1,Math.ceil(total/20));return load();}
  const frag=document.createDocumentFragment();
  for(const r of data.items){
   const tr=node('tr'),identity=node('td');identity.append(node('div',r.packageName,'name'),node('div',r.packageType==='legacy'?'历史任务':'v'+r.versionCode,'sub'));
   identity.append(node('div',r.machineCode,'sub'));
   const state=node('td');state.append(node('div',['等待更新','更新中','已完成','失败'][r.status],r.status===2?'ok':r.status===3?'bad':'busy'));
   const progress=r.status===2?100:Math.max(0,Math.min(100,Math.round(r.downloadedSize/Math.max(1,r.fileSize)*100)));
   const meter=node('progress');meter.max=100;meter.value=progress;state.append(meter,node('div',progress+'%','sub'));
   const details=node('details'),summary=node('summary','详情');details.append(summary);
   let info='记录编号'+': '+r.id+'\n'+'包版本'+': '+r.packageRevision+'\n'+'保存目录'+': '+r.localPath+'\n'+'结果 / 原因'+': '+r.message;
   if(r.receivedAt)info+='\n'+'最近上报'+': '+new Date(r.receivedAt*1000).toLocaleString();
   details.append(node('div',info,'detail'));const end=node('td');end.append(details);
   if(r.status===2||r.status===3){
    const remove=node('button','删除','btn btn-sm btn-danger');remove.type='button';
    remove.onclick=async()=>{
     if(!confirm('删除这条更新记录？云端立即删除，客户端下次联网同步后不再显示，无需客户端确认。不会删除视频或曲库。'))return;
     remove.disabled=true;
     try{
      const response=await fetch('/api/admin/server-update-records/'+encodeURIComponent(r.machineCode)+'/'+encodeURIComponent(r.id),{method:'DELETE',headers:{Authorization:'Bearer '+(token||'')}});
      const body=await response.json();if(!response.ok||body.code!==0)throw new Error(body.message||'删除失败');
      await load();
     }catch(e){$('notice').textContent=e.message||'删除失败';remove.disabled=false;}
    };end.append(remove);
   }
   tr.append(identity,state,node('td',(r.importedCount??'—')+' / '+(r.videoCount??'—')),node('td',date(r.startedAt)),node('td',date(r.finishedAt)),end);frag.append(tr);
  }
  if(!data.items.length){const tr=node('tr'),td=node('td','暂无更新记录');td.colSpan=6;tr.append(td);frag.append(tr);}
  $('rows').replaceChildren(frag);$('notice').textContent='';$('summary').textContent=page+' / '+Math.max(1,Math.ceil(total/20))+' · '+total+' '+'记录';
  $('prev').disabled=page<=1;$('next').disabled=page*20>=total;
 }catch(e){if(own===generation)$('notice').textContent=e.message||'加载失败，将自动重试';}
}
$('delete-failed').onclick=async()=>{
 const button=$('delete-failed');if(button.disabled)return;
 const scope={machineCode:machine.value.trim(),package:$('package').value.trim()};
 const token=sessionStorage.getItem('token')||localStorage.getItem('token');
 const headers={Authorization:'Bearer '+(token||'')};button.disabled=true;
 try{
  const q=new URLSearchParams({...scope,status:'3',page:'1'});
  const preview=await fetch('/api/admin/server-update-records?'+q,{headers});
  const result=await preview.json();if(!preview.ok||result.code!==0)throw new Error(result.message||'读取失败记录数量失败');
  const count=result.data.total;
  if(!count){$('notice').textContent='当前筛选范围内没有失败记录';return;}
  const scopeText='服务器：'+(scope.machineCode||'全部服务器')+'\n更新包：'+(scope.package||'全部更新包');
  if(!confirm(scopeText+'\n当前共 '+count+' 条失败记录，确定批量删除？\n包含所有分页，仅删除执行时仍为失败的记录。云端立即生效，无需客户端确认；不会删除视频或曲库。'))return;
  const response=await fetch('/api/admin/server-update-records/delete-failed',{method:'POST',headers:{...headers,'Content-Type':'application/json'},body:JSON.stringify(scope)});
  const body=await response.json();if(!response.ok||body.code!==0)throw new Error(body.message||'批量删除失败');
  active={machine:scope.machineCode,package:scope.package,status:'3'};
  machine.value=scope.machineCode;$('package').value=scope.package;$('status').value='3';page=1;
  await load();$('notice').textContent='已删除 '+body.data.deletedCount+' 条失败记录';
 }catch(e){$('notice').textContent=e.message||'批量删除失败';}
 finally{button.disabled=false;}
};
$('filters').addEventListener('submit',e=>{e.preventDefault();active={machine:machine.value.trim(),package:$('package').value.trim(),status:$('status').value};page=1;load();});
$('prev').onclick=()=>{if(page>1){page--;load();}};$('next').onclick=()=>{if(page*20<total){page++;load();}};
document.addEventListener('admin-tab-changed',event=>{
 if(event.detail.name!=='server-updates'){generation++;return;}
 if(Object.hasOwn(event.detail,'machineCode')){machine.value=event.detail.machineCode;active={...active,machine:machine.value};page=1;}
 load();
});
if(panel.style.display!=='none')load();
setInterval(()=>{if(!document.hidden&&panel.style.display!=='none'&&!panel.querySelector('details[open]'))load();},15000);
})();
