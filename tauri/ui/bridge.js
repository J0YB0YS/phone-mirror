// connects the page to the Rust side of the app
(() => {
  const T = window.__TAURI__;
  const inv = (c, a) => T.core.invoke(c, a || {});
  window.pm = {
    getState: () => inv('get_state'),
    onState: fn => T.event.listen('state', e => fn(e.payload)),
    start: (serial, mode) => inv('start', { serial, mode }),
    stop: serial => inv('stop', { serial }),
    setSettings: (serial, patch) => inv('set_settings', { serial, patch }),
    setCam: (serial, patch) => inv('set_cam', { serial, patch }),
    cameras: serial => inv('cameras', { serial }),
    vcamInstall: () => inv('vcam_install'),
    setPhone: (serial, patch) => inv('set_phone', { serial, patch }),
    reorder: list => inv('reorder', { list }),
    savePhone: serial => inv('save_phone', { serial }),
    ignore: serial => inv('ignore', { serial }),
    unignore: serial => inv('unignore', { serial }),
    removePhone: serial => inv('remove_phone', { serial }),
    setGlobal: patch => inv('set_global', { patch }),
    setLang: lang => inv('set_lang', { lang }),
    iosFirewall: () => inv('ios_firewall'),
    iosAdd: () => inv('ios_add'),
    guideSeen: () => inv('guide_seen'),
    wifi: o => inv('wifi', { pair: o.pair || '', code: o.code || '', connect: o.connect || '' }),
    win: what => inv('win_action', { what })
  };
  // drag the window by its top bar
  document.addEventListener('mousedown', e => {
    if (e.button === 0 && e.target.closest('.titlebar') && !e.target.closest('button')) { e.preventDefault(); inv('win_action', { what: 'drag' }); }
  });
  document.addEventListener('dblclick', e => { if (e.target.closest('.titlebar') && !e.target.closest('button')) e.preventDefault(); });
})();
