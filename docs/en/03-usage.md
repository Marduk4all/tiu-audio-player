# 3  Usage

## 3.1  Starting

```bash
cargo run --release -p player          # from source
open "dist/TIU Audio Player.app"       # macOS app after scripts/bundle_macos.sh
```

At the first start **Vinyl Stage and Tube Stage are on**, and all three presets (tube, vinyl, overall) are set to *Welcome!*. The welcome page shows short instructions. A folder or file can also be dropped into the window. Supported formats: MP3, M4A (AAC and ALAC), FLAC, Ogg Vorbis, WAV, AIFF (deliberately no Opus).

## 3.2  The window

- **Title row:** next to the name the **overall preset** (a combination of record and tube) with “Save …”, **Options** and the “?” for help texts; website and language on the right. In a narrow window (under 1320 points) this row instead holds the switches **Vinyl Stage: on/off**, **Tube Stage: on/off** and **Bypass** (both chains off together, pressing again restores the previous state), the **CPU indicator**, the red **LIMIT** lamp when needed (only while the output limiter acts), and below it Back, Play/Pause, Next, time and title and the overall preset.
- **Strips** (from 1320 points window width, to the right of the queue, see below): transport, vinyl, tube, volume and limiter.
- **Middle:** the sources **Files** and **Library** with three columns, below them the **queue** (see below).
- **Graph row** (follows the chosen chain; drag the handle above it to change its height): for the **tube** transfer curve (input against output, dashed the reference without tube, level peaks live), frequency response (small signal) and harmonics (H2 to H9 with total distortion); for the **record** its frequency response, tracing distortion (H2) over the record position and channel separation.
- **Bottom:** waveform (the RMS shape, scaled to the loudest point of the track, with “artist - title” as a watermark; click or drag to jump), below it on the left the switch for the graphs, on the right the one for the sound panel, and a message in between when needed.
- **Right:** the sound panel. At the top the switch **Vinyl | Tube** that selects the chain (teal = record, indigo = tube); below it the tabs **Sound**, **Details** and **Listening test**. The graph row follows the chosen chain. The record is described in [chapter 7](07-vinyl.md).

![Graph row of the tube: transfer curve, frequency response, harmonics](../images/graphs-en.png)

Keyboard: space = play/pause, left/right arrows = jump 5 s.

**Columns and queue (since 0.4.0).** After *Open folder* the middle shows three columns: folder, subfolder and tracks; *All* combines them, deeper levels count towards the subfolder. Double-clicking a track plays from there and replaces the queue with the shown list. Right-click: play, play next, add; *Append all* takes the whole list. Below is the **queue**: click plays (a monitor in the style of the strips: one line per track with no., title, artist, year and length, plus the album in a wide window; the playing track is a bar with level bars, played tracks are dimmed; on the right an overview strip shows the whole list, click or drag in it to jump; the header shows the number of tracks and total time (tooltip: time left) and the buttons Open, Save, Clear; the width follows the content, the height first matches the strips and can be changed with the divider; the year comes from the tag), right-click removes, dragging with the mouse changes the order (a line shows where the track goes; the list scrolls at its edge), *Save …* and *Open playlist …* for M3U/M3U8. M3U files can also be dropped onto the window. The queue survives quitting.

**Library (since 0.4.0).** Above the columns you switch between **Files** and **Library**; each keeps its own selection. With **Files**, *Open …* sits next to them (menu: file, folder, playlist; a file goes into the queue on its own, a folder into the columns). *Add folder …* reads the tags of all tracks below it; the columns are then artist (album artist, else artist), album and tracks. A field next to *Artist* searches the names. On start the columns open where the last played track is, with the track marked. *Rescan* only opens new and changed files, *Remove* takes a folder out of the library (the files stay). A folder that cannot be reached keeps its entries. The library is stored in `library.tsv` next to the settings.

**Folders under *Files*.** The three columns at the top show only folders: folder, subfolder and sub-subfolder. Clicking a folder in the third column moves all columns one level deeper, *‹ Back* next to *Open …* one level up again (also beyond the folder you opened). The tracks of the chosen folder are at the bottom left, next to the queue.

**Server (since 0.5.0).** The third source next to *Files* and *Library* is a Subsonic server (Navidrome, Airsonic, Gonic and others, also OpenSubsonic). *Server* shows a sign-in form: address (for example `192.168.1.10:4533` or `http://192.168.1.10:4533`; without `http://` or `https://` the app tries both, and an address copied from the browser with `/app/…` is cut down to the server), user and password. The password is only read to sign in; the address, user and a token (MD5 of password and salt, as the protocol provides) are stored, not the password. The columns are artist, album and tracks; the search next to *Artist* filters the names. When played, a track is downloaded as the original file into a folder `cache` next to the settings and played from there; the next track in the queue is fetched ahead of time (gapless). The folder is emptied at start and on sign-out and keeps at most twelve tracks. On start the artist and album are back at the last played track, and *Play* plays it. *Reload* reads the server again, *Sign out* forgets the login. Tracks from the server are not stored in saved playlists and not in the queue after a restart. With *All* under Artist the track list is empty: for a server that would be every track at once. Unencrypted `http://` is common on your own network or over Tailscale; on an open network use `https://`.

**CD (since 0.6.0).** The *CD* tab next to *Files* reads an inserted audio CD (macOS, Windows and Linux; *Search again* looks again, ⏏ ejects the CD). The tracks appear as artist *Audio CD*, album and track list; titles are the file names macOS shows on the CD, otherwise *Track 1, 2, …*. Nothing is fetched from the network. A track is read sector by sector from the drive into a temporary folder when played, and played from there (playing straight from the CD stutters): playback starts after about five seconds of lead, the rest is read in the background, and a whole track takes 20 to 60 seconds depending on the drive. Only one track is read at a time; switching cancels the reading. The waveform appears only once the track is fully read. Unreadable sectors become silence (up to 100 per track). CD files that come in through *Open …* or the remembered queue take the same route.

**Eco mode (Options → Eco mode).** For laptops and battery. **Eco** computes the vinyl stage at 4× instead of 8× oversampling, the tube always at 4×, and switches off hum, microphonics and supply ripple of the tube as well as the disturbances of the record (crackle, rumble, wow and flutter, groove noise, warp); the interface redraws a little less often. Measured (processor cycles of the whole app, start preset with vinyl), this saves about a third of the computing work; the basic sound stays. A small “ECO” or “ECO+” mark then appears next to the CPU display. The percentage display (“CPU”) barely drops because the processor clocks lower when there is less to do; the gain shows in power use (Activity Monitor: energy). **Eco+** also switches off the tube's negative feedback (about 43 % fewer cycles in total than without eco mode) and sounds audibly different: more distortion, less damping of the speaker. Your own choice of features is kept and applies again as soon as eco mode is off. The circuit is rebuilt on a change, a short click is possible.

**Dark appearance.** Under *Options → Display → Appearance* you can choose **Light** (default), **Dark** and **System** (follows the operating system). Dark recalls the first Winamp: matt grey case, black displays, green glowing text, level bars from green through yellow to red. The choice applies at once and is remembered.

**Genre column (since 0.6.0).** Under *Options → Display*, *Genre as an extra column* switches library and server to four columns: genre, artist, album, tracks. The genre comes from the files' tags (the library has to be rescanned once for that) or from the server. The width of all columns is set by dragging the dividers; a double-click on a divider makes them equal again. The widths are remembered.

### The strips

![Five strips: transport, vinyl, tube, volume, limiter](../images/strips-en.png)

Like the channel strips of a mixing desk, five strips of fixed height sit to the right of the queue. The queue row can still be resized vertically; a **double-click on the separator** above it sets it so that the strips are fully visible. Every strip has a bold title and, where something can be switched off, a small ON/OFF switch.

![The transport strip](../images/transport-en.png)

- **Transport:** at the top a pointer instrument for the **CPU load** (grey, yellow from 50 %, red from 80 %). Below it the green title window: the **artist** first, then the title (a ticker runs if the text does not fit), a line with **source** (CD, Server, Library or File), **file format** and **bit rate** plus a drawn **channel symbol** (one circle = mono, two = stereo; sample rate and bit depth are in the tooltip), and the time with a progress bar. Then Back, Play/Pause and Next, **Repeat** (off, all, one track), **Shuffle** (random order) and **Bypass Simulation** (record and tube off together; pressing again restores the previous state).
- **Vinyl:** ON/OFF, the record with the tonearm (the stylus follows the **Position** knob: outer to inner groove), the record preset, the knobs **Position** and **Mastering** (limiter before cutting), cartridge and stylus as a short note. **EDIT ▸ Vinyl** opens the sound panel at the record.
- **Tube:** ON/OFF, the two tubes (they glow with the level), the tube preset, the knobs **Preamp** and **Amp**, the current **distortion (THD)** with the harmonics H2 to H6. **EDIT ▸ Tube** opens the sound panel at the tube.
- **Volume:** as described below.
- **Limiter:** ON/OFF, two vertical meters (left the gain reduction, right the true-peak level of both channels), the knobs **Ceiling** (−6 to 0 dBTP) and **Release** (10 to 1000 ms), and below them a display with gain reduction (GR) and peak level (TP).

**Volume (since 0.6.0).** As the fourth strip stands a vertical fader with a stereo level meter (after fader and limiter, a gradient from teal to pink, with a peak mark), mute and balance. The fader runs from +10 dB to −∞ dB; drag or scroll changes it, a double-click sets 0 dB. The balance knob is dragged, a double-click centres it. Mute leaves the fader where it is. A lamp above the bars lights on clipping or when the limiter acts. The fader applies equally to record, tube and bypass and is remembered. The queue shows file names without the extension, and numbers in names sort as numbers (2 before 10).



The basic settings of the chosen chain.

**Tube:**

- **Preset of the chosen chain** (*Tube preset* or *Vinyl preset*): choose, *Save as …*, *Delete* (own ones only). Shows *(changed)* as soon as a value differs from the preset. See [Presets](04-presets.md).
- **Preamp, output stage, speaker:** choose from the catalogue; changes are cross-faded.
- **Speaker mix:** 0 % = signal without the speaker curve, 100 % = full speaker.
- **Level:** *Preamp* (input level) and *Output stage* (level between preamp and output tube), each −24 to +24 dB. More level = more saturation = more tube sound and distortion; 0 dB is clean.

**Record:** the vinyl preset, the **cartridge** (five types: MM, high-inductance MM, low- and medium-impedance MC, MM with odd harmonics) and the **stylus shape** (spherical, elliptical, line contact). Everything else is in the Details tab, each with its own switch.

## 3.4  The Details tab

All quirks of real devices, in signal order, each one switchable. On the tube side the default sounds clean; on the record side the disturbances are on at first (rumble −60 dB, wow and flutter 0.1 %, 4 crackles per second, groove noise −62 dB).

**Tube:**

| Block | Contents |
|---|---|
| Component tolerance | spread of all parts, *Re-roll* for another random series |
| Tube condition | age, warm-up, *Warm up again* |
| 1  Source and input | input network, source resistance |
| 2  Preamp | cathode capacitor, heater hum, microphonics |
| 3  Phase inverter | phase inverter of the push-pull stages |
| 4  Output stage and power supply | sag, hum from the supply, shared supply |
| 5  Output transformer | core saturation, treble resonance |
| 6  Negative feedback | switch, amount 0 to 24 dB, presence, *Value of the output stage* |
| 7  Speaker | speaker cable (choice) |
| 8  Interference | hum, noise, mains frequency 50/60 Hz |

**Options (⚙ at the very top, after *Bypass*):** Everything that applies to the whole program is in this menu rather than in the tabs: calculation accuracy (8× oversampling), display (measuring window, note on the heights) and output (output headroom, true-peak limiter).

Note: tolerance and age take effect when you release the slider, because the circuit is then rebuilt.

**Record** (details in [chapter 7](07-vinyl.md)):

| Block | Contents |
|---|---|
| Component tolerance | the same slider as for the tube, applies to both chains |
| Cutting (mastering) | limiter with threshold, bass mono with corner frequency, vertical limit |
| Groove and stylus | tracing distortion, record position from outer to inner, crosstalk |
| Cartridge and arm | distortion, resonance with load and cable, termination (resistance, capacitance), tonearm resonance (effective mass, compliance) |
| Turntable and groove (disturbances) | record warp, rumble, wow and flutter, crackle, groove noise, each with a level or height |
| MC step-up transformer (MC only) | ideal, 1:10, 1:20, 1:30; bandwidth, core distortion |
| Phono preamp (RIAA) | type (ideal, tube passive, tube with feedback, transistor); except with ideal input capacitance, noise, distortion; equalisation with component tolerance |

## 3.5  The Listening test tab (ABX)

You choose what is compared: **Vinyl**, **Tube** or **Vinyl and tube**. You listen alternately without (A) and with (B) the chosen chain; the other one stays as you set it. X is one of the two at random; say which. During the test *Vinyl Stage*, *Tube Stage* and *Bypass* are locked and no hint about X is visible. The result (hits, probability of doing as well by guessing according to a one-sided binomial test) appears only at the end; then the previous settings are restored. 4 to 40 rounds, default 12. Tip: first raise the levels in the Sound tab until you think you hear a difference, then check whether the test confirms it.

## 3.6  CPU indicator

It measures the **processing time of the whole program** (sound, decoding and window), as in the computer's activity monitor: 100 % is one full processor core. It is taken every half second and slightly smoothed (on Windows the indicator shows only the load of the audio path). For the sound: if the calculation cannot keep up, it crackles. Grey, yellow from 50 %, red from 80 %. In bypass the load drops: the record stops computing at once, the tube model after ten seconds (switching for a quick comparison keeps it warm); on switching back it starts again after a short, inaudible settling. More load: push-pull output stage, strong feedback, two preamps, 8× oversampling and the record. The window redraws only twice per second when paused or idle and about 25 times per second during playback; with the graphs hidden, even less.

## 3.7  What is saved

When quitting, the player writes `settings.txt`:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Saved are the sound values of both chains, switches, the names of the three presets, whether record and tube are on, the chosen chain, the choice in the listening test, oversampling, output headroom and limiter, panels, heights, tab, window size and position, the chosen source, last opened folder and last played track (marked, but not started). Next to it are the queue (`queue.m3u`) and the library (`library.tsv`). Not saved: playback position. A faulty file is skipped; deleting the file restores the start presets (both chains on).
