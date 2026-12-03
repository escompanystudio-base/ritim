// Çalma eklentileri: çalma hızı, beğenilmeyenleri atla, otomatik oynatmayı kapat,
// göze batmayan oynatıcı, video kalitesi.
const R = window.__RITIM__;
if (R) {
  // ---------- playback-speed ----------
  {
    let btn = null;
    let off = null;
    let speed = 1;
    const apply = () => {
      const v = R.player.video();
      if (!v) return;
      if (Math.abs(v.playbackRate - speed) > 0.001 && !R.player.isAd()) v.playbackRate = speed;
      v.preservesPitch = R.opts('playback-speed').preservePitch !== false;
    };
    R.plugin('playback-speed', {
      start(o) {
        speed = +o.speed || 1;
        R.player.ready.then(apply);
        off = R.on('track', apply);
        const v = R.player.video();
        if (v) v.addEventListener('ratechange', apply);
        btn = R.ui.barButton({
          id: 'speed',
          menu: true,
          icon: 'speed',
          title: 'Çalma hızı',
          order: 10,
          onClick: (e, el) =>
            R.ui.popover(el, (pop) => {
              const label = R.el('span', {}, speed.toFixed(2) + 'x');
              const range = R.el('input', { type: 'range', min: 0.25, max: 3, step: 0.05, value: speed });
              range.addEventListener('input', () => {
                speed = +range.value;
                label.textContent = speed.toFixed(2) + 'x';
                apply();
              });
              range.addEventListener('change', () => R.ui.saveOpt('playback-speed', { speed }));
              const presets = R.el('div', { style: { display: 'flex', gap: '6px', marginTop: '8px' } },
                [0.75, 1, 1.25, 1.5, 2].map((s) =>
                  R.el('button', { class: 'ritim-act', onclick: () => { speed = s; range.value = s; label.textContent = s.toFixed(2) + 'x'; apply(); R.ui.saveOpt('playback-speed', { speed }); } }, s + 'x')
                ));
              pop.append(R.el('h4', {}, 'Çalma hızı'), R.el('label', {}, range, label), presets);
            }),
        });
      },
      update(o) {
        speed = +o.speed || 1;
        apply();
      },
      stop() {
        btn && btn.remove();
        off && off();
        const v = R.player.video();
        if (v) {
          v.removeEventListener('ratechange', apply);
          v.playbackRate = 1;
        }
      },
    });
  }

  // ---------- skip-disliked-songs ----------
  {
    let offs = [];
    const check = () => {
      if (R.player.likeStatus() === 'DISLIKE') {
        setTimeout(() => {
          if (R.player.likeStatus() === 'DISLIKE') R.commands.next();
        }, 400);
      }
    };
    R.plugin('skip-disliked-songs', {
      start() {
        offs = [R.on('track', check), R.on('state', (e) => e.change === 'meta' && check())];
      },
      stop() {
        offs.forEach((f) => f());
      },
    });
  }

  // ---------- disable-autoplay ----------
  {
    let off = null;
    let applied = false;
    const pause = () => {
      const o = R.opts('disable-autoplay');
      if (o.applyOnce !== false && applied) return;
      applied = true;
      const v = R.player.video();
      const api = R.player.api();
      if (!v || !api) return;
      const stop = () => api.pauseVideo();
      if (!v.paused) stop();
      else v.addEventListener('play', stop, { once: true });
      setTimeout(() => v.removeEventListener('play', stop), 5000);
    };
    R.plugin('disable-autoplay', {
      start() {
        off = R.on('track', pause);
      },
      stop() {
        off && off();
      },
    });
  }

  // ---------- unobtrusive-player ----------
  {
    let handler = null;
    R.plugin('unobtrusive-player', {
      start() {
        // Bir şarkıya tıklanınca YouTube Music oynatıcı sayfasını açar; açılıyorsa hemen geri kapat.
        let userOpened = false;
        handler = (e) => {
          if (e.target.closest && e.target.closest('ytmusic-player-bar, ytmusic-miniplayer')) userOpened = true;
        };
        document.addEventListener('click', handler, true);
        const obs = new MutationObserver(() => {
          const page = document.querySelector('ytmusic-player-page');
          const layout = document.querySelector('ytmusic-app-layout');
          const open = layout && layout.getAttribute('player-ui-state') === 'PLAYER_PAGE_OPEN';
          if (open && !userOpened) {
            const toggle = document.querySelector('ytmusic-player-bar .toggle-player-page-button');
            if (toggle) toggle.click();
            else if (layout) layout.playerUiState = 'MINIPLAYER';
          }
          if (!open) userOpened = false;
          void page;
        });
        R.waitFor('ytmusic-app-layout').then((l) => l && obs.observe(l, { attributes: true, attributeFilter: ['player-ui-state'] }));
        this._obs = obs;
      },
      stop() {
        document.removeEventListener('click', handler, true);
        this._obs && this._obs.disconnect();
      },
    });
  }

  // ---------- quality-changer ----------
  {
    let btn = null;
    let off = null;
    const LABELS = { highres: '4K+', hd2160: '2160p', hd1440: '1440p', hd1080: '1080p', hd720: '720p', large: '480p', medium: '360p', small: '240p', tiny: '144p', auto: 'Otomatik' };
    const setQ = (q) => {
      const api = R.player.api();
      if (!api) return;
      try {
        if (q === 'auto') api.setPlaybackQualityRange('auto', 'auto');
        else api.setPlaybackQualityRange(q, q);
        if (api.setPlaybackQuality) api.setPlaybackQuality(q);
      } catch (e) {}
    };
    R.plugin('quality-changer', {
      start(o) {
        off = R.on('track', () => setTimeout(() => setQ(R.opts('quality-changer').quality || 'auto'), 800));
        R.player.ready.then(() => setQ(o.quality || 'auto'));
        btn = R.ui.barButton({
          id: 'quality',
          menu: true,
          icon: 'hd',
          title: 'Video kalitesi',
          order: 30,
          onClick: (e, el) =>
            R.ui.popover(el, (pop) => {
              const api = R.player.api();
              const levels = (api && api.getAvailableQualityLevels && api.getAvailableQualityLevels()) || [];
              const cur = api && api.getPlaybackQuality ? api.getPlaybackQuality() : '';
              pop.append(R.el('h4', {}, 'Video kalitesi'));
              if (!levels.length) pop.append(R.el('div', {}, 'Bu parçada video yok.'));
              for (const l of levels) {
                pop.append(
                  R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0', textAlign: 'left', outline: l === cur ? '2px solid #ff4e45' : '' },
                    onclick: () => { setQ(l); R.ui.toast(R.tf('Kalite: {q}', { q: R.t(LABELS[l] || l) })); } }, LABELS[l] || l)
                );
              }
            }),
        });
      },
      update(o) {
        setQ(o.quality || 'auto');
      },
      stop() {
        btn && btn.remove();
        off && off();
      },
    });
  }
}
