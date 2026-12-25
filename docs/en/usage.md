# Usage

TIU Audio Player plays your music through a simulation: first a **vinyl record** (cartridge, stylus, equalisation), then a **tube hi-fi chain** (preamp, output stage, transformer, speaker). Every part can be switched off on its own. How it is calculated is described in [Technology](technology.md).

![The main window with library, queue, album, strips, sound panel and waveform](../images/gui-main-en.png)

## Quick start

1. **Launch.** Pre-built apps are on the [Releases](https://github.com/Marduk4all/tiu-audio-player/releases/latest) page (macOS, Windows, Linux). From source: `cargo run --release -p player`.
2. **Get music in.** Drag a folder, a file or an M3U playlist into the window. Or pick a **Source** at the top: *Files*, *CD*, *Library* or *Server*.
3. **Play.** Double-click a track. It and everything below it go into the **queue**.
4. **Hear what the simulation does.** The **Pure Direct** button in the transport strip switches vinyl, tube, EQ and loudness off together; press it again to restore the previous state. Flip between the two states, ideally with the [listening test](#listening-test-abx).
5. **Change the sound.** Click **Show sound panel** at the bottom right, choose **Vinyl** or **Tube** at the top, and pick a preset.

On first start vinyl and tube are on; the help texts, the sound panel and the graphs are hidden, and the appearance follows the system. Supported formats: MP3, M4A (AAC and ALAC), FLAC, Ogg Vorbis, WAV, AIFF.

On first start the screen offers the four sources directly (open a folder, create a library, set up a music server, play an audio CD).

Keyboard: **Space** = play/pause, **← →** = skip 5 seconds.

## The window

From top to bottom:

- **Header.** Name and version on the left, the **overall preset** (vinyl, tube and all strips together) in the middle with *Save …*, *Options* and **?** (help texts on/off). On the right the links **Technology**, **Manual** and **Website** and the DE/EN switch. When space gets tight, strips drop out in this order: first the album, then the limiter, then vinyl and tube (their switches and the bypass then move up to the title bar), last loudness and EQ. Transport and volume stay if at all possible, and the queue always keeps its width. If there is not even room for those (narrow window or wide sound panel), the transport and volume controls move up to the top as before.
- **Source.** Columns to choose from (see [Sources](#sources)).
- **Queue and strips.** One row made of queue, album, transport, vinyl, tube, volume and limiter.
- **Graphs** (can be shown). They follow the chosen chain: for the tube transfer curve, frequency response and harmonics; for the vinyl frequency response, tracing distortion and channel separation. Drag the handle above to change the height.
- **Waveform.** The loudness shape of the track with its name as a watermark. Click or drag to seek.
- **Audio output** (at the very bottom, in the middle). Chooses the output device and shows connection type and sample rate. *System default* follows the operating system; a device of your own is remembered. Linux usually does not report the connection type. On macOS, choose AirPlay in Control Centre.
- **Sound panel** (can be shown, on the right). **Vinyl | Tube** at the top, then the tabs *Sound*, *Details* and *Listening test*.

![Graphs of the tube chain: transfer curve, frequency response, harmonics](../images/graphs-en.png)

## Sources

The switch at the top left chooses the source. Each source remembers its selection.

**Files.** Three columns show folders, subfolders and sub-subfolders; the tracks of the chosen folder are on the right. A click in the third column moves all columns one level deeper, *‹ Back* one level up. *Open …* takes a file, a folder or a playlist.

**Library.** *Add folder …* reads the tags of all tracks below it. The columns are artist, album and track, optionally with the genre in front (*Options → Display*). The search field next to *Artist* filters the names. *Rescan* opens only new and changed files, *Remove* takes a folder out of the library (the files stay). Drag the separators to set column widths; a double-click distributes them evenly.

**Server.** A Subsonic server (Navidrome, Airsonic, Gonic and others, OpenSubsonic too). You enter address, user and password. Only address, user and a token (MD5 of password and salt, as the protocol prescribes) are stored, not the password. A track is downloaded as the original file into a cache folder when played (the next one beforehand, so playback stays gapless). Plain `http://` is usual on your own network; on open networks use `https://`.

**CD.** Reads an audio CD in the drive. A track is read sector by sector into a temporary folder; playback starts after about five seconds. Reading a whole track takes 20 to 60 seconds depending on the drive. Unreadable sectors become silence. Nothing is fetched from the internet; the tracks are named as the system shows them.

**Choosing tracks.** A double-click plays from that track and replaces the queue with the list shown. Right-click: *play*, *play next*, *append*. *Append all* takes the whole list. The track column shows only the title; the artist appears when you hover.

## Queue

One row per track with number, title, artist, album, year and length. The columns fit their content. The current track is a highlighted bar with level meters, played tracks are dimmed. On the right a narrow bar shows the whole list; click or drag in it to jump.

- The header shows the **remaining play time** of the queue (rest of the current track plus all following ones). The tooltip adds the number of tracks and the total length.
- **Open**, **Save**, **Clear** in the header; playlists are M3U/M3U8. M3U files can also be dropped into the window.
- **Drag** to reorder (a line shows where the track will go), **right-click** removes.
- The queue survives a restart, except for tracks from a server.
- The row height can be changed at the divider above; a **double-click** shows the strips in full.

## The strips

![Queue, album, transport, vinyl, tube, volume and limiter](../images/strips-en.png)

Like the channel strips of a mixing desk they stand in one row. Each has a heading and, where there is something to switch off, a small **ON/OFF** switch with the power symbol (green when on).

**Album.** Appears to the right of the queue once enough room is left (it is the first strip to drop out). It shows the cover (embedded picture, an image file in the folder such as `cover.jpg` or `folder.jpg`, or the server's cover), below it artist, album, year, track count and play time. Two cables connect the album to the transport and swing when you resize the window; they are pure decoration.

**Transport.** At the top a needle meter for the **CPU load**. Below it the title window: artist and title (a ticker if too long), source, format and bit rate with a symbol for mono (one circle) or stereo (two), time with progress bar. Then previous, play/pause, next, **Repeat** (off, all, one track), **Shuffle** and **Bypass Simulation** (vinyl and tube off together; press again to restore the previous state).

**Vinyl.** The record with tonearm, the vinyl preset, the knobs **Position** (stylus from outside to inside) and **Mastering** (limiter before cutting) and a short note on cartridge and stylus. **EDIT ▸ Vinyl** opens the sound panel at the vinyl chain.

**Tube.** The two tubes glow with the level. Also the tube preset, the knobs **Preamp** and **Amp**, the live **distortion (THD)** with harmonics H2 to H6, and **EDIT ▸ Tube**.

**Volume.** A fader from +10 dB to −∞ with stereo meter and peak mark, plus **Mute** and **Balance** (a small horizontal fader at the top). Drag or use the mouse wheel; a double-click resets to 0 dB or centre. A lamp shows clipping. The fader acts the same on vinyl, tube and bypass.

**EQ.** A simple tone control, very narrow, after the tube and before the volume, off by default: **bass** and **treble** as two knobs one above the other, each ±10 dB with a gentle slope, flat at the centre (double-click sets 0 dB). The window shows the frequency response, the corner frequencies (default 200 Hz and 6 kHz) can be adjusted in the EQ tab of the sound panel (bass 100 to 400 Hz, treble 2 to 8 kHz). A small third knob **Air** adds a very gentle treble lift modelled on the Air Band of the Maag EQ4, boost only, 0 to +17 dB. Choose its corner frequency (2.5 · 5 · 10 · 15 · 20 · 40 kHz, default 40 kHz) in the EQ tab. Off means unchanged. The figures of the Harman Kardon PM6 series amplifiers served as the model (bass and treble ±10 dB each, corner frequencies 200 or 400 Hz and 2 or 6 kHz); there is no published circuit for the PM635i itself.

**Loudness.** An adaptive loudness after the volume, off by default. It measures the level that arrives after the fader and, when playback is quieter, raises bass and high treble the way the ear hears them weaker at low levels (equal-loudness contours, ISO 226). The window shows the curve from 20 Hz to 20 kHz: solid what is applied, dashed what the contours ask for without the limit; top right the boost at 100 Hz and 10 kHz. Below it the estimated level **at the ear** in phon. Knobs **Strength** (0 to 150 %) and **Limit** (largest bass boost, +6 to +18 dB). **SET REFERENCE**: set the volume where it sounds right to you and press it while music plays; that level counts as 80 phon, where the stage does nothing. The button flashes green briefly. **EDIT ▸ Loudness** opens the *Loudness* tab in the sound panel (reference, strength, limit and smoothing of the measurement, the switch in the Details tab). The switch is locked during a blind test. Instead of measuring the reference you can also set it up by hand: the small “Offset” knob below the two knobs (±12 dB) shifts the reference. Turned right, the level counts as further below the reference, so quiet pieces are raised more; left, less. “Set reference” resets the offset to 0.

**Limiter.** A true-peak limiter at the end of the chain: gain reduction on the left, peak level of both channels on the right, plus **Ceiling** (−6 to 0 dBTP) and **Release** (10 to 1000 ms).

## Sound panel

**Vinyl | Tube** at the top chooses which chain you edit; the graphs follow. The presets of the chain are in the *Sound* tab.

### Sound tab

| Tube | Vinyl |
|---|---|
| ![Sound tab of the tube chain](../images/sound-tube-en.png) | ![Sound tab of the vinyl chain](../images/sound-vinyl-en.png) |

- **Preset:** choose, *Save as …*, *Delete* (own presets only). *(modified)* appears as soon as a value differs from the preset.
- **Tube:** preamp, output stage and speaker from the catalogue; **Speaker mix** (0 % = without speaker curve, 100 % = full speaker); **Level** of preamp and output stage (−24 to +24 dB each). More level means more saturation, more tube sound and more distortion; 0 dB is clean.
- **Vinyl:** cartridge (MM, high-inductance MM, MC low and medium impedance, MM with odd harmonics) and stylus shape (spherical, elliptical, line contact).

### Details tab

All the quirks of real equipment, **in signal order and each one switchable**. At the top is the **component tolerance** (spread of all parts; “Roll dice” changes the random series), for the tube also age and warm-up. Tolerance and age take effect when you release the slider, because the circuit is rebuilt then.

| Tube | Vinyl |
|---|---|
| ![Details of the tube chain](../images/details-tube-en.png) | ![Details of the vinyl chain](../images/details-vinyl-en.png) |

- **Tube:** 1 source and input · 2 preamp (cathode capacitor, heater hum, microphony) · 3 phase inverter · 4 output stage and power supply (sag, hum, shared supply) · 5 output transformer · 6 feedback and presence · 7 speaker cable · 8 disturbances (hum, noise, 50/60 Hz).
- **Vinyl:** cutting (limiter, mono bass, vertical limit) · groove and stylus (tracing distortion, record position) · cartridge and arm (crosstalk, distortion, resonance with load, tonearm resonance) · turntable and groove (warp, rumble, wow and flutter, crackle, groove noise) · MC transformer (MC only) · phono preamp with RIAA equalisation.

The tube chain sounds clean by default. On the vinyl chain the disturbances start on (rumble −60 dB, wow 0.1 %, crackle 4 per second, groove noise −62 dB).

### Room correction

The **Room correction** button below the chain selector opens five bell filters against booming notes in the room. Each band can be switched on its own and has **frequency** (20 Hz to 20 kHz), **gain** (−15 to +20 dB) and **bandwidth** (0.05 to 3 octaves). A curve shows the result. The filters sit after volume and loudness, right before the limiter.

To find resonances: sit in your listening seat, switch on **pink noise** quietly (it replaces the music), boost a band with a narrow bandwidth and turn its frequency slowly. Where it booms clearly more than next to it, cut that band. This helps most below about 300 Hz. The noise ends when you start a track or leave the panel.

**Pure Direct** leaves the room correction on. It is saved with the settings but belongs to no preset.

### Listening test (ABX)

![The Listening test tab](../images/test-en.png)

You choose what is compared: **Vinyl**, **Tube** or **Vinyl and tube**. You hear the chosen chain alternately off (A) and on (B); X is randomly one of the two and you say which. During the test the switches for vinyl, tube and bypass are locked. The result (hits and the probability of getting that many by guessing, one-sided binomial test) is shown only at the end; then the previous setting is restored. 4 to 40 rounds, default 12. Tip: first raise the levels in the *Sound* tab until you think you hear a difference, then check whether the test confirms it.

## Presets

A preset stores all sound settings of a chain under one name. There are three kinds:

| Kind | Contents | Included |
|---|---|---|
| **Tube** | preamp, output stage, speaker, cable, tolerance, age, levels, feedback, all detail switches | 10, from *Neutral* via *Single-ended hi-fi*, *Push-pull hi-fi*, *Guitar-combo style* and *Small tube radio* to *Aged hi-fi amplifier* |
| **Vinyl** | cartridge, stylus, record position, limiter, mono bass, load, phono preamp, switches and levels of the disturbances | 11, from *Record neutral* via *Typical MM cartridge* and *Fine MC cartridge* to *Warped record, heavy arm* |
| **Overall** | both together | 6, including *Digital pure*, *1960s hi-fi system with record* and *Warm record evening* |

The **overall preset** also stores all strips: switches (vinyl, tube, EQ, loudness, limiter) and the position of every knob and fader (EQ with air, loudness with offset, limiter with ceiling and release, output headroom, volume, balance and mute). The built-in overall presets leave the strips unchanged. Not part of presets: bypass, oversampling and display settings. Choosing a single preset sets the overall preset to *(custom setting)*, and the other way round.

The included presets are **approximations of designs**, not replicas of particular devices; their values are estimates.

**Own presets.** If the name already exists as an own preset, the program warns first; only a second press on *Overwrite* replaces it. Built-in presets cannot be overwritten. *Save as …* writes a text file (`key = value`, one line per value) into the settings folder: `presets` for tube, `presets_phono` for vinyl, `presets_total` for overall presets. Example:

```text
name = Push-pull class AB (1960s hi-fi)
preamp = ECC83, zwei Stufen
output = EL34 Gegentakt, Klasse AB
speaker = Zweiwege-Standbox 4 Ω
tolerance = 0.4
age = 0.3
feedback_db = -1
feat_feedback = true
```

(The component names are the catalogue's German ones as written in the files; the sound panel shows them in the chosen language.)

**Your own tubes and circuits** are data (TOML), not program code. Started with `TUBE_PRESETS=/path/to/folder`, the player reads them without recompiling; the format is in [`tube-dsp/presets/README.md`](../../tube-dsp/presets/README.md).

## Options

![The Options menu](../images/gui-options-en.png)

- **Eco mode** (for laptops on battery). *Eco* calculates the vinyl with 4× instead of 8× oversampling and switches off hum, microphony and supply ripple of the tube and the disturbances of the vinyl. That saves about a third of the work, the basic sound stays. *Eco+* additionally switches off the feedback (about 43 % less work) and sounds audibly different: more distortion, less damping of the speaker. The CPU percentage barely drops because the processor clocks down when there is less to do; the gain shows in power consumption. Your own choice of details is kept.
- **Calculation accuracy.** 8× instead of 4× oversampling.
- **Display.** Measuring window of the distortion meter, **Appearance** (Light, Dark, System) and the genre column.
- **Output.** Output headroom (default −5 dB) and true-peak limiter (−0.5 dBTP).

![Light theme: the main window](../images/light/gui-main-en.png)

### The CPU meter

It shows the processing time of the whole program (sound, decoding and interface) like the computer's activity monitor: 100 % is one full processor core. Grey, yellow from 50 %, red from 80 %. If the sound calculation cannot keep up, the sound crackles. In bypass the load drops: the vinyl stops calculating at once, the tube model after ten seconds. Most expensive are a push-pull output stage, strong feedback, two preamp stages, 8× oversampling and the vinyl.

## What is stored

On quitting, the player writes `settings.txt` into the settings folder:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Stored are all sound values, switches, presets, the chosen chain, panels, window size and position, source, last opened folder and last played track (marked, not started). Next to it are the queue (`queue.m3u`), the library (`library.tsv`) and your own presets. The play position is not stored. Deleting `settings.txt` restores the start settings.
