(function () {
  const panel = document.getElementById('panel-player-licenses');
  if (!panel) return;
  const modules = [['TV','TV'],['投屏','投屏'],['霸屏','霸屏'],['fusion','投影融合'],['effects','特效管理'],['scene','场景模板'],['cave','CAVE校正'],['stage','舞台控制'],['vod','VOD配置']];
  const layers = [[1,'视频1'],[2,'视频2'],[3,'视频3'],[4,'视频4'],[10,'输入1'],[11,'输入2'],[21,'歌词'],[30,'弹幕'],[31,'投屏'],[40,'文本'],[41,'消息'],[50,'霸屏'],[60,'图片'],[70,'Logo'],[71,'二维码']];
  const defaultModules = ['TV','霸屏','fusion','scene'], defaultLayers = [1,10,41,60,71];
  const el = id => document.getElementById(id);
  const token = () => sessionStorage.getItem('token') || localStorage.getItem('token') || '';
  const canManage = () => window.currentUser?.role === 'admin' || (window.currentUser?.role === 'agent' && window.currentUser?.player_license_permission?.enabled === true);
  const allowedModules = () => canManage() ? modules.map(([id])=>id) : [];
  const active = () => panel.style.display !== 'none' && canManage();
  const message = el('player-license-message'), issue = el('player-license-issue'), selectedDevice = el('player-device');
  const serialInput = el('player-device-serial'), searchButton = el('player-device-search'), supplierInput = el('player-supplier');
  const expiryInput = el('player-expiry'), quickDates = panel.querySelector('#player-quick-dates');
  let devices = [], records = [], pending = null, loading = false;
  let formDirty = false, chosenLicenseId = null;
  let batch = null;
  function dateInputValue(date) {
    return [date.getFullYear(),String(date.getMonth()+1).padStart(2,'0'),String(date.getDate()).padStart(2,'0')].join('-');
  }
  function calendarMonthsFromToday(months) {
    const date = new Date(), day = date.getDate();
    date.setDate(1); date.setMonth(date.getMonth()+months);
    date.setDate(Math.min(day,new Date(date.getFullYear(),date.getMonth()+1,0).getDate()));
    return date;
  }
  function setExpiry(date, selected) {
    formDirty = true;
    expiryInput.value = dateInputValue(date);
    selectQuickDate(selected);
    updatePreview();
  }
  function selectQuickDate(selected) {
    quickDates.querySelectorAll('button').forEach(button => {
      const active = button === selected;
      button.classList.toggle('active',active);
      button.setAttribute('aria-pressed',String(active));
    });
  }
  async function api(path, options = {}) {
    const r = await fetch(path, {...options, headers: {'Content-Type':'application/json','Authorization':'Bearer ' + token(), ...options.headers}});
    const j = await r.json().catch(() => ({message:'响应无效'}));
    if (!r.ok || j.code !== 0) throw new Error(j.message || '请求失败');
    return j.data;
  }
  function renderOptions(id, name, items, selected) {
    const root = el(id);
    root.replaceChildren();
    for (const [value,label] of items) {
      const l = document.createElement('label'), i = document.createElement('input');
      i.type = 'checkbox'; i.name = name; i.value = String(value); i.checked = selected.includes(value);
      if(id==='player-modules' && !allowedModules().includes(value)){i.checked=false;i.disabled=true;l.title='管理员未分配此模块';}
      l.append(i, document.createTextNode(label)); root.append(l);
    }
    const count = id === 'player-modules' ? el('player-module-count') : el('player-layer-count');
    if (count) count.textContent = `已选 ${root.querySelectorAll('input:checked').length} 项`;
  }
  function chooseDevice(fp, record = records.find(x => x.deviceFingerprint === fp && x.isCurrent) || records.find(x => x.deviceFingerprint === fp), supplier = '') {
    const device = devices.find(d => d.fingerprint === fp);
    const serial = device?.serial || record?.deviceSerial || record?.device?.serial || '';
    if (fp && !Array.from(selectedDevice.options).some(o => o.value === fp)) {
      selectedDevice.add(new Option(serial || fp, fp));
    }
    if (fp) selectedDevice.disabled = false;
    selectedDevice.value = fp;
    for (const [id,value] of Object.entries({
      'player-customer':record?.customer?.name || 'HVIDEO', 'player-supplier':device?.agent_name || supplier || record?.supplier?.name || '',
      'player-address':record?.customer?.address || '', 'player-contact':record?.customer?.contact || '',
      'player-channels':record?.license?.input_channel_count ?? 1, 'player-usage':record?.license?.usage_mode || 'buyout',
      'player-arrears':record?.license?.arrears_amount ?? 0, 'player-payment-qr':record?.license?.payment_qr_url || ''
    })) el(id).value = value;
    renderOptions('player-modules','module',modules,record?.license?.modules || defaultModules);
    if(record?.license?.modules?.some(m=>!allowedModules().includes(m)))message.textContent='历史授权中有未获分配的模块，本次续签已取消这些模块，请核对后签发。';
    renderOptions('player-layers','layer',layers,record?.license?.enabled_layers || defaultLayers);
    const d = record?.validity?.expiry_time ? new Date(record.validity.expiry_time * 1000) : null;
    expiryInput.value = d ? dateInputValue(d) : dateInputValue(calendarMonthsFromToday(12));
    selectQuickDate(d ? null : quickDates.querySelector('[data-years="1"]'));
    pending = null;
    formDirty = false;
    chosenLicenseId = record?.licenseId || null;
    renderHistory();
    updatePreview();
  }
  async function searchDevices(value = serialInput.value.trim(), supplier = supplierInput.value.trim()) {
    if (!value) { message.textContent = '请输入设备序列号'; return; }
    message.textContent = '正在查找设备…';
    try {
      const devicePath = window.currentUser?.role==='admin' ? '/api/admin/devices' : '/api/agent/devices';
      const result = await api(devicePath+'?page=1&page_size=100&serial=' + encodeURIComponent(value));
      const history = await api('/api/admin/player-licenses');
      if (batch?.active()) return;
      records = Array.isArray(history) ? history : [];
      devices = result?.list || [];
      selectedDevice.replaceChildren(new Option(devices.length ? '请选择匹配设备' : '未找到匹配设备',''));
      selectedDevice.disabled = devices.length === 0;
      for (const d of devices) selectedDevice.add(new Option((d.serial || '') + (d.device_name ? ' · ' + d.device_name : ''), d.fingerprint));
      if (devices.length === 1) chooseDevice(devices[0].fingerprint, undefined, supplier || devices[0].agent_name || '');
      message.textContent = devices.length ? '找到 ' + devices.length + ' 台设备，请选择授权设备' : '未找到匹配设备';
    } catch (e) { if (!batch?.active()) message.textContent = e.message; }
  }
  const stamp = v => v ? new Date(Number(v)*1000).toLocaleString() : '—';
  function renderHistory() {
    const body = el('player-license-records'); body.replaceChildren();
    const visibleRecords = selectedDevice.value ? records.filter(r => r.deviceFingerprint === selectedDevice.value) : [];
    const record = visibleRecords.find(r => r.isCurrent) || visibleRecords[0];
    el('player-license-empty').hidden = Boolean(record);
    if (!record) return;
    const license = record.license || {};
    const card = document.createElement('article'); card.className = 'player-license-record';
    card.dataset.licenseId = record.licenseId;
    const details = document.createElement('dl'); details.className = 'player-record-details';
    const row = document.createElement('div'), term = document.createElement('dt'), description = document.createElement('dd');
    term.textContent = '记录时间'; description.textContent = stamp(record.createdAt);
    row.append(term,description); details.append(row);
    const actions = document.createElement('div'); actions.className = 'player-record-actions';
    const renew = document.createElement('button'), download = document.createElement('button');
    renew.type = download.type = 'button'; renew.textContent = '回填续签'; download.textContent = '下载授权'; download.className = 'secondary';
    renew.onclick = () => chooseDevice(record.deviceFingerprint,record);
    download.disabled=(license.modules || []).some(module => !allowedModules().includes(module));
    if(download.disabled)download.title='授权包含管理员未分配的模块';
    download.onclick = async () => {
      download.disabled = true;
      try {
        const file = await api('/api/admin/player-licenses/' + encodeURIComponent(record.licenseId) + '/file');
        const serial = record.deviceSerial || record.device?.serial || devices.find(d => d.fingerprint === record.deviceFingerprint)?.serial || record.deviceFingerprint;
        await playerLicenseDownloads.zip([{serial,content:file.content}],playerLicenseDownloads.folderName(serial) + '.zip');
      } catch (error) { message.textContent = error.message; }
      finally { download.disabled = false; }
    };
    actions.append(renew,download); card.append(details,actions); body.append(card);
  }
  function updatePreview() {
    el('player-preview-customer').textContent = el('player-customer').value.trim() || '未填写客户名称';
    el('player-preview-supplier').textContent = supplierInput.value.trim() || '—';
    el('player-preview-device').textContent = selectedDevice.selectedOptions[0]?.textContent || '尚未选择设备';
    el('player-preview-expiry').textContent = expiryInput.value || '—';
    el('player-preview-channels').textContent = Number(el('player-channels').value) > 0 ? el('player-channels').value : '不限';
    el('player-preview-usage').textContent = el('player-usage').selectedOptions[0]?.textContent || '正常销售';
    el('player-preview-modules').textContent = Array.from(panel.querySelectorAll('#player-modules input:checked'), input => modules.find(([value]) => value === input.value)?.[1] || input.value).join('、') || '—';
    el('player-preview-layers').textContent = Array.from(panel.querySelectorAll('#player-layers input:checked'), input => layers.find(([value]) => value === Number(input.value))?.[1] || input.value).join('、') || '—';
  }
  async function load() {
    if (!token() || !active() || loading) return;
    if (batch?.active()) return;
    loading = true;
    try {
      const serialSearch=serialInput.value.trim();
      const devicePath=window.currentUser?.role==='admin'?'/api/admin/devices':'/api/agent/devices';
      devices=(await api(devicePath+'?page=1&page_size=500'+(serialSearch?'&serial='+encodeURIComponent(serialSearch):'')))?.list||[];
      const history = await api('/api/admin/player-licenses');
      if (batch?.active()) return;
      records = Array.isArray(history) ? history : [];
      const latest = records.find(r => r.deviceFingerprint === selectedDevice.value && r.isCurrent) || records.find(r => r.deviceFingerprint === selectedDevice.value);
      if (selectedDevice.value && !formDirty && latest?.licenseId !== chosenLicenseId) chooseDevice(selectedDevice.value,latest);
      else renderHistory();
    } catch (e) { if (!batch?.active()) message.textContent = e.message; }
    finally { loading = false; }
  }
  function requestId() {
    const bytes = crypto.getRandomValues(new Uint8Array(16)); bytes[6] = (bytes[6] & 15) | 64; bytes[8] = (bytes[8] & 63) | 128;
    const hex = Array.from(bytes,x => x.toString(16).padStart(2,'0')).join('');
    return [hex.slice(0,8),hex.slice(8,12),hex.slice(12,16),hex.slice(16,20),hex.slice(20)].join('-');
  }
  function readSettings() {
    const customerName = el('player-customer').value.trim();
    const inputChannelCount = Number(el('player-channels').value);
    const arrearsAmount = Number(el('player-arrears').value);
    const enabledLayers = Array.from(panel.querySelectorAll('#player-layers input:checked'),i => Number(i.value));
    if (!customerName) throw new Error('请填写客户名称');
    if (!enabledLayers.length) throw new Error('至少选择一个启用图层');
    if (!Number.isInteger(inputChannelCount) || inputChannelCount < 0 || inputChannelCount > 2147483647 || !Number.isFinite(arrearsAmount) || arrearsAmount < 0) throw new Error('输入通道数或欠费金额无效');
    return {customerName,supplierName:supplierInput.value.trim(),customerAddress:el('player-address').value.trim() || null,customerContact:el('player-contact').value.trim() || null,inputChannelCount,modules:Array.from(panel.querySelectorAll('#player-modules input:checked'),i => i.value),enabledLayers,usageMode:el('player-usage').value,arrearsAmount,paymentQrUrl:el('player-payment-qr').value.trim() || null};
  }
  issue.onclick = async () => {
    if(!canManage()){message.textContent='管理员尚未开放播放器授权权限';return;}
    if (batch?.active()) { await batch.preview(); return; }
    const fp = selectedDevice.value, expiry = el('player-expiry').value;
    const now = Math.floor(Date.now()/1000), expiryTime = Math.floor(new Date(expiry + 'T23:59:59').getTime()/1000);
    if (!fp || !Number.isFinite(expiryTime) || expiryTime <= now) { message.textContent = '请选择设备，填写客户名称和有效的到期日期'; return; }
    let settings;
    try { settings = readSettings(); } catch (error) { message.textContent = error.message; return; }
    const input = {...settings,deviceFingerprint:fp,deviceSerial:devices.find(d => d.fingerprint === fp)?.serial || records.find(r => r.deviceFingerprint === fp)?.deviceSerial || records.find(r => r.deviceFingerprint === fp)?.device?.serial || null,expiryTime};
    const snapshot = JSON.stringify(input);
    if (!pending || pending.snapshot !== snapshot) pending = {snapshot, body:{...input,requestId:requestId(),issueTime:now}};
    issue.disabled = true; message.textContent = '正在签发并发布…';
    try {
      const out = await api('/api/admin/player-licenses',{method:'POST',body:JSON.stringify(pending.body)});
      pending = null; formDirty = false; await load();
      message.textContent = '播放器授权已发布，设备序列号：' + (input.deviceSerial || '—') + '。普通模式下设备下次云端同步生效；网络 VOD 使用 VOD 服务器授权。';
    } catch (e) { message.textContent = e.message; }
    finally { issue.disabled = false; }
  };
  selectedDevice.onchange = () => chooseDevice(selectedDevice.value);
  panel.querySelector('.player-license-form').addEventListener('input',event => {
    if (!event.target.closest('.player-license-device-search')) formDirty = true;
    if (event.target.matches('input[type=checkbox]')) {
      const root = event.target.closest('.player-license-options'), counter = root?.id === 'player-modules' ? el('player-module-count') : el('player-layer-count');
      if(root && counter)counter.textContent=`已选 ${root.querySelectorAll('input:checked').length} 项`;
    }
    updatePreview();
  });
  panel.querySelector('.player-license-form').addEventListener('change',updatePreview);
  quickDates.querySelectorAll('button').forEach(button => {
    button.setAttribute('aria-pressed','false');
    button.addEventListener('click',() => {
      const months = Number(button.dataset.months || 0) + Number(button.dataset.years || 0) * 12;
      const date = calendarMonthsFromToday(button.dataset.permanent === 'true' ? 1200 : months);
      setExpiry(date,button);
    });
  });
  expiryInput.addEventListener('input',() => selectQuickDate(null));
  searchButton.onclick = () => searchDevices();
  serialInput.addEventListener('keydown', e => { if (e.key === 'Enter') searchDevices(); });
  el('player-license-refresh').onclick = () => batch?.active() ? batch.refresh() : load();
  el('tab-player-licenses').addEventListener('click',load);
  chooseDevice('');
  batch = createPlayerLicenseBatch({panel,api,readSettings,requestId,canManage,updatePreview,onSingle:load});
  window.addEventListener('hashchange',load);
  document.addEventListener('admin-tab-changed', event => {
    if (event.detail?.name === 'player-licenses') {
      const query = new URLSearchParams(location.search), serial = query.get('serial') || '';
      if (serial) { serialInput.value = serial; supplierInput.value = query.get('supplier') || ''; searchDevices(serial, supplierInput.value); }
      load();
    }
  });
  document.addEventListener('player-permissions-ready',()=>{
    if(!selectedDevice.value)chooseDevice('');
    else panel.querySelectorAll('#player-modules input').forEach(input=>{
      input.disabled=!allowedModules().includes(input.value);
      if(input.disabled)input.checked=false;
    });
    load();
  });
  setTimeout(() => {
    const query = new URLSearchParams(location.search), serial = query.get('serial') || '';
    if (serial) { serialInput.value = serial; supplierInput.value = query.get('supplier') || ''; searchDevices(serial, supplierInput.value); }
    load();
  },0);
  setInterval(load,15000);
})();
