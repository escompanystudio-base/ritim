// Ses eklentileri: ekolayzır, sıkıştırıcı, geçiş efekti, sessizlik atlama, üstel ses,
// hassas ses, çıkış cihazı.
const R = window.__RITIM__;
if (R) {
  const A = R.audio;

  // ---------- equalizer ----------
  {
    const BANDS = [
      ['b32', 32], ['b64', 64], ['b125', 125], ['b250', 250], ['b500', 500],
      ['b1k', 1000], ['b2k', 2000], ['b4k', 4000], ['b8k', 8000], ['b16k', 16000],
    ];
    const PRESETS = {
      flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
      bass: [7, 6, 5, 3, 1, 0, 0, 0, 0, 0],
      treble: [0, 0, 0, 0, 0, 1, 3, 5, 6, 7],
      vocal: [-2, -2, -1, 1, 3, 4, 4, 3, 1, 0],
      rock: [5, 4, 3, 1, -1, -1, 1, 3, 4, 5],
      pop: [-1, 1, 3, 4, 3, 0, -1, -1, 1, 2],
      electronic: [6, 5, 2, 0, -2, 2, 1, 2, 5, 6],
    };
    let filters = null;
    let btn = null;
    const gains = (o) => (o.preset && o.preset !== 'custom' && PRESETS[o.preset]) || BANDS.map(([k]) => +o[k] || 0);
    const apply = (o) => {
      if (!filters) return;
      const g = gains(o);
      filters.forEach((f, i) => f.gain.setTargetAtTime(g[i], f.context.currentTime, 0.05));
    };
    const build = () => {
      const ctx = A.ensure();
      if (!ctx) return false;
      filters = BANDS.map(([, freq], i) => {
        const f = ctx.createBiquadFilter();
        f.type = i === 0 ? 'lowshelf' : i === BANDS.length - 1 ? 'highshelf' : 'peaking';
        f.frequency.value = freq;
        f.Q.value = 1.1;
        return f;
      });
      for (let i = 0; i < filters.length - 1; i++) filters[i].connect(filters[i + 1]);
      A.setStage('equalizer', filters[0], filters[filters.length - 1], 20);
      return true;
    };
    R.plugin('equalizer', {
      start(o) {
        R.player.ready.then(() => {
          if (build()) apply(o);
        });
        btn = R.ui.barButton({
          id: 'eq',
          icon: 'eq',
          title: 'Ekolayzır',
          order: 5,
          onClick: (e, el) =>
            R.ui.popover(el, (pop) => {
              const cur = { ...R.opts('equalizer') };
              const sel = R.el('select', {},
                Object.keys(PRESETS).concat('custom').map((p) =>
                  R.el('option', { value: p, selected: cur.preset === p }, { flat: 'Düz', bass: 'Bas', treble: 'Tiz', vocal: 'Vokal', rock: 'Rock', pop: 'Pop', electronic: 'Elektronik', custom: 'Özel' }[p])
                ));
              const sliders = R.el('div', { style: { display: 'flex', gap: '6px', alignItems: 'flex-end', marginTop: '10px' } });
              const inputs = [];
              BANDS.forEach(([k, f], i) => {
                const val = gains(cur)[i];
                const inp = R.el('input', { type: 'range', min: -12, max: 12, step: 1, value: val,
                  style: { writingMode: 'vertical-lr', direction: 'rtl', width: '22px', height: '110px' } });
                inp.addEventListener('input', () => {
                  cur.preset = 'custom';
                  sel.value = 'custom';
                  cur[k] = +inp.value;
                  apply(cur);
                });
                inp.addEventListener('change', () => {
                  const vals = { preset: 'custom' };
                  BANDS.forEach(([kk], j) => (vals[kk] = +inputs[j].value));
                  R.ui.saveOpt('equalizer', vals);
                });
                inputs.push(inp);
                sliders.append(R.el('div', { style: { display: 'flex', flexDirection: 'column', alignItems: 'center', fontSize: '10px', gap: '4px' } },
                  inp, f >= 1000 ? f / 1000 + 'k' : String(f)));
              });
              sel.addEventListener('change', () => {
                cur.preset = sel.value;
                const g = gains(cur);
                inputs.forEach((inp, i) => (inp.value = g[i]));
                apply(cur);
                R.ui.saveOpt('equalizer', { preset: sel.value });
              });
              pop.append(R.el('h4', {}, 'Ekolayzır'), R.el('label', {}, 'Hazır ayar', sel), sliders);
            }),
        });
      },
      update(o) {
        apply(o);
      },
      stop() {
        A.removeStage('equalizer');
        filters = null;
        btn && btn.remove();
      },
    });
  }

  // ---------- audio-compressor ----------
  {
    let comp = null;
    const apply = (o) => {
      if (!comp) return;
      comp.threshold.value = +o.threshold;
      comp.ratio.value = +o.ratio;
      comp.knee.value = +o.knee;
      comp.attack.value = +o.attack;
      comp.release.value = +o.release;
    };
    R.plugin('audio-compressor', {
      start(o) {
        R.player.ready.then(() => {
          const ctx = A.ensure();
          if (!ctx) return;
          comp = ctx.createDynamicsCompressor();
          apply(o);
          A.setStage('compressor', comp, comp, 10);
        });
      },
      update: apply,
      stop() {
        A.removeStage('compressor');
        comp = null;
      },
    });
  }

  // ---------- crossfade ----------
  // Gerçek mod (Pear'daki gibi): çalan şarkının ses akışı Rust'tan (yt-dlp) alınır ve sessiz bir
  // "gölge" ses öğesinde videoyla senkron çalınır. Şarkı biterken ana çıkış susturulup sonraki
  // şarkıya geçilir; gölge, biten şarkının kalanını çalarken yavaşça kısılır, yeni şarkı açılır.
  {
    let gain = null;
    let shadow = null;
    let shadowFor = '';
    let timer = null;
    let fadeTimer = null;
    let offs = [];
    let transitioning = false;
    const o = () => R.opts('crossfade');
    const curve = (t) => (o().curve === 'linear' ? t : t * t);
    const kill = (a) => {
      if (!a) return;
      try {
        a.pause();
        a.removeAttribute('src');
        a.load();
      } catch (e) {}
    };
    const killShadow = () => {
      kill(shadow);
      shadow = null;
      shadowFor = '';
    };
    let gen = 0;
    const prepare = async (s, attempt = 0) => {
      if (o().mode === 'fade' || !s || !s.videoId) return killShadow();
      const id = s.videoId;
      // Aynı şarkı için sağlam bir gölge varsa yeniden kurma (şarkı adı gecikmeli gelince iki kez tetiklenir).
      if (shadow && shadowFor === id && !shadow.error && attempt === 0) return;
      const my = ++gen;
      killShadow();
      try {
        const url = await R.invoke('audio_url', { videoId: id });
        if (my !== gen || !R.player.state || R.player.state.videoId !== id || transitioning) return;
        const a = new Audio();
        a.preload = 'auto';
        a.volume = 0;
        a.src = url;
        shadow = a;
        shadowFor = id;
        R.crossfadeShadow = a; // test ve hata ayıklama için
        const v = R.player.video();
        a.addEventListener('loadedmetadata', () => {
          if (v) a.currentTime = v.currentTime;
          if (v && !v.paused) a.play().catch(() => {});
        }, { once: true });
        a.addEventListener('error', () => {
          // Geçici yükleme hatası: birkaç kez yeniden dene
          if (shadow === a && attempt < 3) setTimeout(() => shadow === a && prepare(R.player.state, attempt + 1), 1500);
        }, { once: true });
      } catch (e) {
        console.debug('[Ritim] crossfade akışı alınamadı', e);
      }
    };
    const sync = () => {
      const v = R.player.video();
      if (!shadow || !v || transitioning || shadow.readyState < 1) return;
      if (v.paused && !shadow.paused) shadow.pause();
      if (!v.paused && shadow.paused) shadow.play().catch(() => {});
      if (Math.abs(shadow.currentTime - v.currentTime) > 0.35) shadow.currentTime = v.currentTime;
    };
    const tick = () => {
      const v = R.player.video();
      if (!v || !gain || R.player.isAd()) return;
      sync();
      const fo = +o().fadeOut || 5;
      const left = v.duration - v.currentTime;
      if (transitioning || !isFinite(left) || v.duration < fo * 3 || v.paused) return;
      if (R.player.repeatMode() === 'ONE' || left > fo) return;
      const cur = (R.player.state || {}).videoId;
      if (shadow && shadowFor === cur && shadow.readyState >= 3) {
        transitioning = true;
        const s = shadow;
        shadow = null;
        shadowFor = '';
        const exp = R.enabled('exponential-volume') ? v.volume * v.volume : 1;
        const vol = v.muted ? 0 : Math.min(1, v.volume * exp);
        s.currentTime = v.currentTime;
        s.volume = vol;
        if (s.paused) s.play().catch(() => {});
        const t0 = performance.now();
        const dur = Math.max(500, left * 1000);
        clearInterval(fadeTimer);
        fadeTimer = setInterval(() => {
          const t = Math.min(1, (performance.now() - t0) / dur);
          s.volume = Math.max(0, vol * curve(1 - t));
          if (t >= 1) {
            clearInterval(fadeTimer);
            kill(s);
          }
        }, 50);
        R.emit('crossfade', { from: cur });
        gain.gain.cancelScheduledValues(gain.context.currentTime);
        gain.gain.setValueAtTime(0, gain.context.currentTime);
        R.commands.next();
        setTimeout(() => (transitioning = false), 4000);
      } else {
        gain.gain.value = Math.max(0, curve(left / fo));
      }
    };
    const fadeIn = (s) => {
      if (gain) {
        const ctx = gain.context;
        const fi = +o().fadeIn;
        gain.gain.cancelScheduledValues(ctx.currentTime);
        if (fi > 0) {
          gain.gain.setValueAtTime(0.0001, ctx.currentTime);
          gain.gain[o().curve === 'linear' ? 'linearRampToValueAtTime' : 'exponentialRampToValueAtTime'](1, ctx.currentTime + fi);
        } else gain.gain.setValueAtTime(1, ctx.currentTime);
      }
      prepare(s);
    };
    R.plugin('crossfade', {
      start() {
        R.player.ready.then(() => {
          const ctx = A.ensure();
          if (!ctx) return;
          gain = ctx.createGain();
          A.setStage('crossfade', gain, gain, 90);
          timer = setInterval(tick, 100);
          prepare(R.player.state);
        });
        offs = [R.on('track', fadeIn), R.on('state', (e) => (e.change === 'seek' || e.change === 'playpause') && sync())];
      },
      update() {
        prepare(R.player.state);
      },
      stop() {
        clearInterval(timer);
        clearInterval(fadeTimer);
        offs.forEach((f) => f());
        killShadow();
        A.removeStage('crossfade');
        gain = null;
      },
    });
  }

  // ---------- skip-silences ----------
  {
    let timer = null;
    let silentSince = 0;
    let buf = null;
    R.plugin('skip-silences', {
      start() {
        R.player.ready.then(() => {
          const an = A.analyser();
          if (!an) return;
          buf = new Float32Array(an.fftSize);
          timer = setInterval(() => {
            const v = R.player.video();
            if (!v || v.paused || R.player.isAd() || !isFinite(v.duration)) return (silentSince = 0);
            const o = R.opts('skip-silences');
            if (o.onlySkipBeginning && v.currentTime > 15) return (silentSince = 0);
            an.getFloatTimeDomainData(buf);
            let sum = 0;
            for (let i = 0; i < buf.length; i++) sum += buf[i] * buf[i];
            // Ses seviyesinden bağımsız ölçüm: çıkıştaki sinyali öğenin ses düzeyine böl.
            const vol = R.enabled('exponential-volume') ? Math.pow(v.volume, 3) : v.volume;
            const level = v.muted ? 0 : Math.max(vol, 0.002);
            if (level === 0) return (silentSince = 0);
            const rms = Math.sqrt(sum / buf.length) / level;
            const now = performance.now();
            // Geçiş efekti şarkı sonunda sesi kısarken bunu sessizlik sanma.
            const fading = R.enabled('crossfade') && v.duration - v.currentTime < (+R.opts('crossfade').fadeOut || 5) + 1;
            if (rms < 0.0015 && v.currentTime > 0.3 && !fading) {
              if (!silentSince) silentSince = now;
              const min = (+o.minSilence || 1.5) * 1000;
              if (now - silentSince > min && v.duration - v.currentTime > 2) {
                // sessizliğin sonunu yakalamak için küçük adımlarla ilerle
                v.currentTime = Math.min(v.duration - 0.5, v.currentTime + 1);
              }
            } else silentSince = 0;
          }, 100);
        });
      },
      stop() {
        clearInterval(timer);
      },
    });
  }

  // ---------- exponential-volume ----------
  // Öğenin ses özelliğine dokunmak YouTube'un kendi ses mantığıyla çakışıyor. Bunun yerine
  // zincire bir kazanç düğümü ekleyip toplam sesi v^3 yapıyoruz: öğe v, düğüm v^2.
  {
    const EXP = 3;
    let gain = null;
    let vid = null;
    const sync = () => {
      if (!gain || !vid) return;
      const v = vid.muted ? 0 : vid.volume;
      gain.gain.setTargetAtTime(Math.pow(v, EXP - 1), gain.context.currentTime, 0.02);
    };
    R.plugin('exponential-volume', {
      start() {
        R.player.ready.then(() => {
          const ctx = A.ensure();
          vid = R.player.video();
          if (!ctx || !vid) return;
          gain = ctx.createGain();
          A.setStage('exp-volume', gain, gain, 80);
          vid.addEventListener('volumechange', sync);
          sync();
        });
      },
      stop() {
        if (vid) vid.removeEventListener('volumechange', sync);
        A.removeStage('exp-volume');
        gain = null;
      },
    });
  }

  // ---------- precise-volume ----------
  {
    let hud = null;
    let hudTimer = null;
    let wheel = null;
    let keys = null;
    const showHud = (vol) => {
      if (!R.opts('precise-volume').showHud) return;
      if (!hud || !hud.isConnected) {
        hud = R.el('div', { style: { position: 'fixed', top: '80px', left: '50%', transform: 'translateX(-50%)', zIndex: 99999,
          background: 'rgba(0,0,0,.75)', color: '#fff', padding: '10px 18px', borderRadius: '10px', font: '600 15px Roboto, sans-serif',
          pointerEvents: 'none', transition: 'opacity .3s' } });
        document.body.appendChild(hud);
      }
      hud.textContent = `🔊 ${Math.round(vol)}%`;
      hud.style.opacity = '1';
      clearTimeout(hudTimer);
      hudTimer = setTimeout(() => hud && (hud.style.opacity = '0'), 900);
    };
    const step = (dir) => {
      const api = R.player.api();
      if (!api) return;
      const s = +R.opts('precise-volume').steps || 2;
      const vol = R.player.setVolume(api.getVolume() + dir * s);
      showHud(vol);
    };
    R.plugin('precise-volume', {
      start() {
        wheel = (e) => {
          const bar = e.target.closest && e.target.closest('ytmusic-player-bar, ytmusic-miniplayer, #volume-slider, ytmusic-player');
          if (!bar) return;
          e.preventDefault();
          step(e.deltaY < 0 ? 1 : -1);
        };
        keys = (e) => {
          if (!R.opts('precise-volume').arrowsShortcut) return;
          const t = e.target;
          if (t && (t.isContentEditable || /INPUT|TEXTAREA|SELECT/.test(t.tagName))) return;
          if (e.key === 'ArrowUp' && !e.ctrlKey && !e.altKey) {
            e.preventDefault();
            step(1);
          } else if (e.key === 'ArrowDown' && !e.ctrlKey && !e.altKey) {
            e.preventDefault();
            step(-1);
          }
        };
        window.addEventListener('wheel', wheel, { passive: false, capture: true });
        window.addEventListener('keydown', keys, true);
        R.css('precise-volume', 'ytmusic-player-bar #volume-slider { --paper-slider-knob-color: #fff; }');
      },
      stop() {
        window.removeEventListener('wheel', wheel, { capture: true });
        window.removeEventListener('keydown', keys, true);
        R.css('precise-volume', '');
      },
    });
  }

  // ---------- custom-output-device ----------
  {
    let btn = null;
    const pick = async (label) => {
      try {
        const devs = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audiooutput');
        const d = label ? devs.find((x) => x.label === label) : null;
        await A.setSink(d ? d.deviceId : '');
        return true;
      } catch (e) {
        R.ui.toast(R.tf('Ses cihazı değiştirilemedi: {e}', { e: e.message }));
        return false;
      }
    };
    R.plugin('custom-output-device', {
      start(o) {
        R.player.ready.then(() => o.deviceLabel && pick(o.deviceLabel));
        btn = R.ui.barButton({
          id: 'output',
          menu: true,
          icon: 'speaker',
          title: 'Ses çıkış cihazı',
          order: 40,
          onClick: async (e, el) => {
            let devs = [];
            try {
              devs = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audiooutput');
              if (devs.length && !devs[0].label) {
                // Etiketler için izin
                const s = await navigator.mediaDevices.getUserMedia({ audio: true }).catch(() => null);
                if (s) s.getTracks().forEach((t) => t.stop());
                devs = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'audiooutput');
              }
            } catch (err) {}
            R.ui.popover(el, (pop) => {
              const cur = R.opts('custom-output-device').deviceLabel || '';
              pop.append(R.el('h4', {}, 'Ses çıkış cihazı'));
              const all = [{ label: '', name: 'Varsayılan cihaz' }].concat(devs.filter((d) => d.deviceId !== 'default').map((d) => ({ label: d.label, name: d.label || 'Bilinmeyen cihaz' })));
              for (const d of all) {
                pop.append(R.el('button', { class: 'ritim-act', style: { display: 'block', width: '100%', margin: '4px 0', textAlign: 'left', outline: d.label === cur ? '2px solid #ff4e45' : '' },
                  onclick: async () => { if (await pick(d.label)) { R.ui.saveOpt('custom-output-device', { deviceLabel: d.label }); R.ui.toast(R.tf('Çıkış: {name}', { name: R.t(d.name) })); } } }, d.name));
              }
            });
          },
        });
      },
      update(o) {
        pick(o.deviceLabel);
      },
      stop() {
        btn && btn.remove();
        A.setSink('').catch(() => {});
      },
    });
  }
}
