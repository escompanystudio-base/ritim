// Sadece CSS ile çalışan küçük eklentiler.
const R = window.__RITIM__;
if (R) {
  const cssPlugin = (id, css) =>
    R.plugin(id, {
      start: () => R.css(id, typeof css === 'function' ? css(R.opts(id)) : css),
      update: () => R.css(id, typeof css === 'function' ? css(R.opts(id)) : css),
      stop: () => R.css(id, ''),
    });

  cssPlugin(
    'no-google-login',
    `ytmusic-guide-signin-promo-renderer, a[href*="accounts.google.com/ServiceLogin"],
     ytmusic-nav-bar .sign-in-link, tp-yt-paper-button.sign-in-link, ytmusic-guide-section-renderer:has(ytmusic-guide-signin-promo-renderer),
     yt-button-renderer.sign-in-link { display: none !important; }`
  );

  cssPlugin(
    'blur-nav-bar',
    `#nav-bar-background, ytmusic-nav-bar #nav-bar-background { background: rgba(3,3,3,.45) !important;
       backdrop-filter: blur(18px) saturate(1.4) !important; -webkit-backdrop-filter: blur(18px) saturate(1.4) !important; opacity: 1 !important; }
     #nav-bar-divider { display: none !important; }`
  );

  cssPlugin(
    'performance-improvement',
    (o) => `
    ${o.reduceAnimations !== false ? `*, *::before, *::after { animation-duration: .01ms !important; transition-duration: .05s !important; }
      ytmusic-carousel-shelf-renderer #items { scroll-behavior: auto !important; }` : ''}
    ${o.lazyThumbs !== false ? `ytmusic-shelf-renderer, ytmusic-carousel-shelf-renderer, ytmusic-grid-renderer,
      ytmusic-responsive-list-item-renderer, ytmusic-two-row-item-renderer { content-visibility: auto; contain-intrinsic-size: auto 240px; }` : ''}
    `
  );
}
