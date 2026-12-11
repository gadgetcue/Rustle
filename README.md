# Rustle

A fast, native music player for YouTube Music on Windows, written in Rust, with a macOS
Music style interface. No Electron, no Chromium and no web view: egui draws the interface
and rodio plays the audio.

**Made by [GadgetCue](https://github.com/gadgetcue).**

![Listen Now](docs/mockups/home.png)

| Playlist | Now playing |
| :---: | :---: |
| ![Playlist](docs/mockups/playlist.png) | ![Up next](docs/mockups/now-playing-queue.png) |

![Full player with synced lyrics (lyrics blurred in this picture)](docs/mockups/now-playing-lyrics.png)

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

## Installation

**Requirements:** Windows 10 or 11, 64-bit. No administrator rights and no other runtime
are needed.

1. Open [Releases](https://github.com/gadgetcue/Rustle/releases) and download
   `Rustle-Setup-0.1.0.exe`.
2. Run it. The installer is not code signed, so Windows SmartScreen may warn you. Choose
   **More info**, then **Run anyway**.
3. In the installer window, tick **Add a desktop shortcut** if you want one, then choose
   **Install**.
4. Open Rustle from the Start menu. Sign in from the sidebar if you want your library; the
   sign-in happens in your own browser.

Rustle is installed for your user only, in `%LOCALAPPDATA%\Programs\Rustle`.

**Silent install**

```powershell
.\Rustle-Setup-0.1.0.exe /VERYSILENT
```

**Updating:** quit Rustle and run the newer installer over the old copy. Your settings,
downloads and sign-in are kept. Rustle does not update itself.

## Uninstallation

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

## Build from source (Windows)

Needs Rust (MSVC toolchain), the Visual Studio C++ build tools and Inno Setup 6.

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

The installer is written to `dist\`. For a quick local build use
`cargo build --profile quick`.

The platform code for macOS and Linux is kept, but Rustle has only been built and tested on
Windows.

## Credits

- **Rustle** by [GadgetCue](https://github.com/gadgetcue).
- Based on [ytm-rs](https://github.com/grapedjuice/ytm-rs), Copyright (C) grapedjuice and
  contributors, modified for Rustle in December 2026.
- Fonts and icons keep their own licences, listed in `assets/fonts`.

## Licence and notices

Free software under the GNU General Public License v3.0; see [LICENSE](LICENSE). What the app
talks to is listed in [PRIVACY.md](PRIVACY.md).

Rustle is not affiliated with Google, YouTube or Apple. Album artwork in the screenshots
belongs to its owners.
