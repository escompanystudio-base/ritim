// Arayüz eklentileri: geri/ileri okları, uygulama içi menü (başlık çubuğu), mini oynatıcı,
// albüm işlemleri, indirici düğmesi, birlikte dinle.
const R = window.__RITIM__;
if (R) {
  // ---------- navigation ----------
  {
    let box = null;
    let keys = null;
    const overlaps = (a, b) => {
      if (!a || !b) return false;
      const r1 = a.getBoundingClientRect();
      const r2 = b.getBoundingClientRect();
      return r1.width > 0 && r2.width > 0 && r1.left < r2.right && r1.right > r2.left && r1.top < r2.bottom && r1.bottom > r2.top;
    };
    const mount = async () => {
      const left = await R.waitFor('ytmusic-nav-bar .left-content, ytmusic-nav-bar #left-content');
      if (!box) return;
      if (!box.isConnected && left) left.appendChild(box);
      // Dar düzende (yeni tasarım/dar kenar çubuğu) oklar arama kutusunun üstüne binerse sağa taşı.
      const search = document.querySelector('ytmusic-nav-bar ytmusic-search-box, ytmusic-nav-bar .center-content');
      if (box.parentElement === left && overlaps(box, search)) {
        const right = document.querySelector('ytmusic-nav-bar .right-content, ytmusic-nav-bar #right-content');
        if (right) {
          box.style.marginLeft = '0';
          box.style.marginRight = '8px';
          right.insertBefore(box, right.firstChild);
        }
      }
    };
    R.plugin('navigation', {
      start() {
        const mk = (dir, d, title) => {
          const b = R.el('button', { class: 'ritim-btn', title, onclick: () => (dir < 0 ? history.back() : history.forward()) });
          const svg = R.ui.icon('settings');
          svg.firstChild.setAttribute('d', d);
          b.appendChild(svg);
          return b;
        };
        box = R.el('div', { class: 'ritim-nav', style: { display: 'inline-flex', marginLeft: '12px', gap: '2px' } },
          mk(-1, 'M20 11H7.8l5.6-5.6L12 4l-8 8 8 8 1.4-1.4L7.8 13H20v-2z', 'Geri (Alt+←)'),
          mk(1, 'M12 4l-1.4 1.4 5.6 5.6H4v2h12.2l-5.6 5.6L12 20l8-8z', 'İleri (Alt+→)'));
        mount();
        this._timer = setInterval(mount, 3000);
        keys = (e) => {
          if (e.altKey && e.key === 'ArrowLeft') history.back();
          else if (e.altKey && e.key === 'ArrowRight') history.forward();
          else if (e.button === 3) history.back();
        };
        window.addEventListener('keydown', keys);
        this._mouse = (e) => {
          if (e.button === 3) history.back();
          if (e.button === 4) history.forward();
        };
        window.addEventListener('mouseup', this._mouse);
      },
      stop() {
        clearInterval(this._timer);
        box && box.remove();
        window.removeEventListener('keydown', keys);
        window.removeEventListener('mouseup', this._mouse);
      },
    });
  }

  // ---------- in-app-menu (özel başlık çubuğu) ----------
  {
    const H = 32;
    let bar = null;
    let offColor = null;
    const act = (action) => R.invoke('window_action', { action });
    const menus = () => [
      ['Ritim', [
        ['Ayarlar…', () => act('settings'), 'Ctrl+,'],
        ['Mini oynatıcı', () => act('mini')],
        null,
        ['Yeniden başlat', () => act('restart')],
        ['Çıkış', () => act('quit')],
      ]],
      ['Görünüm', [
        ['Yenile', () => act('reload'), 'F5'],
        ['Yakınlaştır', () => act('zoom-in'), 'Ctrl++'],
        ['Uzaklaştır', () => act('zoom-out'), 'Ctrl+-'],
        ['Gerçek boyut', () => act('zoom-reset'), 'Ctrl+0'],
        ['Tam ekran', () => R.commands.fullscreen(!document.fullscreenElement), 'F11'],
        ['Geliştirici araçları', () => act('devtools')],
      ]],
      ['Gezinme', [
        ['Geri', () => history.back(), 'Alt+←'],
        ['İleri', () => history.forward(), 'Alt+→'],
        ['Ana sayfa', () => act('home')],
      ]],
      ['Oynatıcı', [
        ['Oynat / duraklat', () => R.commands.playPause()],
        ['Sonraki', () => R.commands.next()],
        ['Önceki', () => R.commands.previous()],
        ['Şarkı sözleri', () => R.commands.toggleLyrics && R.commands.toggleLyrics()],
      ]],
    ];
    let openMenu = null;
    const closeMenu = () => {
      openMenu && openMenu.remove();
      openMenu = null;
    };
    const showMenu = (anchor, items) => {
      closeMenu();
      const r = anchor.getBoundingClientRect();
      const m = R.el('div', { class: 'ritim-menu', style: { left: r.left + 'px', top: H + 'px' } });
      for (const it of items) {
        if (!it) m.append(R.el('hr'));
        else m.append(R.el('div', { class: 'ritim-mi', onclick: () => { closeMenu(); it[1](); } }, R.el('span', {}, it[0]), R.el('kbd', {}, it[2] || '')));
      }
      document.body.appendChild(m);
      openMenu = m;
    };
    R.plugin('in-app-menu', {
      start(o) {
        R.css(
          'in-app-menu',
          `:root { --ritim-tb: ${H}px; }
          .ritim-titlebar { position: fixed; top: 0; left: 0; right: 0; height: ${H}px; z-index: 10000; display: flex; align-items: center;
            background: var(--ritim-tb-bg, #0f0f0f); color: #ddd; font: 13px "YouTube Sans", Roboto, sans-serif; user-select: none; transition: background .6s; }
          .ritim-titlebar .drag { flex: 1; height: 100%; }
          .ritim-titlebar .logo { padding: 0 10px 0 12px; font-weight: 700; color: #fff; }
          .ritim-titlebar .mb { padding: 0 10px; height: 100%; display: flex; align-items: center; cursor: default; }
          .ritim-titlebar .mb:hover { background: rgba(255,255,255,.1); }
          .ritim-titlebar .wc { width: 46px; height: 100%; border: 0; background: none; color: #ddd; font-size: 14px; cursor: default; }
          .ritim-titlebar .wc:hover { background: rgba(255,255,255,.12); }
          .ritim-titlebar .wc.x:hover { background: #e81123; color: #fff; }
          .ritim-menu { position: fixed; z-index: 10001; background: #2a2a2a; border: 1px solid #3a3a3a; border-radius: 8px; padding: 4px;
            min-width: 230px; box-shadow: 0 10px 30px rgba(0,0,0,.5); font: 13px Roboto, sans-serif; color: #eee; }
          .ritim-menu .ritim-mi { display: flex; justify-content: space-between; padding: 7px 12px; border-radius: 5px; cursor: default; }
          .ritim-menu .ritim-mi:hover { background: #3d3d3d; }
          .ritim-menu kbd { color: #999; font: inherit; }
          .ritim-menu hr { border: 0; border-top: 1px solid #3a3a3a; margin: 4px 0; }
          ytmusic-app-layout { margin-top: ${H}px !important; height: calc(100vh - ${H}px) !important; }
          ytmusic-nav-bar, #nav-bar-background, #nav-bar-divider { top: ${H}px !important; }
          ytmusic-player-page { top: calc(${H}px + var(--ytmusic-nav-bar-height, 64px)) !important; }
          tp-yt-app-drawer#guide { top: ${H}px !important; }`
        );
        bar = R.el('div', { class: 'ritim-titlebar' });
        bar.append(R.el('div', { class: 'logo' }, 'Ritim'));
        for (const [name, items] of menus()) {
          const mb = R.el('div', { class: 'mb' }, name);
          mb.addEventListener('click', () => (openMenu ? closeMenu() : showMenu(mb, items)));
          mb.addEventListener('mouseenter', () => openMenu && showMenu(mb, items));
          bar.append(mb);
        }
        const drag = R.el('div', { class: 'drag' });
        drag.addEventListener('mousedown', (e) => {
          if (e.button !== 0) return;
          if (e.detail === 2) act('maximize');
          else act('drag');
        });
        bar.append(drag,
          R.el('button', { class: 'wc', title: 'Küçült', onclick: () => act('minimize') }, '—'),
          R.el('button', { class: 'wc', title: 'Ekranı kapla', onclick: () => act('maximize') }, '▢'),
          R.el('button', { class: 'wc x', title: 'Kapat', onclick: () => act('close') }, '✕'));
        const mount = () => document.body && !bar.isConnected && document.body.appendChild(bar);
        mount();
        this._timer = setInterval(mount, 2000);
        this._doc = (e) => openMenu && !openMenu.contains(e.target) && !bar.contains(e.target) && closeMenu();
        document.addEventListener('mousedown', this._doc);
        this._keys = (e) => {
          if (e.key === 'F5') { e.preventDefault(); act('reload'); }
          if (e.key === 'F11') { e.preventDefault(); R.commands.fullscreen(!document.fullscreenElement); }
          if (e.ctrlKey && (e.key === '+' || e.key === '=')) { e.preventDefault(); act('zoom-in'); }
          if (e.ctrlKey && e.key === '-') { e.preventDefault(); act('zoom-out'); }
          if (e.ctrlKey && e.key === '0') { e.preventDefault(); act('zoom-reset'); }
        };
        window.addEventListener('keydown', this._keys);
        if (o.albumColor) {
          offColor = R.on('album-color', (c) => bar.style.setProperty('--ritim-tb-bg', `rgb(${c.map((x) => Math.round(x * 0.25)).join(',')})`));
          R.on('track', async (s) => {
            if (!R.opts('in-app-menu').albumColor) return;
            const c = await R.dominantColor(s && s.imageUrl);
            if (c && bar) bar.style.setProperty('--ritim-tb-bg', `rgb(${c.map((x) => Math.round(x * 0.25)).join(',')})`);
          });
        }
      },
      stop() {
        clearInterval(this._timer);
        bar && bar.remove();
        closeMenu();
        document.removeEventListener('mousedown', this._doc);
        window.removeEventListener('keydown', this._keys);
        offColor && offColor();
        R.css('in-app-menu', '');
      },
    });
  }

  // ---------- picture-in-picture (mini oynatıcı düğmesi) ----------
  {
    let btn = null;
    R.plugin('picture-in-picture', {
      start() {
        btn = R.ui.barButton({ id: 'mini', icon: 'mini', title: 'Mini oynatıcı', order: 60, menu: true, onClick: () => R.invoke('window_action', { action: 'mini' }) });
      },
      stop() {
        btn && btn.remove();
      },
    });
  }

  // ---------- downloader ----------
  {
    let btn = null;
    let unlisten = null;
    const download = (url, title) => {
      R.ui.toast(R.tf('İndirme başladı: {title}', { title: title || url }));
      R.invoke('download', { url, title })
        .then((dir) => R.ui.toast(R.tf('İndirildi → {dir}', { dir }), 4000))
        .catch((e) => R.ui.toast(R.tf('İndirme hatası: {e}', { e }), 6000));
    };
    R.plugin('downloader', {
      start() {
        btn = R.ui.barButton({
          id: 'download',
          menu: true,
          icon: 'download',
          title: 'İndir',
          order: 50,
          onClick: (e, el) =>
            R.ui.popover(el, (pop) => {
              const s = R.player.state || {};
              const list = new URLSearchParams(location.search).get('list');
              pop.append(R.el('h4', {}, 'İndir'));
              pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0' },
                onclick: () => s.videoId && download(s.videoId, `${s.artist} - ${s.title}`) }, 'Çalan şarkıyı indir'));
              if (list) {
                pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0' },
                  onclick: () => download(`https://music.youtube.com/playlist?list=${list}`, 'Liste') }, 'Bu listenin tamamını indir'));
              }
              const browse = location.pathname.startsWith('/playlist') || location.pathname.startsWith('/browse');
              if (browse && !list) {
                pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0' },
                  onclick: () => download(location.href, document.title) }, 'Bu sayfayı (albüm/liste) indir'));
              }
            }),
        });
        try {
          const ev = window.__TAURI__ && window.__TAURI__.event;
          if (ev) ev.listen('download-progress', (e) => {
            const p = e.payload;
            if (p.status === 'iniyor' && btn) btn.el.title = R.tf('İndiriliyor %{p}', { p: Math.round(p.percent) });
            if (p.status === 'bitti' && btn) btn.el.title = R.t('İndir');
          }).then((u) => (unlisten = u));
        } catch (e) {}
      },
      stop() {
        btn && btn.remove();
        unlisten && unlisten();
      },
    });
  }

  // ---------- album-actions ----------
  {
    let timer = null;
    const run = async (kind, undo) => {
      // Sayfadaki şarkı satırlarının beğeni düğmeleri
      const rows = R.$$('ytmusic-responsive-list-item-renderer, ytmusic-playlist-shelf-renderer ytmusic-responsive-list-item-renderer');
      let n = 0;
      for (const row of rows) {
        const r = row.querySelector('ytmusic-like-button-renderer');
        if (!r) continue;
        const st = r.getAttribute('like-status');
        const target = kind === 'like' ? 'LIKE' : 'DISLIKE';
        const should = undo ? st === target : st !== target;
        if (!should) continue;
        const b = r.querySelector(kind === 'like' ? '#button-shape-like button, .like' : '#button-shape-dislike button, .dislike');
        if (b) {
          b.click();
          n++;
          await new Promise((res) => setTimeout(res, 250));
        }
      }
      R.ui.toast(R.tf('{n} şarkı güncellendi', { n }));
    };
    const mount = () => {
      const header = document.querySelector('ytmusic-responsive-header-renderer .action-buttons, ytmusic-detail-header-renderer .action-buttons, ytmusic-editable-playlist-detail-header-renderer .action-buttons');
      if (!header || header.querySelector('.ritim-album-actions')) return;
      const mk = (label, k, u) => R.el('button', { class: 'ritim-act', style: { background: 'rgba(255,255,255,.1)', color: '#fff', border: '0', borderRadius: '18px', padding: '8px 14px', cursor: 'pointer', font: '500 13px Roboto' }, onclick: () => run(k, u) }, label);
      header.appendChild(R.el('div', { class: 'ritim-album-actions', style: { display: 'flex', gap: '6px', marginLeft: '8px', flexWrap: 'wrap' } },
        mk('👍 Hepsini beğen', 'like', false), mk('Beğeniyi kaldır', 'like', true), mk('👎 Hepsini beğenme', 'dislike', false), mk('Beğenmemeyi kaldır', 'dislike', true)));
    };
    R.plugin('album-actions', {
      start() {
        timer = setInterval(mount, 1500);
      },
      stop() {
        clearInterval(timer);
        R.$$('.ritim-album-actions').forEach((e) => e.remove());
      },
    });
  }

}
