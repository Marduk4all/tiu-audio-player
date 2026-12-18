# 5  Technology and tests

## 5.1  Architecture

The workspace has three crates: **`tube-dsp`** (tube calculation without input or output, portable to other platforms later), **`phono-dsp`** (vinyl chain; depends on `tube-dsp` and uses its oversampler, tolerance and filters) and **`player`** (interface, decoding, audio output). The vinyl chain runs before the tube in the same audio thread.

| Task | Crate |
|---|---|
| Interface | eframe / egui 0.38 |
| Folder dialog | rfd |
| Metadata | lofty |
| Decoding | symphonia |
| Sample-rate conversion | rubato |
| Buffer between threads | rtrb |
| Audio output | cpal |
| Server (Subsonic) | ureq (HTTP, rustls), serde_json, md-5 |

**Sleep mode:** If bypass stays on for more than ten seconds, the tube model stops computing (`SLEEP_AFTER_S` in `tube-dsp/src/model.rs`); only the delay keeps running so the bypass stays time-aligned. On switching back it is cleared, runs inaudibly for 0.12 s and is then faded in. A new model created in bypass (app start, a control moved) sleeps at once.

**Server:** `player/src/subsonic.rs` speaks the Subsonic protocol (JSON, token login `md5(password + salt)`), downloads tracks into a cache next to the settings and provides the columns through the `MediaSource` trait; all network access runs in its own threads.

**Threads:** the GUI thread handles the interface and track list. The decoder thread decodes, adapts the sample rate, calculates the vinyl model, the tube model, the output headroom and the limiter (`player/src/truepeak.rs`) and fills the buffer. The audio callback only reads from the buffer, without locks, memory allocation or file access. A small buffer makes controls audible quickly.

## 5.2  Structure of `tube-dsp`

| File | Contents |
|---|---|
| `tube.rs`, `triode.rs`, `table.rs` | Koren equations, characteristic tables |
| `stage.rs` | `Stage` trait, stages (triode, cathode follower, output stages, transformer, input network), `Feature` switches |
| `phase.rs` | Phase inverters |
| `supply.rs` | Power supply built from parts |
| `speaker.rs` | Load network: cable, crossover, speaker (biquad chain) |
| `interference.rs` | Hum and noise |
| `tolerance.rs` | Component tolerance and ageing |
| `oversample.rs` | 4×/8× oversampling (Kaiser FIR) |
| `model.rs` | Whole chain, negative feedback (Newton), level matching |
| `circuit.rs` | Circuits from TOML data |
| `analysis.rs` | Measurement functions (distortion, frequency response) |

Central property: every function has its own `Feature` switch (`Stage::set_feature`) so that it can be switched off individually; new functions get a switch at their position in the signal path.

## 5.2a  Structure of `phono-dsp`

| File | Contents |
|---|---|
| `model.rs` | Whole record chain (`PhonoModel`), switches (`PhonoFeature`), levels (`PhonoLevel`), settings, latency, bypass, loudness matching |
| `cutside.rs` | Mastering limiter, bass mono, vertical limit, crosstalk |
| `groove.rs` | Groove velocity, stylus tracing distortion, record position |
| `cartridge.rs` | Cartridge as an LCR network with load, distortion, values from TOML |
| `sut.rs` | MC step-up transformer (bandwidth, core) |
| `preamp.rs` | Phono preamp from parts (tube passive or with feedback, transistor) |
| `riaa.rs` | Cutting curve and equalisation (exact time constants, bilinear) |
| `disturb.rs` | Rumble, groove noise, crackle, wow and flutter |
| `biquad.rs` | Filter building blocks |
| `presets/cartridge`, `presets/stylus` | Cartridges and styli as data (TOML) |

The record chain uses `tube-dsp` for the oversampler (8×), the random tolerance and helper functions. It runs in the decoder thread **before** the tube; the bypass compensates its delay (135 samples at 48 kHz).

## 5.3  Building and testing

```bash
cargo build --release
cargo test --release --workspace      # takes over 100 s, the preset tests about 50 s
cargo test --release -p phono-dsp cpu -- --ignored --nocapture   # computing load of the record chain (about 11 to 17 % of a core)
scripts/bundle_macos.sh               # dist/TIU Audio Player.app
```

The tests check measured values against expected ones (for example the frequency response against a voltage divider within 0.25 dB, a cross-check with complex arithmetic within 0.15 dB, smoothness of the characteristics, stability of the feedback with an impulse and loud music, bit-exactness with functions switched off). Format tests with real files need `ffmpeg`. CI (`.github/workflows/ci.yml`) builds and tests on macOS, Linux and Windows. The workflow `.github/workflows/release.yml` builds the programs for macOS (Apple Silicon), Linux and Windows when a tag `v*` is set (or by hand) and attaches them to the GitHub release; they are not signed.

State of the tests (0.7.0): 83 in `phono-dsp` (plus one timing measurement, run by hand), 78 and 80 in `tube-dsp` (library and presets), 90 in the player library, 28 in the program, 7 format tests.

## 5.4  Command-line tool

`tube-dsp-cli` runs test signals through the model and prints measurements:

```bash
cargo run --release -p tube-dsp --bin tube-dsp-cli -- list
cargo run --release -p tube-dsp --bin tube-dsp-cli -- harmonics --freq 1000 --level -12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- response --level -40
cargo run --release -p tube-dsp --bin tube-dsp-cli -- alias --freq 15000 --level -6 --drive 12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- step
cargo run --release -p tube-dsp --bin tube-dsp-cli -- channels
```

`--preamp`, `--output`, `--speaker` choose the building blocks, `--tolerance` and `--seed` the spread, `--hum`, `--noise`, `--mains` the interference, `--presets FOLDER` loads your own data.

## 5.5  How each function is built

The same applies to every function: fix a measurement with a number beforehand; put the function into preset data rather than code; add a control and an explanatory text to the interface; write tests in the pattern of the existing ones; add it to the component tolerance; measure the time against the real-time limit; and run an ABX session to listen. The detailed development log with all measurements is in [`PLAN.md`](../../PLAN.md) (German).
