// Yaş doğrulaması ekranını kapatıp oynatmayı yeniden dener.
// Not: Google tarafında oturum gerektiren kısıtlamalar her zaman aşılamaz.
const R = window.__RITIM__;
if (R) {
  let obs = null;
  const check = () => {
    const err = document.querySelector('ytmusic-player-error-message-renderer, .ytmusic-player-error-message-renderer, yt-playability-error-supported-renderers');
    if (!err) return;
    const text = (err.textContent || '').toLowerCase();
    if (!/age|yaş|confirm your age|sign in to confirm/.test(text)) return;
    const btn = err.querySelector('button, tp-yt-paper-button, a.yt-simple-endpoint');
    if (btn && /confirm|onayla|i understand|anladım/i.test(btn.textContent || '')) {
      btn.click();
      return;
    }
    // Gömülü (embed) oynatıcıdan aynı kimlikle yeniden yükle
    const api = R.player.api();
    const id = api && api.getVideoData && api.getVideoData().video_id;
    if (id && !err.__ritimRetried) {
      err.__ritimRetried = true;
      try {
        api.loadVideoById({ videoId: id, startSeconds: 0 });
        R.ui.toast('Yaş doğrulaması atlanmaya çalışıldı');
      } catch (e) {}
    }
  };
  R.plugin('bypass-age-restrictions', {
    start() {
      obs = new MutationObserver(check);
      R.waitFor('ytmusic-player').then((p) => p && obs.observe(p, { childList: true, subtree: true }));
    },
    stop() {
      obs && obs.disconnect();
    },
  });
}
