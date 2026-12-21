# TIU Audio Player

*TIU = „Tools I Use“.*

**Ein Musikplayer mit schaltbarer Platten- und Röhrenverstärker-Simulation und einem Blindtest, der zeigt, ob du den Unterschied hörst.**

[![Release](https://img.shields.io/github/v/release/Marduk4all/tiu-audio-player)](https://github.com/Marduk4all/tiu-audio-player/releases/latest)
[![CI](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml/badge.svg)](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#lizenz)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

[English](README.md) · **Deutsch** · [Website](https://marduk4all.github.io/tiu-audio-player/de/)

<p align="center">
  <img src="docs/images/gui-main-de.png" width="860" alt="TIU Audio Player: Bibliotheksspalten, Warteschlange mit den fünf Streifen, Röhren-Klang-Panel und Wellenform">
</p>

<p align="center">
  <a href="https://github.com/Marduk4all/tiu-audio-player/releases/latest"><b>⬇ Herunterladen</b></a> ·
  <a href="docs/bedienung.md">Bedienung</a> ·
  <a href="docs/technik.md">Technik</a> ·
  <a href="#schnellstart">Schnellstart</a>
</p>

---

## Der Player

- **Vier Quellen:** Dateien in drei Ordnerebenen, **Audio-CD** (sektorweise gelesen, mit Auswerfen), Bibliothek nach Tags (wahlweise mit Genre-Spalte) oder Subsonic-/OpenSubsonic-Server wie Navidrome. Spaltenbreiten einstellbar.
- **Warteschlange als Monitor** im Stil der Streifen: Spalten mit Titel, Interpret, Album, Jahr und Dauer, Umsortieren per Drag and Drop, M3U-Playlists, lückenlose Wiedergabe, MP3, M4A, FLAC, Ogg, WAV, AIFF.
- **Merkt sich** den zuletzt gespielten Titel, auch auf dem Server.
- **Wellenform** mit dem Titel als Wasserzeichen.
- **Streifen** neben der Warteschlange: ein **Album**-Streifen mit Cover (eingebettet, aus dem Ordner oder vom Server) sowie Interpret, Album, Jahr, Titelzahl und Spieldauer, durch zwei schwingende Kabel mit dem Transport verbunden; dazu **Transport** (CPU-Zeiger, Interpret und Titel mit Lauftext, Quelle, Format und Datenrate mit Mono-/Stereo-Symbol, Repeat, Shuffle, *Bypass Simulation*), **Vinyl** (Platte mit Tonarm), **Röhre** (glühende Röhren, Klirrfaktor live), **Lautstärke** (Fader, Stereo-Pegel, Mute, Balance, Clip-Lampe), eine adaptive **Loudness** (Pegel hinter dem Fader, Kurven gleicher Lautstärke) und ein **True-Peak-Limiter** mit Ceiling und Release.
- **Ausgangsschutz:** Reserve und True-Peak-Limiter.
- **Dunkelmodus** (Winamp-Farben) und **Sparmodus** (Eco, Eco+: weniger Prozessorzyklen, mit ECO-Marke und Takt in GHz am CPU-Zeiger), beides unter **Optionen**.
- **Offline:** kein Konto, keine Telemetrie. Oberfläche auf Deutsch und Englisch.

<p align="center">
  <img src="docs/images/strips-de.png" width="760" alt="Warteschlange, Album mit Cover, Transport, Vinyl, Röhre, Lautstärke und Limiter, mit den Kabeln zwischen Album und Transport">
</p>

## Die Simulation

- **Plattenkette:** Mastering-Limiter, Schneidkurve, Nadelabtastung, MM-/MC-Tonabnehmer, Übersprechen, RIAA, Rumpeln, Gleichlauf, Knistern.
- **Röhrenkette:** Vorstufe 12AX7/12AU7/12AT7, Endstufe EL34/6L6GC (Eintakt, Gegentakt, Klasse AB), Ausgangsübertrager, Gegenkopplung, Netzteil, Kabel und Lautsprecher.
- **Jedes Teil ist ein Schalter**, dazu Bauteilstreuung und Röhrenalterung. Optional 8× Oversampling im Menü **Optionen**.
- **Bypass und fairer Vergleich:** gleiche Lautstärke mit und ohne jede Kette. Das Röhrenmodell schläft im langen Bypass und spart CPU.
- **Blindtest (ABX)** für Platte, Röhre oder beides, mit Urteil.
- **Live-Grafiken** und **Presets** für jede Kette und für beide zusammen.

<p align="center">
  <img src="docs/images/gui-compact-de.png" width="420" alt="Kompakte Ansicht mit Bibliothek, Warteschlange und Wellenform">
  <img src="docs/images/gui-details-de.png" width="420" alt="Reiter Feinheiten der Plattenkette: jede Eigenheit als Schalter">
</p>

<p align="center">
  <img src="docs/images/light/gui-main-de.png" width="860" alt="Helles Design">
</p>

## Ehrlich gesagt

Das Modell folgt seinen Gleichungen und ist dagegen getestet, und das Programm wurde an mehreren Systemen ausgiebig gehört. Aber die meisten Bauteilwerte sind Schätzungen, und nichts wurde an einem echten Verstärker gemessen. Quellen und Grenzen stehen in der [Technik](docs/technik.md).

## Schnellstart

**macOS (Apple Silicon):** `TIU-Audio-Player-macos-arm64.zip` aus der [neuesten Version](https://github.com/Marduk4all/tiu-audio-player/releases/latest) laden, entpacken, Rechtsklick auf die App, *Öffnen* (ad hoc signiert).

**Windows und Linux (x86_64):** zip oder tar.gz vom selben Release laden. Nicht signiert. Windows wurde auf einem echten Rechner getestet, Linux unter CachyOS. Unter Windows `TIU Audio Player.exe` starten (die App startet maximiert). Unter Linux legt `install.sh` im Paket einen Starter mit Symbol im Anwendungsmenü an (`install.sh --remove` entfernt ihn wieder).

**Aus dem Quellcode:**

```bash
cargo run --release -p player
scripts/bundle_macos.sh      # macOS-App in dist/
```

## Dokumentation

[Bedienung](docs/bedienung.md) (Fenster, Quellen, Streifen, Presets, Hörtest) · [Technik](docs/technik.md) (die ganze Signalkette mit Quellen, Architektur, Grenzen) · [English](docs/en/README.md) · [Entwicklungsverlauf](PLAN.md)

## Lizenz

Doppelt lizenziert unter [MIT](LICENSE-MIT) oder [Apache-2.0](LICENSE-APACHE), nach deiner Wahl.
