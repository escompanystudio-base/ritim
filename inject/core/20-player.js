// Oynatıcı köprüsü: durum takibi, Rust'a bildirim, komutlar ve istekler.

const R = window.__RITIM__;
if (R) {
  const P = (R.player = {});

  P.api = () => {
    if (P._api && P._api.isConnected) return P._api;
    P._api = document.querySelector('#movie_player');
    return P._api;
  };
  P.video = () => document.querySelector('video.html5-main-video') || document.querySelector('video');
  // YouTube Music iki oynatıcı çubuğu tasarımı sunuyor: klasik (ytmusic-player-bar) ve yeni (ytmusic-miniplayer).
  P.bar = () => document.querySelector('ytmusic-player-bar') || document.querySelector('ytmusic-miniplayer');
  P.isNew = () => !document.querySelector('ytmusic-player-bar') && !!document.querySelector('ytmusic-miniplayer');
  const BTN = {
    next: ['ytmusic-player-bar .next-button', '.ytmusicPlayerControlsNextButton button'],
    previous: ['ytmusic-player-bar .previous-button', '.ytmusicPlayerControlsPreviousButton button'],
    shuffle: ['ytmusic-player-bar .shuffle', '.ytmusicPlayerControlsShuffleButton button'],
    repeat: ['ytmusic-player-bar .repeat', '.ytmusicPlayerControlsRepeatButton button'],
  };
  P.btn = (name) => BTN[name].map((s) => document.querySelector(s)).find(Boolean) || null;
  P.app = () => document.querySelector('ytmusic-app');
  P.queueEl = () => document.querySelector('#queue');
  P.store = () => {
    const q = P.queueEl();
    return q && q.queue && q.queue.store && q.queue.store.store;
  };

  const click = (sel) => {
    const el = typeof sel === 'string' ? document.querySelector(sel) : sel;
    if (el) {
      el.click();
      return true;
    }
    return false;
  };

  P.likeButton = (kind) => {
    const nw = document.querySelector(`segmented-like-dislike-button-view-model -button-view-model button`);
    if (nw) return nw;
    const bar = document.querySelector('ytmusic-player-bar');
    if (!bar) return null;
    return (
      bar.querySelector(`#button-shape-${kind} button`) ||
      bar.querySelector(`ytmusic-like-button-renderer .${kind} button`) ||
      bar.querySelector(`ytmusic-like-button-renderer [aria-label*="${kind === 'like' ? 'Like' : 'Dislike'}"]`)
    );
  };

  P.likeStatus = () => {
    const r = document.querySelector('ytmusic-player-bar ytmusic-like-button-renderer');
    if (r) return r.getAttribute('like-status') || 'INDIFFERENT';
    const l = document.querySelector('segmented-like-dislike-button-view-model like-button-view-model button');
    const d = document.querySelector('segmented-like-dislike-button-view-model dislike-button-view-model button');
    if (l && l.getAttribute('aria-pressed') === 'true') return 'LIKE';
    if (d && d.getAttribute('aria-pressed') === 'true') return 'DISLIKE';
    return 'INDIFFERENT';
  };

  P.repeatMode = () => {
    try {
      const st = P.store();
      if (st) return st.getState().queue.repeatMode || 'NONE';
    } catch (e) {}
    const b = P.bar();
    return (b && b.getAttribute('repeat-mode')) || 'NONE';
  };

  P.isAd = () => {
    const api = P.api();
    if (api && api.classList.contains('ad-showing')) return true;
    return !!document.querySelector('.ad-showing, .ytp-ad-player-overlay');
  };

  P.bestThumb = (list) => {
    if (!list || !list.length) return '';
    const sorted = [...list].sort((a, b) => (b.width || 0) - (a.width || 0));
    let url = sorted[0].url || sorted[0].src || '';
    // lh3.googleusercontent: boyutu büyüt
    url = url.replace(/=w\d+-h\d+(-[a-z0-9-]+)?$/i, '=w544-h544-l90-rj');
    return url;
  };

  P.collect = () => {
    const api = P.api();
    const v = P.video();
    let pr = {};
    try {
      pr = (api && api.getPlayerResponse && api.getPlayerResponse()) || {};
    } catch (e) {}
    const vd = pr.videoDetails || {};
    let data = {};
    try {
      data = (api && api.getVideoData && api.getVideoData()) || {};
    } catch (e) {}
    const md = (navigator.mediaSession && navigator.mediaSession.metadata) || null;
    const bar = P.bar();
    const ti = document.querySelector('ytmusic-track-info');
    const barTitle = (bar && bar.querySelector('.title') && bar.querySelector('.title').textContent.trim()) ||
      (ti && ti.querySelector('.ytAttributedStringHost') && ti.querySelector('.ytAttributedStringHost').textContent.trim());
    const byline = bar && bar.querySelector('.byline') ? bar.querySelector('.byline').textContent.trim() :
      ti ? [...ti.querySelectorAll('.ytAttributedStringLink')].map((a) => a.textContent.trim()).join(' • ') : '';
    const parts = byline.split(/\s+•\s+/).map((s) => s.trim()).filter(Boolean);

    const videoId = vd.videoId || data.video_id || '';
    const title = (md && md.title) || barTitle || vd.title || data.title || '';
    const artist = (md && md.artist) || parts[0] || vd.author || data.author || '';
    let album = (md && md.album) || '';
    let year = '';
    if (!album && parts.length >= 3 && /^\d{4}$/.test(parts[2])) {
      album = parts[1];
      year = parts[2];
    } else if (parts.length >= 3 && /^\d{4}$/.test(parts[2])) {
      year = parts[2];
    }
    const image = (md && md.artwork && P.bestThumb(md.artwork)) || P.bestThumb(vd.thumbnail && vd.thumbnail.thumbnails);
    const params = new URLSearchParams(location.search);
    const playlistId = params.get('list') || data.list || '';
    const duration = v && isFinite(v.duration) && v.duration > 0 ? v.duration : +vd.lengthSeconds || 0;
    let volume = 100;
    let muted = false;
    try {
      volume = api ? api.getVolume() : Math.round((v ? v.volume : 1) * 100);
      muted = api ? api.isMuted() : !!(v && v.muted);
    } catch (e) {}
    const micro = (pr.microformat && pr.microformat.microformatDataRenderer) || {};
    return {
      videoId,
      playlistId,
      title,
      alternativeTitle: vd.title && vd.title !== title ? vd.title : '',
      artist,
      album,
      year,
      imageUrl: image,
      url: videoId ? `https://music.youtube.com/watch?v=${videoId}` : '',
      duration,
      elapsed: v ? v.currentTime || 0 : 0,
      isPaused: v ? v.paused : true,
      hasSong: !!(videoId && title),
      volume,
      muted,
      likeStatus: P.likeStatus(),
      repeat: P.repeatMode(),
      shuffle: !!(bar && bar.hasAttribute('shuffle-on')) || (P.btn('shuffle') || {}).getAttribute?.('aria-pressed') === 'true',
      mediaType: vd.musicVideoType || '',
      isAd: P.isAd(),
      views: +vd.viewCount || 0,
      uploadDate: micro.uploadDate || '',
    };
  };

  // --- Rust'a bildirim ---
  let last = null;
  let lastSent = 0;
  let trackTimer = null;
  // Şarkı değişimi tek yerden izlenir: hem Rust'a 'track' gider hem sayfa eklentilerine R 'track' olayı.
  let trackKey = '';
  const send = (change) => {
    const s = P.collect();
    // Periyodik bildirim yeni şarkıyı önce yakalarsa değişim olayını kaçırma.
    if (change === 'tick' && s.videoId && s.videoId + '|' + s.title !== trackKey) onTrackMaybe();
    last = s;
    lastSent = Date.now();
    P.state = s;
    R.emit('state', { change, state: s });
    R.invoke('player_update', { change, player: s }).catch(() => {});
  };
  P.send = send;

  const onTrackMaybe = () => {
    // Meta veriler (mediaSession, oynatıcı çubuğu) birkaç yüz ms gecikmeli güncellenir.
    clearTimeout(trackTimer);
    trackTimer = setTimeout(() => {
      const s = P.collect();
      const key = s.videoId + '|' + s.title;
      if (s.videoId && key !== trackKey) {
        trackKey = key;
        send('track');
        R.emit('track', P.state);
      }
    }, 450);
  };

  const hookVideo = (v) => {
    if (!v || v.__ritimHooked) return;
    v.__ritimHooked = true;
    v.addEventListener('play', () => send('playpause'));
    v.addEventListener('pause', () => send('playpause'));
    v.addEventListener('seeked', () => send('seek'));
    v.addEventListener('volumechange', () => send('meta'));
    v.addEventListener('loadedmetadata', onTrackMaybe);
    v.addEventListener('durationchange', onTrackMaybe);
    v.addEventListener('timeupdate', () => {
      if (Date.now() - lastSent >= 1000) send('tick');
      R.emit('time', v.currentTime);
    });
    v.addEventListener('ended', () => R.emit('ended'));
    R.emit('video', v);
  };

  P.ready = new Promise((resolve) => {
    const tryHook = () => {
      const api = P.api();
      const v = P.video();
      if (!api || !v) return false;
      hookVideo(v);
      try {
        api.addEventListener('videodatachange', (name) => {
          if (name === 'dataloaded' || name === 'newdata') onTrackMaybe();
        });
      } catch (e) {}
      // beğeni / tekrar / karıştır değişimleri
      const bar = P.bar();
      if (bar) {
        new MutationObserver(() => {
          const s = P.collect();
          if (!last) return;
          if (s.likeStatus !== last.likeStatus || s.repeat !== last.repeat || s.shuffle !== last.shuffle) send('meta');
          if (s.title !== last.title) onTrackMaybe();
        }).observe(bar, { attributes: true, subtree: true, attributeFilter: ['like-status', 'title', 'repeat-mode', 'shuffle-on', 'aria-pressed', 'aria-label'] });
      }
      resolve(api);
      R.emit('ready', api);
      onTrackMaybe();
      return true;
    };
    if (tryHook()) return;
    const obs = new MutationObserver(() => {
      if (tryHook()) obs.disconnect();
    });
    const start = () => obs.observe(document.documentElement, { childList: true, subtree: true });
    if (document.documentElement) start();
    else document.addEventListener('DOMContentLoaded', start);
  });

  // Video öğesi değişirse (nadiren) yeniden bağlan
  setInterval(() => {
    const v = P.video();
    if (v && !v.__ritimHooked) hookVideo(v);
  }, 3000);

  // Sayfa içi gezinmeleri kaydet (kaldığın yerden devam için)
  let lastUrl = '';
  setInterval(() => {
    if (location.href !== lastUrl) {
      lastUrl = location.href;
      R.invoke('nav_update', { url: lastUrl }).catch(() => {});
      R.emit('navigate', lastUrl);
    }
  }, 1000);

  // --- sesi ayarla (kaydırıcıyla birlikte) ---
  P.setVolume = (vol) => {
    vol = Math.max(0, Math.min(100, Math.round(vol)));
    const api = P.api();
    if (api) {
      api.setVolume(vol);
      if (vol > 0 && api.isMuted()) api.unMute();
    }
    const slider = document.querySelector('ytmusic-player-bar #volume-slider') || document.querySelector('.ytMusicMiniPlayerVolumeWrapper input');
    if (slider) {
      slider.value = vol;
    }
    try {
      // YouTube'un kendi kalıcı ses ayarı
      localStorage.setItem(
        'yt-player-volume',
        JSON.stringify({ data: JSON.stringify({ volume: vol, muted: false }), expiration: Date.now() + 2592e6, creation: Date.now() })
      );
    } catch (e) {}
    send('meta');
    return vol;
  };

  P.navigateVideo = (videoId, playlistId, startSeconds) => {
    const app = P.app();
    const endpoint = { watchEndpoint: { videoId } };
    if (playlistId) endpoint.watchEndpoint.playlistId = playlistId;
    if (app) {
      app.dispatchEvent(new CustomEvent('yt-navigate', { detail: { endpoint }, bubbles: true, composed: true }));
      if (startSeconds) {
        const id = setInterval(() => {
          const api = P.api();
          if (api && api.getVideoData && api.getVideoData().video_id === videoId) {
            clearInterval(id);
            api.seekTo(startSeconds, true);
          }
        }, 300);
        setTimeout(() => clearInterval(id), 10000);
      }
    } else {
      location.href = `/watch?v=${videoId}` + (playlistId ? `&list=${playlistId}` : '');
    }
  };

  // --- komutlar ---
  const C = R.commands;
  C.play = () => P.api() && P.api().playVideo();
  C.pause = () => P.api() && P.api().pauseVideo();
  C.playPause = () => {
    const v = P.video();
    if (!v) return;
    if (v.paused) C.play();
    else C.pause();
  };
  C.next = () => click(P.btn('next')) || (P.api() && P.api().nextVideo());
  C.previous = () => click(P.btn('previous')) || (P.api() && P.api().previousVideo());
  C.seek = (sec) => P.api() && P.api().seekTo(Math.max(0, +sec || 0), true);
  C.seekBy = (d) => {
    const v = P.video();
    if (v) C.seek(v.currentTime + (+d || 0));
  };
  C.setVolume = (vol) => P.setVolume(+vol);
  C.volumeStep = (d) => {
    const api = P.api();
    if (api) P.setVolume(api.getVolume() + (+d || 0));
  };
  C.toggleMute = () => {
    const api = P.api();
    if (!api) return;
    api.isMuted() ? api.unMute() : api.mute();
    send('meta');
  };
  C.mute = () => {
    const api = P.api();
    if (api && !api.isMuted()) api.mute();
    send('meta');
  };
  C.unmute = () => {
    const api = P.api();
    if (api && api.isMuted()) api.unMute();
    send('meta');
  };
  C.setRepeat = (mode) => {
    // Tekrar düğmesi NONE -> ALL -> ONE -> NONE döngüsündedir
    const order = ['NONE', 'ALL', 'ONE'];
    const want = order.indexOf(String(mode));
    if (want < 0) return;
    const cur = order.indexOf(P.repeatMode());
    const n = (want - (cur < 0 ? 0 : cur) + 3) % 3;
    for (let i = 0; i < n; i++) click(P.btn('repeat'));
  };
  C.like = () => click(P.likeButton('like'));
  C.dislike = () => click(P.likeButton('dislike'));
  C.shuffle = () => click(P.btn('shuffle'));
  C.switchRepeat = (n) => {
    n = Math.max(1, Math.min(3, +n || 1));
    for (let i = 0; i < n; i++) click(P.btn('repeat'));
  };
  C.fullscreen = (on) => {
    if (on && !document.fullscreenElement) {
      const page = document.querySelector('ytmusic-player-page');
      if (page && !page.hasAttribute('player-page-open')) click('ytmusic-player-bar .toggle-player-page-button');
      document.documentElement.requestFullscreen().catch(() => {});
    } else if (!on && document.fullscreenElement) {
      document.exitFullscreen().catch(() => {});
    }
  };
  C.navigate = (url) => {
    if (typeof url === 'string' && url.startsWith('https://music.youtube.com/')) location.href = url;
  };
  C.playVideo = (arg) => {
    const id = typeof arg === 'string' ? arg : arg && arg.videoId;
    if (id) P.navigateVideo(id, arg && arg.playlistId, arg && arg.startSeconds);
  };
  C.refresh = () => send('meta');

  // --- istekler (cevap bekleyen) ---
  const Q = R.requests;
  const itemRenderer = (it) =>
    it.playlistPanelVideoRenderer ||
    (it.playlistPanelVideoWrapperRenderer &&
      it.playlistPanelVideoWrapperRenderer.primaryRenderer &&
      it.playlistPanelVideoWrapperRenderer.primaryRenderer.playlistPanelVideoRenderer) ||
    null;
  const txt = (t) => (t ? (t.simpleText || (t.runs || []).map((r) => r.text).join('')) : '');

  Q.getQueue = () => {
    const st = P.store();
    if (!st) throw new Error('sıra bulunamadı');
    const q = st.getState().queue;
    const items = (q.items || []).map((it, index) => {
      const r = itemRenderer(it) || {};
      return {
        index,
        videoId: r.videoId || '',
        title: txt(r.title),
        artist: txt(r.shortBylineText) || txt(r.longBylineText),
        duration: txt(r.lengthText),
        thumbnail: P.bestThumb(r.thumbnail && r.thumbnail.thumbnails),
        selected: !!r.selected,
      };
    });
    return { items, autoPlaying: !!q.autoplay, repeatMode: q.repeatMode || 'NONE', raw: undefined };
  };
  Q.getNextSong = () => {
    const { items } = Q.getQueue();
    const cur = items.findIndex((i) => i.selected);
    return items[cur + 1] || null;
  };
  Q.addToQueue = async (args) => {
    const st = P.store();
    const q = P.queueEl();
    const app = P.app();
    if (!st || !q || !app) throw new Error('sıra hazır değil');
    const videoId = args && args.videoId;
    const playlistId = args && args.playlistId;
    if (!videoId && !playlistId) throw new Error('videoId veya playlistId gerekli');
    const pos = (args && args.insertPosition) || 'INSERT_AT_END';
    const body = { queueContextParams: st.getState().queue.queueContextParams, queueInsertPosition: pos };
    if (videoId) body.videoIds = [videoId];
    else body.playlistId = playlistId;
    const res = await app.networkManager.fetch('/music/get_queue', body);
    const items = ((res && res.queueDatas) || []).map((d) => d && d.content).filter(Boolean);
    if (!items.length) throw new Error('şarkı bulunamadı');
    const s = st.getState().queue;
    const sel = (s.items || []).findIndex((it) => (itemRenderer(it) || {}).selected);
    const len = (s.items || []).length;
    const explicit = args && Number.isInteger(args.index) ? Math.max(0, Math.min(len, args.index)) : null;
    q.dispatch({
      type: 'ADD_ITEMS',
      payload: {
        nextQueueItemId: s.nextQueueItemId,
        index: explicit !== null ? explicit : pos === 'INSERT_AFTER_CURRENT_VIDEO' && sel >= 0 ? sel + 1 : len,
        items,
        shuffleEnabled: false,
        shouldAssignIds: true,
      },
    });
    return { ok: true };
  };
  Q.moveQueue = ({ index, toIndex }) => {
    P.queueEl().dispatch({ type: 'MOVE_ITEM', payload: { fromIndex: +index, toIndex: +toIndex } });
    return { ok: true };
  };
  Q.removeQueue = ({ index }) => {
    P.queueEl().dispatch({ type: 'REMOVE_ITEM', payload: +index });
    return { ok: true };
  };
  Q.setQueueIndex = ({ index }) => {
    P.queueEl().dispatch({ type: 'SET_INDEX', payload: +index });
    return { ok: true };
  };
  Q.clearQueue = () => {
    P.queueEl().dispatch({ type: 'CLEAR' });
    return { ok: true };
  };
  Q.search = async ({ query, params, continuation }) => {
    const app = P.app();
    if (!app) throw new Error('uygulama hazır değil');
    const body = continuation ? { continuation } : { query: String(query || ''), params };
    return await app.networkManager.fetch('/search', body);
  };
  Q.getFullscreen = () => ({ state: !!document.fullscreenElement });
  // Kitaplıktaki çalma listeleri (ytmdesktop /playlists biçimi: [{id, title}])
  Q.getPlaylists = async () => {
    const app = P.app();
    if (!app) throw new Error('uygulama hazır değil');
    const res = await app.networkManager.fetch('/browse', { browseId: 'FEmusic_liked_playlists' });
    const out = [];
    const walk = (o) => {
      if (!o || typeof o !== 'object') return;
      const r = o.musicTwoRowItemRenderer;
      if (r) {
        const id = r.navigationEndpoint?.browseEndpoint?.browseId || '';
        const title = txt(r.title);
        if (id.startsWith('VL')) out.push({ id: id.slice(2), title });
        return;
      }
      for (const v of Object.values(o)) walk(v);
    };
    walk(res);
    return out;
  };
  Q.getState = () => P.collect();
}
