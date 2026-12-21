# TIU Audio Player

*TIU = “Tools I Use”.*

**A music player with a switchable vinyl and tube-amplifier simulation, and a blind test to check whether you hear it.**

[![Release](https://img.shields.io/github/v/release/Marduk4all/tiu-audio-player)](https://github.com/Marduk4all/tiu-audio-player/releases/latest)
[![CI](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml/badge.svg)](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

**English** · [Deutsch](README.de.md) · [Website](https://marduk4all.github.io/tiu-audio-player/)

<p align="center">
  <img src="docs/images/gui-main-en.png" width="860" alt="TIU Audio Player: library columns, queue with the five strips, tube sound panel and waveform">
</p>

<p align="center">
  <a href="https://github.com/Marduk4all/tiu-audio-player/releases/latest"><b>⬇ Download</b></a> ·
  <a href="docs/en/usage.md">Usage</a> ·
  <a href="docs/en/technology.md">Technology</a> ·
  <a href="#quick-start">Quick start</a>
</p>

---

## The player

- **Four sources:** files in three folder levels, an **audio CD** (read sector by sector, with eject), a library sorted by tags (optionally with a genre column), or a Subsonic/OpenSubsonic server such as Navidrome. Column widths are adjustable.
- **Queue as a monitor** in the style of the strips: columns with title, artist, album, year and length, reorder by drag and drop, M3U playlists, gapless playback, MP3, M4A, FLAC, Ogg, WAV, AIFF.
- **Remembers** the last played track, also on the server.
- **Waveform** with the title as a watermark.
- **Strips** next to the queue: an **album** strip with the cover (embedded, from the folder or from the server) and artist, album, year, track count and play time, connected to the transport by two swinging cables; then **transport** (CPU meter, artist and title with a ticker, source, format and bit rate with a mono/stereo symbol, repeat, shuffle, *Bypass Simulation*), **vinyl** (record with tonearm), **tube** (glowing tubes, live distortion), **volume** (fader, stereo meter, mute, balance, clip lamp), an adaptive **loudness** (level after the fader, equal-loudness contours) and a **true-peak limiter** with ceiling and release.
- **Output protection:** headroom and a true-peak limiter.
- **Dark mode** (Winamp colours) and **eco mode** (Eco, Eco+: fewer processor cycles, with an ECO marker and the clock speed in GHz at the CPU meter), both in **Options**.
- **Offline:** no account, no telemetry. English and German interface.

<p align="center">
  <img src="docs/images/strips-en.png" width="760" alt="Queue, album with cover, transport, vinyl, tube, volume and limiter, with the cables between album and transport">
</p>

## The simulation

- **Vinyl chain:** mastering limiter, cutting curve, stylus tracing, MM/MC cartridge, crosstalk, RIAA, rumble, wow and flutter, crackle.
- **Tube chain:** 12AX7/12AU7/12AT7 preamp, EL34/6L6GC output stage (single-ended, push-pull, class AB), output transformer, negative feedback, power supply, cable and speaker.
- **Every part is a switch**, plus component tolerance and tube ageing. Optional 8× oversampling in the **Options** menu.
- **Bypass and fair comparison:** equal loudness with and without each chain. The tube model sleeps in a long bypass to save CPU.
- **Blind test (ABX)** for vinyl, tube or both, with a verdict.
- **Live graphs** and **presets** for each chain and for both together.

<p align="center">
  <img src="docs/images/gui-compact-en.png" width="420" alt="Compact view with library, queue and waveform">
  <img src="docs/images/gui-details-en.png" width="420" alt="Details tab of the vinyl chain: every quirk as a switch">
</p>

<p align="center">
  <img src="docs/images/light/gui-main-en.png" width="860" alt="Light theme">
</p>

## Honest about what it is

The model follows its equations and is tested against them, and the program has been listened to extensively on several systems. But most component values are estimates and nothing was measured against a real amplifier. Sources and limits are in [Technology](docs/en/technology.md).

## Quick start

**macOS (Apple Silicon):** download `TIU-Audio-Player-macos-arm64.zip` from the [latest release](https://github.com/Marduk4all/tiu-audio-player/releases/latest), unzip, right-click the app, *Open* (ad-hoc signed).

**Windows and Linux (x86_64):** download the zip or tar.gz from the same release. Unsigned. Windows has been tested on a real machine; Linux on CachyOS. On Windows run `TIU Audio Player.exe` (the app starts maximized). On Linux, `install.sh` in the package adds a launcher with an icon to the application menu (`install.sh --remove` takes it out again).

**From source:**

```bash
cargo run --release -p player
scripts/bundle_macos.sh      # macOS app in dist/
```

## Documentation

[Usage](docs/en/usage.md) (window, sources, strips, presets, listening test) · [Technology](docs/en/technology.md) (the whole signal chain with sources, architecture, limits) · [German](docs/README.md) · [Development log (German)](PLAN.md)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
