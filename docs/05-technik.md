# 5  Technik und Tests

## 5.1  Architektur

Der Workspace hat drei Crates: **`tube-dsp`** (Röhrenrechnung, ohne Ein-/Ausgabe, später auf andere Plattformen übertragbar), **`phono-dsp`** (Phono-Strecke, hängt von `tube-dsp` ab und nutzt dessen Oversampler, Streuung und Filter) und **`player`** (Oberfläche, Dekodierung, Audioausgabe). Die Phono-Strecke läuft vor der Röhre im selben Audio-Thread.

| Aufgabe | Crate |
|---|---|
| Oberfläche | eframe / egui 0.38 |
| Ordnerdialog | rfd |
| Metadaten | lofty |
| Dekodierung | symphonia |
| Abtastratenwandlung | rubato |
| Puffer zwischen Threads | rtrb |
| Audioausgabe | cpal |

**Threads:** Der GUI-Thread bedient Oberfläche und Titelliste. Der Decoder-Thread dekodiert, passt die Abtastrate an, rechnet das Röhrenmodell und füllt den Puffer. Der Audio-Callback liest nur aus dem Puffer, ohne Sperren, Speicheranforderungen oder Dateizugriffe. Ein kleiner Puffer sorgt dafür, dass Regler schnell hörbar wirken.

## 5.2  Aufbau von `tube-dsp`

| Datei | Inhalt |
|---|---|
| `tube.rs`, `triode.rs`, `table.rs` | Koren-Gleichungen, Kennlinientabellen |
| `stage.rs` | `Stage`-Trait, Stufen (Triode, Kathodenfolger, Endstufen, Übertrager, Eingangsnetzwerk), `Feature`-Schalter |
| `phase.rs` | Phasenumkehrstufen |
| `supply.rs` | Netzteil aus Bauteilen |
| `speaker.rs` | Lastnetzwerk: Kabel, Weiche, Lautsprecher (Biquad-Kette) |
| `interference.rs` | Brummen und Rauschen |
| `tolerance.rs` | Bauteilstreuung und Alterung |
| `oversample.rs` | 4×/8×-Oversampling (Kaiser-FIR) |
| `model.rs` | Gesamtkette, Gegenkopplung (Newton), Pegelabgleich |
| `circuit.rs` | Schaltungen aus TOML-Daten |
| `analysis.rs` | Messfunktionen (Klirr, Frequenzgang) |

Zentrale Eigenschaft: Jede Funktion ist ein eigener `Feature`-Schalter (`Stage::set_feature`), damit sie sich einzeln abschalten lässt; neue Funktionen bekommen einen Schalter in ihrer Signalposition.

## 5.3  Bauen und Testen

```bash
cargo build --release
cargo test --release --workspace      # dauert über 100 s, Preset-Tests etwa 50 s
scripts/bundle_macos.sh               # dist/TIU Audio Player.app
```

Die Tests prüfen Messwerte gegen erwartete Werte (zum Beispiel Frequenzgang gegen Spannungsteiler auf 0,25 dB, Gegenprobe mit komplexer Rechnung auf 0,15 dB, Glattheit der Kennlinien, Stabilität der Gegenkopplung mit Impuls und lauter Musik, Bitgleichheit bei ausgeschalteten Funktionen). Format-Tests mit echten Dateien brauchen `ffmpeg`. Die CI (`.github/workflows/ci.yml`) baut und testet auf macOS, Linux und Windows.

## 5.4  Kommandozeilenwerkzeug

`tube-dsp-cli` rechnet Testsignale durch das Modell und gibt Messwerte aus:

```bash
cargo run --release -p tube-dsp --bin tube-dsp-cli -- list
cargo run --release -p tube-dsp --bin tube-dsp-cli -- harmonics --freq 1000 --level -12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- response --level -40
cargo run --release -p tube-dsp --bin tube-dsp-cli -- alias --freq 15000 --level -6 --drive 12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- step
cargo run --release -p tube-dsp --bin tube-dsp-cli -- channels
```

`--preamp`, `--output`, `--speaker` wählen Bausteine, `--tolerance` und `--seed` die Streuung, `--hum`, `--noise`, `--mains` die Störungen, `--presets ORDNER` lädt eigene Daten.

## 5.5  Vorgehen je Funktion

Für jede Funktion gilt dasselbe: vorab eine Messung mit Zahl festlegen, die Funktion als Preset-Daten statt im Code verankern, Regler und Erklärtext in der Oberfläche, Tests im Muster der bisherigen, Eintrag in die Bauteilstreuung, Zeitmessung gegen die Echtzeitgrenze und ein ABX-Durchlauf zum Hören. Der ausführliche Entwicklungsverlauf mit allen Messwerten steht in [`PLAN.md`](../PLAN.md).
