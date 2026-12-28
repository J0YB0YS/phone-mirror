const PEN_SVG = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M16.5 3.5l4 4L8 20H4v-4z"/></svg>';
const TRASH_SVG = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/></svg>';
const X_SVG = '<svg width="12" height="12" viewBox="0 0 11 11"><path d="M1 1l9 9M10 1l-9 9" stroke="currentColor" stroke-width="1.4"/></svg>';
const SCREEN_SVG = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="6" y="2.5" width="12" height="19" rx="2.5"/><path d="M10.5 18.5h3"/></svg>';
const CAM_SVG = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><path d="M3 8h3.5L8.5 5h7l2 3H21v11H3z"/><circle cx="12" cy="13" r="3.5"/></svg>';
let S = { phones: [], fresh: [], ignored: [], lang: 'en' };
let userPicked = false, sel = null, toastT = null, modalKind = null, modalArg = null, wifiMsg = '', wifiBusy = false;
const asked = new Set();
const $ = id => document.getElementById(id);
const esc = v => String(v == null ? '' : v).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
function t(k, ...a) { const d = I18N[S.lang] || I18N.en; const v = d[k] != null ? d[k] : I18N.en[k]; return typeof v === 'function' ? v(...a) : (v == null ? k : v); }

// ---------- updating the page in place (no flashing: only what changed is touched) ----------
function morphChildren(from, to) {
  const fc = [...from.childNodes], tc = [...to.childNodes];
  for (let i = 0; i < tc.length; i++) {
    const f = fc[i], n = tc[i];
    if (!f) { from.appendChild(n.cloneNode(true)); continue; }
    if (f.nodeType !== n.nodeType || f.nodeName !== n.nodeName) { from.replaceChild(n.cloneNode(true), f); continue; }
    if (f.nodeType === 3 || f.nodeType === 8) { if (f.nodeValue !== n.nodeValue) f.nodeValue = n.nodeValue; continue; }
    if (f.nodeType === 1) {
      for (const a of [...f.attributes]) if (!n.hasAttribute(a.name)) f.removeAttribute(a.name);
      for (const a of [...n.attributes]) if (f.getAttribute(a.name) !== a.value) f.setAttribute(a.name, a.value);
      if (f.tagName === 'INPUT' && n.hasAttribute('value') && f !== document.activeElement && f.value !== n.getAttribute('value')) f.value = n.getAttribute('value');
      morphChildren(f, n);
    }
  }
  for (let i = fc.length - 1; i >= tc.length; i--) from.removeChild(fc[i]);
}
function patch(el, html) {
  if (el._html === html) return;
  el._html = html;
  const d = document.createElement('div'); d.innerHTML = html;
  morphChildren(el, d);
}

function statusOf(p) {
  if (p.kind === 'ios' && !p.running && S.ios && S.ios.ready) return { dot: 'on', text: t('iosReady') };
  if (p.running) return { dot: 'run', text: p.mode === 'camera' ? t('stCam') : t('stRun') };
  if (p.status === 'on') return { dot: 'on', text: t('stOn') };
  if (p.status === 'unauth') return { dot: 'unauth', text: t('stUnauth') };
  return { dot: '', text: t('stOff') };
}
function toast(msg) {
  const el = $('toast'); el.querySelector('span').textContent = msg;
  el.classList.add('show'); clearTimeout(toastT);
  toastT = setTimeout(() => el.classList.remove('show'), 1600);
}
function seg(attr, key, val, opts) {
  return '<div class="seg">' + opts.map(([v, label]) =>
    `<button class="${String(val) === v ? 'on' : ''}" ${attr}="${key}" data-v="${v}">${label}</button>`).join('') + '</div>';
}
function tog(attr, key, val, label, sub, dis) {
  return `<div class="tg ${val ? 'on' : ''} ${dis ? 'dis' : ''}" ${attr}="${key}"><div>${label}${sub ? `<small>${sub}</small>` : ''}</div><div class="sw"></div></div>`;
}

// ---------- side list ----------
function sideHtml() {
  let h = `<div class="sideHead"><h3>${t('myPhones')}</h3>
    <button class="plus" data-act="add" title="${t('addPhone')}">${S.fresh.length ? '<span class="badge"></span>' : ''}
    <svg width="14" height="14" viewBox="0 0 14 14"><path d="M7 1.5v11M1.5 7h11" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg></button></div>`;
  if (!S.phones.length) h += `<div class="none" style="padding:6px 8px">${t('noPhones')}</div>`;
  for (const p of S.phones) {
    const st = statusOf(p);
    h += `<div class="ph ${p.serial === sel ? 'sel' : ''}" data-s="${esc(p.serial)}" draggable="true" title="${t('dragTip')}">
      <div class="ic">${phoneArt(p.model, 26)}</div>
      <div style="min-width:0;flex:1"><div class="nm">${esc(p.name)}</div>
      <div class="st ${st.dot}"><span class="dot ${st.dot}"></span>${st.text}</div></div>
      <button class="pen" data-ren="${esc(p.serial)}" title="${t('rename')}">${PEN_SVG}</button></div>`;
  }
  h += `<div class="glob">
    ${tog('data-g', 'notify', S.notify, t('notify'))}
    ${tog('data-g', 'startup', S.startup, t('startup'), t('startupSub'))}
    <div class="ver">${t('ver', S.version || '')}</div>
  </div>`;
  return h;
}

// ---------- main panel ----------
function lensList(cam) {
  if (!cam) return ['1'];
  const out = [];
  const add = z => { const v = String(Math.round(z * 10) / 10); if (z >= cam.zmin - 0.001 && z <= cam.zmax + 0.001 && !out.includes(v)) out.push(v); };
  if (cam.zmin < 1) add(cam.zmin);
  [1, 2, 3, 5, 10].forEach(add);
  return out.length ? out : ['1'];
}
function pickCam(cams, facing) {
  const c = (cams || []).filter(x => x.facing === facing);
  c.sort((a, b) => a.zmin - b.zmin || (b.zmax - b.zmin) - (a.zmax - a.zmin) || a.id - b.id);
  return c[0] || null;
}

// ---------- iPhone ----------
function iosGo(p) {
  const i = S.ios || {};
  if (p.running) return `<button class="btn red go" id="goBtn">${t('stopShow')}</button>`;
  if (!i.fw) return '';
  if (i.ready) return `<button class="btn pri go" disabled>${t('iosFromPhone')}</button>`;
  return `<button class="btn pri go" id="goBtn">${t('iosGetReady')}</button>`;
}
function iosHtml(p) {
  const s = p.settings, i = S.ios || {};
  let top = '';
  if (!i.have) top = `<div class="err">${t('iosMissing')}</div>`;
  else if (i.pin) top = `<div class="iospin"><div>${t('iosPinT')}</div><b class="ltr">${esc(i.pin)}</b><small>${t('iosPinS')}</small></div>`;
  else if (i.needHevc) top = `<div class="hint">${t('iosHevc')}</div>`;
  else if (p.running) top = `<div class="hint ok">${i.link === 'usb' ? t('iosOnUsb') : t('iosOnWifi')}</div>`;
  else if (!i.fw) top = `<div class="hint"><b>${t('iosFwT')}</b><br>${t('iosFwP')}<br><button class="btn pri" data-act="iosFw" style="margin-top:10px" ${i.fwJob ? 'disabled' : ''}>${i.fwJob ? t('iosFwWait') : t('iosAllow')}</button></div>`;
  const how = p.running || !i.fw ? '' : `<div class="sec full"><h4>${t('iosHowT')}</h4>
      <ol class="steps">${[1, 2, 3].map(n => `<li><span class="n">${n}</span>${t('ios' + n)}</li>`).join('')}</ol>
      <div class="note">${i.cable ? t('iosCable') : i.usb ? t('iosHotspot') : t('iosWifi')}</div></div>`;
  return `${top}<div class="grid">
    ${how}
    <div class="sec"><h4>${t('sound')}</h4>${seg('data-k', 'audio', s.audio === 'phone' ? 'phone' : 'pc', [['pc', t('sPc')], ['phone', t('iosMute')]])}<div class="mh">${t('iosSound')}</div></div>
    <div class="sec"><h4>${t('quality')}</h4>${seg('data-k', 'size', ['1440', '1080'].includes(s.size) ? s.size : '0', [['0', t('best')], ['1440', '1440'], ['1080', '1080']])}${seg('data-k', 'fps', s.fps, [['60', t('fps', 60)], ['120', t('fps', 120)]])}
      <div class="mh">${t('iosQual')}</div></div>
    <div class="sec full"><h4>${t('windowSec')}</h4>
      ${tog('data-t', 'onTop', s.onTop, t('onTop'))}
      ${tog('data-t', 'fullscreen', s.fullscreen, t('fullscreen'), t('iosFull'))}
      ${tog('data-t', 'borderless', s.borderless, t('borderless'))}
    </div>
    <div class="sec full">${tog('data-p', 'autoMirror', p.autoMirror, t('iosAuto'), t('iosAutoSub'))}</div>
  </div>`;
}

function goButton(p, tab) {
  if (p.kind === 'ios') return iosGo(p);
  const ready = p.status === 'on';
  if (p.running && p.mode === tab) return `<button class="btn red go" id="goBtn">${t('stopShow')}</button>`;
  if (p.running) return `<button class="btn pri go" id="goBtn">${tab === 'camera' ? t('toCam') : t('toScreen')}</button>`;
  const virt = tab === 'camera' && p.cam.output === 'virtual';
  const ok = ready && (!virt || (S.obsCam && S.vcamReady));
  return `<button class="btn ${tab === 'camera' ? 'grn' : 'pri'} go" id="goBtn" ${ok ? '' : 'disabled'}>${virt ? t('startVcam') : tab === 'camera' ? t('startCam') : t('showScreen')}</button>`;
}

function screenHtml(p) {
  const s = p.settings;
  return `<div class="grid">
    <div class="sec"><h4>${t('sound')}</h4>${seg('data-k', 'audio', s.audio, [['pc', t('sPc')], ['phone', t('sPhone')], ['both', t('sBoth')]])}</div>
    <div class="sec"><h4>${t('quality')}</h4>${seg('data-k', 'size', s.size, [['0', t('qOrig')], ['1920', '1920'], ['1280', '1280']])}${seg('data-k', 'fps', s.fps, [['60', t('fps', 60)], ['120', t('fps', 120)]])}</div>
    <div class="sec"><h4>${t('phoneSec')}</h4>
      ${tog('data-t', 'screenOff', s.screenOff, t('screenOff'), s.viewOnly ? t('screenOffView') : '', s.viewOnly)}
      ${tog('data-t', 'stayAwake', s.stayAwake, t('stayAwake'), '', s.viewOnly)}
      ${tog('data-t', 'powerOffOnClose', s.powerOffOnClose, t('powerOff'), '', s.viewOnly)}
      ${tog('data-t', 'viewOnly', s.viewOnly, t('viewOnly'), t('viewOnlySub'))}
    </div>
    <div class="sec"><h4>${t('windowSec')}</h4>
      ${tog('data-t', 'onTop', s.onTop, t('onTop'))}
      ${tog('data-t', 'fullscreen', s.fullscreen, t('fullscreen'))}
      ${tog('data-t', 'borderless', s.borderless, t('borderless'))}
      ${tog('data-t', 'h265', s.h265, t('h265'), t('h265Sub'))}
    </div>
    <div class="sec full">${tog('data-p', 'autoMirror', p.autoMirror, t('autoMirror'), t('autoMirrorSub'))}</div>
  </div>`;
}

function cameraHtml(p) {
  const c = p.cam;
  const busy = (S.camBusy || []).includes(p.serial);
  if (!p.cams && p.status === 'on' && !busy && !asked.has(p.serial)) { asked.add(p.serial); setTimeout(() => pm.cameras(p.serial), 0); }
  // old saved lists had no video sizes: ask again once
  if (p.cams && p.cams[0] && !p.cams[0].sizes && p.status === 'on' && !busy && !asked.has(p.serial)) { asked.add(p.serial); setTimeout(() => pm.cameras(p.serial), 0); }
  const virt = c.output === 'virtual';
  const outSec = `<div class="sec full"><h4>${t('output')}</h4>
    ${seg('data-c', 'output', c.output || 'window', [['window', t('outWindow')], ['virtual', t('outVirtual')]])}
    ${virt ? vcamStatus() : ''}</div>`;
  let camSec, qualSec = '';
  if (busy) camSec = `<div class="none"><span class="spin"></span>${t('camFinding')}</div>`;
  else if (!p.cams) camSec = `<div class="none">${p.status === 'on' ? t('camNone') : t('camConnect')}</div>`;
  else {
    const facings = ['back', 'front'].filter(f => p.cams.some(x => x.facing === f));
    const cam = pickCam(p.cams, c.facing) || pickCam(p.cams, facings[0]);
    const lenses = lensList(cam);
    const zoom = lenses.includes(String(c.zoom)) ? String(c.zoom) : '1';
    const rot = ((+c.rot || 0) % 360 + 360) % 360;
    camSec = seg('data-c', 'facing', cam ? cam.facing : c.facing, facings.map(f => [f, t(f)])) +
      `<div class="mh" style="margin-top:14px">${t('lens')}</div>
       <div class="lens">${lenses.map(z => `<button class="${z === zoom ? 'on' : ''}" data-c="zoom" data-v="${z}">${z}x</button>`).join('')}</div>
       <div class="mh">${t('rotate')}</div>
       <div class="rotrow">
         <button class="rotb" data-act="rotL" title="${t('rotL')}"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4v6h6"/><path d="M3.5 13a8.5 8.5 0 1 0 2.2-7.3L3 10"/></svg></button>
         <div class="rotpic"><div style="transform:rotate(${rot}deg)"></div><span>${rot}°</span></div>
         <button class="rotb" data-act="rotR" title="${t('rotR')}"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 4v6h-6"/><path d="M20.5 13a8.5 8.5 0 1 1-2.2-7.3L21 10"/></svg></button>
         <span class="rothint">${rot === 90 || rot === 270 ? t('portrait') : t('landscape')}</span>
       </div>
       <div style="margin-top:6px">${tog('data-ct', (cam ? cam.facing : c.facing) === 'front' ? 'mirrorFront' : 'mirrorBack',
         (cam ? cam.facing : c.facing) === 'front' ? c.mirrorFront !== false : c.mirrorBack === true, t('mirror'), t('mirrorSub'))}</div>`;
    if (cam) {
      const ars = [['16:9', '16:9'], ['4:3', '4:3'], ['1:1', '1:1'], ['full', t('arFull')]];
      const target = a => a === '4:3' ? 4 / 3 : a === '1:1' ? 1 : a === 'full' ? cam.w / cam.h : 16 / 9;
      const ar = c.ar || '16:9';
      const sizes = (cam.sizes || []).filter(([w, h]) => Math.abs(w / h - target(ar)) < 0.03).sort((a, b) => b[0] * b[1] - a[0] * a[1]);
      const label = (w, h) => { const m = Math.min(w, h); const tag = m >= 2100 ? '4K' : m >= 1400 ? '1440p' : m >= 1000 ? '1080p' : m >= 700 ? '720p' : ''; return `${w}×${h}${tag ? `<small>${tag}</small>` : ''}`; };
      const res = c.res && c.res !== 'max' && sizes.some(([w, h]) => `${w}x${h}` === c.res) ? c.res : 'max';
      const fpsList = (cam.fps || []).filter(f => f <= 60).sort((a, b) => b - a);
      const fps = c.fps && c.fps !== 'max' && fpsList.includes(+c.fps) ? String(c.fps) : 'max';
      qualSec = `<div class="sec full"><h4>${t('camQuality')}</h4>
        <div class="mh" style="margin-top:0">${t('aspect')}</div>${seg('data-c', 'ar', ar, ars)}
        <div class="mh">${t('resolution')}</div>
        <div class="chips"><button class="${res === 'max' ? 'on' : ''}" data-c="res" data-v="max">${t('best')}${sizes[0] ? `<small>${sizes[0][0]}×${sizes[0][1]}</small>` : ''}</button>
          ${sizes.slice(0, 8).map(([w, h]) => `<button class="${res === `${w}x${h}` ? 'on' : ''}" data-c="res" data-v="${w}x${h}">${label(w, h)}</button>`).join('')}</div>
        <div class="mh">${t('fpsT')}</div>
        <div class="chips"><button class="${fps === 'max' ? 'on' : ''}" data-c="fps" data-v="max">${t('best')}${fpsList[0] ? `<small>${fpsList[0]}</small>` : ''}</button>
          ${fpsList.map(f => `<button class="${fps === String(f) ? 'on' : ''}" data-c="fps" data-v="${f}">${t('fps', f)}</button>`).join('')}</div>
      </div>`;
    }
  }
  const isBack = c.facing === 'back';
  return `<div class="info">${virt ? t('camInfoVirtual') : t('camInfo')}</div>
  <div class="grid">
    ${outSec}
    <div class="sec full"><h4>${t('camWhich')}${p.status === 'on' && !busy ? `<button class="link" data-act="recam">${t('refresh')}</button>` : ''}</h4>${camSec}</div>
    ${qualSec}
    <div class="sec"><h4>${t('phoneSec')}</h4>
      ${tog('data-ct', 'mic', c.mic && !virt, t('mic'), virt ? t('micVirtual') : t('micSub'), virt)}
      ${tog('data-ct', 'torch', c.torch && isBack, t('torch'), '', !isBack)}
      ${tog('data-ct', 'stayAwake', c.stayAwake, t('stayAwake'))}
      ${tog('data-ct', 'dim', c.dim, t('dim'), t('dimSub'))}
    </div>
    <div class="sec"><h4>${t('windowSec')}</h4>
      ${tog('data-ct', 'onTop', c.onTop, t('onTop'), '', virt)}
      ${tog('data-ct', 'fullscreen', c.fullscreen, t('fullscreen'), '', virt)}
      ${tog('data-ct', 'borderless', c.borderless, t('borderless'), '', virt)}
    </div>
  </div>`;
}

function vcamStatus() {
  if (!S.obsCam) return `<div class="hint" style="margin:10px 0 0">${t('needObs')}</div>`;
  if (S.vcamJob === 'downloading') return `<div class="vcambox"><span>${t('vcamGetting')}</span><div class="bar"><i></i></div></div>`;
  if (!S.vcamReady) return `<div class="vcambox">${S.vcamJob === 'error' ? `<span style="color:#FF9A9D">${t('vcamErr')}</span>` : `<span>${t('vcamNeed')}</span>`}<button class="btn pri" data-act="vcam" style="padding:7px 12px">${t('vcamGet')}</button></div>`;
  return `<div class="vcambox"><span class="dot run"></span><span>${t('vcamReadyT')}</span></div>`;
}

function mainHtml() {
  const p = S.phones.find(x => x.serial === sel);
  if (!p) {
    return `<div class="empty"><div>${phoneArt('', 48)}<b style="margin-top:12px">${t('emptyT')}</b>
      <div>${t('emptyP')}</div><button class="btn pri" data-act="guide" style="margin-top:16px">${t('showMe')}</button></div></div>`;
  }
  const tab = p.tab === 'camera' ? 'camera' : 'screen';
  const st = statusOf(p), mn = modelName(p.model);
  return `<div class="head">
    <div class="big">${phoneArt(p.model, 40)}</div>
    <div class="t"><input class="name" id="nameIn" value="${esc(p.name)}" spellcheck="false" title="${t('rename')}">
      <div class="pill ${st.dot}"><span class="dot ${st.dot}"></span>${st.text}${mn && mn !== p.name ? ` <span class="mdl">· ${esc(mn)}</span>` : ''}</div></div>
    ${goButton(p, tab)}
  </div>
  ${p.kind === 'ios' ? '' : `<div class="tabs">
    <button class="${tab === 'screen' ? 'on' : ''}" data-tab="screen">${SCREEN_SVG}${t('tabScreen')}${p.running && p.mode === 'screen' ? '<span class="live"></span>' : ''}</button>
    <button class="cam ${tab === 'camera' ? 'on' : ''}" data-tab="camera">${CAM_SVG}${t('tabCamera')}${p.running && p.mode === 'camera' ? '<span class="live"></span>' : ''}</button>
  </div>`}
  ${p.error ? `<div class="err">${esc(p.error)}</div>` : ''}
  ${p.status === 'unauth' ? `<div class="hint">${t('allowHint')}</div>` : ''}
  ${p.kind === 'ios' ? iosHtml(p) : tab === 'camera' ? cameraHtml(p) : screenHtml(p)}
  <div class="foot"><button class="btn red" data-del="${esc(p.serial)}">${t('delPhone')}</button></div>`;
}

// ---------- pop-ups ----------
function modalHtml() {
  const close = `<button class="x" data-act="close">${X_SVG}</button>`;
  if (modalKind === 'rename') {
    const p = S.phones.find(x => x.serial === modalArg); if (!p) return '';
    return `${close}<h5>${t('renameT')}</h5><p>${t('renameP')}</p>
      <input class="field" id="renIn" value="${esc(p.name)}" spellcheck="false" maxlength="40">
      <div class="row"><button class="btn pri" data-act="renOk">${t('save')}</button><button class="btn red" data-act="close">${t('cancel')}</button></div>`;
  }
  if (modalKind === 'delete') {
    const p = S.phones.find(x => x.serial === modalArg); if (!p) return '';
    return `<h5>${esc(t('delT', p.name))}</h5><p>${t('delP')}</p>
      <div class="row"><button class="btn red" data-act="delOk">${t('del')}</button><button class="btn sec" data-act="close">${t('cancel')}</button></div>`;
  }
  if (modalKind === 'add') {
    let h = `${close}<h5>${t('addT')}</h5><div class="mh">${t('connectedPhones')}</div>`;
    if (!S.fresh.length) h += `<div class="none">${t('noNew')}</div>`;
    for (const f of S.fresh) h += `<div class="li"><div class="nm">${esc(f.name)}<div class="sub">${f.status === 'unauth' ? t('stUnauth') : esc(modelName(f.model) || f.model)}</div></div>
      <button class="btn pri" data-save="${esc(f.serial)}" ${f.status === 'on' ? '' : 'disabled'}>${t('save')}</button>
      <button class="btn red" data-ign="${esc(f.serial)}">${t('ignore')}</button></div>`;
    h += `<div class="mh">${t('ignoredList')}</div>`;
    if (!S.ignored.length) h += `<div class="none">${t('noIgnored')}</div>`;
    for (const f of S.ignored) h += `<div class="li"><div class="nm">${esc(f.name)}<div class="sub">${f.status === 'off' ? t('isOff') : t('isOn')}</div></div>
      <button class="btn sec" data-unign="${esc(f.serial)}">${t('bringBack')}</button></div>`;
    if (S.ios && S.ios.have && !S.phones.some(p => p.kind === 'ios')) h += `<div class="mh">iPhone</div><div class="li"><div class="nm">iPhone<div class="sub">${t('iosAddP')}</div></div><button class="btn pri" data-act="iosAdd">${t('save')}</button></div>`;
    h += `<div class="mh">${t('wifiT')}</div><div class="note">${t('wifiNote')}</div>
      <div class="wifi"><input class="field ltr" id="wPair" placeholder="Pairing: 192.168.1.5:37000"><input class="field ltr" id="wCode" placeholder="Code" maxlength="8"></div>
      <div class="wifi" style="margin-top:8px"><input class="field ltr" id="wConn" placeholder="IP & Port: 192.168.1.5:41000"><button class="btn pri" data-act="wifi" ${wifiBusy ? 'disabled' : ''}>${wifiBusy ? '…' : t('connect')}</button></div>
      ${wifiMsg ? `<div class="wifiout">${esc(wifiMsg)}</div>` : ''}`;
    return h;
  }
  if (modalKind === 'guide') {
    return `${close}<h5>${t('guideT')}</h5><p>${t('guideP')}</p>
      <ol class="steps">${[1, 2, 3, 4, 5, 6].map(i => `<li><span class="n">${i}</span>${t('g' + i)}</li>`).join('')}</ol>
      <div class="note">${t('gNote')}</div>
      <div class="row"><button class="btn pri" data-act="close">${t('gotIt')}</button></div>`;
  }
  return '';
}
function openModal(kind, arg) {
  modalKind = kind; modalArg = arg || null; if (kind === 'add') wifiMsg = '';
  const box = $('mBox'); box.className = 'box' + (kind === 'add' || kind === 'guide' ? ' wide' : '');
  box._html = null; box.innerHTML = modalHtml();
  $('modal').classList.add('show');
  if (kind === 'rename') setTimeout(() => { const i = $('renIn'); if (i) { i.focus(); i.select(); } }, 60);
}
function closeModal() {
  if (modalKind === 'guide' && !S.guideShown) pm.guideSeen();
  $('modal').classList.remove('show'); modalKind = null;
}

// ---------- right-click menu ----------
function showCtx(serial, x, y) {
  const c = $('ctx');
  c.innerHTML = `<button data-ren="${esc(serial)}">${PEN_SVG}${t('rename')}</button><hr><button class="red" data-del="${esc(serial)}">${TRASH_SVG}${t('del')}</button>`;
  c.classList.add('show');
  const w = c.offsetWidth, h = c.offsetHeight;
  c.style.left = Math.max(8, Math.min(x, innerWidth - w - 8)) + 'px';
  c.style.top = Math.max(8, Math.min(y, innerHeight - h - 8)) + 'px';
}
function hideCtx() { $('ctx').classList.remove('show'); }

function render() {
  document.documentElement.lang = S.lang;
  document.documentElement.dir = S.lang === 'fa' ? 'rtl' : 'ltr';
  $('langBtn').textContent = t('langBtn'); $('langBtn').title = t('langTip');
  $('helpBtn').title = t('help'); $('minBtn').title = t('min'); $('closeBtn').title = t('close');
  if (!userPicked || !S.phones.find(p => p.serial === sel)) {
    const c = S.phones.find(p => p.running) || S.phones.find(p => p.status === 'on') || S.phones[0];
    sel = c ? c.serial : null;
  }
  patch($('side'), sideHtml());
  patch($('main'), mainHtml());
  if (modalKind) patch($('mBox'), modalHtml());
}

// ---------- clicks ----------
document.addEventListener('click', e => {
  if (!e.target.closest('#ctx')) hideCtx();
  if (e.target.closest('#helpBtn')) { openModal('guide'); return; }
  if (e.target.closest('#langBtn')) { S.lang = S.lang === 'fa' ? 'en' : 'fa'; pm.setLang(S.lang); render(); if (modalKind) openModal(modalKind, modalArg); return; }
  if (e.target === $('modal')) { closeModal(); return; }
  const el = e.target.closest('[data-act],[data-ren],[data-del],[data-save],[data-ign],[data-unign],[data-g],[data-k],[data-t],[data-p],[data-c],[data-ct],[data-tab],[data-s],#goBtn');
  if (!el) return;
  const d = el.dataset;
  if (d.ren) { hideCtx(); openModal('rename', d.ren); return; }
  if (d.del) { hideCtx(); openModal('delete', d.del); return; }
  if (d.act) {
    if (d.act === 'close') closeModal();
    else if (d.act === 'add' || d.act === 'guide') openModal(d.act);
    else if (d.act === 'renOk') saveRename();
    else if (d.act === 'delOk') { pm.removePhone(modalArg); closeModal(); toast(t('deleted')); }
    else if (d.act === 'wifi') doWifi();
    else if (d.act === 'recam' && sel) { pm.cameras(sel); }
    else if (d.act === 'vcam') { pm.vcamInstall(); }
    else if (d.act === 'iosFw') { pm.iosFirewall(); }
    else if (d.act === 'iosAdd') { pm.iosAdd(); toast(t('phoneSaved')); closeModal(); }
    else if ((d.act === 'rotL' || d.act === 'rotR') && sel) {
      const p = S.phones.find(x => x.serial === sel); if (!p) return;
      const r = (((+p.cam.rot || 0) + (d.act === 'rotR' ? 90 : -90)) % 360 + 360) % 360;
      p.cam.rot = r; render(); pm.setCam(p.serial, { rot: r });
      toast(p.running && p.mode === 'camera' ? t('applied') : t('saved'));
    }
    return;
  }
  if (d.save) { pm.savePhone(d.save); sel = d.save; toast(t('phoneSaved')); if (modalKind === 'add' && S.fresh.length <= 1) closeModal(); return; }
  if (d.ign) { pm.ignore(d.ign); toast(t('ignoredT')); return; }
  if (d.unign) { pm.unignore(d.unign); toast(t('restored')); return; }
  if (d.s) { if (!e.target.closest('.pen')) { sel = d.s; userPicked = true; render(); } return; }
  if (d.g) { S[d.g] = !S[d.g]; render(); pm.setGlobal({ [d.g]: S[d.g] }); toast(t('saved')); return; }
  const p = S.phones.find(x => x.serial === sel);
  if (!p) return;
  const liveScreen = p.running && p.mode === 'screen', liveCam = p.running && p.mode === 'camera';
  if (d.tab) { if (p.tab !== d.tab) { p.tab = d.tab; render(); pm.setPhone(p.serial, { tab: d.tab }); } return; }
  if (el.id === 'goBtn') {
    if (el.disabled) return;
    const tab = p.tab === 'camera' ? 'camera' : 'screen';
    if (p.running && p.mode === tab) pm.stop(p.serial); else pm.start(p.serial, tab);
    return;
  }
  if (d.k) {
    if (String(p.settings[d.k]) === d.v) return;
    p.settings[d.k] = d.v; render(); pm.setSettings(p.serial, { [d.k]: d.v }); toast(liveScreen && !(p.kind === 'ios' && d.k !== 'audio') ? t('applied') : t('saved')); return;
  }
  if (d.t) { p.settings[d.t] = !p.settings[d.t]; render(); pm.setSettings(p.serial, { [d.t]: p.settings[d.t] }); toast(liveScreen ? t('applied') : t('saved')); return; }
  if (d.p) { p.autoMirror = !p.autoMirror; render(); pm.setPhone(p.serial, { autoMirror: p.autoMirror }); toast(t('saved')); return; }
  if (d.c) {
    if (String(p.cam[d.c]) === d.v) return;
    const patchObj = { [d.c]: d.v };
    if (d.c === 'facing') { patchObj.zoom = '1'; patchObj.res = 'max'; if (d.v === 'front') patchObj.torch = false; }
    if (d.c === 'ar') patchObj.res = 'max';
    Object.assign(p.cam, patchObj); render(); pm.setCam(p.serial, patchObj); toast(liveCam ? t('applied') : t('saved')); return;
  }
  if (d.ct) { p.cam[d.ct] = !p.cam[d.ct]; render(); pm.setCam(p.serial, { [d.ct]: p.cam[d.ct] }); toast(liveCam ? t('applied') : t('saved')); }
});

document.addEventListener('contextmenu', e => {
  e.preventDefault();
  const ph = e.target.closest('.ph');
  if (ph) showCtx(ph.dataset.s, e.clientX, e.clientY); else hideCtx();
});
window.addEventListener('blur', hideCtx);

// ---------- hold and drag to reorder "My phones" ----------
let dragS = null;
function clearDrop() { document.querySelectorAll('.ph.dropBefore,.ph.dropAfter').forEach(x => x.classList.remove('dropBefore', 'dropAfter')); }
document.addEventListener('dragstart', e => {
  const ph = e.target.closest && e.target.closest('.ph');
  if (!ph) return;
  dragS = ph.dataset.s; ph.classList.add('dragging');
  e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', dragS);
});
document.addEventListener('dragover', e => {
  const ph = e.target.closest && e.target.closest('.ph');
  if (!dragS || !ph || ph.dataset.s === dragS) { clearDrop(); return; }
  e.preventDefault();
  const r = ph.getBoundingClientRect(), before = e.clientY < r.top + r.height / 2;
  clearDrop(); ph.classList.add(before ? 'dropBefore' : 'dropAfter');
});
document.addEventListener('drop', e => {
  const ph = e.target.closest && e.target.closest('.ph');
  if (!dragS || !ph || ph.dataset.s === dragS) return;
  e.preventDefault();
  const r = ph.getBoundingClientRect(), before = e.clientY < r.top + r.height / 2;
  const list = S.phones.map(p => p.serial).filter(s => s !== dragS);
  let i = list.indexOf(ph.dataset.s); if (!before) i++;
  list.splice(i, 0, dragS);
  S.phones.sort((a, b) => list.indexOf(a.serial) - list.indexOf(b.serial));
  pm.reorder(list); render();
});
document.addEventListener('dragend', () => { document.querySelectorAll('.ph.dragging').forEach(x => x.classList.remove('dragging')); clearDrop(); dragS = null; });

function saveRename() {
  const i = $('renIn'), p = S.phones.find(x => x.serial === modalArg);
  if (!i || !p) return closeModal();
  const v = i.value.trim();
  if (v && v !== p.name) { p.name = v; pm.setPhone(p.serial, { name: v }); toast(t('nameSaved')); }
  closeModal(); render();
}
async function doWifi() {
  if (wifiBusy) return;
  const o = { pair: ($('wPair') || {}).value, code: ($('wCode') || {}).value, connect: ($('wConn') || {}).value };
  wifiBusy = true; wifiMsg = ''; render();
  const r = await pm.wifi(o);
  wifiBusy = false; wifiMsg = t(r.key) + (r.detail ? '\n' + r.detail : ''); render();
}
function saveName() {
  const i = $('nameIn'); const p = S.phones.find(x => x.serial === sel);
  if (!i || !p) return;
  const v = i.value.trim();
  if (v && v !== p.name) { p.name = v; pm.setPhone(p.serial, { name: v }); toast(t('nameSaved')); render(); }
  else i.value = p.name;
}
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') { if (modalKind) closeModal(); hideCtx(); }
  if (e.target.id === 'renIn' && e.key === 'Enter') saveRename();
  if (e.target.id === 'nameIn' && e.key === 'Enter') e.target.blur();
  if (e.target.id === 'nameIn' && e.key === 'Escape') { const p = S.phones.find(x => x.serial === sel); e.target.value = p ? p.name : ''; e.target.blur(); }
});
document.addEventListener('focusout', e => { if (e.target.id === 'nameIn') saveName(); });

let first = true;
function got(s) {
  S = s; render();
  if (first) { first = false; if (!S.guideShown && !S.phones.length) openModal('guide'); else if (!S.guideShown) pm.guideSeen(); }
}
pm.onState(got);
pm.getState().then(got);
