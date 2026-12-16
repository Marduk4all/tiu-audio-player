# 7  Vinyl chain (the record)

The vinyl chain sits **before** the tube chain and models what happens between a digital master and the input of an amplifier when the music goes through a record. It can be switched on and off separately from the tube, has its own presets and its own tab. The file counts as the digital master; what the record makes of it is the model.

All numbers and curves in this chapter come from the source code (`phono-dsp`) and the tests. **Levels, curves and characteristic values of the building blocks are assumptions** unless a source is named; sources and their limits are in [Research and sources](02-research.md) (section on the record).

## 7.1  Signal path

```
File
  → Mastering:  limiter
  → Cutting:    RIAA pre-emphasis → bass mono, vertical limit
  → Groove:     tracing distortion (stylus) → crosstalk
  → Cartridge:  distortion → resonance with load
  → Disturbances injected: rumble, groove noise, crackle   (wow and flutter already act at the input)
  → MC step-up transformer (MC only, selectable)
  → Phono preamp: RIAA equalisation
  → Tube chain
```

The distortions sit between pre-emphasis and equalisation. The equalisation raises lows and lowers highs; so tracing distortion hits the raised highs, and disturbances from the groove become darker. It is calculated with **8× oversampling** (384 kHz at 48 kHz): at 4× the error of the bilinear transform at 20 kHz was 0.3 dB, at 8× below 0.1 dB. Both channels run together because bass mono, vertical limit and crosstalk couple them.

The chain is delayed by **135 samples** (at 48 kHz, about 2.8 ms): 48 from the oversampler and 87 as a fixed base delay for wow and flutter. The bypass is delayed by the same time and cross-fades in 20 ms.

## 7.2  Building blocks

### Mastering and cutting

| Block | What is calculated | Values (assumptions) |
|---|---|---|
| **Limiter** | peak limiter before cutting, both channels linked, no look-ahead | threshold −12 to 0 dB, default −3 dB; attack 0.2 ms, release 0.15 s; peaks may briefly exceed it by a few per cent |
| **Cutting curve** | RIAA pre-emphasis, exact inverse of the equalisation | τ = 3180, 318, 75 µs |
| **Bass mono** | difference (L−R) below the corner removed: fourth-order Butterworth high-pass on L−R | 60 to 300 Hz, default 150 Hz |
| **Vertical limit** | L−R is the vertical movement of the stylus; its integral is softly limited to a maximum | 30 µm, leak at 5 Hz |

Mono signals are not affected by bass mono, vertical limit or crosstalk (tested: 0.3 dB, both channels equal).

### Groove and stylus

**Tracing distortion.** The stylus has a radius and does not follow the groove point by point. To second order of the parallel curve of the groove, `u = v + d/dt[r·v²/(2·v_x²)]`, hence `HD2 = r·V·ω/(2·v_x²)`: it grows with frequency and level and falls with the square of the groove velocity `v_x`. That velocity is about 51 cm/s at the outer edge and 21 cm/s inside (33⅓ rpm, groove radius 146 to 60 mm); the **record position** sets by hand where the stylus runs. Level mapping: 0 dBFS at 1 kHz = 20 cm/s peak, −12 dBFS = 5 cm/s. The addition is softly limited to 30 % of full scale; skipping of the stylus (mistracking) is not modelled.

| Stylus | Radius |
|---|---|
| Spherical | 18 µm |
| Elliptical (default) | 8 µm |
| Line contact | 4 µm |

### Cartridge

Equivalent circuit `H(s) = 1/(1 + R/Rl + s(L/Rl + R·C) + s²·L·C)` with coil inductance L, coil resistance R, load resistance Rl and capacitance C (cable and input), normalised to 0 dB at 1 kHz. In an MM the coil forms a resonant circuit with the capacitance (a lift below the roll-off); in an MC the resonance lies far above the audible range, and the load practically only affects the level.

| Type | Coil | Default load | Second / third harmonic | Channel separation 1 kHz / 10 kHz |
|---|---|---|---|---|
| MM, standard | 500 mH, 1200 Ω | 47 kΩ, 200 pF | 0.7 % / – | 28 / 18 dB |
| MM, high inductance | 700 mH, 1800 Ω | 47 kΩ, 300 pF | 0.7 % / – | 26 / 16 dB |
| MC, low impedance | 15 µH, 6 Ω | 100 Ω | 0.4 % / – | 30 / 22 dB |
| MC, medium impedance | 100 µH, 40 Ω | 1 kΩ | 0.4 % / – | 30 / 22 dB |
| MM, odd harmonics | as MM standard | 47 kΩ, 200 pF | 0.05 % / 1.5 % from 10 cm/s | 28 / 18 dB |

The distortion figures refer to 5 cm/s (second harmonic) and 20 cm/s (third). With an elliptical stylus at −12 dBFS and 1 kHz this gives about 1 % second harmonic in total. The distortion is an even part `c₂·v²` (made DC-free by a 10 Hz high-pass) and an odd part `c₃·v·e(v)²` with a soft threshold.

**Crosstalk.** Each channel receives a share of the other, at 1 kHz with the value of the table, larger towards high frequencies (second high-pass at 6 kHz; the curve is an assumption). The normalisation keeps a mono signal at the same level. The graph *Channel separation* shows the calculated curve per channel.

### MC step-up transformer

MC only, selectable under Details: **Ideal** (default, not modelled), **1:10**, **1:20** or **1:30**. The cartridge sees 47 kΩ/n² as its load (470 Ω, 118 Ω, 52 Ω); the slider *Load resistance* then rests. Output voltage of the MC (assumption): 0.3 mV (low) and 0.5 mV (medium impedance) at 5 cm/s. The preamp sees the stepped-up voltage: with tubes a higher ratio gives less noise and more drive.

Secondary side (the same for all ratios): 200 H, leakage inductance 20 mH, winding capacitance 150 pF, 800 Ω; primary winding 1 Ω. All values are assumptions.

| Switch | Effect | Examples |
|---|---|---|
| **Bandwidth** | bottom: high-pass from the primary inductance (200 H/n²) and the resistance in front; top: second-order low-pass from coil, leakage inductance and capacitances | lower corner 0.5 Hz (1:10) to 4 Hz (1:30, 6 Ω); at 20 kHz +0.8 dB (6 Ω), at 40 Ω +0.9 dB (1:10) and −2 dB (1:30) |
| **Core distortion** | the magnetising current grows with the square of the flux, its voltage drop gives odd harmonics | third harmonic at 20 Hz and −19 dB: 0.02 % (1:10), 1.4 % (1:30); below 0.01 % at 200 Hz |

With *Equalisation deviation*, inductances (10 %), winding capacitance (5 %) and resistance (3 %) spread per channel.

### Phono preamp

Selectable under Details: **Ideal** (default), **Tube, passive RIAA**, **Tube, RIAA in the feedback** or **Transistor**.

**Ideal.** RIAA equalisation from three R-C networks (C = 10 nF; R = 318 kΩ, 31.8 kΩ, 7.5 kΩ), normalised to 0 dB at 1 kHz. Spread with the slider *Component tolerance*: resistors 1 %, capacitors 3 %. The cutting curve is the exact inverse of the equalisation with nominal values. Such an inverse has, in digital form, a pole at half the calculation rate that never decays (a step in the signal would start a lasting oscillation there, which made the record permanently far too loud when a preset was changed during playback). The roots at z = −1 in both equalisation and cutting curve are therefore at z = −0.999 (decay 2.6 ms at 384 kHz); in the audible range this changes the response by less than 0.02 dB. The cutting curve is exact, the equalisation is not; a small deviation from the counter-curve remains, different per channel.

**Tube.** Two triodes (ECC83-like, 250 V, 100 kΩ plate resistor, −1.5 V). The input follows from the full scale of the groove: 20 cm/s peak corresponds to 20 mV (MM, 5 mV at 5 cm/s). All values are assumptions.

| Type | Network (standard values) | Deviation from RIAA (nominal) | Second harmonic at 5 mV, 1 kHz |
|---|---|---|---|
| **Passive** | between the stages: 220 kΩ in series, 30 kΩ + 10 nF and 3.6 nF to ground | up to +0.3 dB (100 to 400 Hz) | about 0.16 % |
| **Feedback** | from the output to the cathode (2.2 kΩ): 1 MΩ ‖ 3.3 nF in series with 82 kΩ ‖ 910 pF | −0.7 dB at 40 Hz, +0.2 dB at 16 kHz | below 0.001 % |

The deviation with feedback comes from the finite gain and from the fact that a non-inverting amplifier cannot fall below 1. The loop is solved per sample without delay.

**Transistor.** Two directly coupled stages on 24 V (quiescent currents 100 µA and 1 mA, collector resistors 100 kΩ and 10 kΩ, current gain 300), equalisation from the output to the emitter (390 Ω): 180 kΩ ‖ 18 nF in series with 15 kΩ ‖ 5 nF. The characteristics are exponential and the loop is solved per sample. Nominal values: −0.25 dB at 40 Hz, +0.1 dB at 16 kHz, second harmonic at 5 mV and 1 kHz about 0.002 %. The output limits at about ten times full scale (cut-off upwards, saturation downwards); with tubes on 250 V the limit is far higher.

Three switches, with a tube or transistor preamp:

- **Input capacitance of the preamp:** on top of the load capacitance (tube passive about 105 pF, with feedback about 50 pF, transistor 20 pF). With MM the treble resonance drops.
- **Preamp noise:** 1.5 µV (tube) or 0.8 µV (transistor) rms at the input (20 kHz bandwidth), before the equalisation.
- **Preamp distortion:** the curved characteristics and, with transistors, the overload limit; off, the stages amplify linearly.

The switch **Equalisation deviation** applies here too: resistors (1 %), capacitors (3 %), amplification factor (4 %) and transconductance (8 %) of both tubes then spread per channel, with transistors current gain (24 %) and quiescent currents (8 %).

### Tonearm

The effective mass of arm and cartridge rests on the spring of the stylus suspension: `f₀ = 1000 / (2π·√(M·C))` with M in g and C in µm/mN (18 g and 15 µm/mN give about 9.7 Hz). The cartridge puts out the movement of the stylus against the arm, a second-order high-pass `s²/(s² + s·ω₀/Q + ω₀²)` with Q = 2.5 (assumption). It acts on everything the stylus traces, music and disturbances, before the equalisation. Controls: effective mass and compliance, 5 to 35 each. With component tolerance, mass (5 %) and compliance (15 %) spread. At 20 Hz the default lifts by about 2 dB; more important is what goes into the tube chain below 20 Hz and loads the output transformer there.

### Disturbances

All five are **on** at first and can be switched individually. Warp, rumble, noise and crackle are injected behind the cartridge and **before** the equalisation, where they arise in the groove.

| Disturbance | Model | Level (assumptions) |
|---|---|---|
| **Record warp** | velocity of the warp: fundamental 0.556 Hz (one revolution) and harmonics up to 9 Hz with height 1/k², strength and phase from the seed; out of phase (vertical), 20 % in phase | height of the fundamental 0 to 2 mm, default 0.5 mm |
| **Rumble** | white noise through a 6 to 40 Hz band-pass; 30 % of the power equal in both channels | −80 to −30 dB, default −60 dB (before equalisation); −41 dB at the output |
| **Wow and flutter** | time-varying delay of both channels, cubic interpolation: wow at the rotation frequency 0.556 Hz plus 30 % at twice that (eccentricity), flutter as noise around 8 Hz with 35 % of the wow size | 0 to 0.3 % largest speed deviation, default 0.1 %; the amount glides to its value in 40 ms |
| **Crackle** | random single impulses (Poisson), level uniform in dB over 30 dB, left, right or in 40 % both | 0 to 40 per second, default 4; largest impulse −20 dBFS before equalisation |
| **Groove noise** | white noise, 30 % equal in both channels | −80 to −40 dB, default −62 dB (before equalisation); −65.6 dB at the output |

The random sequences depend on the seed of the tolerance (*Re-roll* changes them). Rumble and noise spread per channel (20 % and 10 %).

## 7.3  Component tolerance

The slider *Component tolerance* applies to both chains. On the record side these spread: RIAA resistors (1 %) and capacitors (3 %), coil inductance (5 %), coil resistance (3 %) and cable capacitance (5 %), stylus radius (8 %), distortion (15 %), crosstalk (20 %), rumble (20 %) and noise (10 %); all assumptions. The order of the random numbers per channel is fixed, so that a switch does not shift anything else.

## 7.4  Usage

- **Top:** *Vinyl Stage: on/off* left of *Tube Stage*, next to it **Bypass** (both off; press again to restore the previous state). Second row: open buttons on the left, **overall preset** (record and tube together) on the right.
- **Side panel:** the switch *Vinyl | Tube* selects the chain; the tabs are below. **Sound** (record) only holds cartridge and stylus shape, below the vinyl preset. **Details** lists all quirks in signal order, each with a switch and, where there is a value, the control below it: limiter threshold, bass-mono corner, record position, termination (load), disturbance levels.
- **Graph row:** follows the chosen chain: frequency response of both channels, tracing distortion over the record position and channel separation.
- **Listening test:** compares record, tube or both (see [Usage](03-usage.md)).

## 7.5  Tests

83 tests in `phono-dsp` (plus tests in `player`): RIAA counter-curve exact (the pair cancels to 10⁻⁹ dB), frequency responses against the analytic curve (0.1 to 0.15 dB), tracing distortion against the formula (8 %), distortion against the targets (5 %), channel separation through the whole chain at 1 and 8 kHz for all cartridges, limiter threshold, bass mono (over 30 dB at 50 Hz out of phase), vertical limit, mono pass-through, disturbance levels (rumble within 1.5 dB, noise within 0.5 dB), crackle density, wow path and freedom from jumps, latency and bypass, changing settings during playback, loudness matching. Computing load (release, everything on, 8×): about 11 % of a core, with the tube preamp 13 % passive and 17 % with feedback, 21 % with the transistor stage (by hand: `cargo test --release -p phono-dsp cpu -- --ignored --nocapture`).

## 7.6  Limits

- No measured values of real cartridges; the five types are general examples.
- The tracing distortion is an approximation for small to medium distortion; mistracking (skipping) is missing.
- Cutting is simplified: no treble limit from the behaviour of the cutter, no preview of the master, no groove-spacing control (advance and variable pitch).
- The tonearm resonance has a fixed damping and is the same for both directions of movement. No footfall, no feedback from the speaker, no warp or eccentricity beyond wow and flutter, no static charge, no equalisation curves other than RIAA.
- The transistor stage is simplified: no temperature drift, no frequency limits of the transistors, no current noise, no loading between the stages beyond the input resistance.
- The tube preamp has fixed operating points: no grid current, no mains hum, no microphonics, no power supply of its own. Without a selected transformer, MC cartridges are calculated as if an ideal one sat in front.
- The MC step-up transformer has no noise of its own, no hysteresis and no remanence.
- Wow and flutter act on the signal before the tube like any other delay; the chain is not tuned to the pitch of the music.

## 7.7  Loudness matching

As with the tube model, the record matches its loudness to the bypass, so that "record on" and "off" can be compared at equal volume. The matching is a fixed gain, recalculated on every change (cartridge, load, tolerance, switches) and glided in softly. It determines the RMS of music from the frequency response of the whole chain, with equal energy per octave between 60 Hz and 10 kHz. A treble resonance raises the loudness a little, and the gain lowers it again. In addition there is a slow follow-up (time constant about 4 s, at most ±3 dB): it compensates losses that depend on the programme, above all the reduction of wide bass by bass mono and the crosstalk. On real music this loss was up to 0.9 dB; with the follow-up it stays below 0.2 dB. With very quiet music (below about −45 dBFS RMS) it rests, otherwise it would measure the groove noise too. Distortion, noise, rumble, crackle and the mastering limiter are not taken into account; at −20 dBFS their influence is small. A test measures all four combinations of record and tube (on/off) with music of equal energy per octave: the deviation is below 0.1 dB.
