// Görsel eklentiler: görselleştirici, albüm rengi teması, ambiyans modu, saat, saydam pencere (CSS).
const R = window.__RITIM__;
if (R) {
  // Kapaktan baskın rengi çıkar (sayfa içinden, CORS'suz <img> ile)
  const colorCache = new Map();
  R.dominantColor = (url) =>
    new Promise((resolve) => {
      if (!url) return resolve(null);
      if (colorCache.has(url)) return resolve(colorCache.get(url));
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => {
        try {
          const c = document.createElement('canvas');
          c.width = c.height = 32;
          const g = c.getContext('2d', { willReadFrequently: true });
          g.drawImage(img, 0, 0, 32, 32);
          const d = g.getImageData(0, 0, 32, 32).data;
          // doygunluğu yüksek pikselleri tercih eden basit ağırlıklı ortalama
          let r = 0, gg = 0, b = 0, w = 0;
          for (let i = 0; i < d.length; i += 4) {
            const R1 = d[i], G1 = d[i + 1], B1 = d[i + 2];
            const max = Math.max(R1, G1, B1), min = Math.min(R1, G1, B1);
            const sat = max ? (max - min) / max : 0;
            const lum = (max + min) / 510;
            const wt = 0.05 + sat * sat * (lum > 0.1 && lum < 0.92 ? 1 : 0.1);
            r += R1 * wt; gg += G1 * wt; b += B1 * wt; w += wt;
          }
          const col = [Math.round(r / w), Math.round(gg / w), Math.round(b / w)];
          colorCache.set(url, col);
          resolve(col);
        } catch (e) {
          resolve(null);
        }
      };
      img.onerror = () => resolve(null);
      img.src = url;
    });

  // ---------- visualizer ----------
  {
    let canvas = null;
    let raf = 0;
    let color = [255, 78, 69];
    let offTrack = null;
    const draw = () => {
      raf = requestAnimationFrame(draw);
      const an = R.audio.analyser();
      if (!an || !canvas || !canvas.isConnected) return;
      const host = canvas.parentElement;
      const w = (canvas.width = host.clientWidth);
      const h = (canvas.height = host.clientHeight);
      const g = canvas.getContext('2d');
      g.clearRect(0, 0, w, h);
      const o = R.opts('visualizer');
      const col = o.color ? o.color : `rgb(${color.join(',')})`;
      g.fillStyle = col;
      g.strokeStyle = col;
      if (o.style === 'wave') {
        const data = new Uint8Array(an.fftSize);
        an.getByteTimeDomainData(data);
        g.lineWidth = 3;
        g.beginPath();
        for (let i = 0; i < data.length; i++) {
          const x = (i / data.length) * w;
          const y = (data[i] / 255) * h;
          i ? g.lineTo(x, y) : g.moveTo(x, y);
        }
        g.stroke();
      } else {
        const data = new Uint8Array(an.frequencyBinCount);
        an.getByteFrequencyData(data);
        const n = 64;
        if (o.style === 'circle') {
          const cx = w / 2, cy = h / 2, rad = Math.min(w, h) * 0.28;
          g.lineWidth = 4;
          for (let i = 0; i < n; i++) {
            const v = data[Math.floor((i / n) * data.length * 0.7)] / 255;
            const a = (i / n) * Math.PI * 2;
            g.beginPath();
            g.moveTo(cx + Math.cos(a) * rad, cy + Math.sin(a) * rad);
            g.lineTo(cx + Math.cos(a) * (rad + v * rad), cy + Math.sin(a) * (rad + v * rad));
            g.stroke();
          }
        } else {
          const bw = w / n;
          for (let i = 0; i < n; i++) {
            const v = data[Math.floor((i / n) * data.length * 0.7)] / 255;
            const bh = v * h * 0.9;
            g.globalAlpha = 0.85;
            g.fillRect(i * bw + 1, h - bh, bw - 2, bh);
          }
          g.globalAlpha = 1;
        }
      }
    };
    const mount = async () => {
      const host = await R.waitFor('ytmusic-player #song-media-window, ytmusic-player #player');
      if (!host) return;
      if (!canvas) {
        canvas = R.el('canvas', { class: 'ritim-visualizer', style: { position: 'absolute', inset: '0', width: '100%', height: '100%', pointerEvents: 'none', zIndex: 5, mixBlendMode: 'screen' } });
      }
      if (getComputedStyle(host).position === 'static') host.style.position = 'relative';
      host.appendChild(canvas);
    };
    R.plugin('visualizer', {
      start() {
        R.player.ready.then(async () => {
          R.audio.ensure();
          await mount();
          cancelAnimationFrame(raf);
          draw();
        });
        offTrack = R.on('track', async (s) => {
          const c = await R.dominantColor(s && s.imageUrl);
          if (c) color = c;
          if (canvas && !canvas.isConnected) mount();
        });
      },
      stop() {
        cancelAnimationFrame(raf);
        canvas && canvas.remove();
        offTrack && offTrack();
      },
    });
  }

  // ---------- album-color-theme ----------
  {
    let off = null;
    const apply = async (s) => {
      const c = await R.dominantColor((s && s.imageUrl) || (R.player.state && R.player.state.imageUrl));
      if (!c) return;
      const k = +R.opts('album-color-theme').intensity || 0.6;
      const mix = (f) => c.map((x) => Math.round(x * f));
      const dark = mix(0.18 * k + 0.05);
      const mid = mix(0.32 * k + 0.08);
      const bright = c;
      R.css(
        'album-color-theme',
        `:root, ytmusic-app {
          --ritim-accent: rgb(${bright.join(',')});
          --ytmusic-general-background-c: rgb(${dark.join(',')}) !important;
          --ytmusic-general-background-a: rgb(${dark.join(',')}) !important;
          --ytmusic-brand-background-solid: rgb(${mid.join(',')}) !important;
          --ytmusic-player-bar-background: rgb(${mid.join(',')}) !important;
          --yt-spec-brand-background-solid: rgb(${mid.join(',')}) !important;
        }
        body, ytmusic-app-layout, #layout { background: linear-gradient(180deg, rgb(${mid.join(',')}) 0%, rgb(${dark.join(',')}) 55%) !important; transition: background .8s; }
        ytmusic-player-bar, ytmusic-miniplayer { background: rgb(${mid.join(',')}) !important; transition: background .8s; }
        #nav-bar-background, ytmusic-app-layout > [slot="guide"], #guide-wrapper, #mini-guide-background { background: rgba(${dark.join(',')}, .92) !important; }
        #progress-bar { --paper-slider-active-color: rgb(${bright.join(',')}) !important; --paper-slider-knob-color: rgb(${bright.join(',')}) !important; }
        ytmusic-player-page { background: transparent !important; }`
      );
      R.emit('album-color', c);
    };
    R.plugin('album-color-theme', {
      start() {
        off = R.on('track', apply);
        R.player.ready.then(() => apply());
      },
      update() {
        apply();
      },
      stop() {
        off && off();
        R.css('album-color-theme', '');
      },
    });
  }

  // ---------- ambient-mode ----------
  {
    let canvas = null;
    let timer = null;
    let off = null;
    const img = new Image();
    img.crossOrigin = 'anonymous';
    const paint = () => {
      if (!canvas) return;
      const o = R.opts('ambient-mode');
      const g = canvas.getContext('2d');
      const v = R.player.video();
      const hasVideo = v && v.videoWidth > 0 && getComputedStyle(v).display !== 'none' && v.offsetWidth > 0;
      try {
        if (hasVideo) g.drawImage(v, 0, 0, canvas.width, canvas.height);
        else if (img.complete && img.naturalWidth) g.drawImage(img, 0, 0, canvas.width, canvas.height);
      } catch (e) {}
      canvas.style.filter = `blur(${+o.blur || 100}px) saturate(1.3)`;
      canvas.style.opacity = String(+o.opacity || 0.6);
      const sz = (+o.size || 100) / 100;
      canvas.style.transform = `translate(-50%,-50%) scale(${sz * 1.15})`;
    };
    const mount = async () => {
      const host = await R.waitFor('ytmusic-player-page #main-panel, ytmusic-player-page');
      if (!host) return;
      if (!canvas) {
        canvas = R.el('canvas', { width: 64, height: 36, class: 'ritim-ambient',
          style: { position: 'absolute', left: '50%', top: '50%', width: '100%', height: '100%', pointerEvents: 'none', zIndex: 0, transition: 'opacity .6s' } });
      }
      if (getComputedStyle(host).position === 'static') host.style.position = 'relative';
      host.insertBefore(canvas, host.firstChild);
      R.css('ambient-mode', `ytmusic-player-page #main-panel > *:not(.ritim-ambient) { position: relative; z-index: 1; }
        ${R.opts('ambient-mode').fullscreen ? '' : ':fullscreen .ritim-ambient { display: none; }'}`);
    };
    R.plugin('ambient-mode', {
      start() {
        R.player.ready.then(mount);
        timer = setInterval(() => {
          if (canvas && !canvas.isConnected) mount();
          paint();
        }, 120);
        off = R.on('track', (s) => {
          if (s && s.imageUrl) img.src = s.imageUrl;
        });
      },
      update() {
        paint();
      },
      stop() {
        clearInterval(timer);
        off && off();
        canvas && canvas.remove();
        R.css('ambient-mode', '');
      },
    });
  }

  // ---------- clock ----------
  {
    let el = null;
    let timer = null;
    const render = () => {
      if (!el) return;
      const o = R.opts('clock');
      el.textContent = new Date().toLocaleTimeString('tr-TR', {
        hour: '2-digit', minute: '2-digit', second: o.seconds ? '2-digit' : undefined, hour12: !!o.hour12,
      });
      if (!el.isConnected) mount();
    };
    const mount = async () => {
      const right = await R.waitFor('ytmusic-nav-bar .right-content, ytmusic-nav-bar #right-content');
      if (right && el) right.insertBefore(el, right.firstChild);
    };
    R.plugin('clock', {
      start() {
        el = R.el('div', { class: 'ritim-clock', style: { font: '500 16px "YouTube Sans", Roboto, sans-serif', color: 'var(--ytmusic-text-primary, #fff)', margin: '0 16px', whiteSpace: 'nowrap', fontVariantNumeric: 'tabular-nums' } });
        mount();
        render();
        timer = setInterval(render, 1000);
      },
      update: render,
      stop() {
        clearInterval(timer);
        el && el.remove();
        el = null;
      },
    });
  }

  // ---------- transparent-player (sayfa tarafı; pencere efekti Rust'ta) ----------
  R.plugin('transparent-player', {
    start(o) {
      const a = Math.max(0, Math.min(1, +o.opacity));
      R.css(
        'transparent-player',
        `html, body, ytmusic-app, ytmusic-app-layout, #layout, ytmusic-browse-response, ytmusic-search-page, ytmusic-player-page,
         ytmusic-tabbed-search-results-renderer, #content, .background-gradient { background: transparent !important; }
         html { background: rgba(0,0,0,${a * 0.6}) !important; }
         #nav-bar-background, ytmusic-player-bar, #guide-wrapper, #mini-guide-background, ytmusic-app-layout > [slot=guide] {
           background: rgba(16,16,16,${a}) !important; }
         :root { --ytmusic-general-background-c: transparent !important; --ytmusic-general-background-a: transparent !important; }`
      );
    },
    stop() {
      R.css('transparent-player', '');
    },
  });
}
