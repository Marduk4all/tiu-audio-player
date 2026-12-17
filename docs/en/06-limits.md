# 6  Limits and outlook

## 6.1  Honest limits

- **No reference measurements.** The component values are estimates or typical data-sheet values from memory; nothing was measured against a real device. The tests show that the model follows its formulas, not that it sounds like a particular amplifier.
- **Sound not evaluated.** The presets and default levels are estimates; the sound has only been listened to by the project owner, not assessed systematically.
- **Sources not checked.** Of most AES papers only the abstracts were seen ([Research](02-research.md)).
- **Simplifications in the model:** the output stage is a voltage source with a fixed internal resistance. The power supply works on averages (no individual charging pulses). Ageing and warm-up are level curves, not a changing tone colour. Transformers have no hysteresis, and the treble resonance does not depend on the load. Noise is not tied to the gain.
- **Negative feedback:** single-ended stages become restless in the bass from about 14 dB; there is no compensation capacitor and no protection against oscillation.
- **Speaker:** the voltage at the cabinet is calculated, not the sound (no radiation, no time difference between the drivers).
- **Platforms:** tested on macOS only. The Linux and Windows packages are built for each release but have not been tried on real machines. The Mac app is only ad-hoc signed (first start: right-click, *Open*).
- **Server:** The Subsonic client is only tested against a mock server and a Navidrome server of the project owner, not against Airsonic or Gonic. Tracks are downloaded completely before playing (no streaming with seeking ahead), and tracks from the server are not in saved playlists.
- **Interface:** audibility and looks were checked by the project owner; logic and layout stability are tested automatically.

## 6.2  Vinyl chain

The vinyl chain is built ([chapter 7](07-vinyl.md), which also lists its limits). As on the tube side, levels, characteristic values and curves are assumptions; usually only the order of magnitude is supported (sources in [Research](02-research.md)). Not built yet: mistracking. The interface of the vinyl chain is only tested automatically for its logic.

## 6.3  Other open points

- Try the Linux and Windows packages on real machines, above all reading the audio CD there (checked only on macOS with a real drive; the system calls for Linux and Windows have been compiled but not run).
- CD: no track names from the network, no CD-Text; the waveform appears only after reading.
- Developer signature and notarisation for the Mac app.
- Choose reference devices or measured curves to compare with.
- More tubes (the 6550 is missing because the parameter sources contradict each other), transformer hysteresis, rectifier charging pulses.
