# 4  Klang-Presets

Ein Preset fasst alle Klangeinstellungen unter einem Namen zusammen: Vorstufe, Endstufe, Lautsprecher, Kabel, Streuung, Alter, Zufallsreihe, Pegel, Lautsprecher-Mix, Quellwiderstand, Gegenkopplung, Presence, gemeinsames Netzteil, Mikrofonie, Brummen, Rauschen und alle Schalter der Feinheiten.

**Nicht enthalten:** Vinyl Stage und Tube Stage an/aus, Bypass, Oversampling-Faktor, Netzfrequenz, Ausgangsreserve und Limiter, Anzeigeeinstellungen.

## 4.1  Mitgelieferte Presets

Es sind **Annäherungen an Bauarten**, keine Nachbildungen bestimmter Geräte. Die Werte sind Schätzungen; der Klang wurde nicht gegen echte Geräte geprüft.

| Preset | Vorstufe, Endstufe, Lautsprecher | Besonderheiten (Streuung / Alter / Brummen) |
|---|---|---|
| Start-Preset (Willkommen!) | ECC83 zwei Stufen, EL34 Gegentakt, Regalbox 8 Ω | Mix 80 %, Vorstufe auf Standard (0 dB) |
| Eintakt-Hi-Fi (Klasse A) | ECC82, EL34 Eintakt, Breitbänder 8 Ω | 40 % / 20 % / −76 dBFS |
| Gegentakt-Hi-Fi (Williamson-Art) | ECC83 zwei Stufen, EL34 Gegentakt (Übertrager), Zweiwege-Standbox 4 Ω | 30 % / 10 % / −84 dBFS |
| Gegentakt Klasse AB (Hi-Fi der 1960er) | ECC83 zwei Stufen, EL34 Klasse AB, Zweiwege-Standbox 4 Ω | 10 dB Gegenkopplung, Röhrengleichrichter (Einbruch bei Lautstärke) |
| Gitarren-Combo-Art | ECC83 eine Stufe, EL34 Klasse AB, Breitbänder 8 Ω | ohne Gegenkopplung, Mikrofonie 60 %, 70 % / 50 % / −66 dBFS |
| Kleines Röhrenradio | ECC81, Übertrager klein, Breitbänder 8 Ω | 60 % / 60 % / −60 dBFS, Mikrofonie 50 % |
| Röhrenvorstufe, sauber (vor Transistor-Endstufe) | ECC83 zwei Stufen, Direkt, ideale Last | Lautsprecher-Mix 0 %, −90 dBFS |
| Warm und gesättigt (Eintakt, stark angefahren) | ECC83 eine Stufe, EL34 Eintakt, Regalbox 8 Ω | ohne Gegenkopplung, hoher Pegel |
| Gealterter Hi-Fi-Verstärker | ECC83 zwei Stufen, EL34 Gegentakt (Übertrager), Regalbox 8 Ω | 90 % / 80 % / −62 dBFS, Mikrofonie 70 % |
| Neutral (kaum Färbung) | ECC83 Kathodenfolger, Direkt, ideale Last | Streuung und Alter 0, Brummen und Rauschen aus; Kontrollpunkt |

(Streuung / Alter als Anteil des Reglers, Brummen als Pegel. „Gegenkopplung“ ohne Angabe heißt: Wert der gewählten Endstufe.)

Prüfung: Alle nennen nur vorhandene Bausteine und Kabel; jedes lädt und setzt seine Werte (Test im Player); alle laufen stabil mit Musiksignal (Ausgang endlich, Spitzen nicht über dem Eingang, Pegel −3,4 bis +0,1 dB gegenüber dem Eingang dank Lautheitsabgleich). **Nicht geprüft: Klang.**

## 4.2  Eigene Presets

„Speichern unter …“ legt eine Textdatei an:

- macOS: `~/Library/Application Support/AudioTubePlayer/presets/`
- Linux: `~/.config/AudioTubePlayer/presets/`
- Windows: `%APPDATA%\AudioTubePlayer\presets\`

Format wie `settings.txt`, `schlüssel = wert`, eine Zeile pro Wert. Beispiel (Auszug):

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

Die mitgelieferten liegen im Quellcode unter `player/presets/*.txt`.

## 4.3  Eigene Röhren und Schaltungen

Röhren, Vorstufen, Endstufen und Lautsprecher sind Daten (TOML, `tube-dsp/presets/`), keine Programmteile. Eigene Dateien kommen ohne Neukompilieren dazu: Ordner anlegen und den Player mit `TUBE_PRESETS=/Pfad/zum/Ordner` starten. Das Dateiformat steht in [`tube-dsp/presets/README.md`](../tube-dsp/presets/README.md).

## 4.4  Platten-Presets und Gesamt-Presets

Es gibt drei Arten von Presets. Ein **Röhren-Preset** (die zehn oben) setzt nur die Röhrenstrecke, ein **Platten-Preset** nur die Platte, ein **Gesamt-Preset** beide zusammen; welche Schlüssel zu welcher Art gehören, entscheidet das Präfix `phono_`. Die Bauteilstreuung (`tolerance`, `age`, `seed`) gehört zur Röhre und steht deshalb in Gesamt-Presets, nicht in Platten-Presets. Wählst du ein Einzelpreset, steht das Gesamt-Preset auf „(eigene Einstellung)“, und umgekehrt.

| Art | Mitgeliefert | Eigene Presets |
|---|---|---|
| Röhre | 10 (siehe oben) | Ordner `presets` |
| Platte | Start-Preset Vinyl (Willkommen!) · Platte neutral · Typisches MM-System · Feines MC-System · Alte Pressung, Innenrille · Klirrender Tonabnehmer · MM an Röhren-Phono (passiv) · MM an Transistor-Phono (nüchtern) · MC mit Übertrager 1:30 · MC mit Übertrager 1:20 an Röhre · Verzogene Platte, schwerer Arm | Ordner `presets_phono` |
| Gesamt | Start-Preset Gesamt (Willkommen!) · Digital pur · Hi-Fi-Anlage der 1960er mit Platte · Warmer Plattenabend · Küchenradio mit alter Platte · Gealterte Anlage | Ordner `presets_total` |

Die Ordner liegen neben `settings.txt`. Ein Platten-Preset enthält Tonabnehmer, Nadel, Plattenposition, Limiter-Schwelle, Bass-mono-Grenze, Last, die Schalter und die Pegel der Störungen (`phono_cart`, `phono_stylus`, `phono_pos`, `phono_limiter`, `phono_bassmono`, `phono_load_ohm`, `phono_load_pf`, `phono_feat_*`, `phono_rumble_db`, `phono_wow_pct`, `phono_crackle_rate`, `phono_noise_db`, `phono_arm_mass`, `phono_compliance`, `phono_warp_mm`). Nicht enthalten ist, ob die Platte an ist.

