// Birlikte dinle ("music-together"): internet modu (oda kodu + WebRTC) ve yerel ağ modu (Rust).
// İnternet modunda sinyalleşme için herkese açık PeerJS sunucusu kullanılır; müzik verisi
// aktarılmaz, yalnızca "şu şarkı, şu saniye, çalıyor/duruyor" bilgisi gönderilir.
const R = window.__RITIM__;
if (R) {
  const SIGNAL = 'wss://0.peerjs.com/peerjs?key=peerjs';
  const ICE = [
    { urls: 'stun:stun.l.google.com:19302' },
    { urls: 'stun:global.stun.twilio.com:3478' },
    // PeerJS'in herkese açık TURN sunucuları (sıkı NAT arkasındaki kullanıcılar için)
    { urls: ['turn:eu-0.turn.peerjs.com:3478', 'turn:us-0.turn.peerjs.com:3478'], username: 'peerjs', credential: 'peerjsp' },
  ];
  const rand = (n, chars = 'abcdefghjkmnpqrstuvwxyz23456789') =>
    Array.from(crypto.getRandomValues(new Uint8Array(n)), (b) => chars[b % chars.length]).join('');
  const roomPeer = (code) => 'ritim-room-' + String(code).toLowerCase().replace(/[^a-z0-9]/g, '');

  const T = (R.together = { status: 'Kapalı', peers: [], connected: false, code: '' });
  let ws = null;
  let hb = null;
  let retry = null;
  let peers = new Map(); // peerId -> { pc, dc, name }
  let offs = [];
  let btn = null;
  let current = '';

  const setStatus = (s) => {
    T.status = s;
    R.emit('together-status', T);
  };

  // ---------- sinyal ----------
  const signal = (id, onMsg) => {
    const sock = new WebSocket(`${SIGNAL}&id=${encodeURIComponent(id)}&token=${rand(12)}&version=1.5.4`);
    sock.onmessage = (m) => {
      try {
        onMsg(JSON.parse(m.data));
      } catch (e) {}
    };
    clearInterval(hb);
    hb = setInterval(() => sock.readyState === 1 && sock.send(JSON.stringify({ type: 'HEARTBEAT' })), 5000);
    return sock;
  };
  const sendSig = (type, dst, payload) => ws && ws.readyState === 1 && ws.send(JSON.stringify({ type, dst, payload }));

  // PeerJS sunucusu mesaj şemasını denetler: sdp nesne olmalı, her mesajda type + connectionId bulunmalı.
  const wirePc = (peerId, cid) => {
    const pc = new RTCPeerConnection({ iceServers: ICE });
    pc.onicecandidate = (e) => e.candidate && sendSig('CANDIDATE', peerId, { candidate: e.candidate.toJSON(), type: 'data', connectionId: cid });
    pc.onconnectionstatechange = () => {
      if (['failed', 'closed', 'disconnected'].includes(pc.connectionState)) dropPeer(peerId);
    };
    return pc;
  };
  const dropPeer = (peerId) => {
    const p = peers.get(peerId);
    if (!p) return;
    peers.delete(peerId);
    try {
      p.pc.close();
    } catch (e) {}
    T.peers = [...peers.values()].map((x) => x.name).filter(Boolean);
    T.connected = peers.size > 0;
    if (R.opts('music-together').role === 'guest') {
      setStatus('Bağlantı koptu, yeniden deneniyor…');
      scheduleRetry();
    } else setStatus(`Oda açık · ${T.peers.length} dinleyici`);
  };

  // ---------- oda sahibi ----------
  const syncMsg = () => {
    const s = R.player.state || R.player.collect();
    return JSON.stringify({ type: 'sync', videoId: s.videoId, playlistId: s.playlistId, elapsed: s.elapsed, paused: s.isPaused, title: s.title, artist: s.artist, at: Date.now() });
  };
  const broadcast = (msg) => {
    for (const p of peers.values()) if (p.dc && p.dc.readyState === 'open') p.dc.send(msg);
  };
  const onHostData = (peerId, m) => {
    const p = peers.get(peerId);
    if (m.type === 'hello') {
      p.name = String(m.name || 'Misafir').slice(0, 32);
      T.peers = [...peers.values()].map((x) => x.name).filter(Boolean);
      T.connected = true;
      setStatus(`Oda açık · ${T.peers.length} dinleyici`);
      R.ui.toast(R.tf('{name} odaya katıldı', { name: p.name }));
    } else if (m.type === 'suggest' && /^[\w-]{11}$/.test(m.videoId || '')) {
      R.ui.toast(R.tf('{name} sıraya ekledi: {title}', { name: p.name || 'Misafir', title: m.title || m.videoId }));
      R.requests.addToQueue({ videoId: m.videoId, insertPosition: 'INSERT_AT_END' }).catch(() => {});
    }
  };
  const startHost = (code) => {
    const me = roomPeer(code);
    setStatus('Oda açılıyor…');
    ws = signal(me, async (msg) => {
      if (msg.type === 'OPEN') {
        T.code = code;
        setStatus(`Oda açık · kod: ${code.toUpperCase()}`);
        R.ui.toast(R.tf('Birlikte dinle odası açıldı. Kod: {code}', { code: code.toUpperCase() }), 5000);
      } else if (msg.type === 'ID-TAKEN') {
        setStatus('Bu oda kodu kullanımda; ayarlardan kodu silip yeni kod oluştur.');
      } else if (msg.type === 'OFFER') {
        const peerId = msg.src;
        const cid = msg.payload.connectionId;
        const pc = wirePc(peerId, cid);
        peers.set(peerId, { pc, dc: null, name: '' });
        pc.ondatachannel = (e) => {
          const dc = e.channel;
          peers.get(peerId).dc = dc;
          dc.onopen = () => dc.send(syncMsg());
          dc.onmessage = (ev) => {
            try {
              onHostData(peerId, JSON.parse(ev.data));
            } catch (er) {}
          };
        };
        await pc.setRemoteDescription(msg.payload.sdp);
        const ans = await pc.createAnswer();
        await pc.setLocalDescription(ans);
        sendSig('ANSWER', peerId, { sdp: { type: 'answer', sdp: ans.sdp }, type: 'data', connectionId: cid });
      } else if (msg.type === 'CANDIDATE') {
        const p = peers.get(msg.src);
        if (p) p.pc.addIceCandidate(msg.payload.candidate).catch(() => {});
      } else if (msg.type === 'LEAVE' || msg.type === 'EXPIRE') {
        dropPeer(msg.src);
      }
    });
    ws.onclose = () => current && scheduleRetry();
    let lastBeat = 0;
    offs.push(
      R.on('state', (e) => {
        const beat = Date.now() - lastBeat > 5000;
        if (e.change === 'track' || e.change === 'playpause' || e.change === 'seek' || beat) {
          lastBeat = Date.now();
          broadcast(syncMsg());
        }
      })
    );
  };

  // ---------- misafir ----------
  let guestDc = null;
  const startGuest = (code) => {
    const me = 'ritim-g-' + rand(10);
    const host = roomPeer(code);
    setStatus('Odaya bağlanılıyor…');
    ws = signal(me, async (msg) => {
      if (msg.type === 'OPEN') {
        const cid = 'dc_' + rand(11);
        const pc = wirePc(host, cid);
        const dc = pc.createDataChannel('ritim');
        guestDc = dc;
        peers.set(host, { pc, dc, name: 'Oda sahibi' });
        dc.onopen = () => {
          T.connected = true;
          setStatus(`Bağlı · oda ${code.toUpperCase()}`);
          R.ui.toast(R.t('Odaya bağlanıldı'));
          dc.send(JSON.stringify({ type: 'hello', name: R.opts('music-together').name || 'Dinleyici' }));
        };
        dc.onmessage = (ev) => {
          try {
            const m = JSON.parse(ev.data);
            if (m.type === 'sync') {
              // ağ gecikmesini telafi et
              if (!m.paused && m.at) m.elapsed += Math.min(3, (Date.now() - m.at) / 1000);
              R.commands.togetherSync(m);
            }
          } catch (er) {}
        };
        const offer = await pc.createOffer();
        await pc.setLocalDescription(offer);
        sendSig('OFFER', host, { sdp: { type: 'offer', sdp: offer.sdp }, type: 'data', connectionId: cid, label: cid, reliable: true, serialization: 'json' });
      } else if (msg.type === 'ANSWER') {
        const p = peers.get(host);
        if (p) await p.pc.setRemoteDescription(msg.payload.sdp);
      } else if (msg.type === 'CANDIDATE') {
        const p = peers.get(host);
        if (p) p.pc.addIceCandidate(msg.payload.candidate).catch(() => {});
      } else if (msg.type === 'EXPIRE') {
        setStatus('Oda bulunamadı (kod yanlış ya da oda sahibi çevrimdışı). Tekrar deneniyor…');
        scheduleRetry();
      }
    });
    ws.onclose = () => current && !T.connected && scheduleRetry();
  };

  const scheduleRetry = () => {
    clearTimeout(retry);
    retry = setTimeout(() => {
      const key = current;
      if (!key) return;
      teardown(false);
      current = key;
      run();
    }, 6000);
  };

  const teardown = (resetStatus = true) => {
    clearTimeout(retry);
    clearInterval(hb);
    offs.forEach((f) => f());
    offs = [];
    for (const p of peers.values()) {
      try {
        p.pc.close();
      } catch (e) {}
    }
    peers = new Map();
    guestDc = null;
    if (ws) {
      ws.onclose = null;
      try {
        ws.close();
      } catch (e) {}
    }
    ws = null;
    T.peers = [];
    T.connected = false;
    current = '';
    if (resetStatus) setStatus('Kapalı');
  };

  const run = () => {
    const o = R.opts('music-together');
    if (o.mode === 'lan' || !['host', 'guest'].includes(o.role)) return;
    let code = String(o.roomCode || '').trim().toLowerCase();
    if (o.role === 'host' && !code) {
      code = rand(6);
      R.ui.saveOpt('music-together', { roomCode: code.toUpperCase() });
    }
    if (!code) return setStatus('Misafir olarak bağlanmak için oda kodunu gir.');
    current = `${o.role}|${code}`;
    if (o.role === 'host') startHost(code);
    else startGuest(code);
  };

  // Misafir: oda sahibinin şarkısına ve konumuna uy
  let syncing = false;
  R.commands.togetherSync = (m) => {
    if (!R.enabled('music-together') || R.opts('music-together').role !== 'guest') return;
    const api = R.player.api();
    const v = R.player.video();
    if (!api || !m || !m.videoId) return;
    const cur = api.getVideoData && api.getVideoData().video_id;
    if (cur !== m.videoId) {
      if (syncing) return;
      syncing = true;
      R.player.navigateVideo(m.videoId, m.playlistId, m.elapsed);
      R.ui.toast(`${R.t('Oda')}: ${m.title} — ${m.artist}`);
      setTimeout(() => (syncing = false), 3000);
      return;
    }
    if (v && Math.abs(v.currentTime - m.elapsed) > 2.5) api.seekTo(m.elapsed, true);
    if (v && m.paused && !v.paused) api.pauseVideo();
    if (v && !m.paused && v.paused) api.playVideo();
  };

  const suggest = () => {
    const s = R.player.state || {};
    const id = new URLSearchParams(location.search).get('v') || s.videoId;
    if (!id) return;
    const o = R.opts('music-together');
    if (o.mode === 'lan') R.invoke('together_suggest', { videoId: id, title: s.title || '' });
    else if (guestDc && guestDc.readyState === 'open') guestDc.send(JSON.stringify({ type: 'suggest', videoId: id, title: s.title || '' }));
    R.ui.toast(R.t('Odaya önerildi'));
  };

  R.plugin('music-together', {
    start() {
      btn = R.ui.barButton({
        id: 'together',
        menu: true,
        icon: 'people',
        title: 'Birlikte dinle',
        order: 55,
        onClick: async (e, el) => {
          const o = R.opts('music-together');
          let st;
          if (o.mode === 'lan') {
            const r = await R.invoke('together_status').catch(() => ({}));
            st = { role: r.role, connected: r.connected, peers: r.peers || [], status: r.error || (r.connected ? R.t('Bağlı') : ''), code: r.address };
          } else st = { role: o.role, connected: T.connected, peers: T.peers, status: T.status, code: (o.roomCode || '').toUpperCase() };
          R.ui.popover(el, (pop) => {
            pop.append(R.el('h4', {}, 'Birlikte dinle'));
            const role = { host: 'Oda sahibi', guest: 'Misafir' }[st.role] || 'Kapalı';
            pop.append(R.el('div', {}, R.t('Rol') + ': ' + R.t(role)));
            if (st.code) pop.append(R.el('div', { style: { margin: '6px 0', fontSize: '15px' } }, (o.mode === 'lan' ? R.t('Oda adresi') : R.t('Oda kodu')) + ': ', R.el('b', {}, st.code)));
            if (st.status) pop.append(R.el('div', { style: { color: '#bbb', margin: '4px 0' } }, st.status));
            if (st.role === 'host') pop.append(R.el('div', {}, R.t('Dinleyenler') + ': ' + (st.peers.join(', ') || R.t('henüz kimse yok'))));
            if (st.role === 'guest') pop.append(R.el('button', { class: 'ritim-act', onclick: suggest }, 'Bu şarkıyı odaya öner'));
            if (!['host', 'guest'].includes(st.role)) pop.append(R.el('div', { style: { color: '#aaa', marginTop: '6px' } }, 'Ayarlar → Birlikte dinle bölümünden rol seç.'));
          });
        },
      });
      run();
    },
    update(o) {
      const key = `${o.role}|${String(o.roomCode || '').trim().toLowerCase()}`;
      if (o.mode !== 'lan' && key === current) return; // yalnızca ad vb. değişti
      teardown();
      run();
    },
    stop() {
      teardown();
      btn && btn.remove();
    },
  });
}
