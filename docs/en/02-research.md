# 2  Research and sources

## 2.1  What research says, and what it does not

No study is known that cleanly shows "tubes sound warmer, and this is why". The literature names three mechanisms, which act with different strength depending on device and level:

1. **overload behaviour** (soft or hard limiting),
2. **high output resistance** (the frequency response follows the speaker impedance),
3. **low-order distortion** (above all with little or no negative feedback).

In the linear range and with equal frequency response the differences become very small. The project therefore does not claim to create "the tube sound". It rebuilds the three mechanisms separately, makes each one switchable and offers a blind test with which you can check yourself whether you hear the difference.

**Important note on the sources:** they come from research by the project owner. Of most AES papers only the abstracts were seen; none of it was verified by us. The statements below repeat what was noted about the works, not our own examination of the publications. No links or DOI numbers are given that were not checked.

## 2.2  Sources on the sound

| Source | Statement (as noted) | Relation to the model |
|---|---|---|
| Hamm (1973), "Tubes versus Transistors: Is There an Audible Difference?", *JAES* 21(4) | Under heavy overload the harmonic spectrum differs clearly | Characteristics of the tube stages, harmonics display H2–H9 ([1.3](01-signal-path.md#13--preamp), [1.5](01-signal-path.md#15--output-tubes)) |
| Bussey & Haigler (1981), *ICASSP* | Tube output resistance above 5 Ω against below 0.1 Ω; after equalising the frequency response the differences were subtle | Output resistance and speaker load as a linear filter ([1.9](01-signal-path.md#19--cable-crossover-speaker)); speaker mix to hear the effect |
| Barbour (1998), "The Cool Sound of Tubes", *IEEE Spectrum* | Low order without feedback, softer clipping, transformers | Negative feedback 0 to 24 dB ([1.7](01-signal-path.md#17--negative-feedback-and-presence)), output transformer with saturation ([1.6](01-signal-path.md#16--output-transformer)) |
| *JAES* 25(3) (1977), "Transistors Can Sound Better Than Tubes" | Counter-check: a tube-like spectrum can be produced with transistors | Tube sound is no magic; output stage "direct" (0.1 Ω) as the transistor counterpart; blind test |
| Masters & Clark (1987), *Stereo Review* | Double-blind test without significant differences (method disputed) | Listening test (ABX) in the player |
| Geddes & Lee (2003), *AES 115* | Distortion factor and intermodulation do not predict the rating | The distortion display is a measurement, not a verdict on quality |
| Tan, Moore et al. (2003/2004) | Soft clipping disturbs little, hard clipping strongly | Soft grid-current limit instead of hard table edges |
| Williams & Brookes (2007), *AES 122* | "Warmth" relates to the ratio of the first three harmonics to the rest | Harmonics display (H2 to H9) |

## 2.3  Sources on the modelling

- **Koren**, tube models for SPICE: triode equation (see [1.3](01-signal-path.md#13--preamp)) and pentode model. The parameters used come from Table 1 and the errata list (`wdv.com/Electronics/Software/SpiceVacuumTubes/errata.txt`); the EL34 line is only there, not in the article. Not checked against a data sheet; for the 6550 the sources contradict each other, so it is not included.
- **Pakarinen & Yeh** (2009), *Computer Music Journal*: survey of modelling methods for tube amplifiers.
- **Dempwolf, Holters & Zölzer** (2011), *DAFx*: physical model of the 12AX7 with grid current.
- **Unchecked, from memory:** Otala (1970), transient intermodulation; Hiraga (1977), "Amplifier Musicality". Neither enters any number of the model.

## 2.4  How the literature determined the order of the building blocks

Derived from the sources (not proven as a whole):

1. Output resistance with speaker impedance as a linear filter: the best-supported effect, therefore built first.
2. Asymmetric characteristic (inherent in the triode).
3. Grid current with a shift of the operating point, and supply sag.
4. Transformer (first only a band-pass, later saturation and leakage).
5. Negative feedback only after transformer, couplings and phase inverter, because it encloses these parts and its stability depends on their frequency behaviour.

"Even harmonics = warm" is too simple: push-pull output stages largely cancel the even parts. This is why single-ended and push-pull are separate output stages.

## 2.5  What follows for judging it

- The model is a **tool for trying things out**, not proof of an audible difference.
- Whoever hears a difference should confirm it in the listening test. The test says whether you did better than guessing (one-sided binomial test; 12 of 16 are enough for p below 5 %).
- Loudness matching is mandatory: otherwise the volume decides.
- Reference measurements on real devices are missing. Without them "sounds right" remains an opinion (see [Limits](06-limits.md)).

## 2.6  The record: what research says, and what it does not

A reading list was evaluated for the vinyl chain ([chapter 7](07-vinyl.md)). Here too the sources usually support the **order of magnitude** of an effect, not the numbers in the model. Only the texts and summaries named were seen, no full versions of the AES papers.

| Statement | Source (short) | Where in the model |
|---|---|---|
| Tracing distortion from the stylus geometry, growing with frequency, level and towards the inner groove | Jovanovic 2023 (Tracing Distortion) | tracing distortion, record position, stylus shape |
| Cartridges distort, mainly second harmonic, about 1 % on average | Hi-Fi World (measurements) | cartridge distortion, default values |
| Some cartridges show odd harmonics above about 10 cm/s | Stereophile (Decca) | cartridge "MM, odd harmonics" |
| Cartridge as an LCR network; response depends on load and cable | Elliott; audioXpress | resonance with load, termination |
| With MC the load has practically no effect on the response | Stereophile | MC types, load control |
| Record: about 70 dB dynamic range, channel separation at best about 30 dB | phys.org | groove noise, limiter, crosstalk |
| In cutting, limiters and mono bass restrain the signal; the vertical cutting angle limits the level | Sound on Sound; Frayne and Davis; Bastiaans (10° equals −3 dB) | limiter, bass mono, vertical limit |
| A loop through CD quality (16 bit, 44.1 kHz) was not audible in blind tests | Meyer and Moran | listening test (record and tube testable separately) |
| RIAA equalisation | no reliable listening study found | component tolerance as the only influence |

**Open:** these sources do not say whether the quirks of the record are audible; that is what the listening test is for. Levels and frequency curves of rumble, wow and flutter, crackle, noise and crosstalk are assumptions.
