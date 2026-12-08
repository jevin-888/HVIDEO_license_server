(() => {
  'use strict';
  const $ = id => document.getElementById('h265-' + id);
  let clients = [], selected = '';
  const token = () => sessionStorage.getItem('token') || localStorage.getItem('token') || '';
  function message(text, error=false) { $('message').textContent=text; $('message').style.color=error?'#b91c1c':'#176b44'; }
  async function api(path, options={}) {
    const response=await fetch(path,{...options,headers:{Authorization:'Bearer '+token(),'Content-Type':'application/json',...options.headers}});
    if(response.status===401) { location.href='/auth/login'; throw new Error('登录已过期'); }
    const result=await response.json();
    if(!response.ok || result.code!==0) throw new Error(result.message || '请求失败');
    return result.data;
  }
  const date = n => n ? new Date(n*1000).toLocaleString() : '永久';
  function cell(row,text) { const c=document.createElement('td');c.textContent=text;row.append(c);return c; }
  function button(host,text,action) { const b=document.createElement('button');b.type='button';b.textContent=text;b.onclick=action;host.append(b); }
  function renderClients() {
    $('clients').replaceChildren();const query=$('search').value.toLowerCase();
    clients.filter(c=>[c.machineCode,c.deviceName,c.customer].some(v=>v.toLowerCase().includes(query))).forEach(c=>{
      const row=document.createElement('tr');cell(row,c.deviceName+' / '+c.machineCode);cell(row,c.customer||'—');cell(row,c.appVersion);cell(row,date(c.lastSeen));
      cell(row,c.enabled!==1?'未授权 / 已停用':c.expiresAt && c.expiresAt<=Date.now()/1000?'已到期':date(c.expiresAt));
      button(cell(row,''),'管理',()=>{
        selected=c.machineCode;$('selected').textContent=c.deviceName+' · '+c.machineCode;$('customer').value=c.customer;$('note').value=c.note;
        $('enabled').checked=c.enabled===1;$('permanent').checked=c.expiresAt===0;
        const d=new Date((c.expiresAt||Date.now()/1000+86400*365)*1000);d.setMinutes(d.getMinutes()-d.getTimezoneOffset());$('expiry').value=d.toISOString().slice(0,16);
        $('expiry').disabled=$('permanent').checked;$('grant').hidden=false;
      });$('clients').append(row);
    });
    if(!$('clients').children.length) {const row=document.createElement('tr');cell(row,'暂无匹配电脑，请先启动客户端联网登记。').colSpan=6;$('clients').append(row);}
  }
  async function load() {
    const results=await Promise.all([api('/api/admin/h265/clients'),api('/api/admin/h265/releases')]);clients=results[0];renderClients();$('releases').replaceChildren();
    results[1].forEach(r=>{
      const row=document.createElement('tr');cell(row,r.version);cell(row,(r.fileSize/1048576).toFixed(1)+' MB');cell(row,r.notes);cell(row,r.published?'已发布':'已下架');
      const actions=cell(row,'');if(r.published){const a=document.createElement('a');a.href=r.downloadUrl;a.textContent='下载 ';actions.append(a);}
      button(actions,r.published?'下架':'发布',async()=>{try{await api('/api/admin/h265/releases/'+encodeURIComponent(r.id),{method:'PUT',body:JSON.stringify({published:!r.published})});await load();message('版本状态已更新');}catch(e){message(e.message,true);}});$('releases').append(row);
    });
  }
  $('refresh').onclick=()=>load().then(()=>message('列表已刷新')).catch(e=>message(e.message,true));$('search').oninput=renderClients;
  $('permanent').onchange=()=>{$('expiry').disabled=$('permanent').checked;};$('cancel').onclick=()=>{$('grant').hidden=true;};
  $('grant').onsubmit=async e=>{e.preventDefault();const expiry=$('permanent').checked?0:Math.floor(new Date($('expiry').value).getTime()/1000);
    if(!Number.isFinite(expiry)||expiry<0||($('enabled').checked&&expiry!==0&&expiry<=Date.now()/1000)){message('请选择未来的到期时间或永久授权',true);return;}
    const b=e.submitter;b.disabled=true;try{await api('/api/admin/h265/clients/'+encodeURIComponent(selected),{method:'PUT',body:JSON.stringify({customer:$('customer').value,note:$('note').value,enabled:$('enabled').checked,expiresAt:expiry})});$('grant').hidden=true;await load();message('授权已保存，请客户端刷新注册状态');}catch(err){message(err.message,true);}finally{b.disabled=false;}};
  $('upload').onsubmit=e=>{e.preventDefault();const file=$('file').files[0],version=$('version').value.trim();
    if(!file||file.name!=='hvideo-h265-'+version+'.exe'||file.size>512*1024*1024){message('请检查版本号、文件名和 512 MB 大小限制',true);return;}
    const body=new FormData();body.append('file',file);const xhr=new XMLHttpRequest(),b=e.submitter;b.disabled=true;$('progress').hidden=false;$('progress').value=0;
    xhr.open('POST','/api/admin/h265/releases?'+new URLSearchParams({version,notes:$('notes').value}));xhr.setRequestHeader('Authorization','Bearer '+token());
    xhr.upload.onprogress=e=>{if(e.lengthComputable)$('progress').value=e.loaded/e.total*100;};
    xhr.onload=async()=>{try{if(xhr.status===401){location.href='/auth/login';return;}const result=JSON.parse(xhr.responseText);if(xhr.status!==200||result.code!==0)throw new Error(result.message||'上传失败');$('upload').reset();await load();message('软件已发布，可从下载页面获取');}catch(err){message(err.message,true);}finally{b.disabled=false;$('progress').hidden=true;}};
    xhr.onerror=()=>{message('网络错误，上传失败',true);b.disabled=false;$('progress').hidden=true;};xhr.send(body);
  };
  document.addEventListener('admin-tab-changed',e=>{if(e.detail.name==='h265')load().catch(err=>message(err.message,true));});
  if(document.getElementById('panel-h265').style.display!=='none')load().catch(err=>message(err.message,true));
})();
