# QMXPan Özel Sürüm (Special Edition)

**QRP Labs QMX / QMX+** için düşük maliyetli bir panadaptör. **Waveshare
ESP32-S3-Touch-LCD-4.3** (800×480 dokunmatik ekran) üzerinde çalışır. Kart QMX'in USB
portuna takılır; I/Q sesini ve CAT portunu okuyup canlı spektrum ve şelale gösterir.
Spektruma dokununca telsiz o frekansa ayarlanır.

*English: [README.md](README.md)*

> **QMX'in tasarımcısı Hans Summers, G0UPL'a adanmıştır.**
> Bütün arayüz, QMX'in iki satırlık nokta matris LCD'sinin grafik ekrana taşınmış hâlidir.

Bu, ilk görünümünü koruyan [QMXPan](https://github.com/sozden/QMXPan)'ın özel sürümüdür. İkisi de
aynı kartta çalışır ve ayarlarını aynı biçimde saklar; kartı silmeden birinden ötekine geçilebilir.

![QMX+ üzerinde 3D baskı kutusunda QMXPan](docs/photos/qmxpan-se-on-qmx-plus.jpg)

![QMXPan ekranları](docs/screens/overview.png)

## Özellikler

| | Full | Lite |
|---|:-:|:-:|
| Spektrum + şelale, ×1…×16 büyütme, dokun/sürükle ile ayar | ✓ | ✓ |
| Dört renk düzeninde nokta matris LCD görünümü: QMX, Full LCD, Night, Color | ✓ | ✓ |
| Tepe tutma çizgisi ve bant planı şeridi (sadeleştirilmiş IARU 1. bölge) | ✓ | ✓ |
| Bant düğmeleri ve bant başına frekans hafızası; modlar (LSB/USB/CW/DIGI/AM) | ✓ | ✓ |
| Frekans tuş takımı ve 12 hafıza kanalı (frekans + mod) | ✓ | ✓ |
| QMX'in kendi S-metresi; gönderirken güç ve SWR | ✓ | ✓ |
| CW çözücü, FT8 çözücü (liste ve şelale etiketleri) | ✓ | ✓ |
| METERS sayfası: ibreli SWR / S-metre / güç | ✓ | ✓ |
| UTC saati | internetten (NTP) | elle kurulur, FT8 ile kendiliğinden düzeltilir |
| WiFi, web ayar sayfası, WiFi'den yazılım güncelleme | ✓ | – |
| Spektrumda DX cluster spotları | ✓ | – |
| PROPAGATION sayfası (güneş verisi, gece/gündüz haritası) | ✓ | – |

**Hangisini seçmeli?**
- Çalıştığınız yerde WiFi varsa **Full**.
- Portatif ya da internetsiz kullanımda **Lite**.

Lite hiç WiFi başlatmaz. Bu sayede daha çok bellek boş kalır ve açılış daha sadedir.

## Gerekenler

- I/Q modu olan (CAT komutu `Q9`) bir yazılım yüklü QRP Labs QMX ya da QMX+.
- Waveshare **ESP32-S3-Touch-LCD-4.3** (8 MB PSRAM; 0.16.2 sürümünden itibaren hem 16 MB
  hem eski 8 MB flash sürümü).
- USB kablosu: kartın **USB OTG** portu QMX'in USB portuna bağlanır. Kartın diğer USB
  portu (UART) yalnız yazılım yüklemek için kullanılır.
- Kart için 5 V besleme.

> **QMX+ sahipleri:** QMX+ için olan yazılımı kullanın. Düz QMX yazılımı QMX+ üzerinde bazı
> bantlara geçmez; QMXPan o zaman *"QMX: xx m not available"* uyarısı gösterir.

### Önerilen kutu

Printables'taki [ESP32-S3 4.3" LCD Case](https://www.printables.com/model/1690244-esp32-s3-43-lcd-case)
Waveshare kartına tam oturuyor ve iki USB portu yandan erişilebilir kalıyor. QMX+'ın üstünde
de güzel duruyor (yukarıdaki fotoğraf). Kutuyu
[Andrei S. (@AndreiS_406073)](https://www.printables.com/@AndreiS_406073) tasarladı ve kamu
malı (CC0) olarak paylaştı. QMXPan'ın parçası değildir. Teşekkürler Andrei!

## Yükleme

### En kolayı: tarayıcıdan

1. Bilgisayarda Chrome ya da Edge ile **[yükleme sayfasını](https://sozden.github.io/QMXPan-SE/)** açın.
2. Kartın **UART** USB portunu bilgisayara bağlayın.
3. **Install Full** ya da **Install Lite** düğmesine basın, seri portu seçip onaylayın.

İlk yüklemede **Erase device** kutusunu işaretleyin. Güncellemede işaretlemeyin; böylece
WiFi, çağrı işareti ve ayarlar korunur.

### Elle

[Releases](https://github.com/sozden/QMXPan-SE/releases) sayfasından `qmxpan-se-full-<sürüm>.bin`
ya da `qmxpan-se-lite-<sürüm>.bin` dosyasını indirip `0x0` adresine yazın:

```bash
espflash write-bin 0x0 qmxpan-se-full-0.16.2.bin
```

Bu tek parça imaj kayıtlı ayarları da siler.

## İlk açılış

1. Kartı QMX'e bağlayın, sonra kartı besleyin.
2. **QMX'in 12 V'unu bir kez kapatıp açın.** QMX ancak böyle USB'de görünür. QMXPan
   USB portunu kendisi yeniden dener. Kart kendisi yeniden başlarken (WiFi kaydı, yazılım
   güncelleme) önce QMX'i kapatır: QMX'in VOL düğmesine uzun basıp yeniden açın. Kartın elektriği
   kesildiyse QMX'in 12 V'unu yukarıdaki gibi kapatıp açın.
3. **Full:** kart `QMXPan-Setup` adlı bir WiFi ağı açar.
   1. Bu ağa bağlanın.
   2. `http://192.168.71.1` adresini açın.
   3. Evdeki WiFi ağınızın adını ve şifresini girin.
   4. Kart yeniden başlayınca IP adresi üstte birkaç saniye, sonra **MENU → ABOUT** penceresinde görünür.
      O adresten şu ayarlar yapılır:
      - çağrı işareti ve DX cluster
      - harita için konum kodu (locator)
      - spektrum seviyesi kalibrasyonu
      - yazılım güncelleme
4. **Lite (ya da WiFi'siz Full):**
   1. Sağ üstteki saate (**set time**) dokunun.
   2. Çağrı işaretinizi yazın.
   3. Doğru bir saatin *bir sonraki* dakikasını ayarlayın.
   4. O saatin saniyesi tam :00 olduğunda **SET TIME**'a basın.

   Sonrasında FT8 çözümleri saati kendiliğinden düzeltir.

Aynı pencere **MENU → STATION** yolundan da açılır.

## Ekranlar

| | |
|---|---|
| ![Ana ekran](docs/screens/pan.png) **Ana ekran:** 48 kHz spektrum ve şelale | ![FT8 listesi](docs/screens/ft8-list.png) **FT8 listesi:** çözümler, çağrı işaretleri spektrumda |
| ![FT8 şelale](docs/screens/ft8-waterfall.png) **FT8 şelale:** FT8 bölgesi ×16 büyütmede | ![CW çözücü](docs/screens/cw.png) **CW çözücü** |
| ![Bant penceresi](docs/screens/band.png) **Bant penceresi** | ![Görüntü ayarları](docs/screens/display.png) **Görüntü ayarları** |
| ![Çağrı işareti ve saat](docs/screens/station.png) **Callsign & clock** | ![METERS](docs/screens/meters.png) **METERS sayfası** |
| ![Frekans tuş takımı](docs/screens/keypad.png) **Frekans tuş takımı** | ![Mod penceresi](docs/screens/mode.png) **Mod penceresi** |
| ![Menü](docs/screens/menu.png) **Menü:** üstünde spektrum akmaya devam eder | ![Hafızalar](docs/screens/memory.png) **Hafızalar** |
| ![PROPAGATION](docs/screens/prop.png) **PROPAGATION sayfası** (Full) | ![ABOUT](docs/screens/about.png) **ABOUT** |
| ![Full LCD renkleri](docs/screens/skin-full-lcd.png) **Full LCD renkleri** | ![Night renkleri](docs/screens/skin-night.png) **Night renkleri** |
| ![Color renkleri](docs/screens/skin-color.png) **Color renkleri** | ![Color ile FT8 şelalesi](docs/screens/ft8-color.png) **Color ile FT8 şelalesi** |

## Kullanım

- Ayar için spektruma ya da şelaleye **dokunun veya sürükleyin**. FT8 ya da DX etiketine kısa dokunuş o istasyona ayarlar.
- **Frekansa** dokununca frekans yazılabilir: `14.074` MHz, `14074` kHz sayılır.
- Frekansın **son üç basamağına** dokununca ayar adımı değişir. QMX'teki gibi basamağın altında
  çizgi durur: 1 kHz, 100 Hz ya da 10 Hz.
- **BAND** ve **MODE** (ya da üstteki mod yazısı) bant ve mod pencerelerini açar.
- **MENU → MEMORIES** 12 kanal tutar. Boş bir kanala dokununca o anki frekans ve mod kaydedilir.
- **ZOOM** sırayla ×1 → ×2 → ×4 → ×8 → ×16 yapar.
- **FT8** sırayla şunlar arasında geçer: liste → etiketli şelale → kapalı. Şelale görünümü FT8 bölgesine yaklaşır.
- **CW** CW çözücüyü gösterir.
- **MENU → DISPLAY → Colors** görünümü seçer: **QMX** (üstte ışıklı LCD, koyu spektrum),
  **Full LCD** (bütün ekran ışıklı), **Night** (her yer koyu) ya da **Color** (aynı yazılar, tam renkli).
- **MENU** ayrıca METERS sayfasını (S-metreye dokunmak da açar), DISPLAY ayarlarını, STATION'ı ve
  Full'da PROPAGATION sayfasını açar.
- Spektrumun altındaki şerit bant planıdır: noktalı CW, kesikli dijital, düz çizgi fonik, kalın çizgi
  radyo farları (**Color** düzeninde bölümler renkle ayrılır). Sadeleştirilmiştir; kendi lisansınızı ve ulusal planı esas alın.
- QMX gönderirken S-metrenin yerinde güç ve SWR görünür (2'nin üstünde "!", 3'ün üstünde ters renk).
  QMXPan kendisi QMX'i hiçbir zaman göndermeye geçirmez.
- **AM** ile yayın istasyonları dinlenir, örneğin 41 m bandı (7,2–7,45 MHz). QMX yazılımının
  1_04_001 ya da sonrası gerekir; QRP Labs AM'i orada deneysel, yalnız alma ve 3,2 kHz
  filtreli olarak ekledi. Taşıyıcıya dokununca 1 kHz adımla ayarlanır; ses QMX'ten gelir.

## Güncelleme

- **Full:** kartın web sayfasında `qmxpan-se-full-ota-<sürüm>.bin` dosyasını seçip **Upload**'a basın.
  İlk deneme bağlantıyı koparırsa sayfa kendiliğinden yeniden dener.
- **Lite:** yükleme sayfasını yeniden kullanın, *Erase device* işaretsiz kalsın.

## Kaynaktan derleme

- Rust `esp` araç zinciri ([espup](https://github.com/esp-rs/espup)), `ldproxy` ve `espflash` gerekir.
- ESP-IDF v5.4.2'yi `esp-idf-sys` kendisi indirir.

```bash
cargo build --release
```

```bash
cargo build --release --no-default-features
```

İlk komut Full'ü, ikincisi Lite'ı derler. `tools/package.ps1` iki paketi de derleyip
tüm sürüm dosyalarını `dist/` altına yazar.

> `sdkconfig.defaults` içinde `partitions.csv` için mutlak bir yol var
> (`CONFIG_PARTITION_TABLE_CUSTOM_FILENAME`). Bunu kendi klasörünüze göre değiştirin.

## Katkıda bulunanlar

- Önerileri ve katkıları için **TA2GY Cem Karagöz** ve **TA7MVL Mevlüt Zengin**'e teşekkürler.

## Teşekkürler

- [ft8_lib](https://github.com/kgoba/ft8_lib), Karlis Goba (MIT): FT8 çözme.
- Güneş verisi: [N0NBH, hamqsl.com](https://www.hamqsl.com/solar.html) (yalnız Full).
- Harita: [Natural Earth](https://www.naturalearthdata.com/) (kamu malı).
- Espressif ESP-IDF ve esp-rs kütüphaneleri.
- Önerilen kutu: Andrei S.'nin [ESP32-S3 4.3" LCD Case](https://www.printables.com/model/1690244-esp32-s3-43-lcd-case) modeli (CC0).

QMX ve QMX+ QRP Labs ürünleridir. QMXPan bağımsız bir projedir ve QRP Labs ile bağlantısı yoktur.

## Lisans

MIT, bkz. [LICENSE](LICENSE). Pakette gelen ft8_lib (`components/ft8_lib`) kendi MIT lisansını korur.
