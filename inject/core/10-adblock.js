// Reklam ayıklayıcı ("do-not-track" eklentisi, sayfa tarafı).
// Sayfa betiklerinden önce çalışmalı; bu yüzden eklenti kaydı beklemeden kurulur.
// Yöntem: oynatıcı yanıtlarındaki reklam alanlarını (adPlacements, playerAds, adSlots)
// JSON.parse, fetch yanıtları ve ytInitialPlayerResponse üzerinden siler.

const R = window.__RITIM__;
if (R) {
  const o = R.opts('do-not-track');
  const on = !!o.enabled;
  const AD_KEYS = ['adPlacements', 'playerAds', 'adSlots', 'adBreakHeartbeatParams'];

  const prune = (obj) => {
    if (!obj || typeof obj !== 'object') return obj;
    let hit = false;
    for (const k of AD_KEYS) {
      if (k in obj) {
        delete obj[k];
        hit = true;
      }
    }
    for (const nested of ['playerResponse', 'ytInitialPlayerResponse']) {
      if (obj[nested] && typeof obj[nested] === 'object') {
        for (const k of AD_KEYS) {
          if (k in obj[nested]) {
            delete obj[nested][k];
            hit = true;
          }
        }
      }
    }
    if (hit) R.adsPruned = (R.adsPruned || 0) + 1;
    return obj;
  };
  R.pruneAds = prune;

  if (on && o.pruneAds !== false) {
    // 1) JSON.parse ile gelen yanıtlar
    const origParse = JSON.parse;
    JSON.parse = function (text, reviver) {
      const out = origParse.call(this, text, reviver);
      try {
        if (out && typeof out === 'object' && (out.playerAds || out.adPlacements || out.adSlots || out.playerResponse)) {
          prune(out);
        }
      } catch (e) {}
      return out;
    };

    // 2) fetch().json() ile gelen /player yanıtları
    const origJson = Response.prototype.json;
    Response.prototype.json = async function () {
      const data = await origJson.call(this);
      try {
        if (this.url && /\/youtubei\/v1\/(player|next)/.test(this.url)) prune(data);
      } catch (e) {}
      return data;
    };

    // 3) Sayfa ilk yüklenirken gömülü gelen ytInitialPlayerResponse
    let initial;
    try {
      Object.defineProperty(window, 'ytInitialPlayerResponse', {
        configurable: true,
        get: () => initial,
        set: (v) => {
          initial = prune(v);
        },
      });
    } catch (e) {}
  }

  if (on && o.blockStats !== false) {
    // İzleme/istatistik istekleri: reklam ölçümü ve izleme pikselleri.
    const BLOCK = [
      /\/api\/stats\/ads/,
      /\/pagead\//,
      /\/ptracking/,
      /\/api\/stats\/qoe\?.*adformat/,
      /doubleclick\.net/,
      /googlesyndication\.com/,
      /\/generate_204\?.*ad/,
      /\/log_event\?.*ad/,
    ];
    const blocked = (u) => {
      try {
        const s = String(u && u.url ? u.url : u);
        return BLOCK.some((re) => re.test(s));
      } catch (e) {
        return false;
      }
    };
    const origFetch = window.fetch;
    window.fetch = function (input, init) {
      if (blocked(input)) return Promise.resolve(new Response('', { status: 204 }));
      return origFetch.call(this, input, init);
    };
    const origOpen = XMLHttpRequest.prototype.open;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      if (blocked(url)) {
        this.__ritimBlocked = true;
        url = 'data:text/plain,';
      }
      return origOpen.call(this, method, url, ...rest);
    };
    const origBeacon = navigator.sendBeacon && navigator.sendBeacon.bind(navigator);
    if (origBeacon) {
      navigator.sendBeacon = (url, data) => (blocked(url) ? true : origBeacon(url, data));
    }
  }

  // Reklam kartlarını, "Premium'a geç" afişlerini ve tanıtımları gizle (kozmetik filtre).
  if (on) {
    R.css(
      'adblock-cosmetic',
      `ytmusic-mealbar-promo-renderer, ytmusic-statement-banner-renderer,
       .ytmusic-popup-container ytmusic-mealbar-promo-renderer,
       ytd-player-legacy-desktop-watch-ads-renderer, .ytp-ad-module, .ytp-ad-overlay-container,
       ytmusic-brand-video-singleton-renderer, ytmusic-brand-video-shelf-renderer,
       #player-ads, .video-ads { display: none !important; }`
    );
  }
}
