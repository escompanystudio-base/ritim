# Ritim

YouTube Music için **Rust (Tauri v2)** ile sıfırdan yazılmış, hafif ve eklentili masaüstü istemcisi.
Pear Desktop'taki (eski adı th-ch/youtube-music) eklentilerin hepsini, ytmdesktop'un uzaktan kontrol ve
entegrasyon özelliklerini tek uygulamada toplar. Arayüz Türkçe ve İngilizce.

- Electron yok: Windows'un kendi **WebView2** motoru kullanılır, kurulum ~10 MB.
- Reklam engelleme yerleşik: oynatıcı yanıtından reklam ayıklama, ağ seviyesinde reklam/izleme alan adı engelleme,
  kozmetik filtre ve sızan reklamlar için 16x hızlandırıcı.
- Tüm eklentiler **Ayarlar** penceresinden (`Ctrl+,`) açılıp kapatılır; çoğu yeniden başlatma gerektirmez.

<p align="center">
  <img src="docs/screenshots/demo.gif" width="760" alt="Ritim: YouTube Music Keşfet sayfası, yeni çıkanlar, ruh halleri ve trendler">
</p>

## Çalıştırma

Gerekenler: Rust (1.80+), Windows 10/11 (WebView2 çalışma zamanı Windows 11'de hazır gelir).

```powershell
cd src-tauri
cargo run              # geliştirme sürümü
cargo build --release  # optimize sürüm: src-tauri\target\release\ritim.exe
```

Kurulum dosyası (NSIS/MSI) üretmek için:

```powershell
npm install
npm run build          # src-tauri\target\release\bundle\ altında kurulum dosyaları
```

## Eklentiler (48)

| Kategori | Eklentiler |
|---|---|
| Reklam ve gizlilik | Reklam ve izleme engelleyici · Reklam hızlandırıcı · Google giriş düğmelerini gizle · Yaş doğrulamasını atla |
| Ses | 10 bantlı ekolayzır · Ses sıkıştırıcı · Geçiş efekti (crossfade) · Sessiz kısımları atla · Üstel ses ayarı · Hassas ses kontrolü · Ses çıkış cihazı · Görselleştirici |
| Çalma | Çalma hızı · Beğenilmeyenleri atla · Otomatik oynatmayı kapat · Video kalitesi · Altyazı seçici · Video/şarkı geçişi · SponsorBlock · Göze batmayan oynatıcı · Albüm işlemleri |
| Şarkı sözleri | Senkron sözler (YouTube Music + LRCLIB, satıra tıklayınca atlar) · Genius sözleri |
| Görünüm | Albüm rengi teması · Ambiyans modu · Bulanık gezinme çubuğu · Dar kenar çubuğu · Saat · Geri/ileri okları · Uygulama içi menü · Saydam pencere (Mica/Akrilik) · Mini oynatıcı · Performans iyileştirme |
| Entegrasyonlar | Discord Rich Presence · Last.fm + ListenBrainz scrobble · Bildirimler · API sunucusu (Pear uyumlu) · ytmdesktop uyumlu sunucu (REST + Socket.IO + mDNS) · Birlikte dinle (internet: oda kodu / yerel ağ) · Tuna (OBS) · Amuse · Lumia Stream |
| Sistem | Genel kısayollar + Windows medya paneli + medya tuşları · Görev çubuğu düğmeleri ve ilerleme · Güncelleyici (SHA-256 doğrulamalı) · Kimlik doğrulamalı SOCKS5 proxy · TouchBar (yalnızca macOS) |
| Araçlar | İndirici (MP3/Opus/M4A/FLAC, kapak gömme, liste indirme; yt-dlp, ffmpeg ve Deno ilk kullanımda kendiliğinden indirilir) |

Ayrıca: sistem tepsisi, tepsiye küçültme, bilgisayar açılınca başlatma, kaldığın yerden devam, yakınlaştırma,
özel CSS, özel User-Agent, tek örnek kilidi, pencere konumu hatırlama.

### Hesap gerektiren entegrasyonlar

- **Discord:** hazır gelir, bir şey yapman gerekmez (varsayılan uygulama kimliği Pear Desktop'ınkidir;
  istersen kendi kimliğini ayarlardan girebilirsin).
- **Last.fm:** <https://www.last.fm/api/account/create> adresinden ücretsiz API anahtarı ve gizli anahtar al,
  ayarlara gir, "Last.fm hesabını bağla"ya bas ve tarayıcıda izin ver.
- **ListenBrainz:** <https://listenbrainz.org/settings/> sayfasındaki kullanıcı jetonunu yapıştır.
- **İndirici:** kurulum gerekmez; araçlar ilk indirmede resmi GitHub sürümlerinden iner ve SHA-256 ile doğrulanır.

## API sunucusu

Pear Desktop'ın `/api/v1` yollarıyla uyumludur, yani mevcut istemciler (Stream Deck eklentileri, telefon
uygulamaları, betikler) doğrudan çalışır. Varsayılan adres `http://127.0.0.1:26538`.

```text
POST /auth/{istemci-adı}          -> uygulamada onay sorulur, {"accessToken": "..."} döner
Authorization: Bearer <jeton>

GET  /api/v1/song                 POST /api/v1/play | pause | toggle-play | next | previous
GET  /api/v1/volume               POST /api/v1/volume {"volume": 50}
POST /api/v1/seek-to {"seconds"}  POST /api/v1/go-forward | go-back {"seconds"}
POST /api/v1/like | dislike       GET  /api/v1/like-state
GET  /api/v1/shuffle              POST /api/v1/shuffle
GET  /api/v1/repeat-mode          POST /api/v1/switch-repeat {"iteration": 1}
POST /api/v1/toggle-mute          GET|POST /api/v1/fullscreen
GET  /api/v1/queue                POST /api/v1/queue {"videoId", "insertPosition"}
PATCH /api/v1/queue {"index"}     PATCH|DELETE /api/v1/queue/{index}    DELETE /api/v1/queue
GET  /api/v1/queue/next           POST /api/v1/search {"query"}
WS   /api/v1/ws                   PLAYER_INFO, VIDEO_CHANGED, PLAYER_STATE_CHANGED, POSITION_CHANGED, ...
```

## ytmdesktop uyumlu sunucu

Varsayılan port `9863` (Amuse widget'ı da aynı portta sunulur). ytmdesktop istemcileri ağda `_ytmdesktop._tcp`
mDNS kaydıyla sunucuyu bulur, `POST /api/v1/auth/requestcode` + `/auth/request` ile kod onayıyla bağlanır
(Ritim onay penceresi açar), sonra `GET /api/v1/state`, `GET /api/v1/playlists`, `POST /api/v1/command` ve
Socket.IO `/api/v1/realtime` (`state-update`) kullanır.

## Proje yapısı

```text
src-tauri/
  catalog.json            eklenti kataloğu: ad, açıklama, seçenekler (ayarlar arayüzü buradan üretilir)
  build.rs                inject/ altındaki JS'yi tek pakette birleştirir, komut izinlerini üretir
  src/lib.rs              uygulama kurulumu
  src/config.rs           kalıcı ayarlar (%APPDATA%\app.ritim.desktop\config.json)
  src/windows.rs          ana pencere, ayarlar, mini oynatıcı; WebView2 argümanları (reklam alan adı engeli, proxy)
  src/page.rs             Rust -> sayfa komutları ve istek/yanıt köprüsü
  src/commands.rs         sayfanın ve pencerelerin çağırdığı komutlar
  src/tray.rs             sistem tepsisi
  src/integrations/       Discord, scrobbler, medya paneli, kısayollar, görev çubuğu, API, Amuse,
                          Tuna/Lumia, birlikte dinle, proxy köprüsü, indirici, bildirimler
inject/
  core/                   sayfaya belge oluşmadan enjekte edilen çekirdek: eklenti çalıştırıcı,
                          reklam ayıklayıcı, oynatıcı köprüsü, arayüz yardımcıları, ortak ses zinciri
  plugins/                sayfa tarafı eklentileri
ui/                       ayarlar penceresi ve mini oynatıcı
```

Yeni eklenti eklemek için `catalog.json`'a bir kayıt ekleyip sayfa tarafını `inject/plugins/` altında
`R.plugin('kimlik', { start(opts) {}, update(opts) {}, stop() {} })` ile, yerel tarafı
`src-tauri/src/integrations/` altında yazman yeterli.

## Bilinen sınırlar

- **Birlikte dinle** internet modunda herkese açık PeerJS sinyal sunucusunu ve TURN sunucularını kullanır (Pear ile aynı).
- **Gerçek crossfade** çalan şarkının ses akışını yt-dlp ile alır; akış alınamazsa sade kıs/aç geçişine düşer.
- **Güncelleyici** varsayılan olarak `escompanystudio-base/ritim` deposuna bakar; depo yayımlanana kadar "henüz sürüm yok" der.
- **Yaş doğrulamasını atla** her şarkıda çalışmayabilir; oturum gerektiren kısıtlamaları aşamaz.
- **TouchBar** yalnızca macOS içindir; Windows'ta devre dışıdır.
- Google girişi WebView2'de sorun çıkarırsa Ayarlar → Gelişmiş → Tarayıcı kimliği alanına standart bir Chrome
  User-Agent'ı girip yeniden başlat.
- YouTube Music hem klasik hem yeni oynatıcı çubuğu tasarımını sunuyor; ikisi de destekleniyor. Arayüzü yeniden değiştirirse DOM'a bağlı eklentiler (albüm işlemleri, video geçişi) güncelleme isteyebilir.

## Geliştirme ipucu

`RITIM_DEBUG_PORT=9229` ortam değişkeniyle başlatırsan sayfa Chrome DevTools protokolüyle incelenebilir
(`edge://inspect` veya `http://127.0.0.1:9229/json`).

## Lisans

MIT
