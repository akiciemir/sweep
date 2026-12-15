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
    See what fills your disk, find large and duplicate files, and clean up through the Recycle Bin.
    <br />
    <a href="#usage"><strong>Explore the docs »</strong></a>
    <br />
    <br />
    <a href="https://github.com/akiciemir/sweep/releases/latest">Download</a>
    &middot;
    <a href="https://github.com/akiciemir/sweep/issues/new?labels=bug">Report Bug</a>
    &middot;
    <a href="https://github.com/akiciemir/sweep/issues/new?labels=enhancement">Request Feature</a>
    <br />
    English | <a href="README.tr.md">Türkçe</a>
  </p>
</div>

<details>
  <summary>Table of Contents</summary>
  <ol>
    <li><a href="#about-the-project">About The Project</a><ul><li><a href="#built-with">Built With</a></li></ul></li>
    <li><a href="#getting-started">Getting Started</a><ul><li><a href="#prerequisites">Prerequisites</a></li><li><a href="#installation">Installation</a></li></ul></li>
    <li><a href="#usage">Usage</a></li>
    <li><a href="#roadmap">Roadmap</a></li>
    <li><a href="#contributing">Contributing</a></li>
    <li><a href="#license">License</a></li>
    <li><a href="#contact">Contact</a></li>
    <li><a href="#acknowledgments">Acknowledgments</a></li>
  </ol>
</details>

<a id="about-the-project"></a>

## About The Project

Sweep reads a drive or folder once and shows where the space goes: folder sizes as a list and a treemap, the largest files, files with the same content, and leftovers that are safe to remove. Nothing is deleted outright. Every removal goes to the Recycle Bin, after you confirm it, so it can be restored. Sweep is part of `aea-win11-tools`.

### Features

- **Folders**: every folder with its size and share, largest first, next to a treemap of the same folder. Double-click to go deeper, `Backspace` to go up.
- **Large files**: the 200 largest files of the scan, with their folder and date.
- **Duplicates**: files compared by content (size, then the first 16 KB, then a BLAKE3 hash of the whole file). Hard links of one file count as one file. **Pick extra copies** picks all but one copy in each group, and the last copy of a group can never be picked.
- **Cleanup**: temporary files older than a day, crash dumps, old installers in Downloads, Rust `target`, `node_modules` and `__pycache__` folders found by the scan, and the Recycle Bin itself.
- Windows and program folders, drive roots, your profile folder and the files Windows keeps at a drive root are never offered for removal.
- Junctions and symbolic links are not followed, so nothing is counted twice.
- Single instance. Open it from the Start Menu, Windows Search or a launcher such as [zest](https://github.com/akiciemir/zest).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="built-with"></a>

### Built With

* [![Rust][Rust-badge]][Rust-url]
* [![egui][egui-badge]][egui-url]

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="getting-started"></a>

## Getting Started

<a id="prerequisites"></a>

### Prerequisites

- Windows 11 (Windows 10 should work but is not tested).
- Rust stable, only when building from source.

<a id="installation"></a>

### Installation

Download the latest release and add a Start Menu shortcut:

```powershell
irm https://raw.githubusercontent.com/akiciemir/sweep/main/install.ps1 | iex
```

Or build from a clone:

```powershell
.\install.ps1 -FromSource
```

The script stops a running copy first, copies `sweep.exe` to `%LOCALAPPDATA%\sweep` and adds a Start Menu shortcut. Options: `-InstallDir <path>`, `-Token <github token>` (or `GH_TOKEN`) for a private repository.

#### Uninstall

```powershell
.\uninstall.ps1
```

Removes the Start Menu shortcut and `sweep.exe`. Settings stay in `%USERPROFILE%\.config\aea\.sweep`; add `-DeleteData` to delete them too.

#### Build and run

```powershell
cargo build --release
.\target\release\sweep.exe
```

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="usage"></a>

## Usage

Pick a drive from the list at the top or press **Folder…** to scan one folder. Sweep remembers the choice and scans it again on the next start. A whole system drive with about a million files takes a minute or two.

### Keys

| Key | Action |
|---|---|
| `F5` | Scan again |
| `Backspace` | Up one folder (Folders view) |
| `Del` | Move the selected item (Folders) or the picked files (Large files, Duplicates) to the Recycle Bin, after a confirmation |
| Double-click | Open a folder in Sweep, open a file (Folders); show the file in Explorer (Large files, Duplicates) |
| Right-click | Open, Show in Explorer, Copy path, Move to Recycle Bin |

### Removing things

Everything Sweep removes goes through the Windows Recycle Bin and needs a confirmation that lists the items and their total size. When Windows cannot recycle a file (it is too large for the bin, or the drive has no bin) Windows asks before deleting it for good. Files in use are skipped and reported in the status bar. **Empty Recycle Bin** in Cleanup is the only action that deletes for good; it asks first and has no `Enter` shortcut.

After a removal Sweep takes the items out of every view and updates the folder totals without scanning again.

### Settings

```text
%USERPROFILE%\.config\aea\.sweep\config.json
```

The file is written when you pick a drive or folder. Every key is optional:

| Key | Default | Meaning |
|---|---|---|
| `last_root` | none | The drive or folder scanned on start |
| `top_files` | `200` | How many of the largest files to list |
| `duplicate_min_kb` | `1024` | Files smaller than this are not checked for duplicates |
| `installer_age_days` | `30` | Installers in Downloads older than this are suggested in Cleanup |
| `exclude` | `[]` | Folders left out of every scan, for example `["D:\\VMs"]` |

If the file cannot be read, Sweep shows the error, uses the defaults and does not write over the file.

### Known limits

- Sizes are file lengths, except for sparse and compressed files, which count the space they take on disk (a Docker or WSL disk image is not counted at its full length), and cloud-only OneDrive files, which count as 0 and are never read. A file with several hard links is counted at each of its paths in folder totals, so `Windows` can look larger than it is.
- Folders that need administrator rights are skipped and counted in the status bar. Run Sweep as administrator to include them.
- Duplicates are searched within one scan, and only after you press **Find duplicates**.
- The exe is not signed, so Windows SmartScreen may ask before the first start.

### Tests

```powershell
cargo test
```

The tests use temporary folders. One test, `shell::tests::recycles`, puts a 1-byte file in the real Recycle Bin, so it only runs with `cargo test -- --ignored`.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="roadmap"></a>

## Roadmap

- [x] Folder sizes with a treemap
- [x] Large files, duplicates and cleanup suggestions
- [x] Removal through the Recycle Bin only
- [x] First public release (v0.1.0)

See the [open issues](https://github.com/akiciemir/sweep/issues) for a full list of proposed features (and known issues).

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contributing"></a>

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first, then:

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'feat: add AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request

### Top contributors:

<a href="https://github.com/akiciemir/sweep/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=akiciemir/sweep" alt="contrib.rocks image" />
</a>

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="license"></a>

## License

Distributed under the GPL-3.0 License. See [`LICENSE.md`](LICENSE.md) for more information.

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="contact"></a>

## Contact

Emir Akıcı - [akici.is-a.dev](https://akici.is-a.dev) - [@akiciemir](https://github.com/akiciemir)

Project Link: [https://github.com/akiciemir/sweep](https://github.com/akiciemir/sweep)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

<a id="acknowledgments"></a>

## Acknowledgments

* [egui](https://github.com/emilk/egui)
* [BLAKE3](https://github.com/BLAKE3-team/BLAKE3)
* [rfd](https://github.com/PolyMeilex/rfd)
* [Squarified Treemaps](https://www.win.tue.nl/~vanwijk/stm.pdf) by Bruls, Huizing and van Wijk
* [Best-README-Template](https://github.com/othneildrew/Best-README-Template)
* [Img Shields](https://shields.io)

<p align="right">(<a href="#readme-top">back to top</a>)</p>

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
