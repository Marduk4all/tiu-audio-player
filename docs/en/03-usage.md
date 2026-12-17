# 3  Usage

## 3.1  Starting

```bash
cargo run --release -p player          # from source
open "dist/TIU Audio Player.app"       # macOS app after scripts/bundle_macos.sh
```

At the first start **Vinyl Stage and Tube Stage are on**, and all three presets (tube, vinyl, overall) are set to *Welcome!*. The welcome page shows short instructions. A folder or file can also be dropped into the window. Supported formats: MP3, M4A (AAC and ALAC), FLAC, Ogg Vorbis, WAV, AIFF (deliberately no Opus).

## 3.2  The window

- **Title row:** next to the name the switches **Vinyl Stage: on/off**, **Tube Stage: on/off** and **Bypass** (both chains off; press again to restore the previous state), the **?** for help texts, the **CPU indicator** and, when needed, the red **LIMIT** lamp (only while the output limiter works); in a narrow window they move below. Website and language on the right.
- **Below:** on the left back, play/pause, next, the time and the current track, on the right the **overall preset** (a combination of record and tube) with *Save …*.
- **Middle:** the sources **Files** and **Library** with three columns, below them the **queue** (see below).
- **Graph row** (follows the chosen chain; drag the handle above it to change its height): for the **tube** transfer curve (input against output, dashed the reference without tube, level peaks live), frequency response (small signal) and harmonics (H2 to H9 with total distortion); for the **record** its frequency response, tracing distortion (H2) over the record position and channel separation.
- **Bottom:** waveform (the RMS shape, scaled to the loudest point of the track, with “artist - title” as a watermark; click or drag to jump), below it on the left the switch for the graphs, on the right the one for the sound panel, and a message in between when needed.
- **Right:** the sound panel. At the top the switch **Vinyl | Tube** that selects the chain (teal = record, indigo = tube); below it the tabs **Sound**, **Details** and **Listening test**. The graph row follows the chosen chain. The record is described in [chapter 7](07-vinyl.md).

Keyboard: space = play/pause, left/right arrows = jump 5 s.

**Columns and queue (since 0.4.0).** After *Open folder* the middle shows three columns: folder, subfolder and tracks; *All* combines them, deeper levels count towards the subfolder. Double-clicking a track plays from there and replaces the queue with the shown list. Right-click: play, play next, add; *Append all* takes the whole list. Below is the **queue**: click plays, right-click removes, *Save …* and *Open playlist …* for M3U/M3U8. M3U files can also be dropped onto the window. The queue survives quitting.

**Library (since 0.4.0).** Above the columns you switch between **Files** and **Library**; each keeps its own selection. With **Files**, *Open …* sits next to them (menu: file, folder, playlist; a file goes into the queue on its own, a folder into the columns). *Add folder …* reads the tags of all tracks below it; the columns are then artist (album artist, else artist), album and tracks. A field next to *Artist* searches the names. On start the columns open where the last played track is, with the track marked. *Rescan* only opens new and changed files, *Remove* takes a folder out of the library (the files stay). A folder that cannot be reached keeps its entries. The library is stored in `library.tsv` next to the settings.

**Folders under *Files*.** The three columns at the top show only folders: folder, subfolder and sub-subfolder. Clicking a folder in the third column moves all columns one level deeper, *‹ Back* next to *Open …* one level up again (also beyond the folder you opened). The tracks of the chosen folder are at the bottom left, next to the queue.

**Server (since 0.5.0).** The third source next to *Files* and *Library* is a Subsonic server (Navidrome, Airsonic, Gonic and others, also OpenSubsonic). *Server* shows a sign-in form: address (for example `192.168.1.10:4533` or `http://192.168.1.10:4533`; without `http://` or `https://` the app tries both, and an address copied from the browser with `/app/…` is cut down to the server), user and password. The password is only read to sign in; the address, user and a token (MD5 of password and salt, as the protocol provides) are stored, not the password. The columns are artist, album and tracks; the search next to *Artist* filters the names. When played, a track is downloaded as the original file into a folder `cache` next to the settings and played from there; the next track in the queue is fetched ahead of time (gapless). The folder is emptied at start and on sign-out and keeps at most twelve tracks. On start the artist and album are back at the last played track, and *Play* plays it. *Reload* reads the server again, *Sign out* forgets the login. Tracks from the server are not stored in saved playlists and not in the queue after a restart. With *All* under Artist the track list is empty: for a server that would be every track at once. Unencrypted `http://` is common on your own network or over Tailscale; on an open network use `https://`.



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
| Calculation accuracy | 8× oversampling (option, twice the computing effort) |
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
| Display | measuring window 0.1 to 1 s, heights of graphs and waveform |
| Output | output headroom −12 to 0 dB (default −5 dB), true-peak limiter; applies to both chains and the bypass ([1.14](01-signal-path.md#114--output-headroom-and-limiter-true-peak)) |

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

It measures how much time the tube and record models together need for the music, relative to its duration, based on one processor core. Above 100 % the calculation cannot keep up (the sound crackles). Grey, orange from 50 %, red from 80 %. In bypass the load drops: the record stops computing at once, the tube model after ten seconds (switching for a quick comparison keeps it warm); on switching back it starts again after a short, inaudible settling. More load: push-pull output stage, strong feedback, two preamps, 8× oversampling and the record (everything on: about 11 % of a core more, up to 17 % with a tube preamp). With the graphs hidden the frame rate drops to save computing power.

## 3.7  What is saved

When quitting, the player writes `settings.txt`:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Saved are the sound values of both chains, switches, the names of the three presets, whether record and tube are on, the chosen chain, the choice in the listening test, oversampling, output headroom and limiter, panels, heights, tab, window size and position, the chosen source, last opened folder and last played track (marked, but not started). Next to it are the queue (`queue.m3u`) and the library (`library.tsv`). Not saved: playback position. A faulty file is skipped; deleting the file restores the start presets (both chains on).
