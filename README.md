# TIU Audio Player

*TIU = “Tools I Use”.*

**A music player that sends your music through a model of a vinyl record (cartridge, stylus, RIAA, crackle) and of a tube amplifier: preamp tubes, output transformer, feedback loop, loudspeaker and cable. Every part can be switched off individually, and a built-in blind test tells you whether you really hear the difference.**

[![Release](https://img.shields.io/github/v/release/Marduk4all/tiu-audio-player)](https://github.com/Marduk4all/tiu-audio-player/releases/latest)
[![CI](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml/badge.svg)](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

**English** · [Deutsch](README.de.md) · [Website](https://marduk4all.github.io/tiu-audio-player/)

<p align="center">
  <img src="docs/images/gui-main-en.png" width="860" alt="TIU Audio Player with the Vinyl Stage and Tube Stage switches, overall preset, library columns with queue, tube sound panel, transfer curve, frequency response, harmonics and waveform">
</p>

<p align="center">
  <a href="https://github.com/Marduk4all/tiu-audio-player/releases/latest"><b>⬇ Download the latest release</b></a> ·
  <a href="docs/en/README.md">Documentation</a> ·
  <a href="docs/en/01-signal-path.md">Signal path</a> ·
  <a href="docs/en/02-research.md">Research and sources</a> ·
  <a href="#quick-start">Quick start</a>
</p>

---

## What it does

You pick a folder of music. The player plays it and, if you like, runs the sound through a simulated record and a simulated tube amplifier. The model is not a single “warmth” effect. It is built from parts, the way a real amplifier is, and the parts can be switched on and off one by one:

- **Preamp tubes:** 12AX7, 12AU7 and 12AT7 triodes (Koren model) with cathode capacitor, coupling capacitor, input network and Miller capacitance.
- **Power stage:** EL34 and 6L6GC pentodes as single-ended, push-pull or class AB, with a phase inverter (long-tailed pair or cathodyne).
- **Output transformer:** core saturation, DC magnetisation and high-frequency resonance.
- **Negative feedback:** solved sample by sample without delay, 0 to 24 dB, with a presence control.
- **Power supply:** rectifier, reservoir capacitor and filter built from parts. Sag, hum from the supply and an optional shared supply for both channels.
- **Cable, crossover and speaker:** the amplifier sees a real load network, so the frequency response follows the speaker impedance.
- **Imperfections:** component tolerance (each channel gets slightly different parts), tube ageing, warm-up, heater hum, microphonics, hum and noise.
- **8× oversampling** as an option, for less aliasing at hard overdrive. Program-wide settings (oversampling, display, output headroom and limiter) are in the **Options** menu at the top.
- **Vinyl chain:** an optional record in front of the tube: mastering limiter, bass mono, cutting curve, stylus tracing distortion, cartridge (MM and MC, with load and cable), channel crosstalk, RIAA equalisation (ideal or as a tube preamp built from parts) and, if you like, rumble, wow and flutter, crackle and groove noise. Own switches, presets and a graph of channel separation, separate from the tube side.

## Hear it, then check it

- **Files, library and server:** browse folders in three levels (folder, subfolder, sub-subfolder, with a Back button), add them to a library sorted by tags (artist, album, track) with an artist search, or connect to a Subsonic/OpenSubsonic server such as Navidrome; queue and M3U playlists. The library stays on your computer, and the server login keeps no password.
- **Vinyl, tube sound and bypass:** vinyl and tube can be switched on and off separately, or both at once with **Bypass**, with matched loudness in every combination (the record chain also follows the music slowly), so the louder version does not win by default.
- **Output protection:** a fixed output headroom (−5 dB by default) and a true-peak limiter as the last stage. A warning lamp appears only while the limiter works.
- **Waveform:** the RMS shape of the track, scaled to its loudest point, with the title as a watermark.
- **Blind test (ABX):** you choose to compare vinyl, tube or both. A is without, B is with, X is one of them at random. After your rounds the player tells you whether you did better than guessing.
- **Live graphs:** for the tube side transfer curve, frequency response and the harmonics H2 to H9 with total distortion; for the vinyl side frequency response, tracing distortion over the record position and channel separation.
- **Presets:** separate presets for the tube side (ten) and the vinyl side (five), plus **overall presets** that set both at once (five). The ten tube presets are built-in sound presets for well-known amplifier designs (single-ended Class A, Williamson-style push-pull, 1960s class AB hi-fi, guitar-combo style, small tube radio, clean tube preamp, warm and saturated, aged, neutral) and your own, saved as text files.

<p align="center">
  <img src="docs/images/gui-details-en.png" width="420" alt="The Details tab of the vinyl chain: every quirk of the record as its own switch, in signal order, with graphs of response, tracing distortion and channel separation">
  <img src="docs/images/gui-test-en.png" width="420" alt="The blind test tab: choose vinyl, tube or both and start a listening comparison with a chosen number of rounds">
</p>

## Honest about what it is

This is a **prototype**. The model follows its equations and is tested against them, but most component values are estimates from typical data sheets, and nothing has been measured against a real amplifier. The presets approximate *design types*, not specific devices. The literature does not show that tubes sound warmer for one clear reason; it names three mechanisms (overload behaviour, high output impedance, low-order distortion), and the player models them separately so you can hear each one. See [Research and sources](docs/en/02-research.md) and [Limits](docs/en/06-limits.md).

## Quick start

**macOS (Apple Silicon):** download `TIU-Audio-Player-macos-arm64.zip` from the [latest release](https://github.com/Marduk4all/tiu-audio-player/releases/latest), unzip, and open the app. It is only ad-hoc signed: on the first start use right-click, then *Open*.

**Windows (64-bit) and Linux (x86_64):** download `TIU-Audio-Player-windows-x86_64.zip` or `TIU-Audio-Player-linux-x86_64.tar.gz` from the same release and unpack it. The packages are unsigned (Windows may warn: *More info*, *Run anyway*) and not yet tested by us on real machines. On Linux you may need `chmod +x tiu-audio-player`.

**From source (macOS, Linux, Windows):**

```bash
cargo run --release -p player
scripts/bundle_macos.sh      # macOS app in dist/
```

Open a folder (or drop it into the window) and browse it in three folder levels, add it to the **Library**, which sorts your tracks by their tags (artist, album, track), or sign in to a **Server** (Subsonic/OpenSubsonic, for example Navidrome). Double-click a track, and switch **Vinyl Stage** and **Tube Stage** on and off. Formats: MP3, M4A (AAC/ALAC), FLAC, Ogg Vorbis, WAV, AIFF. The interface is in English or German, chosen from the system language and switchable with the flags at the top.

## Documentation

| | |
|---|---|
| [Signal path](docs/en/01-signal-path.md) | Every stage from input to speaker with formulas, values and measurements |
| [Research and sources](docs/en/02-research.md) | The studies behind the model and which part answers which finding |
| [Usage](docs/en/03-usage.md) | Window, tabs, controls, blind test |
| [Presets](docs/en/04-presets.md) | Tube, vinyl and overall presets, own presets, file format |
| [Technology and tests](docs/en/05-technology.md) | Architecture, build, command-line tool |
| [Limits and outlook](docs/en/06-limits.md) | What is missing |
| [Vinyl chain](docs/en/07-vinyl.md) | The record in front of the tube: mastering, groove, cartridge, disturbances |

The documentation is in English ([docs/en](docs/en/README.md)) and [German](docs/en/README.md). The full development log (German) with all measurements is in [PLAN.md](PLAN.md).

## Roadmap

Not built yet: mistracking of the stylus. Test the Linux and Windows packages on real machines (they are built by `.github/workflows/release.yml`, unsigned).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
