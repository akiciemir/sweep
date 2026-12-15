<a id="readme-top"></a>

[![Contributors][contributors-shield]][contributors-url]
[![Forks][forks-shield]][forks-url]
[![Stargazers][stars-shield]][stars-url]
[![Issues][issues-shield]][issues-url]
[![License][license-shield]][license-url]

<br />
<div align="center">
  <a href="https://github.com/akiciemir/sweep">
    <img src="assets/logo.svg" alt="Logo" width="80" height="80">
  </a>

  <h3 align="center">Sweep</h3>

  <p align="center">
    Diski neyin doldurduğunu gösterir, büyük ve yinelenen dosyaları bulur, temizliği Geri Dönüşüm Kutusu üzerinden yapar.
    <br />
    <a href="#usage"><strong>Belgeleri incele »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/sweep/releases/latest">İndir</a>
    &middot;
    <a href="https://github.com/akiciemir/sweep/issues/new?labels=bug">Hata Bildir</a>
    &middot;
    <a href="https://github.com/akiciemir/sweep/issues/new?labels=enhancement">Özellik İste</a>
    <br />
    <a href="README.md">English</a> | Türkçe
  </p>
</div>

<details>
  <summary>İçindekiler</summary>
  <ol>
    <li><a href="#about-the-project">Proje Hakkında</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Başlarken</a><ul><li><a href="#prerequisites">Gereksinimler</a></li><li><a href="#installation">Kurulum</a></li></ul></li>
    <li><a href="#usage">Kullanım</a></li>
    <li><a href="#roadmap">Yol Haritası</a></li>
    <li><a href="#contributing">Katkıda Bulunma</a></li>
    <li><a href="#license">Lisans</a></li>
    <li><a href="#contact">İletişim</a></li>
    <li><a href="#acknowledgments">Teşekkürler</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## Proje Hakkında

Sweep bir sürücüyü ya da klasörü bir kez okur ve alanın nereye gittiğini gösterir: liste ve treemap olarak klasör boyutları, en büyük dosyalar, içeriği aynı olan dosyalar ve güvenle kaldırılabilecek artıklar. Hiçbir şey doğrudan silinmez. Her kaldırma, siz onayladıktan sonra Geri Dönüşüm Kutusu'na gider ve geri yüklenebilir. Sweep, `aea-win11-tools` grubunun parçasıdır.

### Özellikler

- **Folders**: her klasör boyutu ve payıyla, büyükten küçüğe; yanında aynı klasörün treemap'i. Çift tıklayınca içine girer, `Backspace` bir üst klasöre çıkar.
- **Large files**: taramadaki en büyük 200 dosya, klasörü ve tarihiyle.
- **Duplicates**: dosyalar içerikle karşılaştırılır (boyut, sonra ilk 16 KB, sonra dosyanın tamamının BLAKE3 özeti). Aynı dosyanın sabit bağlantıları (hard link) tek dosya sayılır. **Pick extra copies** her gruptan bir kopya dışındakileri seçer; bir grubun son kopyası hiçbir zaman seçilemez.
- **Cleanup**: bir günden eski geçici dosyalar, çökme dökümleri, Downloads'taki eski kurulum dosyaları, taramada bulunan Rust `target`, `node_modules` ve `__pycache__` klasörleri ve Geri Dönüşüm Kutusu'nun kendisi.
- Windows ve program klasörleri, sürücü kökleri, kullanıcı profil klasörü ve Windows'un sürücü kökünde tuttuğu dosyalar hiçbir zaman kaldırılmak üzere sunulmaz.
- Junction ve sembolik bağlantılar izlenmez, böylece hiçbir şey iki kez sayılmaz.
- Tek örnek çalışır. Başlat menüsünden, Windows aramasından ya da [zest](https://github.com/akiciemir/zest) gibi bir başlatıcıdan açılır.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="getting-started"></a>

## Başlarken

<a id="prerequisites"></a>

### Gereksinimler

- Windows 11 (Windows 10'da da çalışması beklenir ama denenmedi).
- Rust stable, yalnızca kaynaktan derlerken.

<a id="installation"></a>

### Kurulum

Son sürümü indirip Başlat menüsü kısayolu eklemek için:

```powershell
irm https://raw.githubusercontent.com/akiciemir/sweep/main/install.ps1 | iex
```

Ya da klonlanmış depodan derlemek için:

```powershell
.\install.ps1 -FromSource
```

Script önce çalışan kopyayı kapatır, `sweep.exe` dosyasını `%LOCALAPPDATA%\sweep` altına kopyalar ve Başlat menüsü kısayolu ekler. Seçenekler: `-InstallDir <yol>`, private bir depo için `-Token <github token>` (ya da `GH_TOKEN`).

#### Kaldırma

```powershell
.\uninstall.ps1
```

Başlat menüsü kısayolunu ve `sweep.exe` dosyasını kaldırır. Ayarlar `%USERPROFILE%\.config\aea\.sweep` altında kalır; onları da silmek için `-DeleteData` ekleyin.

#### Derleme ve çalıştırma

```powershell
cargo build --release
.\target\release\sweep.exe
```

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="usage"></a>

## Kullanım

Üstteki listeden bir sürücü seçin ya da tek bir klasörü taramak için **Folder…** düğmesine basın. Sweep seçimi hatırlar ve bir sonraki açılışta yeniden tarar. Yaklaşık bir milyon dosyalı bir sistem sürücüsünün taranması bir iki dakika sürer.

### Tuşlar

| Tuş | İşlev |
|---|---|
| `F5` | Yeniden tara |
| `Backspace` | Bir üst klasör (Folders görünümü) |
| `Del` | Seçili ögeyi (Folders) ya da işaretlenen dosyaları (Large files, Duplicates) onaydan sonra Geri Dönüşüm Kutusu'na taşı |
| Çift tıklama | Klasörü Sweep'te aç, dosyayı aç (Folders); dosyayı Gezgin'de göster (Large files, Duplicates) |
| Sağ tıklama | Open, Show in Explorer, Copy path, Move to Recycle Bin |

### Kaldırma

Sweep'in kaldırdığı her şey Windows Geri Dönüşüm Kutusu'ndan geçer ve ögeleri ile toplam boyutlarını listeleyen bir onay ister. Windows bir dosyayı geri dönüşüme gönderemezse (kutu için fazla büyükse ya da sürücüde kutu yoksa) kalıcı olarak silmeden önce Windows sorar. Kullanımdaki dosyalar atlanır ve durum çubuğunda bildirilir. Cleanup'taki **Empty Recycle Bin** kalıcı silen tek işlemdir; önce sorar ve `Enter` kısayolu yoktur.

Kaldırmadan sonra Sweep ögeleri bütün görünümlerden çıkarır ve klasör toplamlarını yeniden taramadan günceller.

### Ayarlar

```text
%USERPROFILE%\.config\aea\.sweep\config.json
```

Dosya bir sürücü ya da klasör seçildiğinde yazılır. Bütün anahtarlar isteğe bağlıdır:

| Anahtar | Varsayılan | Anlamı |
|---|---|---|
| `last_root` | yok | Açılışta taranan sürücü ya da klasör |
| `top_files` | `200` | Listelenecek en büyük dosya sayısı |
| `duplicate_min_kb` | `1024` | Bundan küçük dosyalar yinelenen diye denetlenmez |
| `installer_age_days` | `30` | Downloads'taki bundan eski kurulum dosyaları Cleanup'ta önerilir |
| `exclude` | `[]` | Hiçbir taramaya girmeyen klasörler, örneğin `["D:\\VMs"]` |

Dosya okunamazsa Sweep hatayı gösterir, varsayılanları kullanır ve dosyanın üstüne yazmaz.

### Bilinen sınırlar

- Boyutlar dosya uzunluğudur; yalnızca seyrek (sparse) ve sıkıştırılmış dosyalarda diskte kapladıkları alan sayılır (Docker ya da WSL disk görüntüsü tam uzunluğuyla sayılmaz), yalnızca bulutta duran OneDrive dosyaları 0 sayılır ve hiç okunmaz. Birkaç sabit bağlantısı olan bir dosya, klasör toplamlarında her yolunda ayrı sayılır; bu yüzden `Windows` olduğundan büyük görünebilir.
- Yönetici izni isteyen klasörler atlanır ve durum çubuğunda sayılır. Onları da saymak için Sweep'i yönetici olarak çalıştırın.
- Yinelenen dosyalar tek bir taramanın içinde ve yalnızca **Find duplicates** düğmesine basıldıktan sonra aranır.
- Exe imzalı değildir; Windows SmartScreen ilk açılışta sorabilir.

### Testler

```powershell
cargo test
```

Testler geçici klasörler kullanır. `shell::tests::recycles` testi gerçek Geri Dönüşüm Kutusu'na 1 baytlık bir dosya koyduğu için yalnızca `cargo test -- --ignored` ile çalışır.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="roadmap"></a>

## Yol Haritası

- [x] Treemap ile klasör boyutları
- [x] Büyük dosyalar, yinelenenler ve temizlik önerileri
- [x] Yalnızca Geri Dönüşüm Kutusu üzerinden kaldırma
- [x] İlk açık sürüm (v0.1.0)

Önerilen özelliklerin (ve bilinen sorunların) tam listesi için [açık issue'lara](https://github.com/akiciemir/sweep/issues) bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contributing"></a>

## Katkıda Bulunma

Katkılar memnuniyetle karşılanır. Önce [CONTRIBUTING.md](CONTRIBUTING.md) dosyasını okuyun, sonra:

1. Projeyi forklayın
2. Feature Branch oluşturun (`git checkout -b feature/AmazingFeature`)
3. Değişikliklerinizi commit'leyin (`git commit -m 'feat: add AmazingFeature'`)
4. Branch'i push'layın (`git push origin feature/AmazingFeature`)
5. Pull Request açın

### Top contributors:

<a href="https://github.com/akiciemir/sweep/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/sweep" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="license"></a>

## Lisans

GPL-3.0 lisansıyla dağıtılır. Ayrıntılar için [`LICENSE.md`](LICENSE.md) dosyasına bakın.

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="contact"></a>

## İletişim

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Proje bağlantısı: [https://github.com/akiciemir/sweep](https://github.com/akiciemir/sweep)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

<a id="acknowledgments"></a>

## Teşekkürler

* [egui](https://github.com/emilk/egui)
* [BLAKE3](https://github.com/BLAKE3-team/BLAKE3)
* [rfd](https://github.com/PolyMeilex/rfd)
* Bruls, Huizing ve van Wijk'in [Squarified Treemaps](https://www.win.tue.nl/~vanwijk/stm.pdf) makalesi
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">başa dön</a>)</p>

[contributors-shield]: https://img.shields.io/github/contributors/akiciemir/sweep.svg?style=for-the-badge
[contributors-url]: https://github.com/akiciemir/sweep/graphs/contributors
[forks-shield]: https://img.shields.io/github/forks/akiciemir/sweep.svg?style=for-the-badge
[forks-url]: https://github.com/akiciemir/sweep/network/members
[stars-shield]: https://img.shields.io/github/stars/akiciemir/sweep.svg?style=for-the-badge
[stars-url]: https://github.com/akiciemir/sweep/stargazers
[issues-shield]: https://img.shields.io/github/issues/akiciemir/sweep.svg?style=for-the-badge
[issues-url]: https://github.com/akiciemir/sweep/issues
[license-shield]: https://img.shields.io/github/license/akiciemir/sweep.svg?style=for-the-badge
[license-url]: https://github.com/akiciemir/sweep/blob/main/LICENSE.md
[Rust-badge]: https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white
[Rust-url]: https://www.rust-lang.org/
[egui-badge]: https://img.shields.io/badge/egui-1E1E1E?style=for-the-badge&logo=rust&logoColor=white
[egui-url]: https://github.com/emilk/egui
