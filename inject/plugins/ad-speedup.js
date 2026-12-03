// Engelleyiciden sızan reklamı sessize alıp 16x hızla geçir, atlanabiliyorsa atla.
const R = window.__RITIM__;
if (R) {
  let timer = null;
  let wasMuted = null;
  const tick = () => {
    const v = R.player.video();
    if (!v) return;
    if (R.player.isAd()) {
      const skip = document.querySelector('.ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button');
      if (skip) skip.click();
      if (wasMuted === null) wasMuted = v.muted;
      v.muted = true;
      v.playbackRate = 16;
      if (isFinite(v.duration) && v.duration > 0 && v.currentTime < v.duration - 0.3) {
        try {
          v.currentTime = v.duration - 0.1;
        } catch (e) {}
      }
    } else if (wasMuted !== null) {
      v.muted = wasMuted;
      wasMuted = null;
      if (v.playbackRate === 16) v.playbackRate = 1;
      R.emit('ad-finished');
    }
  };
  R.plugin('ad-speedup', {
    start() {
      timer = setInterval(tick, 300);
    },
    stop() {
      clearInterval(timer);
    },
  });
}
