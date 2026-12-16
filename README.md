# Rustle

A fast, native music player for YouTube Music on Windows, macOS and Linux, written in Rust, with a macOS
Music style interface. No Electron, no Chromium and no web view: egui draws the interface
and rodio plays the audio.

**Made by [GadgetCue](https://github.com/gadgetcue).**

![Listen Now](docs/mockups/home.png)

| Playlist | Now playing |
| :---: | :---: |
| ![Playlist](docs/mockups/playlist.png) | ![Up next](docs/mockups/now-playing-queue.png) |

![Full player with synced lyrics](docs/mockups/now-playing-lyrics.png)

<p align="center"><img src="docs/mockups/mini-player.png" alt="Floating mini player" width="520"></p>

## Features

- **Browse YouTube Music:** Listen Now, Browse, Radio, search, artists, albums and playlists,
  with or without signing in.
- **Your library:** likes, playlists, history and downloads once you sign in.
- **Full player:** large artwork, synced lyrics with romanization and translation, and an
  up next queue with crossfade.
- **Floating mini player:** a small window with its own search, albums and playlists, that
  you can move and resize smoothly.
- **Sound:** equalizer, volume levelling, sleep timer and a choice of output device,
  including AirPlay speakers.
- **Your own music:** Navidrome or Subsonic, WebDAV, SMB shares and local folders.
- **Extras:** listen together rooms, listening stats, Spotify playlist transfer, Last.fm and
  ListenBrainz scrobbling, SponsorBlock for music videos, and song recognition
  (experimental).
- **Look:** macOS Music style with liquid glass, light and dark, themes and 20 languages.

The macOS and Linux versions have the same interface. They are built and tested on GitHub's
machines but have not yet been tried by hand, and voice search is Windows only.

## Memory and CPU, compared with the website

Rustle is one native process with no browser engine inside. Here it is next to
music.youtube.com in Microsoft Edge, measured on the same PC with the same song.

| | Rustle 0.1.0 | YouTube Music in Edge |
| --- | ---: | ---: |
| **Memory in use, playing** | **89 MB** | 386 MB |
| **Memory reserved, playing** | **145 MB** | 635 MB |
| CPU, playing | 5.0% of one core | 6.8% of one core |
| Memory in use, open and not playing | 16 MB | 301 MB |
| Memory reserved, open and not playing | 139 MB | 580 MB |
| CPU, open and not playing | 3.9% of one core | 6.6% of one core |
| Processes | 1 | 10 to 11 |

In this test Rustle reserved about a quarter of the memory the website did. The CPU
difference is small.

**How it was measured** (December 2026)

- PC: Ryzen 7 4800H, 16 GB RAM, GeForce GTX 1650 Ti, Windows 11. Edge 158.
- Edge had a new, empty profile with one tab and no extensions. Both were signed out, muted,
  in a 1440 x 900 window kept on top.
- The song was *Amazing Grace* by Judy Collins (audio only, no video, no advert during the
  sample).
- After 45 seconds to settle, the figures are averages over 60 seconds, added up over all of
  each app's processes.
- **Memory in use** is the private working set, the figure Task Manager shows. **Memory
  reserved** is private bytes (committed memory).
- Rustle hands unused memory back to Windows from time to time, so its "in use" figure moves
  a lot (22 to 97 MB while playing, 8 to 26 MB when not). The reserved figure is the steadier
  comparison.
- Graphics card memory is not counted.

This is one run on one PC, so expect different numbers on yours.

## Installation

Download from [Releases](https://github.com/gadgetcue/Rustle/releases).

### Windows

**Requirements:** Windows 10 or 11, 64-bit. No administrator rights and no other runtime
are needed.

1. Open [Releases](https://github.com/gadgetcue/Rustle/releases) and download
   `Rustle-Setup-0.1.0.exe`.
2. Run it. The installer is not code signed, so Windows SmartScreen may warn you. Choose
   **More info**, then **Run anyway**.
3. In the installer window, tick **Add a desktop shortcut** if you want one, then choose
   **Install**.
4. Open Rustle from the Start menu. Sign in from the sidebar if you want your library; a small
   sign-in window opens.

Rustle is installed for your user only, in `%LOCALAPPDATA%\Programs\Rustle`.

**Silent install**

```powershell
.\Rustle-Setup-0.1.0.exe /VERYSILENT
```

**Updating:** quit Rustle and run the newer installer over the old copy. Your settings,
downloads and sign-in are kept. Rustle does not update itself.

### macOS

**Requirements:** macOS 11 or newer.

1. Download `Rustle-0.1.0-macos-aarch64.dmg` for Apple silicon, or
   `Rustle-0.1.0-macos-x86_64.dmg` for an Intel Mac.
2. Open it and drag **rustle** to **Applications**.
3. The app is not signed with an Apple developer certificate, so macOS blocks the first launch.
   Open **System Settings > Privacy & Security** and choose **Open Anyway**, or run:

```sh
xattr -dr com.apple.quarantine /Applications/rustle.app
```

### Linux

**Requirements:** x86_64 with glibc 2.35 or newer (Ubuntu 22.04 or later, and recent Fedora or
Arch).

On Debian or Ubuntu, download the `.deb` and run:

```sh
sudo apt install ./rustle_0.1.0_amd64.deb
```

On other distributions, download the `.tar.gz` and run:

```sh
tar -xzf rustle-0.1.0-linux-x86_64.tar.gz
cd rustle-0.1.0-linux-x86_64
./install.sh
```

**Signing in on macOS and Linux:** there is no sign-in window. Sign in with your own browser,
then give Rustle that session's cookie as the sign-in screen describes.
## Uninstallation

### Windows

**From Windows settings**

1. Quit Rustle (including from the system tray).
2. Open **Settings > Apps > Installed apps**.
3. Find **Rustle**, choose **...**, then **Uninstall**.

**From a terminal**

```powershell
& "$env:LOCALAPPDATA\Programs\Rustle\rustle.exe" --uninstall
```

Add `--silent` to uninstall without a window.

Uninstalling removes the app, its shortcuts and its Installed apps entry. Your settings,
downloads and sign-in stay on your PC.

**Removing everything else**

1. Sign out in Rustle before uninstalling, or remove the entries named `rustle` in
   **Control Panel > Credential Manager > Windows Credentials**.
2. Delete the data folder. This also deletes downloaded songs and cannot be undone.

```powershell
Remove-Item -Recurse -Force "$env:APPDATA\rustle"
```

### macOS

Quit Rustle and drag **rustle** from Applications to the Trash. To remove your data too (this
also deletes downloaded songs and cannot be undone):

```sh
rm -rf ~/Library/Application\ Support/rustle
```

Saved sign-ins are in Keychain Access, under `rustle`.

### Linux

```sh
sudo apt remove rustle                      # installed from the .deb
~/.local/lib/rustle/install.sh --uninstall  # installed with install.sh
```

Your settings and downloads stay in `~/.local/share/rustle` until you delete that folder.
## Changelog

See [CHANGELOG.md](CHANGELOG.md). Latest, in 0.1.0:

- Smooth moving and resizing for the mini player.
- Lyrics stay put while the window is resized.
- Windows' own zoom animation for maximize and restore.
- Much lower CPU use during playback.

## Music add-ons

In **Settings > Playback > Add-ons**, choose **Add by URL**, paste an add-on's root URL or
its `manifest.json` address, then **Test** and **Save**. Rustle supports HTTP add-ons with a
searchable catalog and direct audio files. Rustle ships no add-ons and no sources; add only
services whose music you have the right to use.

## Build from source

### Windows

Needs Rust (MSVC toolchain), the Visual Studio C++ build tools and Inno Setup 6.

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

The installer is written to `dist\`. For a quick local build use
`cargo build --profile quick`.

### macOS and Linux

`cargo build --release`, then `macos/bundle.sh` or `linux/deb.sh`. The libraries Linux needs
are listed in `.github/workflows/build.yml`.

## Credits

- **Rustle** by [GadgetCue](https://github.com/gadgetcue).
- Fonts and icons keep their own licences, listed in `assets/fonts`.

## Licence and notices

Free software under the GNU General Public License v3.0; see [LICENSE](LICENSE). What the app
talks to is listed in [PRIVACY.md](PRIVACY.md).

Rustle is not affiliated with Google, YouTube or Apple. Album artwork in the screenshots
belongs to its owners.
