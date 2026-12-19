# Technology

This chapter walks once through the **whole signal chain**, from the audio file to the output: first the vinyl record, then the tube hi-fi chain. For every stage it says what happens in real equipment, where that knowledge comes from, how the player models it and what the tests measure. How to operate the program is in [Usage](usage.md).

## Honest status

- **The model follows its formulas, not a particular device.** The tests show that every stage hits the calculation it is based on. There are **no reference measurements on real amplifiers, cartridges or records.** Component values are estimates or typical data-sheet values; where a value comes from a source, this is stated.
- **The program has been listened to extensively.** It has since run on several computers and systems (macOS, Windows, Linux) in long sessions, and was listened to, tested and cleaned of bugs. That is a practical test of stability and audibility, **not an assessment against real equipment**.
- **The sources are only partly read.** For most AES papers only the abstracts were seen; none of it was verified by us. The tables give what was recorded about the papers. No links or DOI numbers are given that have not been checked.
- **The yardstick is listening.** If you hear a difference, confirm it in the [listening test](usage.md#listening-test-abx).

## What the research says

A study that cleanly shows “tubes sound warmer, and for this reason” is not known. The literature names three mechanisms, working to different degrees depending on device and level:

1. **overload behaviour** (soft or hard limiting),
2. **high output impedance** (the frequency response follows the speaker impedance),
3. **low-order distortion** (above all with no or little feedback).

In the linear range and with the same frequency response the differences become very small. So the project does not claim to produce “the tube sound”. It models the mechanisms one by one, makes each one switchable and offers a blind test with which you can check for yourself whether you hear the difference. The same goes for vinyl: the sources mostly support the **order of magnitude** of an effect, not the numbers in the model.

## The signal chain

```mermaid
flowchart TD
    A[Audio file, decoded, 48 kHz stereo] --> P1
    subgraph Vinyl [Vinyl, 8x oversampling]
    P1[Mastering limiter] --> P2[Cutting: RIAA pre-emphasis, mono bass, vertical limit]
    P2 --> P3[Groove: stylus tracing distortion, crosstalk]
    P3 --> P4[Cartridge: distortion, resonance with load, tonearm]
    P4 --> P5[Disturbances: rumble, groove noise, crackle, wow and flutter]
    P5 --> P6[MC transformer, MC only]
    P6 --> P7[Phono preamp: RIAA equalisation]
    end
    P7 --> B[Preamp input level]
    B --> C
    subgraph Tube [Tube, 4x or 8x oversampling]
    C[Input network, Miller capacitance] --> D[Triode, cathode and coupling capacitor]
    D --> E[Phase inverter, push-pull only]
    E --> F[Output tubes]
    F --> G[Output transformer]
    G -->|feedback, presence| E
    N[Power supply: rectifier, filtering, sag, hum] -.-> F
    G --> K[Cable, crossover, speaker]
    K --> S[Disturbances: hum, noise]
    end
    S --> T[Loudness match, downsampling to 48 kHz]
    T --> U[Output headroom, true-peak limiter]
```

Both channels are calculated separately and get their own, slightly different component values. Vinyl and tube can be switched off individually; the **bypass** skips both and is matched in loudness and delay. Every quirk described below has its own switch in the *Details* tab, in the same order as here.

---

# Part 1: The vinyl record

The vinyl chain stands in front of the tube chain and models what happens between a digital master and the input of an amplifier. The file counts as the digital master; what the record makes of it is the model. It is calculated with **8× oversampling** (384 kHz at 48 kHz): at 4× the error of the bilinear transform at 20 kHz was 0.3 dB, at 8× below 0.1 dB. Both channels run together because mono bass, vertical limit and crosstalk couple them. The chain is delayed by 135 samples (about 2.8 ms); the bypass compensates for this.

The distortions sit between pre-emphasis and equalisation. The equalisation lifts the lows and lowers the highs; so tracing distortion hits the boosted highs, and groove noise gets darker, just like on a real record.

## 1.1  Mastering: limiter

**Background.** Whoever cuts a record must limit loud peaks, otherwise the stylus jumps out of the groove (Sound on Sound; Frayne and Davis).
**Model.** A peak limiter before cutting, both channels linked, no look-ahead: threshold −12 to 0 dB (default −3 dB), attack 0.2 ms, release 0.15 s. Peaks may briefly exceed it by a few per cent.

## 1.2  Cutting: RIAA, mono bass, vertical limit

**RIAA pre-emphasis.** When cutting, the bass is lowered (otherwise the grooves would be too wide) and the treble raised (to cover the groove noise); on playback the equalisation reverses this. The curve is defined by three time constants: 3180, 318 and 75 µs. The model cuts with the exact inverse of the nominal equalisation.

**Mono bass.** Strong out-of-phase bass moves the stylus vertically and is hard to cut; so in the studio the bass is often cut in mono. Model: the difference L−R is removed below a corner (4th-order Butterworth high-pass on L−R, 60 to 300 Hz, default 150 Hz).

**Vertical limit.** L−R is the vertical deflection of the stylus; the vertical cutting angle limits the level (Bastiaans: 10° corresponds to −3 dB). Model: the integral of L−R is softly limited to 30 µm (leak at 5 Hz).

Mono signals stay untouched by mono bass, vertical limit and crosstalk (tested to 0.3 dB, both channels equal).

## 1.3  Groove and stylus: tracing distortion

**Background.** The stylus has a radius and does not follow the groove point by point. This produces distortion that grows with frequency and level and increases towards the inner groove, because the groove speed drops there (Jovanovic 2023, Tracing Distortion).
**Model.** To second order in the parallel curve of the groove, `u = v + d/dt[r·v²/(2·v_x²)]`, hence `HD2 = r·V·ω/(2·v_x²)`: the distortion grows with frequency and level and falls with the square of the groove speed `v_x`. This is about 51 cm/s on the outside and 21 cm/s on the inside (33⅓ rpm, groove radius 146 to 60 mm); the **record position** sets where the stylus runs. Level mapping: 0 dBFS at 1 kHz = 20 cm/s peak. The addition is softly limited to 30 % of full scale.

| Stylus | Radius |
|---|---|
| Spherical | 18 µm |
| Elliptical (default) | 8 µm |
| Line contact | 4 µm |

**Not modelled:** the stylus jumping (mistracking).

## 1.4  Cartridge

**Background.** Electrically a cartridge is a network of coil inductance, coil resistance, load resistance and the capacitance of cable and input; its frequency response depends on load and cable (Elliott; audioXpress). With an MC the load has practically no influence on the frequency response (Stereophile). Cartridges distort, mostly in the second harmonic, about 1 % on average (Hi-Fi World, measurements); some systems show odd harmonics above about 10 cm/s (Stereophile, Decca).

**Model.** Equivalent circuit `H(s) = 1/(1 + R/Rl + s(L/Rl + R·C) + s²·L·C)`, normalised to 0 dB at 1 kHz. With an MM the coil forms a resonant circuit with the capacitance (a lift before the roll-off); with an MC the resonance lies far above the audible range, and the load affects practically only the level.

| Type | Coil | Default load | 2nd / 3rd harmonic | Channel separation 1 kHz / 10 kHz |
|---|---|---|---|---|
| MM, standard | 500 mH, 1200 Ω | 47 kΩ, 200 pF | 0.7 % / – | 28 / 18 dB |
| MM, high inductance | 700 mH, 1800 Ω | 47 kΩ, 300 pF | 0.7 % / – | 26 / 16 dB |
| MC, low impedance | 15 µH, 6 Ω | 100 Ω | 0.4 % / – | 30 / 22 dB |
| MC, medium impedance | 100 µH, 40 Ω | 1 kΩ | 0.4 % / – | 30 / 22 dB |
| MM, odd harmonics | like MM standard | 47 kΩ, 200 pF | 0.05 % / 1.5 % above 10 cm/s | 28 / 18 dB |

The distortion values refer to 5 cm/s (second) and 20 cm/s (third harmonic). With an elliptical stylus at −12 dBFS and 1 kHz this adds up to about 1 % second harmonic. The distortion is an even part `c₂·v²` (DC-free through a high-pass at 10 Hz) and an odd part `c₃·v·e(v)²` with a soft threshold.

**Crosstalk.** The channel separation of a record is at most about 30 dB (phys.org: about 70 dB dynamic range). Per target channel a share of the other is added, at 1 kHz with the value in the table, larger towards high frequencies (second high-pass at 6 kHz; the shape is an assumption). The normalisation keeps a mono signal at the same level.

## 1.5  Tonearm

**Background.** The effective mass of arm and cartridge springs on the stylus suspension and forms a bass resonance that one wants at 8 to 12 Hz.
**Model.** `f₀ = 1000 / (2π·√(M·C))` with M in g and C in µm/mN (18 g and 15 µm/mN give about 9.7 Hz). The cartridge delivers the motion of the stylus against the arm, which is a second-order high-pass `s²/(s² + s·ω₀/Q + ω₀²)` with Q = 2.5 (assumption). It acts on everything the stylus tracks, music and disturbances alike, before the equalisation. At 20 Hz the default lifts by about 2 dB; more important is what below 20 Hz runs into the tube chain and loads the output transformer there.

## 1.6  Record disturbances

All five start **on** and can be switched individually. They are injected after the cartridge and **before** the equalisation, as they arise in the groove. The levels are assumptions.

| Disturbance | Model | Level |
|---|---|---|
| **Warp** | velocity of the wave: fundamental 0.556 Hz (one revolution) and harmonics up to 9 Hz with height 1/k²; out of phase (vertical), 20 % in phase | fundamental 0 to 2 mm, default 0.5 mm |
| **Rumble** | white noise through a 6 to 40 Hz band-pass; 30 % of the power equal in both channels | −80 to −30 dB, default −60 dB (before equalisation; −41 dB at the output) |
| **Wow and flutter** | time-varying delay of both channels, cubic interpolation: wow at the rotation frequency 0.556 Hz plus 30 % double frequency (eccentricity), flutter as noise around 8 Hz at 35 % of the wow size | 0 to 0.3 % peak speed deviation, default 0.1 % |
| **Crackle** | random single impulses (Poisson), level uniform in dB over 30 dB, left, right or 40 % in both | 0 to 40 per second, default 4; largest impulse −20 dBFS |
| **Groove noise** | white noise, 30 % equal in both channels | −80 to −40 dB, default −62 dB (−65.6 dB at the output) |

The random sequences depend on the tolerance seed (“Roll dice” changes it).

## 1.7  MC transformer (MC only)

**Background.** An MC delivers only a few tenths of a millivolt; a transformer raises that in front of the preamp. It brings its own band limits and core distortion.
**Model.** Selectable: **Ideal**, **1:10**, **1:20**, **1:30**. The cartridge sees 47 kΩ/n² as termination (470 Ω, 118 Ω, 52 Ω). MC output voltage (assumption): 0.3 mV (low) and 0.5 mV (medium impedance) at 5 cm/s. Secondary side (the same for all ratios): 200 H, leakage inductance 20 mH, winding capacitance 150 pF, 800 Ω; primary winding 1 Ω.

| Switch | Effect | Examples |
|---|---|---|
| **Band limits** | low end: high-pass from primary inductance (200 H/n²) and the resistance in front; top end: second-order low-pass from coil, leakage inductance and capacitances | lower limit 0.5 Hz (1:10) to 4 Hz (1:30, 6 Ω); +0.8 dB at 20 kHz (6 Ω) |
| **Core distortion** | magnetising current grows with the square of the flux, its voltage drop gives odd harmonics | third harmonic at 20 Hz and −19 dB: 0.02 % (1:10), 1.4 % (1:30); below 0.01 % at 200 Hz |

Not modelled: self-noise, hysteresis and remanence.

## 1.8  Phono preamp and RIAA equalisation

**Background.** The preamp amplifies the tiny voltage and reverses the RIAA pre-emphasis. There are two ways to build the curve: passively between two stages or in the feedback; both deviate slightly from the ideal curve in nominal values. No reliable study on the audibility of the RIAA equalisation itself was found; in the model only the component tolerance affects it.

**Ideal.** Three R-C sections (C = 10 nF; R = 318 kΩ, 31.8 kΩ, 7.5 kΩ), normalised to 0 dB at 1 kHz; tolerance resistors 1 %, capacitors 3 %. An exact digital inverse would have a pole at half the sample rate that never decays (a jump when changing a preset would ring forever). So the roots are at z = −0.999 instead of −1 (decay time 2.6 ms at 384 kHz); in the audible range this changes the frequency response by less than 0.02 dB.

**Tube.** Two triodes (ECC83-like, 250 V, 100 kΩ anode resistor). 20 cm/s peak corresponds to 20 mV (MM, 5 mV at 5 cm/s).

| Design | Network | Deviation from RIAA | Second harmonic (5 mV, 1 kHz) |
|---|---|---|---|
| **Passive** | between the stages: 220 kΩ in series, 30 kΩ + 10 nF and 3.6 nF to ground | up to +0.3 dB (100 to 400 Hz) | about 0.16 % |
| **Feedback** | from output to cathode (2.2 kΩ): 1 MΩ ‖ 3.3 nF in series with 82 kΩ ‖ 910 pF | −0.7 dB at 40 Hz, +0.2 dB at 16 kHz | below 0.001 % |

**Transistor.** Two directly coupled stages on 24 V (quiescent currents 100 µA and 1 mA, current gain 300), equalisation from output to emitter (390 Ω). The characteristics are exponential, the loop is solved per sample. Nominal values: −0.25 dB at 40 Hz, +0.1 dB at 16 kHz, second harmonic about 0.002 %. The output limits at about ten times full scale; for the tube on 250 V the limit is much higher.

Three switches (tube and transistor): **input capacitance** of the preamp (in addition to the load; with an MM the treble resonance drops), **noise** (1.5 µV tube, 0.8 µV transistor at the input, 20 kHz bandwidth) and **distortion** (the curved characteristics; off, the stages amplify linearly). The **equalisation deviation** lets resistors (1 %), capacitors (3 %), amplification factor (4 %) and transconductance (8 %) vary per channel, for the transistor current gain (24 %) and quiescent currents (8 %).

## 1.9  Loudness match of the vinyl

As with the tube, the vinyl matches its loudness to the bypass so that “on” and “off” can be compared at equal volume (otherwise the louder one almost always wins). The match is a fixed gain recalculated at every change and following softly. It determines the RMS value of music from the frequency response of the whole chain, with equal energy per octave between 60 Hz and 10 kHz. In addition a slow tracking (time constant about 4 s, at most ±3 dB) compensates for losses that depend on the programme, above all mono bass and crosstalk: on real music this loss was up to 0.9 dB, with the tracking it stays below 0.2 dB. A test measures all four combinations of vinyl and tube with music of equal octave energy: the deviation is below 0.1 dB.

---

# Part 2: The tube hi-fi chain

## 2.1  Oversampling

The tube stages run at 4 or 8 times the sample rate (192 kHz at 48 kHz playback, 384 kHz with the option) so that the harmonics created by the characteristics do not fold back at the Nyquist frequency (aliasing). Implemented with a Kaiser FIR (β = 8) with 49·factor coefficients; the total delay stays **48 samples** for both factors so that the bypass stays in time.

Measured (push-pull class AB, bookshelf speaker), difference between 4× and 8× without the fundamental: 15 kHz at drive 0.1: −98 dBc, at 0.95: −86 dBc; 5 kHz at 0.95: −49 dBc; 1 kHz at 0.95: −59 dBc. The difference lies mainly in the harmonics and grows with f². The cause was identified as the frequency warping of the bilinear transform at 192 kHz, not aliasing alone. 8× takes about twice the computing time; the default stays 4×.

## 2.2  The triode: Koren model

**Background.** The tube is the source of low-order distortion and soft overload (Hamm 1973; Barbour 1998). A device model must describe the characteristic accurately enough and smoothly. Koren published equations for SPICE for this.
**Model.**

$$E_1=\frac{U_a}{k_p}\ln\left(1+e^{k_p\left(\frac{1}{\mu}+\frac{U_g}{\sqrt{k_{vb}+U_a^2}}\right)}\right),\qquad I_a=\frac{E_1^{x}}{k_{g1}}\left(1+\mathrm{sgn}(E_1)\right)$$

Catalogue (`tube-dsp/presets/tubes.toml`): 12AX7, 12AU7, 12AT7 (triodes), EL34 and 6L6GC (pentodes, also after Koren). The parameters come from Koren's table and its list of corrections; the EL34 row is only there. They are not checked against data sheets. The 6550 is missing because the sources contradict each other.

The **load line** is solved in advance and stored as a characteristic table so that at run time only a look-up is needed. A moving operating point and sag shift the access (table with a second dimension). A soft **grid-current limit** prevents hard edges; a smoothness test over all preamps and drive levels guards this. The lesson from a listening test: hard table edges sounded like disturbance instead of saturation, in line with the findings that soft clipping disturbs little and hard clipping a lot (Tan, Moore et al. 2003/04).

**Preamps in the catalogue:** ECC83 one stage (default level −22 dB), ECC83 two stages (−6 dB), ECC81 (−15 dB), ECC82 (−6 dB), ECC83 cathode follower (0 dB). The default levels are chosen so that every preamp produces about 0.5 % distortion at a peak of −6 dBFS, i.e. starts to saturate comparably.

## 2.3  Input network and Miller capacitance

**Background.** The grid-anode capacitance appears at the input enlarged by the gain (Miller effect). With the source resistance it forms a low-pass.
**Model.** A first-order low-pass (bilinear) in front of every stage. The effective capacitance follows from the small-signal gain A:

- inverting stage: C = C<sub>gk</sub> + C<sub>ga</sub>·(1 − A)
- cathode follower: C = C<sub>ga</sub> + C<sub>gk</sub>·(1 − A)

Tube capacitances (from memory after data sheets, not checked): 12AX7 1.6/1.7 pF, 12AU7 1.6/1.5, 12AT7 2.2/1.5, EL34 15/1.1. Source resistance of the first stage 10 kΩ (adjustable), of the second ECC83 stage 40 kΩ. A very high source resistance (hundreds of kΩ) lets the treble drop audibly, most with the ECC83.

## 2.4  Cathode capacitor, coupling capacitor

**Cathode capacitor.** The operating point moves with the mean anode current, time constant R<sub>k</sub>·C<sub>k</sub> (25 µF in the preamp presets, 100 µF in the output-stage presets, tolerance 20 %). Measured at strong drive: after a jump the level drifts for about 80 ms and settles about 1.1 dB lower; no change for small signals.

**Coupling capacitor.** High-pass at 15 Hz after each preamp stage. None stands in front of the output tubes; there the last of the preamp acts.

## 2.5  Heater hum and microphony

- **Heater hum** (first stage only): mains frequency (50 or 60 Hz), peak at the grid ECC83 60 µV, ECC81 50 µV, ECC82 40 µV; strength and phase vary. Measured ECC83 two stages without signal: −100.6 dBFS rms.
- **Microphony:** the output runs through a band-pass of Q 25 at about 600 Hz (resonance varies 10 % per tube) and returns as a small voltage to the grid of the input tube (strength 0.5·s², at most 0.6). The loop gain stays below 1 at the resonance, so the loop cannot build up. Measured: after a 100 ms burst at 600 Hz it rings on with 7.6·10⁻⁵ (off), 9.6·10⁻⁴ (strength 30 %) and 7.7·10⁻³ (100 %).

## 2.6  Phase inverter (push-pull only)

**Background.** A push-pull output stage needs two out-of-phase signals. The inverter supplies them, but overloads earlier and brings its own distortion and imbalance.
**Model.** The stage is solved statically from tube and resistors (Koren triode, grid-current limit at the input) and folded into the characteristic table of the output stage. That yields the grid voltages of both output tubes instead of the ideal drive (x, −x). Two circuits:

- **Cathodyne** (`split_load`): anode and cathode resistor carry the same current.
- **Long-tailed pair** (`long_tailed`): two triodes with a tail resistor, optionally against a negative voltage.

Measured at 1 kHz, long-tailed pair: H2 −70 dBc at −30 dBFS, −52 dBc at −12 dBFS (without inverter −62 dBc). The imbalance comes mainly from the finite tail resistance. At 100 % tolerance the second harmonic rises in at least 3 of 4 random series.

## 2.7  Output tubes

**Background.** “Even harmonics = warm” is too simple: push-pull output stages cancel the even parts largely, single-ended ones do not (Barbour 1998). That is why both designs are separate output stages.
**Model.** Pentodes after Koren, as **single-ended** (`single_ended_power`) or **push-pull** (`push_pull_power`). The transformer acts as an AC load line through the quiescent point; the operating point is calculated from the quiescent current.

| Output stage | Quiescent current | Load |
|---|---|---|
| EL34 single-ended, transformer | 60 mA at 350 V | 3.5 kΩ |
| EL34 push-pull, transformer | 35 mA per tube | 8 kΩ anode to anode, second tube 2 % different |
| EL34 push-pull, class AB | 12 mA per tube | as above |
| EL34 push-pull, ideal pair | – | without inverter, ideal drive |
| Transformer small/full range, direct | – | preamp outputs without power tube |

## 2.8  Output transformer

**Background.** The transformer matches the high-impedance tube to the low-impedance speaker. At the bottom the core saturates, at the top leakage inductance and winding capacitance determine a resonance (Barbour 1998).
**Model.**

- **Lower side:** second-order high-pass as a state-variable filter. The magnetising branch (proportional to the core flux) saturates cubically. Without saturation it equals the Butterworth high-pass (tested to 0.05 dB). Parameters: `sat_hz` (below this frequency the core saturates at `swing_v`), `swing_v`, `dc_bias` (bias in single-ended designs, creates even harmonics).
- **Upper side:** `high_q`, the Q of the resonance (0 = smooth roll-off).

Single-ended: 40 Hz at 200 V, `dc_bias` 0.25, Q 0.9. Push-pull: 22 Hz at 300 V, Q 0.8. Measured: the core distorts low notes far more than high ones (200 V: 50 Hz 5.4 %, 400 Hz 0.16 %). Single-ended chain 40 Hz: H2 −34 dBc without core, −26 dBc with core and bias. At normal level the saturation stays small; it shows only at large levels and low notes.

**Not modelled:** hysteresis, load dependence of the treble resonance.

## 2.9  Feedback and presence

**Background.** Feedback lowers distortion and output impedance. Without it (or with little) the low-order distortion remains, and the frequency response follows the speaker impedance (Bussey & Haigler 1981; Barbour 1998).
**Model.** The loop encloses the whole output stage (level control, phase inverter, output tubes, transformer) and is solved **per sample without delay**. The output-stage input e follows from

$$e+\beta\,A(e)=(1+T)\,x$$

with Newton iteration. 20·log₁₀(1 + T) is the value in dB; the level stays the same. A first attempt with one sample of delay was unstable from about 10 dB: at 192 kHz the delay costs 75° of phase at 40 kHz. The delay-free solution stays stable up to 20 dB.

Measured (bookshelf speaker, output stage +12 dB, 1 kHz): distortion falls by about the factor 1 + T (push-pull at −18 dBFS: 0.345 % → 0.108 % at 10 dB → 0.034 % at 20 dB). The ripple range of the frequency response caused by the speaker impedance falls from 5.5 dB to 0.7 dB at 20 dB. Defaults: push-pull “transformer” 6 dB, class AB 10 dB, single-ended 3 dB.

**Presence.** An RC element in the feedback path weakens the feedback above 4 kHz down to 20 %: feedback path F(x) = (1 − p)·x + p·LP(x) with p = 0.8·presence. Measured (EL34 push-pull, 12 dB, presence 100 % versus 0): +1.4 / +4.9 / +7.3 dB at 3 / 8 / 15 kHz, bass −0.2 dB.

**Limits.** With single-ended designs the loop becomes restless in the bass from about 14 dB (at 20 dB the bass rings). There is no compensation capacitor and no protection against oscillation. Clipped peaks remain (push-pull at 0 dBFS: 22 % distortion); the feedback no longer helps there.

## 2.10  Power supply

**Background.** Under load the supply voltage drops (sag), differently depending on the rectifier; the filtering leaves residual hum at twice the mains frequency.
**Model.** Built from components (`supply.rs`): rectifier (tube with drop ∝ I^(2/3) after the space-charge law, or diode with almost fixed drop), winding resistance, reservoir capacitor C1, filter section (choke or resistor) and C2. The averaged supply is advanced as a differential-equation system every 16 samples with the mean current. So the sag has two time constants, and a tube sags differently from a diode (after a 0.9 s load step in class AB: 0.62 dB with tube rectifier, 0.14 dB with diode).

**Shared supply.** A loud channel pulls the other down (100 Hz on the left at −3 dBFS: right 1 kHz signal 0.14 dB quieter). With equal load nothing changes.

**Supply hum.** The reservoir capacitor leaves a sawtooth with the height I/(2·f<sub>mains</sub>·C1), the filter section attenuates it at twice the mains frequency with 1/|1 − ω²·L·C2 + jωR·C2|. Measured without signal: single-ended −83 dBFS (peak at 100 Hz), class AB −100 dBFS (push-pull cancels the common-mode hum).

**Not modelled:** the individual charging pulses of the rectifier (mean only), switch-on behaviour, mains voltage fluctuations.

## 2.11  Cable, crossover and speaker

**Background.** A tube output stage has a high output resistance (Bussey & Haigler 1981: above 5 Ω versus below 0.1 Ω for a transistor). A speaker is not a resistive load, its impedance swings widely; with a high output resistance the level follows this curve. After equalising the frequency response the differences in that study were subtle. This effect is the best supported and was therefore built first.
**Model.** The load on the amplifier is a **network** of cable (loop resistance, inductance, capacitance), optional two-way crossover and driver (resonant circuit plus voice coil). `speaker.rs` calculates the transfer function from it, finds zeros and poles (Durand–Kerner), maps them bilinearly and builds a chain of biquads. The output stage is a voltage source with a fixed internal resistance (3 Ω full range, 5 Ω small, 0.1 Ω direct; effectively lower with feedback). The filter follows the voltage divider Z/(Z + R<sub>out</sub>) and is normalised to 0 dB at 1 kHz. A cross-check with an independent complex calculation agrees in the test to 0.15 dB (8 frequencies, three cables, three output resistances).

Speakers: ideal, bookshelf 8 Ω, full-range 8 Ω, floor-standing 4 Ω, two-way floor-standing 4 Ω (impedance 27.9 / 5.9 / 11.5 / 4.1 / 6.3 Ω at 40 / 150 / 1000 / 2500 / 20000 Hz). Cables: ideal, 2.5 mm² 3 m, bell wire 5 m, thin 10 m, poor/oxidised 8 m.

Measurement (two-way speaker, level relative to 1 kHz at 40/100/400/2500/8000/20000 Hz, output resistance 2 Ω): ideal +0.79 −0.73 −0.96 −1.46 −1.86 −0.34 dB; poor cable +1.70 −1.50 −1.87 −2.96 −3.84 −2.77 dB.

The **speaker mix** fades between the signal before (0 %) and after (100 %) the speaker stages so that you hear what the speaker contributes. What is calculated is the voltage at the speaker, not the sound (no radiation, no delay between the drivers, no heating).

## 2.12  Tube disturbances

Added at the output of the circuit, only in the tube part. **Hum:** mains frequency plus harmonics, second harmonic dominates, both channels nearly equal. **Noise:** half white and half pink, channels independent. Level as RMS in dBFS (default −80). Simplification: the level is absolute and not coupled to the tube stages.

## 2.13  Ageing and warm-up

- **Ageing** (“Age”): every tube ages at a different speed (weight 0.6 to 1.4 from the random series). At 100 % the amplification factor μ drops by 5 %, transconductance and quiescent current of the output tubes by 30 % (times weight); the noise rises by up to 6 dB. Measurement (ECC83 two stages, class AB, −30 dBFS): new −29.99 dB, age 100 % −32.6 dB.
- **Warm-up** (default off): level rises with 1 − e^(−t/8 s) (95 % after about 24 s), gain ∝ warm-up degree^1.5. Simplification: level curve, no wandering tone colour.

## 2.14  Component tolerance

All tolerances hang on the “Component tolerance” slider (0 to 100 %) and apply to vinyl and tube. At 100 % (1 σ, limited at ±2 σ):

| Area | Spread |
|---|---|
| Tubes | amplification factor 4 %, transconductance 8 %, operating voltage and resistors 2.5 %, grid bias 5 % |
| Coupling, transformer | coupling-capacitor corner 10 %, transformer corners 8 %, output resistance 5 % |
| Speaker | resistance 3 %, resonance 4 %, Q 8 %, inductance 5 %, crossover parts 3 to 10 % |
| Power supply | drop 15 %, winding 10 %, C1 and C2 20 % |
| Vinyl | RIAA resistors 1 %, capacitors 3 %, coil inductance 5 %, coil resistance 3 %, cable capacitance 5 %, stylus radius 8 %, distortion 15 %, crosstalk 20 %, rumble 20 %, noise 10 %, tonearm: mass 5 %, compliance 15 % |

The values are reproducible through the seed (“Roll dice” draws a new one); the order of random numbers per channel is fixed so that flipping one switch moves nothing else. At tolerance 0 both channels are bit-identical.

## 2.15  Loudness match and bypass

The tube model and the bypass are matched to equal loudness (at −20 dBFS through the whole chain). Otherwise the louder one almost always wins in a comparison; this match is mandatory for comparison tests (Masters & Clark 1987). The bypass runs with cross-fade and delay compensation and can therefore be switched without clicks.

---

# Part 3: Output

## 3.1  Output headroom and true-peak limiter

Behind both chains sits a true-peak limiter as the last stage, so that nothing overloads digitally, not even through a wrongly chosen preset. It comes from the TIU Audio Leveler: the peaks between the samples are detected with 8× interpolation, the gain drops with 5 ms look-ahead already before the peak, the release takes 100 ms. The ceiling is −0.5 dBTP; at normal levels it does not act. The stage delays the sound by about 5 ms (also when switched off, so that nothing shifts when switching).

In front of it is a fixed **output headroom** (default −5 dB, adjustable from −12 to 0 dB). It acts the same on vinyl, tube and bypass so that an A/B comparison stays at equal volume and the limiter normally need not act. If it acts by at least 0.1 dB, the lamp in the strip lights up red. It can be switched off in the options, for example to measure the unrestrained signal.

---

# Architecture and tests

## Structure

The workspace has three crates: **`tube-dsp`** (tube calculation, no input or output), **`phono-dsp`** (vinyl; uses oversampler, tolerance and filters from `tube-dsp`) and **`player`** (interface, decoding, audio output).

| Task | Library |
|---|---|
| Interface | eframe / egui 0.38 |
| Folder dialog | rfd |
| Metadata and cover | lofty |
| Decode cover | image (JPEG, PNG) |
| Audio decoding | symphonia |
| Sample-rate conversion | rubato |
| Buffer between threads | rtrb |
| Audio output | cpal |
| Server (Subsonic) | ureq (HTTP, rustls), serde_json, md-5 |

**Threads.** The GUI thread serves the interface and the track list. The decoder thread decodes, adapts the sample rate, calculates the vinyl, the tube, the output headroom and the limiter, and fills the buffer. The audio callback only reads from the buffer, without locks, allocations or file access. A small buffer makes knobs audible quickly. All network access (server) and loading of covers run in their own threads.

**Sleep mode.** If the bypass stays on for more than ten seconds, the tube model stops calculating; only the delay continues. On switching back it is cleared, runs inaudibly for 0.12 s and is faded in.

**`tube-dsp`:** `tube.rs`, `triode.rs`, `table.rs` (Koren equations, characteristic tables) · `stage.rs` (stages and `Feature` switches) · `phase.rs` · `supply.rs` · `speaker.rs` · `interference.rs` · `tolerance.rs` · `oversample.rs` · `model.rs` (whole chain, feedback, level match) · `circuit.rs` (circuits from TOML) · `analysis.rs`. Every function is its own `Feature` switch so that it can be turned off individually.

**`phono-dsp`:** `model.rs` (whole chain, switches, latency, bypass) · `cutside.rs` (limiter, mono bass, vertical limit, crosstalk) · `groove.rs` · `cartridge.rs` · `sut.rs` (MC transformer) · `preamp.rs` · `riaa.rs` · `disturb.rs` · `biquad.rs`; cartridges and styluses are TOML data.

## Building and testing

```bash
cargo build --release
cargo test --release --workspace      # takes over 100 s, preset tests about 50 s
cargo test --release -p phono-dsp cpu -- --ignored --nocapture   # CPU load of the vinyl
scripts/bundle_macos.sh               # dist/TIU Audio Player.app
```

The tests check measured values against expected ones: frequency response against the voltage divider to 0.25 dB, cross-check with complex calculation to 0.15 dB, RIAA inverse (the pair cancels to 10⁻⁹ dB), tracing distortion against the formula (8 %), distortion against the targets (5 %), channel separation through the whole chain, smoothness of the characteristics, stability of the feedback with an impulse and loud music, levels of the disturbances, latency, bypass and bit-identity with functions switched off. Format tests with real files need `ffmpeg`. Status: 83 tests in `phono-dsp`, 78 and 80 in `tube-dsp` (library and presets), 97 in the player library, 28 in the program, 7 format tests. CI (`.github/workflows/ci.yml`) builds and tests on macOS, Linux and Windows; when a tag `v*` is set, `release.yml` builds the programs for macOS (Apple Silicon), Linux and Windows and attaches them to the release (unsigned; the Mac app only ad hoc).

CPU cost of the vinyl (release, everything on, 8×): about 11 % of one core, with passive tube preamp 13 %, in the feedback 17 %, with a transistor stage 21 %.

## Command-line tool

`tube-dsp-cli` runs test signals through the model and prints measurements:

```bash
cargo run --release -p tube-dsp --bin tube-dsp-cli -- list
cargo run --release -p tube-dsp --bin tube-dsp-cli -- harmonics --freq 1000 --level -12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- response --level -40
cargo run --release -p tube-dsp --bin tube-dsp-cli -- alias --freq 15000 --level -6 --drive 12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- step
cargo run --release -p tube-dsp --bin tube-dsp-cli -- channels
```

`--preamp`, `--output`, `--speaker` choose components, `--tolerance` and `--seed` the spread, `--hum`, `--noise`, `--mains` the disturbances, `--presets FOLDER` loads your own data.

## Procedure per function

The same applies to every function: fix a measurement with a number beforehand, anchor the function as data instead of in code, controls and explanatory text in the interface, tests in the pattern of the existing ones, an entry in the component tolerance, a timing against the real-time limit and an ABX run for listening. The detailed development log with all measured values is in [`PLAN.md`](../../PLAN.md) (German).

---

# Limits

- **No reference measurements.** Component values are estimates or typical data-sheet values; nothing was measured against a real device. Presets and default levels are approximations of designs, not replicas of particular devices.
- **Sound not assessed systematically.** The program was listened to extensively on several systems but not assessed in a controlled study.
- **Sources not verified** (see above): mostly abstracts only.
- **Tube simplifications:** the output stage is a voltage source with a fixed internal resistance. Power supply in the mean only. Ageing and warm-up as a level curve, not a wandering tone colour. Transformer without hysteresis and without load dependence of the treble resonance. Noise not coupled to the gain. Feedback: restless in the bass from about 14 dB with single-ended designs, no protection against oscillation. Speaker: voltage at the speaker, not the sound.
- **Vinyl simplifications:** the five cartridges are general examples without measured data. Tracing distortion is an approximation for small to medium distortion; mistracking is missing. Cutting is simplified (no treble limit from the cutting stylus, no pre-scan of the master, no groove-pitch control). The tonearm resonance has a fixed damping. No floor-borne vibration, no feedback from the speaker, no static charge, no equalisation curves other than RIAA. The transistor stage without temperature drift and frequency limits of the transistors. The tube phono stage has fixed operating points (no grid currents, no mains hum, no microphony). Without a chosen transformer, MC cartridges are calculated as if an ideal one sat in front.
- **Server and CD:** the Subsonic client is tested against a mock in the tests and against a Navidrome server, not against Airsonic or Gonic. Tracks are loaded completely before playing (no streaming with seeking). The CD was tested only on macOS with a real drive; the system calls for Linux and Windows compile but have not run on real drives. No track names from the net, no CD-Text.
- **Platforms:** the Mac app is only ad-hoc signed (first start: right-click, “Open”). Developer signature and notarisation are missing.
- **Open:** fix reference devices or measured curves for comparison; more tubes (6550 missing because of conflicting parameter sources); hysteresis in the transformer; charging pulses of the rectifier; mistracking.

---

# Sources

The statements are given as they were recorded for the papers; mostly only abstracts were seen. Links or DOI numbers are deliberately not given.

## Tube sound

| Source | Statement | Reference in the model |
|---|---|---|
| Hamm (1973), “Tubes versus Transistors: Is There an Audible Difference?”, *JAES* 21(4) | Under strong overload the harmonic spectrum differs clearly | Characteristics of the tube stages, harmonics display H2 to H9 |
| Bussey & Haigler (1981), *ICASSP* | Tube output resistance above 5 Ω versus below 0.1 Ω; after equalising the frequency response the differences were subtle | Output resistance and speaker load as a linear filter; speaker mix |
| Barbour (1998), “The Cool Sound of Tubes”, *IEEE Spectrum* | Low order without feedback, softer clipping, transformers | Feedback 0 to 24 dB, output transformer with saturation |
| *JAES* 25(3) (1977), “Transistors Can Sound Better Than Tubes” | Cross-check: a tube-like spectrum can be made with a transistor | Output stage “direct” (0.1 Ω) as the transistor counterpart; blind test |
| Masters & Clark (1987), *Stereo Review* | Double-blind test without significant differences (method disputed) | Listening test (ABX); loudness match |
| Geddes & Lee (2003), *AES 115* | Distortion and intermodulation do not predict the rating | The distortion meter is a measurement, not a quality verdict |
| Tan, Moore et al. (2003/2004) | Soft clipping disturbs little, hard clipping a lot | Soft grid-current limit instead of hard table edges |
| Williams & Brookes (2007), *AES 122* | “Warmth” relates to the ratio of the first three harmonics to the rest | Harmonics display |

## Modelling

- **Koren**, tube models for SPICE: triode equation and pentode model. The parameters come from Table 1 and the author's list of corrections; the EL34 row is only there. Not checked against data sheets.
- **Pakarinen & Yeh** (2009), *Computer Music Journal*: overview of modelling methods for tube amplifiers.
- **Dempwolf, Holters & Zölzer** (2011), *DAFx*: physical model of the 12AX7 with grid current.
- Unchecked, from memory (they do not feed into numbers): Otala (1970), transient intermodulation; Hiraga (1977), “Amplifier Musicality”.

## Vinyl

| Statement | Source | Reference in the model |
|---|---|---|
| Tracing distortion from the stylus geometry, grows with frequency, level and towards the inner groove | Jovanovic 2023 (Tracing Distortion) | Tracing distortion, record position, stylus shape |
| Cartridges distort, mostly second harmonic, about 1 % on average | Hi-Fi World (measurements) | Distortion, default values |
| Some systems show odd harmonics above about 10 cm/s | Stereophile (Decca) | Cartridge “MM, odd harmonics” |
| Cartridge as an LCR network, frequency response depends on load and cable | Elliott; audioXpress | Resonance with load, termination |
| With an MC the load has practically no influence on the frequency response | Stereophile | MC types, load control |
| Vinyl: about 70 dB dynamic range, channel separation at most about 30 dB | phys.org | Groove noise, limiter, crosstalk |
| When cutting, limiter and mono bass limit; the vertical cutting angle limits the level | Sound on Sound; Frayne and Davis; Bastiaans (10° equals −3 dB) | Limiter, mono bass, vertical limit |
| A loop through CD quality (16 bit, 44.1 kHz) was inaudible in blind tests | Meyer and Moran | Listening test (vinyl and tube can be checked separately) |
| RIAA equalisation | no reliable listening study found | Component tolerance as the only influence |

**Open:** whether the quirks of vinyl are audible, these sources do not say; that is what the listening test is for. Levels and shapes of rumble, wow and flutter, crackle, noise and crosstalk are assumptions.

## What follows for the assessment

- The model is a **tool for trying things out**, not a proof of a sound difference.
- The listening test says whether you did better than guessing (one-sided binomial test; 12 of 16 suffice for p below 5 %).
- The loudness match is mandatory: otherwise volume decides.
- Without reference measurements on real devices, “sounds right” remains a matter of opinion.
