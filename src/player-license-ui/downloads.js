const playerLicenseDownloads = (() => {
  let library;
  function folderName(serial) {
    let name = String(serial || '').trim().replace(/[<>:"/\\|?*\u0000-\u001f]/g,'_').slice(0,160).replace(/[. ]+$/g,'');
    if (!name) name = 'device';
    if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(name)) name = '_' + name;
    return name;
  }
  function save(blob,name) {
    const link = document.createElement('a'), url = URL.createObjectURL(blob);
    link.href = url; link.download = name; link.click();
    setTimeout(() => URL.revokeObjectURL(url),1000);
  }
  async function zip(entries,name,extras = {}) {
    if (!window.fflate) {
      if (!library) library = new Promise((resolve,reject) => {
        const script = document.createElement('script');
        script.src = '/admin-assets/fflate-0.8.2/fflate.js';
        script.onload = resolve;
        script.onerror = () => { script.remove(); library = null; reject(new Error('ZIP 组件加载失败，请重试')); };
        document.head.append(script);
      });
      await library;
    }
    const files = Object.create(null), used = new Set(), encoder = new TextEncoder();
    for (const entry of entries) {
      const base = folderName(entry.serial);
      let folder = base, suffix = 2;
      while (used.has(folder.toLowerCase())) folder = base + ' (' + suffix++ + ')';
      used.add(folder.toLowerCase());
      files[folder + '/license.dat'] = encoder.encode(entry.content);
    }
    for (const [path,content] of Object.entries(extras)) files[path] = encoder.encode(content);
    save(new Blob([window.fflate.zipSync(files,{level:0})],{type:'application/zip'}),name);
  }
  return {folderName,save,zip};
})();
