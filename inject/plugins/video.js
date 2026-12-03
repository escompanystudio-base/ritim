// Video eklentileri: SponsorBlock, altyazı seçici, video/şarkı geçişi.
const R = window.__RITIM__;
if (R) {
  // ---------- sponsorblock ----------
  {
    let segments = [];
    let offs = [];
    let skippedAt = new Set();
    const CATS = ['music_offtopic', 'sponsor', 'intro', 'outro', 'selfpromo'];
    const NAMES = { music_offtopic: 'müzik dışı kısım', sponsor: 'sponsor', intro: 'giriş', outro: 'çıkış', selfpromo: 'tanıtım' };
    const load = async (s) => {
      segments = [];
      skippedAt = new Set();
      if (!s || !s.videoId) return;
      const o = R.opts('sponsorblock');
      const cats = CATS.filter((c) => o[c]);
      if (!cats.length) return;
      try {
        const url = `https://sponsor.ajay.app/api/skipSegments?videoID=${encodeURIComponent(s.videoId)}&categories=${encodeURIComponent(JSON.stringify(cats))}`;
        const r = await R.fetchText(url);
        if (r.status === 200) segments = JSON.parse(r.body).map((x) => ({ start: x.segment[0], end: x.segment[1], cat: x.category, id: x.UUID }));
      } catch (e) {}
    };
    const tick = (t) => {
      for (const seg of segments) {
        if (t >= seg.start && t < seg.end - 0.5 && !skippedAt.has(seg.id)) {
          skippedAt.add(seg.id);
          R.commands.seek(seg.end);
          R.ui.toast(R.tf('SponsorBlock: {what} atlandı', { what: R.t(NAMES[seg.cat] || seg.cat) }));
        }
      }
    };
    R.plugin('sponsorblock', {
      start() {
        offs = [R.on('track', load), R.on('time', tick)];
        if (R.player.state) load(R.player.state);
      },
      update() {
        if (R.player.state) load(R.player.state);
      },
      stop() {
        offs.forEach((f) => f());
        segments = [];
      },
    });
  }

  // ---------- captions-selector ----------
  {
    let btn = null;
    let off = null;
    const tracks = () => {
      const api = R.player.api();
      try {
        api.loadModule && api.loadModule('captions');
        return api.getOption('captions', 'tracklist') || [];
      } catch (e) {
        return [];
      }
    };
    const setTrack = (t) => {
      const api = R.player.api();
      try {
        if (!t) {
          api.setOption('captions', 'track', {});
          api.unloadModule && api.unloadModule('captions');
        } else api.setOption('captions', 'track', t);
      } catch (e) {}
    };
    const auto = () =>
      setTimeout(() => {
        const o = R.opts('captions-selector');
        if (!o.autoload) return;
        const list = tracks();
        const pref = (o.language || '').toLowerCase();
        const t = list.find((x) => x.languageCode && x.languageCode.toLowerCase().startsWith(pref)) || list[0];
        if (t) setTrack(t);
      }, 1500);
    R.plugin('captions-selector', {
      start() {
        off = R.on('track', auto);
        btn = R.ui.barButton({
          id: 'captions',
          menu: true,
          icon: 'cc',
          title: 'Altyazılar',
          order: 25,
          onClick: (e, el) =>
            R.ui.popover(el, (pop) => {
              const list = tracks();
              pop.append(R.el('h4', {}, 'Altyazı'));
              if (!list.length) pop.append(R.el('div', {}, 'Bu parçada altyazı yok.'));
              pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0' }, onclick: () => setTrack(null) }, 'Kapalı'));
              for (const t of list) {
                pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0', textAlign: 'left' },
                  onclick: () => { setTrack(t); R.ui.toast(R.tf('Altyazı: {lang}', { lang: t.displayName || t.languageName || t.languageCode })); } },
                  t.displayName || t.languageName || t.languageCode));
              }
            }),
        });
      },
      stop() {
        btn && btn.remove();
        off && off();
      },
    });
  }

  // ---------- video-toggle ----------
  {
    let btn = null;
    let songMode = false;
    const apply = () => {
      const o = R.opts('video-toggle');
      const hideAll = o.mode === 'hide';
      // YouTube Music'in kendi Şarkı/Video düğmesi varsa onu kullan
      const native = document.querySelector('ytmusic-player-page ytmusic-av-toggle, ytmusic-av-toggle');
      if (native && !hideAll) {
        const want = songMode ? '.song-button' : '.video-button';
        const b = native.querySelector(want);
        if (b && !b.classList.contains('selected') && b.getAttribute('aria-pressed') !== 'true') b.click();
      }
      R.css(
        'video-toggle',
        hideAll || songMode
          ? `ytmusic-player #song-video { display: none !important; }
             ytmusic-player #song-image { display: block !important; opacity: 1 !important; }
             ${hideAll ? 'ytmusic-av-toggle { display: none !important; }' : ''}`
          : ''
      );
      if (btn) {
        btn.el.dataset.active = String(songMode);
        btn.el.title = R.t(songMode ? 'Video moduna geç' : 'Şarkı moduna geç');
      }
    };
    R.plugin('video-toggle', {
      start(o) {
        songMode = !!o.startWithSong;
        if (o.mode !== 'hide') {
          btn = R.ui.barButton({
            id: 'videotoggle',
          menu: true,
            icon: 'video',
            title: 'Şarkı moduna geç',
            order: 20,
            onClick: () => {
              songMode = !songMode;
              apply();
            },
          });
        }
        R.player.ready.then(apply);
      },
      update(o) {
        if (o.mode === 'hide' && btn) {
          btn.remove();
          btn = null;
        }
        apply();
      },
      stop() {
        btn && btn.remove();
        btn = null;
        R.css('video-toggle', '');
      },
    });
  }
}
