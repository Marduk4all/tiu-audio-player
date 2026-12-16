# 1  The simulated signal path

This chapter describes the **tube chain**, from the file to the output. When the record is on, the signal first passes the vinyl chain (chapter 7) and then arrives here. Every function can be switched off individually in the Details tab (same order there as here, top to bottom).

## 1.1  Overview

```mermaid
flowchart TD
    A[Audio file decoded, 48 kHz stereo] --> B[Preamp input level]
    B --> C[Oversampling 4x or 8x]
    C --> D[Preamp: input network, triode, cathode capacitor, coupling capacitor]
    D --> E[Output-stage level control]
    E --> F[Phase inverter, push-pull only]
    F --> G[Output tubes single-ended or push-pull]
    G --> H[Output transformer: core saturation, treble resonance]
    H -->|Negative feedback, presence| E
    N[Power supply: rectifier, filter, sag, hum] -.-> G
    H --> K[Cable, crossover, speaker]
    K --> M[Speaker mix, loudness matching]
    M --> S[Interference: hum, noise]
    S --> T[Downsampling to 48 kHz]
    T --> U[Output headroom, true-peak limiter]
```

Both channels are calculated separately. Each gets its own, slightly different component values (see 1.12).

**Calculation rate:** the tube stages run at 4 or 8 times the sample rate (192 kHz for 48 kHz playback, 384 kHz as an option), so that the harmonics created by the characteristics do not fold back at the Nyquist frequency (aliasing).

## 1.2  Oversampling

`Oversampler::with_factor(4|8)`: Kaiser FIR (β = 8) with 49·factor coefficients. The total delay stays at **48 samples** of the base rate for both factors, so that the bypass (comparison with the tube sound off) stays in time.

Measured (push-pull class AB, bookshelf speaker), difference between 4× and 8× without the fundamental: 15 kHz at drive 0.1: −98 dBc, at 0.95: −86 dBc; 5 kHz at 0.95: −49 dBc; 1 kHz at 0.95: −59 dBc. The difference lies mainly in the harmonics and grows with f². The cause identified is the frequency warping of the bilinear transform at 192 kHz, not aliasing alone (independent of the Kaiser parameter β, tested with 8 and 11). 8× needs about twice the computing time (4 s of music: 0.63 s against 1.23 s). The default remains 4×.

## 1.3  Preamp

### Triode

The triodes follow the **Koren equation** (Koren, SPICE models for vacuum tubes):

$$E_1=\frac{U_a}{k_p}\ln\left(1+e^{k_p\left(\frac{1}{\mu}+\frac{U_g}{\sqrt{k_{vb}+U_a^2}}\right)}\right),\qquad I_a=\frac{E_1^{x}}{k_{g1}}\left(1+\mathrm{sgn}(E_1)\right)$$

Catalogue (`tube-dsp/presets/tubes.toml`): 12AX7, 12AU7, 12AT7 (triodes), EL34 and 6L6GC (pentodes, also after Koren). The parameters come from Koren's table and the accompanying errata list; the EL34 line is only found there. They have not been checked against a data sheet. The 6550 is missing because the sources contradict each other.

The **load line** is solved in advance and stored as a characteristic table, so that only look-ups happen at run time. A moving operating point and sag shift the access (table with a second dimension). The table range automatically reaches the cut-off point of the tube. A soft **grid-current limit** (`grid_limit_v`, `grid_limit_soft`) prevents hard corners; a smoothness test over all preamps and drive levels guards this (a lesson from a listening test: hard table edges sounded like noise rather than saturation).

### Preamps in the catalogue

ECC83 one stage (default level −22 dB), ECC83 two stages (−6 dB), ECC81 (−15 dB), ECC82 (−6 dB) and ECC83 cathode follower (0 dB). The default levels are chosen so that each preamp produces about 0.5 % distortion at a peak of −6 dBFS, that is, starts to saturate comparably.

### Input network and Miller capacitance

Source resistance against tube and Miller capacitance forms a first-order low-pass (bilinear) before each stage. The effective capacitance follows from the small-signal gain A:

- inverting stage: C = C<sub>gk</sub> + C<sub>ga</sub>·(1 − A)
- cathode follower: C = C<sub>ga</sub> + C<sub>gk</sub>·(1 − A)

Values (from memory after data sheets, not checked against them): 12AX7 1.6/1.7 pF, 12AU7 1.6/1.5, 12AT7 2.2/1.5, EL34 15/1.1. Source resistance of the first stage 10 kΩ (adjustable, Details section 1), of the second ECC83 stage 40 kΩ. A very high source resistance (hundreds of kΩ) audibly rolls off the treble, most with the ECC83.

### Cathode capacitor (dynamics)

`cathode_cap_uf` (25 µF in the preamp presets, 100 µF in the output-stage presets, tolerance 20 %): the operating point moves with the mean anode current, time constant R<sub>k</sub>·C<sub>k</sub>. Measured at high drive: after a step the level drifts for about 80 ms and settles about 1.1 dB lower than without dynamics; no change for small signals.

### Coupling capacitor

High-pass at 15 Hz after each preamp stage. There is none before the output tubes; the last one of the preamp acts there.

### Heater hum and microphonics

- **Heater hum** (first stage only): the mains frequency itself (50 or 60 Hz), peak at the grid ECC83 60 µV, ECC81 50 µV, ECC82 40 µV; strength and phase spread with the component tolerance. Measured ECC83 two stages without signal: −100.6 dBFS rms.
- **Microphonics:** the output passes a band-pass of Q 25 at about 600 Hz (the resonance spreads by 10 % per tube) and returns as a small voltage to the grid of the input tube (strength 0.5·s², at most 0.6). The loop gain stays below 1 at the resonance, so the loop cannot build up. Measured: after a 100 ms burst at 600 Hz it rings at 7.6·10⁻⁵ (off), 9.6·10⁻⁴ (strength 30 %) and 7.7·10⁻³ (100 %).

## 1.4  Phase inverter (push-pull only)

The inverter is solved statically from tube and resistors (Koren triode, grid-current limit at the input) and folded into the characteristic table of the output stage. This gives the grid voltages of both output tubes instead of the ideal drive (x, −x). Two circuits:

- **Cathodyne** (`split_load`): anode and cathode resistor carry the same current.
- **Long-tailed pair** (`long_tailed`): two triodes with a tail resistor, optionally to a negative voltage.

Normalised to a small-signal gain of 1; the inverter overloads earlier, though, and adds its own distortion and asymmetry. Measured at 1 kHz, long-tailed pair: H2 −70 dBc at −30 dBFS, −52 dBc at −12 dBFS (−62 dBc without phase inversion). The asymmetry comes mainly from the finite tail resistor. At 100 % component tolerance the second harmonic rises in at least 3 of 4 random series.

## 1.5  Output tubes

Pentodes after Koren, as **single-ended** (`single_ended_power`) or **push-pull** (`push_pull_power`). The transformer acts as an AC load line through the operating point, which is calculated from the idle current.

| Output stage | Idle current | Load |
|---|---|---|
| EL34 single-ended, transformer | 60 mA at 350 V | 3.5 kΩ |
| EL34 push-pull, transformer | 35 mA per tube | 8 kΩ anode to anode, second tube 2 % different |
| EL34 push-pull, class AB | 12 mA per tube | as above |
| EL34 push-pull, ideal pair | – | no phase inverter, ideal drive |
| Transformer small/full range, direct | – | preamp outputs without a power tube |

Push-pull largely cancels the even harmonics, single-ended does not. "Even harmonics = warm" is too simple; this is why single-ended and push-pull are separate output stages.

## 1.6  Output transformer

- **Lower end:** second-order high-pass as a state-variable filter. The magnetising branch (band-pass part, proportional to the core flux) saturates cubically. Without saturation it equals the Butterworth high-pass (tested within 0.05 dB). Parameters: `sat_hz` (below this frequency the core saturates at `swing_v`), `swing_v` (rated peak voltage), `dc_bias` (pre-magnetisation in single-ended stages, produces even harmonics).
- **Upper end:** `high_q`, the Q of the resonance of leakage inductance and winding capacitance (0 = smooth roll-off).

Single-ended: 40 Hz at 200 V, `dc_bias` 0.25, Q 0.9. Push-pull: 22 Hz at 300 V, Q 0.8. Measured: the core distorts low tones far more than high ones (200 V: 50 Hz 5.4 %, 400 Hz 0.16 %). Single-ended chain at 40 Hz: H2 −34 dBc without the core, −26 dBc with core and pre-magnetisation. At normal level the saturation stays small; it only shows at high output-stage levels and low tones.

Not modelled: hysteresis, bandwidth saturation in the treble, dependence of the treble resonance on the load impedance.

## 1.7  Negative feedback and presence

The loop encloses the whole output stage (level control, phase inverter, output tubes, transformer) and is solved **sample by sample without delay**. The input e of the output stage follows from

$$e+\beta\,A(e)=(1+T)\,x$$

by Newton iteration over `Stage::peek` (output for an input without changing the state). 20·log₁₀(1 + T) is the value in dB; the level stays the same. A first attempt with one sample of delay was unstable from about 10 dB: at 192 kHz the delay already costs 75° of phase at 40 kHz. The delay-free solution stays stable up to 20 dB.

Measured (bookshelf, output stage +12 dB, 1 kHz): distortion falls roughly by the factor 1 + T (push-pull at −18 dBFS: 0.345 % → 0.108 % at 10 dB → 0.034 % at 20 dB). The ripple of the frequency response caused by the speaker impedance falls from 5.5 dB to 0.7 dB at 20 dB. Presets: push-pull "transformer" 6 dB, class AB 10 dB, single-ended 3 dB.

**Presence:** an RC network in the feedback branch weakens the feedback above 4 kHz down to 20 %. The return branch is F(x) = (1 − p)·x + p·LP(x) with p = 0.8·presence. Measured (EL34 push-pull, 12 dB, presence 100 % against 0): +1.4 / +4.9 / +7.3 dB at 3 / 8 / 15 kHz, bass −0.2 dB. Presence 0 is bit-identical to before.

**Limits:** in single-ended stages the loop becomes restless in the bass from about 14 dB (at 20 dB the bass rings on; an impulse decays over more than 1 s). There is no compensation capacitor and no protection against oscillation. Clipped peaks remain (push-pull at 0 dBFS: 22 % distortion); feedback does not help there.

## 1.8  Power supply

Built from parts (`supply.rs`): rectifier (tube with a drop ∝ I^(2/3) after the space-charge law, or diode with an almost fixed drop), winding resistance, reservoir capacitor C1, filter (choke with DC resistance, or resistor) and C2. The averaged supply is integrated as a system of differential equations (V1, V2, choke current) every 16 samples with the mean current. The voltage sag therefore has two time constants, and a tube sags differently from a diode. Measured 0.9 s after a load step in class AB: 0.62 dB with a tube rectifier, 0.14 dB with a diode.

**Shared supply:** a loud channel pulls the other down (class AB, 100 Hz on the left at −3 dBFS: 1 kHz on the right 0.14 dB quieter). With equal load on both channels nothing changes (within 0.01 dB).

**Hum from the supply:** the reservoir capacitor leaves a sawtooth of peak-to-peak height I/(2·f<sub>mains</sub>·C1), which the filter attenuates at twice the mains frequency by 1/|1 − ω²·L·C2 + jωR·C2|. Measured without signal: single-ended −83 dBFS (peak at 100 Hz), class AB −100 dBFS (push-pull cancels the common-mode hum).

Not modelled: individual charging pulses of the rectifier (average only), switch-on behaviour, mains voltage fluctuations.

## 1.9  Cable, crossover, speaker

The load on the amplifier is a **network** of cable (loop resistance, loop inductance, capacitance between the conductors), optional two-way crossover and driver (resonant circuit plus voice coil). `speaker.rs` derives the rational transfer function, finds zeros and poles (Durand–Kerner), maps them bilinearly and builds a chain of biquads. The output stage is treated as a voltage source with a fixed internal resistance (3 Ω full range, 5 Ω small, 0.1 Ω direct; effectively lower with feedback). The filter follows the voltage divider Z/(Z + R<sub>out</sub>) and is normalised to 0 dB at 1 kHz so that loudness stays the same.

A cross-check with independent complex arithmetic agrees within 0.15 dB in the test (8 frequencies from 20 Hz to 20 kHz, three cables, three output resistances).

Speakers: ideal, bookshelf 8 Ω, full-range 8 Ω, floorstander 4 Ω, two-way floorstander 4 Ω (impedance 27.9 / 5.9 / 11.5 / 4.1 / 6.3 Ω at 40 / 150 / 1000 / 2500 / 20000 Hz). Cables: ideal, 2.5 mm² 3 m, bell wire 5 m, thin 10 m, bad/oxidised 8 m.

Measurement (two-way speaker, level relative to 1 kHz in dB at 40/100/400/2500/8000/20000 Hz, output resistance 2 Ω): ideal +0.79 −0.73 −0.96 −1.46 −1.86 −0.34; bad cable +1.70 −1.50 −1.87 −2.96 −3.84 −2.77. A bad cable is measurable in the treble.

The **speaker mix** (Sound tab) fades between the signal before (0 %) and after (100 %) the speaker stages, so you hear what the speaker contributes. Not modelled: radiation of sound, time and phase between the drivers, heating, bi-amping, skin effect.

## 1.10  Interference

Added at the output of the circuit, in the tube part only (gone with the bypass). **Hum:** mains frequency plus harmonics, the second harmonic dominates, both channels nearly equal. **Noise:** half white, half pink, channels independent. Level as RMS in dBFS (default −80). Simplification: the level is absolute and not tied to the tube stages.

## 1.11  Behaviour of tubes over time

- **Ageing** (slider *Age*): every tube ages at a different speed (weight 0.6 to 1.4 from the random series). At age 100 % the amplification factor μ drops by 5 %, the transconductance and idle current of the output tubes by 30 % (each times the weight); noise rises by up to 6 dB. Measurement (ECC83 two stages, class AB, −30 dBFS): new −29.99 dB, age 100 % −32.6 dB.
- **Warm-up** (off by default): the level rises with 1 − e^(−t/8 s) (95 % after about 24 s), gain ∝ degree of warm-up^1.5. Simplification: a level curve, not a changing tone colour.

## 1.12  Component tolerance

All tolerances depend on the slider *Component tolerance* (0 to 100 %). At 100 % (1 σ, limited at ±2 σ): tube amplification factor 4 %, transconductance 8 %, supply voltage and resistors 2.5 %, grid bias 5 %, coupling-capacitor corner frequency 10 %, transformer corner frequencies 8 %, output resistance 5 %, speaker: resistance 3 %, resonance 4 %, Q 8 %, inductance 5 %, crossover parts 3 to 10 %; power supply: drop 15 %, winding 10 %, C1 and C2 20 %. The values are reproducible through the seed (*Re-roll* draws a new one). At tolerance 0 both channels are bit-identical.

## 1.13  Loudness matching and bypass

Tube model and bypass are matched to the same loudness (matched at −20 dBFS over the whole chain). Otherwise the louder one almost always wins the comparison. The bypass is cross-faded and delay-compensated (48 samples), so it switches without a click. The vinyl chain has its own loudness matching ([chapter 7](07-vinyl.md)).

## 1.14  Output headroom and limiter (true peak)

Behind both chains a true-peak limiter is the last stage, so that nothing clips digitally, not even with a badly chosen preset. It comes from TIU Audio Leveler: peaks between the samples are detected with 8× interpolation, the gain drops ahead of the peak with 5 ms of look-ahead, the release takes 100 ms. The ceiling is −0.5 dBTP; at normal levels it does nothing. The stage delays the sound by about 5 ms (also when switched off, so that nothing shifts when toggling). Before it sits a fixed output headroom (Details, *Output*, default −5 dB, adjustable from −12 to 0 dB). It acts equally on record, tube and bypass, so that an A/B comparison stays at equal loudness and the limiter normally never has to act. The lamp is invisible while the limiter does nothing. When it reduces by at least 0.1 dB, a red **LIMIT** lamp appears at the top next to the CPU indicator (held for 1.5 s, with the largest reduction in dB). The limiter can be switched off under *Output* in the Details tab, for example to measure the unrestrained signal.
