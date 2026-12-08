function createPlayerLicenseBatch({panel,api,readSettings,requestId,canManage,updatePreview,onSingle}) {
  const el = id => document.getElementById(id);
  const message = el('player-license-message'), dialog = el('player-batch-dialog');
  const issue = el('player-license-issue'), picker = el('player-batch-picker');
  const filters = ['player-batch-agent','player-batch-group','player-batch-model'].map(el);
  const selected = new Set(), limit = 500;
  let enabled = false, loading = false, running = false, ready = false, preparing = false;
  let devices = [], records = new Map(), visible = [], plan = [];
  const date = seconds => seconds ? new Date(seconds * 1000).toLocaleDateString() : '首次授权';
  const isAdmin = () => window.currentUser?.role === 'admin';
  const textCell = (row,value) => { const td = document.createElement('td'); td.textContent = value; row.append(td); return td; };
  function batchPreview() {
    if (!enabled) return;
    el('player-preview-customer').textContent = '批量授权 · ' + selected.size + ' 台';
    el('player-preview-device').textContent = '每台设备独立签发并绑定硬件指纹';
    if (el('player-batch-time-mode').value === 'renew') el('player-preview-expiry').textContent = '各设备分别续期';
    el('player-preview-supplier').textContent = el('player-batch-preserve').checked ? '沿用各设备资料' : el('player-supplier').value || '—';
  }
  function resetOptions(select,entries,label) {
    const old = select.value;
    select.replaceChildren(new Option(label,''));
    for (const [value,name] of entries) select.add(new Option(name,value));
    if (entries.some(([value]) => value === old)) select.value = old;
  }
  function filterOptions() {
    const agents = new Map(), groups = new Map(), models = new Map();
    for (const d of devices) {
      if (d.agent_id) agents.set(d.agent_id,d.agent_name || d.agent_id);
      if (d.model) models.set(d.model,d.model);
    }
    resetOptions(filters[0],[...agents],'全部代理商');
    for (const d of devices) {
      if ((!filters[0].value || d.agent_id === filters[0].value) && d.group_id) groups.set(d.group_id,d.group_name || d.group_id);
    }
    resetOptions(filters[1],[...groups],'全部分组');
    resetOptions(filters[2],[...models],'全部型号');
    el('player-batch-agent-label').hidden = !isAdmin();
  }
  function renderDevices() {
    const tokens = [...new Set(el('player-batch-serials').value.trim().split(/[\s,，;；]+/).filter(Boolean))];
    const matches = new Map();
    for (const d of devices) matches.set(d.serial,(matches.get(d.serial) || 0) + 1);
    const invalid = tokens.filter(serial => matches.get(serial) !== 1);
    const requested = new Set(tokens);
    visible = devices.filter(d => (!filters[0].value || d.agent_id === filters[0].value)
      && (!filters[1].value || d.group_id === filters[1].value)
      && (!filters[2].value || d.model === filters[2].value)
      && (!tokens.length || (requested.has(d.serial) && matches.get(d.serial) === 1)));
    const fingerprints = new Set(visible.map(d => d.fingerprint));
    for (const fp of selected) if (!fingerprints.has(fp)) selected.delete(fp);
    el('player-batch-match-message').textContent = invalid.length ? '以下序列号未注册、无权限或存在重号，已跳过：' + invalid.join('、') : '';
    const root = el('player-batch-devices'); root.replaceChildren();
    for (const d of visible) {
      const row = document.createElement('tr'), td = document.createElement('td'), check = document.createElement('input');
      check.type = 'checkbox'; check.checked = selected.has(d.fingerprint); check.setAttribute('aria-label','选择设备 ' + d.serial);
      check.onchange = () => {
        if (check.checked && selected.size >= limit) { check.checked = false; message.textContent = '每批最多选择 ' + limit + ' 台设备'; return; }
        if (check.checked) selected.add(d.fingerprint); else selected.delete(d.fingerprint);
        selectionStatus();
      };
      td.append(check); row.append(td);
      textCell(row,d.serial); textCell(row,d.model || '—'); textCell(row,d.group_name || '未分组');
      textCell(row,date(records.get(d.fingerprint)?.validity?.expiry_time)); root.append(row);
    }
    selectionStatus();
  }
  function selectionStatus() {
    el('player-batch-selection-status').textContent = ready ? `匹配 ${visible.length} 台 · 已选 ${selected.size} 台（每批最多 ${limit} 台）` : '设备数据未就绪';
    issue.disabled = loading;
    batchPreview();
  }
  async function refresh() {
    if (loading || running || preparing || !enabled) return;
    loading = true; ready = false; issue.disabled = true; selected.clear();
    el('player-batch-selection').disabled = true;
    el('player-batch-selection-status').textContent = '正在载入全部有权限的设备…';
    try {
      const path = isAdmin() ? '/api/admin/devices' : '/api/agent/devices';
      const all = new Map();
      for (let page = 1; ; page++) {
        const data = await api(path + '?page=' + page + '&page_size=200');
        if (!Array.isArray(data?.list) || !Number.isFinite(data.total)) throw new Error('设备列表响应无效');
        for (const d of data.list) if (d.fingerprint && d.serial) all.set(d.fingerprint,d);
        if (page * 200 >= data.total) break;
        if (!data.list.length || page >= 50) throw new Error('设备超过 10000 台或分页不完整，请联系管理员缩小设备范围');
      }
      const licenses = await api('/api/admin/player-licenses');
      if (!Array.isArray(licenses)) throw new Error('授权列表响应无效');
      devices = [...all.values()]; records = new Map(licenses.map(r => [r.deviceFingerprint,r]));
      ready = true; filterOptions(); renderDevices(); message.textContent = '请选择设备并配置统一权限，再预览批量授权';
    } catch (error) {
      devices = []; records.clear(); visible = []; el('player-batch-devices').replaceChildren();
      message.textContent = error.message; el('player-batch-selection-status').textContent = '载入失败，请点击刷新授权重试';
    } finally { loading = false; el('player-batch-selection').disabled = false; issue.disabled = false; }
  }
  async function switchMode(value) {
    if (value === enabled || running || loading || preparing || !canManage()) return;
    enabled = value; panel.classList.toggle('player-batch-active',value);
    el('player-mode-single').setAttribute('aria-pressed',String(!value));
    el('player-mode-batch').setAttribute('aria-pressed',String(value));
    panel.querySelector('.player-license-device-search').hidden = value;
    picker.hidden = !value; el('player-batch-preserve-label').hidden = !value; el('player-batch-time').hidden = !value;
    panel.querySelector('.player-license-history').hidden = value;
    issue.textContent = value ? '预览批量授权' : '签发并发布';
    message.textContent = '';
    if (value) await refresh(); else {
      el('player-expiry').disabled = false;
      el('player-quick-dates').querySelectorAll('button').forEach(button => button.disabled = false);
      el('player-batch-time-mode').value = 'uniform'; el('player-batch-months-label').hidden = true;
      updatePreview(); onSingle();
    }
  }
  function expiryFor(record,now) {
    if (el('player-batch-time-mode').value === 'uniform') return Math.floor(new Date(el('player-expiry').value + 'T23:59:59').getTime()/1000);
    const end = record?.validity?.expiry_time || 0;
    const d = new Date(Math.max(now,end)*1000), day = d.getDate();
    d.setDate(1); d.setMonth(d.getMonth()+Number(el('player-batch-months').value));
    d.setDate(Math.min(day,new Date(d.getFullYear(),d.getMonth()+1,0).getDate()));
    d.setHours(23,59,59,0); return Math.floor(d.getTime()/1000);
  }
  function renderPlan() {
    const root = el('player-batch-preview'); root.replaceChildren();
    for (const item of plan) {
      const row = document.createElement('tr');
      textCell(row,item.body.deviceSerial); textCell(row,item.body.customerName + ' / ' + (item.body.supplierName || '—'));
      textCell(row,date(item.oldExpiry)); textCell(row,date(item.body.expiryTime));
      let statusText = '首次授权';
      if (item.oldExpiry) statusText = '将替换现有授权';
      if (item.status === 'running') statusText = '正在签发…';
      if (item.status === 'failed') statusText = '失败：' + item.error;
      if (item.status === 'success') statusText = '签发成功（等待设备同步）';
      const status = textCell(row,statusText);
      status.dataset.state = item.status; root.append(row);
    }
    const success = plan.filter(x => x.status === 'success').length, failed = plan.filter(x => x.status === 'failed').length;
    el('player-batch-progress').textContent = `共 ${plan.length} 台 · 成功 ${success} 台 · 失败 ${failed} 台` + (running ? ' · 正在处理，请保持页面打开' : '');
    el('player-batch-retry').hidden = !failed; el('player-batch-retry').disabled = running;
    el('player-batch-csv').disabled = running || !plan.some(x => x.status === 'success' || x.status === 'failed');
    el('player-batch-zip').disabled = running || !success;
  }
  async function preview() {
    if (preparing || running) return;
    preparing = true; issue.disabled = true; panel.querySelector('.player-license-form').inert = true;
    try {
      if (!ready || loading) throw new Error('请先成功载入设备');
      if (!selected.size) throw new Error('请先选择要授权的设备');
      if (selected.size > limit) throw new Error('每批最多 500 台设备');
      const settings = readSettings(), now = Math.floor(Date.now()/1000);
      const licenses = await api('/api/admin/player-licenses');
      if (!Array.isArray(licenses)) throw new Error('授权列表响应无效');
      records = new Map(licenses.map(r => [r.deviceFingerprint,r]));
      plan = devices.filter(d => selected.has(d.fingerprint)).map(d => {
        const previous = records.get(d.fingerprint), customer = previous?.customer, supplier = previous?.supplier;
        const metadata = el('player-batch-preserve').checked ? {
          customerName:customer?.name || settings.customerName,
          customerAddress:customer ? customer.address || null : settings.customerAddress,
          customerContact:customer ? customer.contact || null : settings.customerContact,
          supplierName:supplier?.name || d.agent_name || settings.supplierName
        } : {};
        return {oldExpiry:previous?.validity?.expiry_time || 0,status:'pending',error:'',body:{...settings,...metadata,deviceFingerprint:d.fingerprint,deviceSerial:d.serial,requestId:requestId(),issueTime:now,expiryTime:expiryFor(previous,now)}};
      });
      if (plan.some(x => !Number.isFinite(x.body.expiryTime) || x.body.expiryTime <= now)) throw new Error('请填写有效的统一到期日');
      const replacing = plan.filter(x => x.oldExpiry).length;
      const moduleNames = Array.from(panel.querySelectorAll('#player-modules input:checked'),i => i.parentElement.textContent.trim()).join('、') || '无';
      const layerNames = Array.from(panel.querySelectorAll('#player-layers input:checked'),i => i.parentElement.textContent.trim()).join('、');
      el('player-batch-summary').textContent = `本次选择 ${plan.length} 台，其中 ${replacing} 台已有授权将被替换。输入通道：${settings.inputChannelCount || '不限'}；商业模式：${el('player-usage').selectedOptions[0].textContent}；模块：${moduleNames}；图层：${layerNames}。未匹配或无权限的设备不参与签发。请核对后确认。`;
      el('player-batch-confirm').hidden = false; el('player-batch-close').textContent = '返回修改';
      renderPlan(); dialog.showModal();
    } catch (error) { message.textContent = error.message; }
    finally { preparing = false; issue.disabled = false; panel.querySelector('.player-license-form').inert = false; }
  }
  async function run(retry) {
    if (running || !canManage()) return;
    running = true; el('player-batch-confirm').hidden = true; el('player-batch-close').disabled = true;
    const targets = plan.filter(x => retry ? x.status === 'failed' : x.status === 'pending');
    try {
      for (const item of targets) {
        item.status = 'running'; renderPlan();
        try {
          const output = await api('/api/admin/player-licenses',{method:'POST',body:JSON.stringify(item.body),signal:AbortSignal.timeout(30000)});
          if (!output?.content || !output?.licenseId) throw new Error('签发响应无效，请重试此项');
          item.output = output; item.status = 'success'; item.error = '';
        } catch (error) { item.status = 'failed'; item.error = error.message; }
        renderPlan();
      }
    } finally {
      running = false; el('player-batch-close').disabled = false; el('player-batch-close').textContent = '完成'; renderPlan();
    }
  }
  function csv() {
    const cell = value => '"' + String(value ?? '').replace(/^[=+@\-\t\r]/,"'$&").replaceAll('"','""') + '"';
    return '\ufeff' + [['序列号','客户','供应商','原到期日','新到期日','结果','说明'],...plan.map(x => [x.body.deviceSerial,x.body.customerName,x.body.supplierName,date(x.oldExpiry),date(x.body.expiryTime),x.status === 'success' ? '成功' : x.status === 'failed' ? '失败' : '待处理',x.error])].map(row => row.map(cell).join(',')).join('\r\n');
  }
  async function downloadZip() {
    try {
      const entries = plan.filter(x => x.status === 'success').map(item => ({serial:item.body.deviceSerial,content:item.output.content}));
      await playerLicenseDownloads.zip(entries,'player-licenses.zip',{'results.csv':csv()});
    } catch (error) { el('player-batch-progress').textContent = error.message; }
  }
  el('player-mode-single').onclick = () => switchMode(false);
  el('player-mode-batch').onclick = () => switchMode(true);
  filters.forEach(select => select.onchange = () => { selected.clear(); filterOptions(); renderDevices(); });
  el('player-batch-serials').oninput = () => { selected.clear(); renderDevices(); };
  el('player-batch-select-all').onclick = () => {
    if (!ready) return;
    if (visible.length > limit) { message.textContent = '匹配超过 500 台，请用筛选条件缩小范围'; return; }
    visible.forEach(d => selected.add(d.fingerprint)); renderDevices();
  };
  el('player-batch-clear').onclick = () => { selected.clear(); renderDevices(); };
  el('player-batch-time-mode').onchange = () => {
    const renew = el('player-batch-time-mode').value === 'renew';
    el('player-batch-months-label').hidden = !renew; el('player-expiry').disabled = renew;
    el('player-quick-dates').querySelectorAll('button').forEach(button => button.disabled = renew);
    updatePreview(); batchPreview();
  };
  panel.querySelector('.player-license-form').addEventListener('input',batchPreview);
  panel.querySelector('.player-license-form').addEventListener('change',batchPreview);
  el('player-batch-confirm').onclick = () => run(false);
  el('player-batch-retry').onclick = () => run(true);
  el('player-batch-close').onclick = () => { if (!running) dialog.close(); };
  dialog.addEventListener('cancel',event => { if (running) event.preventDefault(); });
  el('player-batch-csv').onclick = () => playerLicenseDownloads.save(new Blob([csv()],{type:'text/csv;charset=utf-8'}),'player-license-results.csv');
  el('player-batch-zip').onclick = downloadZip;
  window.addEventListener('beforeunload',event => { if (running) { event.preventDefault(); event.returnValue = ''; } });
  return {active:() => enabled,preview,refresh};
}
