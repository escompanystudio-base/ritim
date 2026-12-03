// Genel ayarlar (özel CSS) ve eklentilerin başlatılması.

const R = window.__RITIM__;
if (R) {
  const applyGeneral = () => {
    const g = (R.config && R.config.general) || {};
    R.css('custom-user', g.customCss || '');
  };
  R.on('config', applyGeneral);

  const start = () => {
    applyGeneral();
    // Eklentiler oynatıcı hazır olmadan da başlayabilir; oynatıcıya ihtiyaç duyanlar R.player.ready bekler.
    R.startAll();
    // Kaldığın yerden devam: duraklatılmış başlat
    const g = R.config.general || {};
    if (g.resumePaused && g.restoreLastUrl && /\/watch\?/.test(location.href)) {
      R.player.ready.then((api) => {
        const v = R.player.video();
        const stop = () => {
          try {
            api.pauseVideo();
          } catch (e) {}
        };
        if (v && !v.paused) stop();
        else if (v) v.addEventListener('play', stop, { once: true });
        setTimeout(() => v && v.removeEventListener('play', stop), 8000);
      });
    }
    // Ayarlar kısayolu: Ctrl+,
    window.addEventListener('keydown', (e) => {
      if (e.ctrlKey && e.key === ',') {
        e.preventDefault();
        R.invoke('window_action', { action: 'settings' });
      }
    });
    console.info('[Ritim] başladı', R.version, Object.keys(R.plugins).length, 'eklenti');
  };

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start);
  else start();
}
