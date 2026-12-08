(() => {
  const rows = document.getElementById('matrix-node-license-rows');
  const message = document.getElementById('matrix-node-license-message');
  const token = () => sessionStorage.getItem('token') || localStorage.getItem('token');
  async function api(path, options = {}) {
    const response = await fetch(path, {...options, headers:{'Content-Type':'application/json','Authorization':'Bearer '+(token()||''),...options.headers}});
    const result = await response.json().catch(() => ({}));
    if (!response.ok || result.code !== 0) throw new Error(result.message || '请求失败');
    return result.data;
  }
  function date(value) {
    if (!value) return '未签发';
    return new Date(value * 1000).toLocaleString();
  }
  function dateInputValue(value) {
    return [value.getFullYear(), String(value.getMonth() + 1).padStart(2, '0'), String(value.getDate()).padStart(2, '0')].join('-');
  }
  function calendarMonthsFromToday(months) {
    const value = new Date(), day = value.getDate();
    value.setDate(1);
    value.setMonth(value.getMonth() + months);
    value.setDate(Math.min(day, new Date(value.getFullYear(), value.getMonth() + 1, 0).getDate()));
    return value;
  }
  function clearQuickDate(buttons) {
    buttons.forEach(button => {
      button.classList.remove('active');
      button.setAttribute('aria-pressed', 'false');
    });
  }
  async function load() {
    message.textContent = '正在读取';
    try {
      const devices = await api('/api/admin/matrix-node-licenses');
      rows.replaceChildren();
      for (const device of devices) {
        const row = document.createElement('tr');
        const values = [device.serialNumber, device.online ? '在线' : '离线', date(device.firstSeen), date(device.lastSeen), device.licensed ? '有效' : (device.licenseId ? '已过期' : '未授权'), date(device.expiresAt)];
        for (const value of values) { const cell = document.createElement('td'); cell.textContent = value; row.appendChild(cell); }
        const action = document.createElement('td'); action.className = 'matrix-node-license-action';
        const expiry = document.createElement('input'); expiry.type = 'date'; expiry.className = 'matrix-node-license-expiry'; expiry.min = dateInputValue(new Date()); expiry.setAttribute('aria-label', '授权到期日');
        const quickDates = document.createElement('div'); quickDates.className = 'matrix-node-license-quick-dates'; quickDates.setAttribute('aria-label', '授权期限快捷设置');
        const presets = [['1 个月', 1], ['3 个月', 3], ['6 个月', 6], ['1 年', 12], ['3 年', 36], ['永久', 1200]];
        const quickButtons = presets.map(([label, months]) => {
          const button = document.createElement('button'); button.type = 'button'; button.textContent = label;
          button.setAttribute('aria-pressed', 'false'); button.addEventListener('click', () => {
            expiry.value = dateInputValue(calendarMonthsFromToday(months));
            clearQuickDate(quickButtons);
            button.classList.add('active'); button.setAttribute('aria-pressed', 'true');
          });
          quickDates.append(button);
          return button;
        });
        expiry.addEventListener('input', () => clearQuickDate(quickButtons));
        const issue = document.createElement('button'); issue.type = 'button'; issue.className = 'btn btn-primary btn-sm'; issue.textContent = '签发';
        issue.addEventListener('click', async () => {
          if (!expiry.value) { message.textContent = '请选择到期日期'; return; }
          const expiresAt = Math.floor(new Date(expiry.value + 'T23:59:59').getTime() / 1000);
          if (!Number.isFinite(expiresAt) || expiresAt <= Date.now() / 1000) { message.textContent = '请选择有效的到期日期'; return; }
          issue.disabled = true;
          try {
            const bytes = crypto.getRandomValues(new Uint8Array(16)); bytes[6] = (bytes[6] & 15) | 64; bytes[8] = (bytes[8] & 63) | 128;
            const hex = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
            const requestId = [hex.slice(0,8),hex.slice(8,12),hex.slice(12,16),hex.slice(16,20),hex.slice(20)].join('-');
            await api('/api/admin/matrix-node-licenses', {method:'POST',body:JSON.stringify({requestId,serialNumber:device.serialNumber,expiresAt})});
            message.textContent = '授权已签发'; await load();
          } catch (error) { message.textContent = error.message; issue.disabled = false; }
        });
        action.append(expiry, quickDates, issue); row.appendChild(action); rows.appendChild(row);
      }
      message.textContent = `${devices.length} 台设备`;
    } catch (error) { message.textContent = error.message; }
  }
  document.getElementById('matrix-node-license-refresh').addEventListener('click', load);
  document.addEventListener('admin-tab-changed', event => { if (event.detail.name === 'matrix-node-licenses') load(); });
  if (location.hash === '#matrix-node-licenses' && token() && window.currentUser?.role === 'admin') load();
})();
