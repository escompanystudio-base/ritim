// Ritim ayarlar penceresi: katalogdan dinamik olarak eklenti kartları üretir.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (s, r = document) => r.querySelector(s);
let DICT = {};
const t = (s) => (typeof s === "string" && DICT[s]) || s;
const tf = (s, v) => t(s).replace(/\{(\w+)\}/g, (_, k) => (v && v[k] !== undefined ? v[k] : ""));
const h = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith('on') && typeof v === 'function') e.addEventListener(k.slice(2), v);
    else if (k === "class") e.className = v;
    else if (k === "title" || k === "placeholder" || k === "aria-label") e.setAttribute(k, t(v));
    else if (v === true) e.setAttribute(k, '');
    else if (v !== false && v != null) e.setAttribute(k, v);
  }
  for (const c of kids.flat()) if (c != null && c !== false) e.append(c instanceof Node ? c : document.createTextNode(typeof c === "string" ? t(c) : String(c)));
  return e;
};

let catalog = [];
let config = { general: {}, plugins: {}, connected: {} };
let view = 'general';
let query = '';

const toast = (msg) => {
  const t = $('#toast');
  t.textContent = t(String(msg));
  t.hidden = false;
  clearTimeout(toast._t);
  toast._t = setTimeout(() => (t.hidden = true), 2600);
};
const needRestart = () => ($('#restart').hidden = false);
$('#restartBtn').addEventListener('click', () => invoke('window_action', { action: 'restart' }));

const debounce = (fn, ms = 400) => {
  let t;
  return (...a) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
};

async function savePlugin(id, values) {
  Object.assign((config.plugins[id] = config.plugins[id] || {}), values);
  try {
    const restart = await invoke('set_plugin', { id, values });
    if (restart) needRestart();
  } catch (e) {
    toast(tf("Kaydedilemedi: {e}", { e }));
  }
}
async function saveGeneral(values, restart) {
  Object.assign(config.general, values);
  try {
    await invoke('set_general', { values });
    if (restart) needRestart();
  } catch (e) {
    toast(tf("Kaydedilemedi: {e}", { e }));
  }
}

// --- kontroller ---
const sw = (checked, onchange) => {
  const inp = h('input', { type: 'checkbox' });
  inp.checked = !!checked;
  inp.addEventListener('change', () => onchange(inp.checked));
  return h('label', { class: 'sw' }, inp, h('span'));
};

const ACCEL_KEYS = { ' ': 'Space', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', Escape: 'Escape', '+': 'Plus' };
function shortcutInput(value, onchange) {
  const b = h('button', { class: 'btn kbd' }, value || 'Atanmadı');
  let rec = false;
  const stop = () => {
    rec = false;
    b.classList.remove('rec');
    window.removeEventListener('keydown', onKey, true);
  };
  const onKey = (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      b.textContent = value || t("Atanmadı");
      return stop();
    }
    if (e.key === 'Backspace' || e.key === 'Delete') {
      value = '';
      b.textContent = t("Atanmadı");
      onchange('');
      return stop();
    }
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) return;
    const mods = [];
    if (e.ctrlKey) mods.push('CommandOrControl');
    if (e.altKey) mods.push('Alt');
    if (e.shiftKey) mods.push('Shift');
    if (e.metaKey) mods.push('Super');
    let key = ACCEL_KEYS[e.key] || (e.code.startsWith('Key') ? e.code.slice(3) : e.code.startsWith('Digit') ? e.code.slice(5) : e.key.length === 1 ? e.key.toUpperCase() : e.key);
    if (/^Media|^Audio/.test(e.key)) key = e.key;
    value = [...mods, key].join('+');
    b.textContent = value;
    onchange(value);
    stop();
  };
  b.addEventListener('click', () => {
    if (rec) return stop();
    rec = true;
    b.classList.add('rec');
    b.textContent = t("Tuşlara bas… (Sil: Backspace)");
    window.addEventListener('keydown', onKey, true);
  });
  return b;
}

function optionRow(p, o) {
  const cur = (config.plugins[p.id] || {})[o.key];
  const save = (v) => savePlugin(p.id, { [o.key]: v });
  const saveSlow = debounce(save, 350);
  let ctl;
  switch (o.type) {
    case 'bool':
      ctl = sw(cur, save);
      break;
    case 'range': {
      const val = h('span', { class: 'val' }, String(cur));
      const r = h('input', { type: 'range', min: o.min, max: o.max, step: o.step || 1, value: cur });
      r.addEventListener('input', () => {
        val.textContent = r.value;
        saveSlow(+r.value);
      });
      ctl = [r, val];
      break;
    }
    case 'number': {
      const n = h('input', { type: 'number', min: o.min, max: o.max, value: cur });
      n.addEventListener('change', () => save(+n.value));
      ctl = n;
      break;
    }
    case 'select': {
      const s = h('select', {}, o.options.map((x) => h('option', { value: x.value, selected: String(x.value) === String(cur) }, x.label)));
      s.addEventListener('change', () => save(s.value));
      ctl = s;
      break;
    }
    case 'color': {
      const c = h('input', { type: 'color', value: cur || '#ff4e5e' });
      const clear = h('button', { class: 'btn small', onclick: () => save('') }, 'Otomatik');
      c.addEventListener('input', debounce(() => save(c.value), 250));
      ctl = [c, clear];
      break;
    }
    case 'shortcut':
      ctl = shortcutInput(cur, save);
      break;
    case 'action': {
      const st = actionStatus(p.id, o.action);
      const b = h('button', { class: 'btn' }, o.label);
      b.addEventListener('click', async () => {
        b.disabled = true;
        b.textContent = t("Bekleniyor…");
        try {
          const r = await invoke('plugin_action', { id: p.id, action: o.action });
          toast(r && r.user ? tf("Bağlandı: {u}", { u: r.user }) : r && r.latest !== undefined ? (r.available ? tf("Yeni sürüm var: {v}", { v: r.latest }) : r.message || tf("Ritim güncel ({v})", { v: r.current })) : r && r.dryRun ? t("Güncelleme indirildi ve doğrulandı") : t("Tamam"));
          config = await invoke('get_config');
          render();
        } catch (e) {
          toast(String(e));
          b.disabled = false;
          b.textContent = t(o.label);
        }
      });
      ctl = [st, b];
      break;
    }
    case 'password':
    case 'text':
    default: {
      const t = h('input', { type: o.type === 'password' ? 'password' : 'text', value: cur ?? '', spellcheck: 'false', autocomplete: 'off' });
      t.addEventListener('input', debounce(() => save(t.value), 500));
      ctl = t;
    }
  }
  const row = h('div', { class: 'row' }, h('label', { class: 'l' }, o.type === 'action' ? '' : o.label), h('div', { class: 'ctl' }, ctl));
  if (o.help) row.append(h("div", { class: "help" }, o.help));
  if (o.type === "shortcut" && (config.shortcutErrors || []).includes(p.id + "." + o.key)) row.append(h("div", { class: "help", style: "color:#ff8a95" }, "Bu kısayol başka bir uygulama tarafından kullanılıyor"));
  return row;
}

function actionStatus(id, action) {
  if (id === "updater" && action === "update-check") {
    const u = config.update;
    const cur = tf("Sürüm {v}", { v: config.version || "" });
    if (u && u.available) return h("span", { class: "badge ok" }, tf("Yeni sürüm: {v}", { v: u.latest }));
    return h("span", { class: "badge" }, u && u.latest ? cur + " · " + t("güncel") : cur);
  }
  if ((id === "companion-server" || id === "api-server") && action === "revoke-all") {
    const c = config.connected || {};
    const n = id === "api-server" ? c.apiClients || 0 : (c.companionClients || []).length;
    const names = id === "companion-server" ? (c.companionClients || []).join(", ") : "";
    return h("span", { class: "badge" + (n ? " ok" : "") }, n ? tf("{n} bağlı uygulama", { n }) + (names ? ": " + names : "") : t("Bağlı uygulama yok"));
  }
  if (id === 'scrobbler' && action === 'lastfm-connect') {
    const c = config.connected || {};
    if (c.lastfm) {
      return h('span', {}, h('span', { class: 'badge ok' }, tf("Bağlı: {u}", { u: c.lastfmUser || "" })), ' ',
        h('button', { class: 'btn small', onclick: async () => { await invoke('plugin_action', { id, action: 'lastfm-disconnect' }); config = await invoke('get_config'); render(); } }, 'Bağlantıyı kes'));
    }
  }
  return '';
}

function pluginCard(p) {
  const st = config.plugins[p.id] || {};
  const card = h('div', { class: 'card' + (st.enabled ? '' : ' disabled'), id: 'p-' + p.id });
  const badges = [];
  if (p.restart) badges.push(h('span', { class: 'badge r', title: 'Değişiklik yeniden başlatınca geçerli olur' }, 'Yeniden başlatma'));
  if (p.platform === 'macos') badges.push(h('span', { class: 'badge m' }, 'Sadece macOS'));
  badges.push(h('span', { class: 'badge' }, { web: 'Sayfa', native: 'Yerel', both: 'Sayfa + yerel' }[p.side] || p.side));
  const toggle = sw(st.enabled, async (on) => {
    card.classList.toggle('disabled', !on);
    await savePlugin(p.id, { enabled: on });
    renderNav();
  });
  if (p.platform === 'macos' && navigator.userAgent.includes('Windows')) toggle.querySelector('input').disabled = true;
  card.append(
    h('div', { class: 'top' }, h('div', {}, h('h3', {}, p.name, ...badges), h('p', { class: 'd' }, p.description)), toggle)
  );
  if (p.options && p.options.length) card.append(h('div', { class: 'opts' }, p.options.map((o) => optionRow(p, o))));
  return card;
}

// --- genel ayarlar ---
function generalView() {
  const g = config.general;
  const row = (label, ctl, help) => {
    const r = h('div', { class: 'row' }, h('label', { class: 'l' }, label), h('div', { class: 'ctl' }, ctl));
    if (help) r.append(h('div', { class: 'help' }, help));
    return r;
  };
  const zoomVal = h('span', { class: 'val' }, Math.round((g.zoom || 1) * 100) + '%');
  const zoom = h('input', { type: 'range', min: 0.5, max: 2, step: 0.05, value: g.zoom || 1 });
  zoom.addEventListener('input', () => {
    zoomVal.textContent = Math.round(zoom.value * 100) + '%';
  });
  zoom.addEventListener('change', () => saveGeneral({ zoom: +zoom.value }));
  const css = h('textarea', { spellcheck: 'false', placeholder: '/* YouTube Music arayüzüne eklenecek CSS */' });
  css.value = g.customCss || '';
  css.addEventListener('input', debounce(() => saveGeneral({ customCss: css.value }), 600));
  const ua = h('input', { type: 'text', value: g.userAgent || '', placeholder: 'Boş = varsayılan (Edge WebView2)' });
  ua.addEventListener('input', debounce(() => saveGeneral({ userAgent: ua.value }, true), 700));

  return h('div', { class: 'grid' },
    h('div', { class: 'card' }, h('h3', {}, 'Pencere ve başlangıç'), h('div', { class: 'opts' },
      row('Kapatınca tepsiye küçült', sw(g.hideToTray, (v) => saveGeneral({ hideToTray: v }))),
      row('Gizli başlat', sw(g.startMinimized, (v) => saveGeneral({ startMinimized: v }))),
      row('Bilgisayar açılınca başlat', sw(g.autostart, (v) => saveGeneral({ autostart: v }))),
      row('Yakınlaştırma', [zoom, zoomVal])
    )),
    h('div', { class: 'card' }, h('h3', {}, 'Çalma'), h('div', { class: 'opts' },
      row('Kaldığın yerden devam et', sw(g.restoreLastUrl, (v) => saveGeneral({ restoreLastUrl: v })), 'Uygulama son açık sayfayla başlar.'),
      row('Devam ederken duraklatılmış başlat', sw(g.resumePaused, (v) => saveGeneral({ resumePaused: v })))
    )),
    h("div", { class: "card" }, h("h3", {}, "Dil"), h("div", { class: "opts" },
      row("Arayüz dili", (() => { const s = h("select", {}, [["auto", "Otomatik (sistem dili)"], ["tr", "Türkçe"], ["en", "English"]].map(([v, l]) => h("option", { value: v, selected: (g.language || "auto") === v }, l))); s.addEventListener("change", () => saveGeneral({ language: s.value }, true)); return s; })(), "Değişiklik uygulama yeniden başlatılınca tamamen geçerli olur.")
    )),
    h("div", { class: "card" }, h("h3", {}, "Gelişmiş"), h("div", { class: "opts" },
      row('Donanım hızlandırma', sw(g.hardwareAcceleration, (v) => saveGeneral({ hardwareAcceleration: v }, true)), 'Görüntü sorunları yaşarsan kapat (yeniden başlatma gerekir).'),
      row('Tarayıcı kimliği (User-Agent)', ua, 'Google girişinde sorun olursa standart bir Chrome kimliği deneyebilirsin.'),
      h('div', {}, h('label', { class: 'l' }, 'Özel CSS'), css)
    ))
  );
}

function aboutView() {
  const n = catalog.length;
  return h('div', { class: 'about' },
    h('p', {}, tf("Ritim, YouTube Music için Rust (Tauri v2) ile yazılmış hafif bir masaüstü istemcisidir. {n} eklentinin tamamı bu pencereden yönetilir.", { n })),
    h('p', {}, 'Kısayollar: ', h('code', {}, 'Ctrl+,'), ' ayarlar · ', h('code', {}, 'Ctrl+Alt+Shift+M'), ' mini oynatıcı · ', h('code', {}, 'Alt+← / →'), ' geri/ileri'),
    h('p', {}, 'Ayarlar ve günlükler %APPDATA%\\app.ritim.desktop klasöründe tutulur.'),
    h('p', {}, h('button', { class: 'btn', onclick: () => invoke('window_action', { action: 'restart' }) }, 'Uygulamayı yeniden başlat'))
  );
}

// --- gezinme ---
function categories() {
  const cats = [];
  for (const p of catalog) if (!cats.includes(p.category)) cats.push(p.category);
  return cats;
}
function renderNav() {
  const nav = $('#nav');
  nav.textContent = '';
  const btn = (id, label, count) =>
    h('button', { class: view === id && !query ? 'on' : '', onclick: () => { view = id; query = ''; $('#q').value = ''; render(); } },
      h('span', {}, label), count != null ? h('span', { class: 'n' }, count) : '');
  const on = catalog.filter((p) => (config.plugins[p.id] || {}).enabled).length;
  nav.append(btn('general', 'Genel'), btn('all', 'Tüm eklentiler', `${on}/${catalog.length}`));
  nav.append(h('div', { class: 'grp' }, 'Kategoriler'));
  for (const c of categories()) {
    const list = catalog.filter((p) => p.category === c);
    const active = list.filter((p) => (config.plugins[p.id] || {}).enabled).length;
    nav.append(btn('cat:' + c, c, `${active}/${list.length}`));
  }
  nav.append(h('div', { class: 'grp' }, 'Diğer'), btn('about', 'Hakkında'));
}

function render() {
  renderNav();
  const content = $('#content');
  content.textContent = '';
  let title = 'Genel';
  let sub = 'Pencere, başlangıç ve görünüm ayarları';
  if (query) {
    const q = query.toLocaleLowerCase('tr');
    const list = catalog.filter((p) => (p.name + ' ' + p.description + ' ' + p.id).toLocaleLowerCase('tr').includes(q));
    title = tf("“{q}” araması", { q: query });
    sub = tf("{n} eklenti bulundu", { n: list.length });
    content.append(list.length ? h('div', { class: 'grid' }, list.map(pluginCard)) : h('div', { class: 'empty' }, 'Eşleşen eklenti yok.'));
  } else if (view === 'general') {
    content.append(generalView());
  } else if (view === 'about') {
    title = 'Hakkında';
    sub = '';
    content.append(aboutView());
  } else {
    const cat = view.startsWith('cat:') ? view.slice(4) : null;
    const list = cat ? catalog.filter((p) => p.category === cat) : catalog;
    title = cat || 'Tüm eklentiler';
    sub = tf("{n} eklenti · açık olanların ayarları kartın altında görünür", { n: list.length });
    content.append(h('div', { class: 'grid' }, list.map(pluginCard)));
  }
  $("#title").textContent = t(title);
  $("#subtitle").textContent = t(sub);
}

$('#q').addEventListener('input', (e) => {
  query = e.target.value.trim();
  render();
});

(async () => {
  const i18n = await invoke("get_i18n");
  DICT = i18n.dict || {};
  document.documentElement.lang = i18n.lang;
  // Sabit HTML metinlerini çevir
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) { const s = n.nodeValue.trim(); if (s && DICT[s]) n.nodeValue = n.nodeValue.replace(s, DICT[s]); }
  document.querySelectorAll("[placeholder]").forEach((e) => e.setAttribute("placeholder", t(e.getAttribute("placeholder"))));
  document.title = t(document.title);
  [catalog, config] = await Promise.all([invoke("get_catalog"), invoke("get_config")]);
  $("#ver").textContent = " " + tf("{n} eklenti", { n: catalog.length });
  render();
  listen('config-changed', async () => {
    // başka bir yerden (sayfa içi kontroller) değiştiyse yalnızca veriyi tazele
    config = await invoke('get_config');
    renderNav();
  });
})();
