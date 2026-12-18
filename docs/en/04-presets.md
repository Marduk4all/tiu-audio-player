# 4  Sound presets

A preset combines all sound settings under one name: preamp, output stage, speaker, cable, tolerance, age, random seed, levels, speaker mix, source resistance, negative feedback, presence, shared power supply, microphonics, hum, noise and all switches of the Details tab.

**Not included:** Vinyl Stage and Tube Stage on/off, Bypass, oversampling factor, mains frequency, output headroom and limiter, display settings.

## 4.1  Built-in presets

They **approximate design types**; they are not copies of specific devices. The values are estimates; the sound has not been checked against real devices.

| Preset | Preamp, output stage, speaker | Special features (tolerance / age / hum) |
|---|---|---|
| Start preset (Welcome!) | ECC83 two stages, EL34 push-pull, bookshelf 8 Ω | mix 80 %, preamp +4 dB above default |
| Single-ended hi-fi (class A) | ECC82, EL34 single-ended, full-range 8 Ω | 40 % / 20 % / −76 dBFS |
| Push-pull hi-fi (Williamson style) | ECC83 two stages, EL34 push-pull (transformer), two-way floorstander 4 Ω | 30 % / 10 % / −84 dBFS |
| Push-pull class AB (1960s hi-fi) | ECC83 two stages, EL34 class AB, two-way floorstander 4 Ω | 10 dB negative feedback, tube rectifier (sag when loud) |
| Guitar combo style | ECC83 one stage, EL34 class AB, full-range 8 Ω | no feedback, microphonics 60 %, 70 % / 50 % / −66 dBFS |
| Small tube radio | ECC81, small transformer, full-range 8 Ω | 60 % / 60 % / −60 dBFS, microphonics 50 % |
| Tube preamp, clean (before a transistor power amp) | ECC83 two stages, direct, ideal load | speaker mix 0 %, −90 dBFS |
| Warm and saturated (single-ended, driven hard) | ECC83 one stage, EL34 single-ended, bookshelf 8 Ω | no feedback, high level |
| Aged hi-fi amplifier | ECC83 two stages, EL34 push-pull (transformer), bookshelf 8 Ω | 90 % / 80 % / −62 dBFS, microphonics 70 % |
| Neutral (hardly any colouring) | ECC83 cathode follower, direct, ideal load | tolerance and age 0, hum and noise off; reference point |

(Tolerance / age as a share of the slider, hum as a level. Negative feedback without a figure means the value of the chosen output stage.)

Checks: all name existing building blocks and cables only; each loads and sets its values (test in the player); all run stably with a music signal (finite output, peaks not above the input, level −3.4 to +0.1 dB relative to the input thanks to loudness matching). **Not checked: the sound.**

## 4.2  Your own presets

*Save as …* creates a text file:

- macOS: `~/Library/Application Support/AudioTubePlayer/presets/`
- Linux: `~/.config/AudioTubePlayer/presets/`
- Windows: `%APPDATA%\AudioTubePlayer\presets\`

The format is that of `settings.txt`, `key = value`, one line per value. Example (excerpt; preset and building-block names are stored in German):

```text
name = Gegentakt Klasse AB (Hi-Fi der 1960er)
description = Kräftiger Gegentakt-Verstärker in Klasse AB ...
preamp = ECC83, zwei Stufen
output = EL34 Gegentakt, Klasse AB
speaker = Zweiwege-Standbox 4 Ω
tolerance = 0.4
age = 0.3
seed = 1
feedback_db = -1
speaker_mix = 0.8
feat_feedback = true
```

The built-in ones are in the source code under `player/presets/*.txt`.

## 4.3  Your own tubes and circuits

Tubes, preamps, output stages and speakers are data (TOML, `tube-dsp/presets/`), not program code. Your own files are added without recompiling: create a folder and start the player with `TUBE_PRESETS=/path/to/folder`. The file format is described in [`tube-dsp/presets/README.md`](../../tube-dsp/presets/README.md).

## 4.4  Vinyl presets and overall presets

There are three kinds of presets. A **tube preset** (the ten above) sets only the tube chain, a **vinyl preset** only the record, an **overall preset** both together; the prefix `phono_` decides which keys belong to which kind. Component tolerance (`tolerance`, `age`, `seed`) belongs to the tube and is therefore part of overall presets, not of vinyl presets. If you choose a single preset, the overall preset shows *(own settings)*, and vice versa.

| Kind | Built in | Your own presets |
|---|---|---|
| Tube | 10 (see above) | folder `presets` |
| Vinyl | Start preset vinyl (Welcome!) · Vinyl: neutral · Typical MM cartridge · Fine MC cartridge · Old pressing, inner groove · Distorting cartridge · MM on tube phono stage (passive) · MM on transistor phono stage (sober) · MC with step-up transformer 1:30 · MC with step-up transformer 1:20 on tube · Warped record, heavy arm | folder `presets_phono` |
| Overall | Start preset overall (Welcome!) · Pure digital · 1960s hi-fi with a record · Warm record evening · Kitchen radio with an old record · Aged system | folder `presets_total` |

The folders are next to `settings.txt`. A vinyl preset contains cartridge, stylus, record position, limiter threshold, bass-mono limit, load, the switches and the disturbance levels (`phono_cart`, `phono_stylus`, `phono_pos`, `phono_limiter`, `phono_bassmono`, `phono_load_ohm`, `phono_load_pf`, `phono_feat_*`, `phono_rumble_db`, `phono_wow_pct`, `phono_crackle_rate`, `phono_noise_db`, `phono_arm_mass`, `phono_compliance`, `phono_warp_mm`). It does not contain whether the record is on.
