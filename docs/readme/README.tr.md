<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../../marka/solis-logo-koyu.svg">
  <img src="../../marka/solis-logo-acik.svg" alt="Solis" width="340">
</picture>

<h3>Windows 11 görev çubuğu, bu kez senin düzeninle.</h3>

<p><b>Görev çubuğu, Başlat ve arama, Alt+Tab, hızlı ayarlar ve kopyalama geçmişi tek uygulamada.</b></p>

<p>Widget'larını seç, istediğin yere sürükle, temanı belirle. Kapattığında Windows'un görev çubuğu hemen geri gelir.</p>

<p>
<a href="https://github.com/canraenn9/solis/releases/latest"><img src="https://img.shields.io/github/v/release/canraenn9/solis?style=flat-square&color=F95F41&label=solis" alt="Release"></a>
<img src="https://img.shields.io/badge/Windows-11-4A201E?style=flat-square" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-2024-4A201E?style=flat-square" alt="Rust">
<a href="../../LICENSE"><img src="https://img.shields.io/badge/GPL-3.0-F95F41?style=flat-square" alt="GPL-3.0"></a>
</p>

<h3><a href="https://github.com/canraenn9/solis/releases/latest">⬇ Windows için indir</a></h3>

<sub><a href="../../README.md">English</a> · <b>Türkçe</b> · <a href="README.de.md">Deutsch</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.pt.md">Português</a> · <a href="README.ru.md">Русский</a> · <a href="README.ar.md">العربية</a> · <a href="README.fa.md">فارسی</a> · <a href="README.zh.md">中文</a></sub>

<br><br>

<img src="../../docs/img/solis-tr.png" alt="Solis barı, dinamik ada ve hızlı panel" width="100%">

</div>

## Neden Solis

<table>
<tr>
<td width="50%" valign="top"><b>🧩 Düzeni senin</b><br>100'den fazla widget: saat, hava, takvim, yapılacaklar, sistem, piyasalar, haberler, not ve daha fazlası. Bara sürükle, kaldırmak için dışarı çek.</td>
<td width="50%" valign="top"><b>🏝️ Dinamik ada</b><br>Barın ortasında saat, müzik ve zamanlayıcı; ses ve yeni bildirimler de burada belirir. Tıklayınca, güneşin ve ayın gününle birlikte ilerlediği panel açılır.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🔎 Her şeyi bul</b><br>Uygulamalar, dosyalar, Windows ayarları, hesaplama ve döviz tek kutuda. İstersen Win tuşuyla açılır.</td>
<td width="50%" valign="top"><b>🎛️ Hızlı panel</b><br>Ses, ağ, Bluetooth, parlaklık, güç modu ve uygulama sesleri.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>📋 Kopyalama geçmişi</b><br>Win+V ile yazı, resim ve dosyalar, yanında emoji ve semboller. Yalnızca bellekte durur; sabitlediklerin şifreli saklanır.</td>
<td width="50%" valign="top"><b>🪟 Pencere araçları</b><br>Canlı önizleme, kayıtlı düzenler, pencere değiştirici; iş, oyun ve okul için ayrı barlar.</td>
</tr>
<tr>
<td width="50%" valign="top"><b>🎨 Senin görünümün</b><br>Cam dahil 18 tema, vurgu renkleri, köşeler ve klasik tam boy düzen. Altta, üstte, solda ya da sağda, her ekranda.</td>
<td width="50%" valign="top"><b>🌍 10 dil</b><br>Uygulama Windows'un dilini izler, istersen kendin seçersin.</td>
</tr>
</table>

<img src="../../docs/img/duzen-tr.png" alt="Senin görünümün" width="100%">

## Kurulum

1. [Son sürümden](https://github.com/canraenn9/solis/releases/latest) **solis.exe** dosyasını indir. Kurulum programı da hesap da yok.
2. Dosyayı aç. Henüz dijital olarak imzalı olmadığı için Windows mavi bir SmartScreen uyarısı gösterebilir: **Ek bilgi > Yine de çalıştır** de. İndirilen dosyaya güvenmek istemezsen kendin derleyebilirsin (aşağıda).
3. Karşılama ekranında Solis'in neleri üstleneceğini seç, sonra **Başla** düğmesine bas. Emin değilsen **Önce dene**: Solis, Windows'un görev çubuğunun yanında açılır ve hiçbir tuşu devralmaz.
4. Bara sağ tıkla, **Barı düzenle** ile kendine göre kur.

Windows 11 (64 bit) için yapıldı.

### Bilgisayarında neyi değiştirir

- `%USERPROFILE%\.solis`: ayarların, yapılacakların ve panoda sabitlediklerin (şifreli). Solis bilgisayarla birlikte açılıyorsa programın bir kopyası da buradaki `bin` klasörüne gider, yani indirdiğin dosyayı silebilirsin.
- Windows Kimlik Bilgileri Yöneticisi, yalnızca posta kullanırsan: posta uygulama parolan, `Solis/` ile başlayan bir adla. Posta kartından çıkış yapınca silinir.
- `%TEMP%\Solis`: Solis ile aldığın ekran görüntülerinin geçici kopyaları.
- **Bilgisayarla birlikte açılsın** açıksa: bir zamanlanmış görev ve kayıt defterinde bir başlangıç kaydı. İkisinin de adı Solis.
- Solis çalışırken Windows'un görev çubuğu gizlenir. Solis kapanınca, çökse bile geri gelir.

Yönetici izni istemez, sürücü ya da hizmet kurmaz. Ses, Wi-Fi, koyu mod gibi Windows ayarları yalnızca sen Solis'ten değiştirince değişir.

## Kaldırma

1. Bara sağ tıkla, **Barı düzenle** de, **Davranış** sekmesinde **Bilgisayarla birlikte açılsın** seçeneğini kapat. Bu, görevi ve başlangıç kaydını siler.
2. Bara sağ tıkla, **Solis'i kapat** de. Windows'un görev çubuğu geri gelir.
3. `%USERPROFILE%\.solis` klasörünü sil (yolu Dosya Gezgini'ne yapıştırabilirsin). Solis ayarların da onunla gider.
4. İndirdiğin **solis.exe** dosyasını ve varsa `%TEMP%\Solis` klasörünü sil.

Klasörü silmeden önce 1. adımı yap, yoksa başlangıç kayıtları geride kalır.

## Gizlilik

Solis'in sunucusu, hesabı ve izleme kodu yoktur; hiçbir bilgi toplamaz. Widget'lar doğrudan kendi kaynağına bağlanır, o da yalnızca kullandığında:

| Widget | Bağlandığı yer | Gönderilen |
| --- | --- | --- |
| Hava | open-meteo.com | yazdığın şehir ve koordinatı |
| Haberler | trthaber.com, rss.dw.com | seninle ilgili hiçbir şey |
| Fiyatlar | Yahoo Finance | baktığın sembol |
| Oyun fırsatları | epicgames.com, steampowered.com | ülken ve dilin |
| Gecikme | 1.1.1.1 | bir ping |
| Posta | kendi posta sağlayıcın | adresin ve uygulama parolan, şifreli bağlantıyla |
| Win+V'deki GIF'ler | api.klipy.com, yalnızca GIF bölümünü açınca | aradığın kelimeler ve dilin |
| Güncelleme | github.com | yalnızca Denetle'ye basınca |

## Kendin derle

[Rust](https://rustup.rs) ve [w64devkit](https://github.com/skeeto/w64devkit/releases) gerekir (w64devkit içindeki `bin` klasörünü PATH'e ekle). Doğru sürümü `rust-toolchain.toml` seçer.

```powershell
# once, after installing w64devkit
Get-ChildItem "$(Split-Path (Split-Path (Get-Command gcc).Source))\lib\gcc\*\*\libgcc.a" | Copy-Item -Destination { "$($_.DirectoryName)\libgcc_eh.a" }

git clone https://github.com/canraenn9/solis.git
cd solis
cargo test
cargo build --release
```

Çıkan dosya `target\release\solis.exe`. Ayarlar `%USERPROFILE%\.solis` klasöründe düz yazı dosyalarıdır.

## Katkı

Hata bildirimleri, fikirler ve çeviri düzeltmeleri için [Issues](https://github.com/canraenn9/solis/issues) açık. Her dil tek dosyadır: `lang/<kod>/LC_MESSAGES/solis.po`.

## Lisans

Solis, [GNU GPL v3.0](../../LICENSE) ile özgür yazılımdır. Kullanabilir, inceleyebilir, değiştirebilir ve paylaşabilirsin; dağıttığın sürümler aynı lisansla açık kalmalıdır. Kullandığı kütüphanelerin bildirimleri [THIRD-PARTY.txt](../../THIRD-PARTY.txt) dosyasındadır.

Arayüz [Slint](https://slint.dev) ile yapıldı.
