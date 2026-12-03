// Ritim çekirdeği: eklenti çalıştırıcısı, Rust ile köprü, ortak yardımcılar.
// Bu dosya music.youtube.com'a sayfa betiklerinden ÖNCE enjekte edilir.

if (window.top !== window || location.hostname !== 'music.youtube.com' || window.__RITIM__) {
  // Sadece YouTube Music ana çerçevesinde çalış. Diğer dosyalar R tanımsızsa hiçbir şey yapmaz.
} else {
  // YouTube Music Trusted Types zorunlu kılıyor; innerHTML ve dinamik stil için varsayılan politika.
  try {
    if (window.trustedTypes && !window.trustedTypes.defaultPolicy) {
      window.trustedTypes.createPolicy('default', {
        createHTML: (s) => s,
        createScript: (s) => s,
        createScriptURL: (s) => s,
      });
    }
  } catch (e) {
    /* sayfa önce tanımladıysa sorun değil */
  }

  const boot = window.__RITIM_BOOT__ || { config: { general: {}, plugins: {} } };
  const listeners = {};
  const plugins = {};
  const running = {};
  const pendingCss = new Map();
  let cssObserver = null;
  const flushCssLater = () => {
    if (cssObserver) return;
    cssObserver = new MutationObserver(() => {
      if (!(document.head || document.documentElement)) return;
      cssObserver.disconnect();
      cssObserver = null;
      for (const [id, text] of pendingCss) window.__RITIM__.css(id, text);
      pendingCss.clear();
    });
    cssObserver.observe(document, { childList: true, subtree: true });
  };

  const dict = boot.i18n || {};
  const R = {
    lang: boot.lang || 'tr',
    /** Çeviri: anahtar Türkçe metnin kendisi; çeviri yoksa metin aynen döner. */
    t(s) {
      return (typeof s === 'string' && dict[s]) || s;
    },
    tf(s, vars) {
      return R.t(s).replace(/\{(\w+)\}/g, (_, k) => (vars && vars[k] !== undefined ? vars[k] : ''));
    },
    version: boot.version,
    platform: boot.platform,
    config: boot.config,
    plugins,
    running,

    invoke(cmd, args) {
      const t = window.__TAURI_INTERNALS__;
      if (!t) return Promise.reject(new Error('Tauri köprüsü yok'));
      return t.invoke(cmd, args || {});
    },

    // --- olay yolu ---
    on(ev, fn) {
      (listeners[ev] = listeners[ev] || []).push(fn);
      return () => R.off(ev, fn);
    },
    off(ev, fn) {
      const l = listeners[ev];
      if (l) listeners[ev] = l.filter((f) => f !== fn);
    },
    emit(ev, data) {
      for (const fn of listeners[ev] || []) {
        try {
          fn(data);
        } catch (e) {
          console.error('[Ritim] olay', ev, e);
        }
      }
    },

    // --- ayarlar ---
    opts(id) {
      return (R.config.plugins && R.config.plugins[id]) || {};
    },
    enabled(id) {
      return !!R.opts(id).enabled;
    },

    // --- eklenti kaydı ---
    plugin(id, def) {
      plugins[id] = def;
      if (R.started) R.sync(id);
    },
    sync(id) {
      const def = plugins[id];
      if (!def) return;
      const want = R.enabled(id);
      const opts = { ...R.opts(id) };
      try {
        if (want && !running[id]) {
          running[id] = { opts: JSON.stringify(opts) };
          def.start && def.start(opts);
        } else if (!want && running[id]) {
          delete running[id];
          def.stop && def.stop();
        } else if (want && running[id] && running[id].opts !== JSON.stringify(opts)) {
          running[id].opts = JSON.stringify(opts);
          if (def.update) def.update(opts);
          else {
            def.stop && def.stop();
            def.start && def.start(opts);
          }
        }
      } catch (e) {
        console.error('[Ritim] eklenti', id, e);
      }
    },
    startAll() {
      R.started = true;
      for (const id of Object.keys(plugins)) R.sync(id);
    },
    setConfig(cfg) {
      R.config = cfg;
      R.emit('config', cfg);
      if (R.started) for (const id of Object.keys(plugins)) R.sync(id);
    },

    // --- Rust'tan gelen komutlar ve istekler (20-player.js doldurur) ---
    commands: {},
    requests: {},
    command(name, arg) {
      const fn = R.commands[name];
      if (!fn) return console.warn('[Ritim] bilinmeyen komut', name);
      try {
        fn(arg);
      } catch (e) {
        console.error('[Ritim] komut', name, e);
      }
    },
    async request(id, method, args) {
      let value;
      try {
        const fn = R.requests[method];
        if (!fn) throw new Error('bilinmeyen istek: ' + method);
        value = await fn(args);
        if (value === undefined) value = null;
      } catch (e) {
        value = { __error: String((e && e.message) || e) };
      }
      R.invoke('page_response', { id, value }).catch(() => {});
    },

    // --- DOM yardımcıları ---
    $(sel, root) {
      return (root || document).querySelector(sel);
    },
    $$(sel, root) {
      return Array.from((root || document).querySelectorAll(sel));
    },
    waitFor(sel, timeout = 30000) {
      return new Promise((resolve) => {
        const found = document.querySelector(sel);
        if (found) return resolve(found);
        const obs = new MutationObserver(() => {
          const el = document.querySelector(sel);
          if (el) {
            obs.disconnect();
            resolve(el);
          }
        });
        obs.observe(document.documentElement, { childList: true, subtree: true });
        if (timeout) {
          setTimeout(() => {
            obs.disconnect();
            resolve(document.querySelector(sel));
          }, timeout);
        }
      });
    },
    el(tag, attrs, ...children) {
      const e = document.createElement(tag);
      for (const [k, v] of Object.entries(attrs || {})) {
        if (k === 'style' && typeof v === 'object') Object.assign(e.style, v);
        else if (k.startsWith('on') && typeof v === 'function') e.addEventListener(k.slice(2), v);
        else if (k === 'class') e.className = v;
        else if (k === 'title' || k === 'aria-label' || k === 'placeholder') e.setAttribute(k, R.t(v));
        else if (v !== undefined && v !== null && v !== false) e.setAttribute(k, v === true ? '' : v);
      }
      for (const c of children.flat()) {
        if (c === null || c === undefined || c === false) continue;
        e.append(c instanceof Node ? c : document.createTextNode(typeof c === 'string' ? R.t(c) : String(c)));
      }
      return e;
    },
    /** Kimliğe bağlı <style> ekler/günceller; boş css kaldırır. */
    css(id, text) {
      // Betik <html> oluşmadan çalışabilir: o durumda stili sıraya al, belge hazır olunca ekle.
      const target = document.head || document.documentElement;
      if (!target) {
        pendingCss.set(id, text);
        flushCssLater();
        return;
      }
      const sid = 'ritim-css-' + id;
      let s = document.getElementById(sid);
      if (!text) {
        if (s) s.remove();
        return;
      }
      if (!s) {
        s = document.createElement('style');
        s.id = sid;
        target.appendChild(s);
      }
      s.textContent = text;
    },
    fmtTime(sec) {
      sec = Math.max(0, Math.floor(sec || 0));
      const h = Math.floor(sec / 3600);
      const m = Math.floor((sec % 3600) / 60);
      const s = String(sec % 60).padStart(2, '0');
      return h ? `${h}:${String(m).padStart(2, '0')}:${s}` : `${m}:${s}`;
    },
    /** Dış servislere Rust üzerinden istek (CSP/CORS'a takılmaz). */
    async fetchText(url, headers) {
      const r = await R.invoke('fetch_text', { url, headers: headers || null });
      return r;
    },
    async fetchJson(url, headers) {
      const r = await R.fetchText(url, headers);
      if (r.status >= 400) throw new Error('HTTP ' + r.status);
      return JSON.parse(r.body);
    },
  };

  window.__RITIM__ = R;
}
