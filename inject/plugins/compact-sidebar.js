// Kenar çubuğunu her zaman dar (mini) modda tut.
const R = window.__RITIM__;
if (R) {
  let timer = null;
  const apply = () => {
    const app = document.querySelector('ytmusic-app-layout');
    const guideOpen = app && app.hasAttribute('guide-persistent-and-visible');
    if (guideOpen) {
      const btn = document.querySelector('ytmusic-nav-bar #guide-button, #guide-button');
      if (btn) btn.click();
    }
  };
  R.plugin('compact-sidebar', {
    start() {
      R.waitFor('ytmusic-app-layout').then(apply);
      timer = setInterval(apply, 2500);
    },
    stop() {
      clearInterval(timer);
    },
  });
}
