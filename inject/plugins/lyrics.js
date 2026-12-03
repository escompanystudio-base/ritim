// Şarkı sözleri paneli: "synced-lyrics" (YouTube Music + LRCLIB) ve "lyrics-genius" (düz metin).
const R = window.__RITIM__;
if (R) {
  const L = {};
  let panel = null;
  let btn = null;
  let lines = []; // { t: saniye|null, text }
  let lineEls = [];
  let current = -1;
  let source = '';
  let loadingFor = '';
  let offs = [];
  let open = false;

  R.css(
    'lyrics',
    `.ritim-lyrics { position: fixed; right: 12px; top: 76px; bottom: 84px; width: min(420px, 42vw); z-index: 2000;
      background: rgba(18,18,18,.88); backdrop-filter: blur(24px) saturate(1.3); border-radius: 16px;
      border: 1px solid rgba(255,255,255,.08); box-shadow: 0 16px 48px rgba(0,0,0,.5); display: flex; flex-direction: column;
      color: #fff; font-family: "YouTube Sans", Roboto, sans-serif; overflow: hidden; }
    .ritim-lyrics header { display: flex; align-items: center; justify-content: space-between; padding: 14px 16px 8px; }
    .ritim-lyrics header b { font-size: 15px; }
    .ritim-lyrics header small { color: #aaa; font-size: 11px; }
    .ritim-lyrics header button { background: none; border: 0; color: #aaa; font-size: 20px; cursor: pointer; }
    .ritim-lyrics .body { flex: 1; overflow-y: auto; padding: 30% 20px 50%; scroll-behavior: smooth; scrollbar-width: thin; }
    .ritim-lyrics .ln { font-size: 22px; font-weight: 700; line-height: 1.35; margin: 0 0 14px; color: rgba(255,255,255,.38);
      cursor: pointer; transition: color .25s, transform .25s, opacity .25s; transform-origin: left center; }
    .ritim-lyrics .ln:hover { color: rgba(255,255,255,.7); }
    .ritim-lyrics .ln.on { color: #fff; }
    .ritim-lyrics.fx-scale .ln.on { transform: scale(1.06); }
    .ritim-lyrics.fx-fade .ln.past { opacity: .55; }
    .ritim-lyrics .ln .tc { font-size: 11px; color: #888; margin-right: 8px; font-weight: 400; }
    .ritim-lyrics.plain .ln { font-size: 17px; font-weight: 500; color: #ddd; cursor: default; margin-bottom: 6px; }
    .ritim-lyrics .empty { color: #aaa; text-align: center; margin-top: 40%; font-size: 14px; }`
  );

  const parseLrc = (lrc) => {
    const out = [];
    for (const raw of String(lrc).split(/\r?\n/)) {
      const tags = [...raw.matchAll(/\[(\d{1,2}):(\d{1,2}(?:[.:]\d{1,3})?)\]/g)];
      if (!tags.length) continue;
      const text = raw.replace(/\[[^\]]*\]/g, '').trim();
      for (const m of tags) out.push({ t: +m[1] * 60 + parseFloat(m[2].replace(':', '.')), text: text || '♪' });
    }
    return out.sort((a, b) => a.t - b.t);
  };

  const clean = (s) =>
    String(s || '')
      .replace(/\s*[([](official|video|audio|lyrics?|lyric video|visualizer|mv|hd|4k|remaster(ed)?[^)\]]*)[)\]]/gi, '')
      .replace(/\s*-\s*topic$/i, '')
      .trim();

  // --- sağlayıcılar ---
  const fromYtm = async (s) => {
    const app = R.player.app();
    if (!app || !app.networkManager) return null;
    const next = await app.networkManager.fetch('/next', { videoId: s.videoId });
    const tabs =
      next?.contents?.singleColumnMusicWatchNextResultsRenderer?.tabbedRenderer?.watchNextTabbedResultsRenderer?.tabs || [];
    const tab = tabs.find((t) => t?.tabRenderer?.endpoint?.browseEndpoint?.browseId?.startsWith('MPLY'));
    const browseId = tab?.tabRenderer?.endpoint?.browseEndpoint?.browseId;
    if (!browseId) return null;
    const res = await app.networkManager.fetch('/browse', { browseId });
    const timed = res?.contents?.elementRenderer?.newElement?.type?.componentType?.model?.timedLyricsModel?.lyricsData;
    if (timed && timed.timedLyricsData) {
      return {
        synced: true,
        source: timed.sourceMessage || 'YouTube Music',
        lines: timed.timedLyricsData.map((l) => ({ t: (+l.cueRange.startTimeMilliseconds || 0) / 1000, text: l.lyricLine || '♪' })),
      };
    }
    const shelf = res?.contents?.sectionListRenderer?.contents?.[0]?.musicDescriptionShelfRenderer;
    if (shelf) {
      const text = (shelf.description?.runs || []).map((r) => r.text).join('');
      const src = (shelf.footer?.runs || []).map((r) => r.text).join('');
      if (text) return { synced: false, source: src || 'YouTube Music', lines: text.split('\n').map((t) => ({ t: null, text: t })) };
    }
    return null;
  };

  // "(Digital Remaster)", "[Live]", "- 2011 Remaster" gibi ekleri at
  const bare = (t) =>
    clean(t)
      .replace(/\s*[([][^)\]]*(remaster|remix|version|edit|live|mono|stereo|deluxe|feat\.?|ft\.)[^)\]]*[)\]]/gi, '')
      .replace(/\s+-\s+.*(remaster|version|edit|live|mix).*$/i, '')
      .trim();

  const fromLrclib = async (s) => {
    const title = bare(s.title);
    const artist = s.artist.split(/,|&| ve | x /i)[0].trim();
    const q = new URLSearchParams({ artist_name: artist, track_name: title });
    if (s.album) q.set('album_name', s.album);
    if (s.duration) q.set('duration', String(Math.round(s.duration)));
    let item = null;
    try {
      item = await R.fetchJson('https://lrclib.net/api/get?' + q);
      if (!item.syncedLyrics) throw new Error('senkron yok');
    } catch (e) {
      const list = (await R.fetchJson('https://lrclib.net/api/search?' + new URLSearchParams({ track_name: title, artist_name: artist }))) || [];
      const near = (x) => !s.duration || Math.abs(x.duration - s.duration) < 10;
      item = list.find((x) => x.syncedLyrics && near(x)) || list.find((x) => x.syncedLyrics) || item || list[0];
    }
    if (!item) return null;
    if (item.syncedLyrics) return { synced: true, source: 'LRCLIB', lines: parseLrc(item.syncedLyrics) };
    if (item.plainLyrics) return { synced: false, source: 'LRCLIB', lines: item.plainLyrics.split('\n').map((t) => ({ t: null, text: t })) };
    return null;
  };

  const fromGenius = async (s) => {
    const q = `${clean(s.title)} ${s.artist}`;
    const res = await R.fetchJson('https://genius.com/api/search/song?per_page=5&q=' + encodeURIComponent(q));
    const hits = res?.response?.sections?.[0]?.hits || [];
    const romanize = R.opts('lyrics-genius').romanize;
    let hit = hits.find((h) => romanize && /romanized/i.test(h.result?.full_title || '')) || hits[0];
    const url = hit?.result?.url;
    if (!url) return null;
    const page = await R.fetchText(url);
    const doc = new DOMParser().parseFromString(page.body, 'text/html');
    const parts = [...doc.querySelectorAll('[data-lyrics-container="true"]')];
    if (!parts.length) return null;
    let text = '';
    for (const p of parts) {
      p.querySelectorAll('br').forEach((b) => b.replaceWith('\n'));
      p.querySelectorAll('[data-exclude-from-selection="true"]').forEach((x) => x.remove());
      text += p.textContent + '\n';
    }
    return { synced: false, source: 'Genius', lines: text.trim().split('\n').map((t) => ({ t: null, text: t })) };
  };

  const load = async (s) => {
    if (!s || !s.videoId || !s.title) return;
    const key = s.videoId;
    if (loadingFor === key) return;
    loadingFor = key;
    lines = [];
    source = '';
    render('Sözler aranıyor…');
    const sy = R.enabled('synced-lyrics') ? R.opts('synced-lyrics') : null;
    const order = [];
    if (sy) {
      if (sy.preferYtm !== false) order.push(fromYtm);
      order.push(fromLrclib);
      if (sy.preferYtm === false) order.push(fromYtm);
    }
    if (R.enabled('lyrics-genius')) order.push(fromGenius);
    let fallback = null;
    for (const p of order) {
      try {
        const r = await p(s);
        if (loadingFor !== key) return;
        if (r && r.lines.length) {
          if (r.synced) {
            fallback = r;
            break;
          }
          if (!fallback) fallback = r;
        }
      } catch (e) {
        console.debug('[Ritim] söz sağlayıcı', e);
      }
    }
    if (loadingFor !== key) return;
    if (fallback) {
      lines = fallback.lines;
      source = fallback.source;
      render();
    } else render('Bu şarkı için söz bulunamadı.');
  };

  const render = (msg) => {
    if (!panel) return;
    const sy = R.opts('synced-lyrics');
    const body = panel.querySelector('.body');
    panel.querySelector('small').textContent = !source ? '' : /^(kaynak|source)\s*:/i.test(source) ? source : R.tf('Kaynak: {s}', { s: source });
    body.textContent = '';
    lineEls = [];
    current = -1;
    const synced = lines.length && lines[0].t !== null;
    panel.classList.toggle('plain', !synced);
    panel.classList.remove('fx-scale', 'fx-fade');
    if (sy.lineEffect && sy.lineEffect !== 'none') panel.classList.add('fx-' + sy.lineEffect);
    if (msg || !lines.length) {
      body.append(R.el('div', { class: 'empty' }, msg || ''));
      return;
    }
    for (const l of lines) {
      const el = R.el('div', { class: 'ln' });
      if (synced && sy.showTimeCodes) el.append(R.el('span', { class: 'tc' }, R.fmtTime(l.t)));
      el.append(l.text || ' ');
      if (synced) el.addEventListener('click', () => R.commands.seek(l.t));
      body.append(el);
      lineEls.push(el);
    }
    tick();
  };

  const tick = () => {
    if (!panel || !lines.length || lines[0].t === null) return;
    const v = R.player.video();
    if (!v) return;
    const off = (+R.opts('synced-lyrics').offset || 0) / 1000;
    const t = v.currentTime + off + 0.15;
    let i = -1;
    for (let k = 0; k < lines.length; k++) if (lines[k].t <= t) i = k;
    if (i === current) return;
    current = i;
    lineEls.forEach((el, k) => {
      el.classList.toggle('on', k === i);
      el.classList.toggle('past', k < i);
    });
    const el = lineEls[i];
    if (el) {
      const body = panel.querySelector('.body');
      body.scrollTop = el.offsetTop - body.clientHeight * 0.38;
    }
  };

  const show = (on) => {
    open = on;
    if (on) {
      if (!panel) {
        panel = R.el('div', { class: 'ritim-lyrics' },
          R.el('header', {}, R.el('div', {}, R.el('b', {}, 'Şarkı sözleri'), R.el('br'), R.el('small', {})),
            R.el('button', { title: 'Kapat', onclick: () => show(false) }, '×')),
          R.el('div', { class: 'body' }));
      }
      document.body.appendChild(panel);
      if (R.player.state && loadingFor !== R.player.state.videoId) load(R.player.state);
      else render();
    } else if (panel) panel.remove();
    if (btn) btn.el.dataset.active = String(on);
  };
  R.commands.toggleLyrics = () => show(!open);

  const enable = () => {
    if (btn) return;
    btn = R.ui.barButton({ id: 'lyrics', icon: 'lyrics', title: 'Şarkı sözleri', order: 1, onClick: () => show(!open) });
    offs = [
      R.on('track', (s) => {
        loadingFor = '';
        if (open) load(s);
      }),
      R.on('time', tick),
    ];
  };
  const disable = () => {
    if (R.enabled('synced-lyrics') || R.enabled('lyrics-genius')) return;
    show(false);
    btn && btn.remove();
    btn = null;
    offs.forEach((f) => f());
    offs = [];
  };

  for (const id of ['synced-lyrics', 'lyrics-genius']) {
    R.plugin(id, {
      start: enable,
      update() {
        loadingFor = '';
        if (open && R.player.state) load(R.player.state);
      },
      stop: disable,
    });
  }
  L.parseLrc = parseLrc;
  R.lyrics = L;
}
