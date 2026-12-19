// Knows Samsung model codes (SM-S928B = Galaxy S24 Ultra ...) and draws a small picture for each kind of phone
const MODELS = {
  'SM-S901': 'Galaxy S22', 'SM-S906': 'Galaxy S22+', 'SM-S908': 'Galaxy S22 Ultra',
  'SM-S911': 'Galaxy S23', 'SM-S916': 'Galaxy S23+', 'SM-S918': 'Galaxy S23 Ultra', 'SM-S711': 'Galaxy S23 FE',
  'SM-S921': 'Galaxy S24', 'SM-S926': 'Galaxy S24+', 'SM-S928': 'Galaxy S24 Ultra', 'SM-S721': 'Galaxy S24 FE',
  'SM-S931': 'Galaxy S25', 'SM-S936': 'Galaxy S25+', 'SM-S938': 'Galaxy S25 Ultra', 'SM-S937': 'Galaxy S25 Edge', 'SM-S731': 'Galaxy S25 FE',
  'SM-S942': 'Galaxy S26', 'SM-S947': 'Galaxy S26+', 'SM-S948': 'Galaxy S26 Ultra',
  'SM-F936': 'Galaxy Z Fold4', 'SM-F946': 'Galaxy Z Fold5', 'SM-F956': 'Galaxy Z Fold6', 'SM-F966': 'Galaxy Z Fold7', 'SM-F976': 'Galaxy Z Fold8',
  'SM-F721': 'Galaxy Z Flip4', 'SM-F731': 'Galaxy Z Flip5', 'SM-F741': 'Galaxy Z Flip6', 'SM-F766': 'Galaxy Z Flip7', 'SM-F761': 'Galaxy Z Flip7 FE', 'SM-F776': 'Galaxy Z Flip8',
  'SM-N986': 'Galaxy Note20 Ultra', 'SM-N981': 'Galaxy Note20',
  'SM-A546': 'Galaxy A54', 'SM-A556': 'Galaxy A55', 'SM-A566': 'Galaxy A56', 'SM-A356': 'Galaxy A35', 'SM-A366': 'Galaxy A36'
};
function modelName(code) {
  const c = String(code || '').toUpperCase().replace(/_/g, '-');
  return MODELS[c.slice(0, 7)] || '';
}
function phoneKind(code) {
  const c = String(code || '').toUpperCase().replace(/_/g, '-');
  if (/^SM-F9/.test(c)) return 'fold';
  if (/^SM-F7/.test(c)) return 'flip';
  if (/^SM-(S9\d8|N98|N97)/.test(c)) return 'ultra';
  return 'phone';
}
function phoneArt(code, size) {
  const k = phoneKind(code), s = size || 26;
  const body = 'fill="#2B3A66" stroke="#9DB5FF" stroke-width="1.4"';
  const lens = 'fill="#0E1322" stroke="#9DB5FF" stroke-width=".9"';
  if (k === 'fold') {
    return `<svg width="${s * 1.25}" height="${s}" viewBox="0 0 30 24"><rect x="2" y="2.5" width="12.4" height="19" rx="2" ${body}/><rect x="15.6" y="2.5" width="12.4" height="19" rx="2" ${body}/><path d="M15 3v18" stroke="#9DB5FF" stroke-width=".8" opacity=".6"/><circle cx="25.4" cy="5.4" r=".9" ${lens}/></svg>`;
  }
  if (k === 'flip') {
    return `<svg width="${s}" height="${s}" viewBox="0 0 24 24"><rect x="6.5" y="1.5" width="11" height="21" rx="2.6" ${body}/><rect x="7.8" y="2.8" width="8.4" height="6.6" rx="1.4" fill="#16203D" stroke="#9DB5FF" stroke-width=".7"/><circle cx="9.6" cy="4.6" r=".9" ${lens}/><circle cx="12" cy="4.6" r=".9" ${lens}/><path d="M6.8 12h10.4" stroke="#9DB5FF" stroke-width=".8" opacity=".6"/></svg>`;
  }
  if (k === 'ultra') {
    return `<svg width="${s}" height="${s}" viewBox="0 0 24 24"><rect x="5.5" y="1.5" width="13" height="21" rx="1.5" ${body}/><circle cx="8.6" cy="4.6" r="1.3" ${lens}/><circle cx="8.6" cy="8" r="1.3" ${lens}/><circle cx="8.6" cy="11.4" r="1.3" ${lens}/><circle cx="11.6" cy="4.6" r=".8" ${lens}/><path d="M16.6 17.5v3.4" stroke="#9DB5FF" stroke-width="1.2" stroke-linecap="round" opacity=".7"/></svg>`;
  }
  return `<svg width="${s}" height="${s}" viewBox="0 0 24 24"><rect x="6" y="1.5" width="12" height="21" rx="3" ${body}/><circle cx="9.2" cy="4.8" r="1.1" ${lens}/><circle cx="9.2" cy="7.8" r="1.1" ${lens}/><circle cx="9.2" cy="10.8" r="1.1" ${lens}/></svg>`;
}
