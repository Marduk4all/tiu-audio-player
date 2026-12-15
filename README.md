# TIU Audio Player

A music player with a tube-amplifier model (Rust, macOS / Linux / Windows). Plays MP3, M4A, FLAC, Ogg Vorbis, WAV and AIFF through a physically modelled signal chain: preamp tubes, output transformer with feedback loop, loudspeaker and cable, with component tolerances, ageing, warm-up and more. Every feature can be switched off individually.

Ein Musikplayer mit Röhrenverstärker-Modell (Rust, macOS / Linux / Windows). Alle Eigenheiten lassen sich einzeln abschalten. Dokumentation (Schwerpunkt Signalweg, mit Quellen): [docs/](docs/README.md). Entwicklungsverlauf mit allen Messwerten: [PLAN.md](PLAN.md).

## Build / Start

```bash
cargo run --release -p player
scripts/bundle_macos.sh    # macOS app in dist/
```

## Status

Prototype. The Mac app is ad-hoc signed only (first start: right-click, Open). Linux and Windows builds are prepared in CI but not yet tested. A phono stage is planned.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
