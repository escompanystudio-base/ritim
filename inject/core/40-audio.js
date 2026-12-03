// Ortak ses zinciri: video -> [eklenti düğümleri] -> çıkış.
// createMediaElementSource bir öğe için yalnızca bir kez çağrılabildiğinden tüm ses eklentileri
// (ekolayzır, sıkıştırıcı, geçiş efekti, görselleştirici, sessizlik atlama) bu zinciri paylaşır.

const R = window.__RITIM__;
if (R) {
  const A = (R.audio = {});
  let ctx = null;
  let source = null;
  let output = null; // son kazanç (geçiş efekti burayı kullanır)
  let analyser = null;
  const stages = new Map(); // ad -> { input, output, order }

  const rebuild = () => {
    if (!source) return;
    try {
      source.disconnect();
    } catch (e) {}
    for (const s of stages.values()) {
      try {
        s.output.disconnect();
      } catch (e) {}
    }
    let node = source;
    const sorted = [...stages.values()].sort((a, b) => a.order - b.order);
    for (const s of sorted) {
      node.connect(s.input);
      node = s.output;
    }
    node.connect(output);
  };

  A.ensure = () => {
    const v = R.player.video();
    if (!v) return null;
    if (ctx && source && source.mediaElement === v) {
      if (ctx.state === 'suspended') ctx.resume().catch(() => {});
      return ctx;
    }
    if (!ctx) {
      ctx = new AudioContext({ latencyHint: 'playback' });
      output = ctx.createGain();
      analyser = ctx.createAnalyser();
      analyser.fftSize = 2048;
      analyser.smoothingTimeConstant = 0.8;
      output.connect(ctx.destination);
      output.connect(analyser);
      R.emit('audio-context', ctx);
    }
    source = ctx.createMediaElementSource(v);
    rebuild();
    if (ctx.state === 'suspended') ctx.resume().catch(() => {});
    v.addEventListener('play', () => ctx.state === 'suspended' && ctx.resume());
    return ctx;
  };

  A.ctx = () => ctx || A.ensure();
  A.output = () => (A.ensure(), output);
  A.analyser = () => (A.ensure(), analyser);

  /** Zincire bir aşama ekler (veya değiştirir). */
  A.setStage = (name, input, out, order = 50) => {
    if (!A.ensure()) return false;
    stages.set(name, { input, output: out || input, order });
    rebuild();
    return true;
  };
  A.removeStage = (name) => {
    if (!stages.has(name)) return;
    const s = stages.get(name);
    stages.delete(name);
    try {
      s.output.disconnect();
    } catch (e) {}
    rebuild();
  };

  /** Ses çıkış cihazını değiştir (WebAudio zinciri varsa bağlam üzerinden). */
  A.setSink = async (deviceId) => {
    const v = R.player.video();
    if (ctx && ctx.setSinkId) await ctx.setSinkId(deviceId || '');
    else if (v && v.setSinkId) await v.setSinkId(deviceId || '');
  };
}
