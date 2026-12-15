# 4  Klang-Presets

Ein Preset fasst alle Klangeinstellungen unter einem Namen zusammen: Vorstufe, Endstufe, Lautsprecher, Kabel, Streuung, Alter, Zufallsreihe, Pegel, Lautsprecher-Mix, Quellwiderstand, Gegenkopplung, Presence, gemeinsames Netzteil, Mikrofonie, Brummen, Rauschen und alle Schalter der Feinheiten.

**Nicht enthalten:** Röhrenklang an/aus, Oversampling-Faktor, Netzfrequenz, Anzeigeeinstellungen.

## 4.1  Mitgelieferte Presets

Es sind **Annäherungen an Bauarten**, keine Nachbildungen bestimmter Geräte. Die Werte sind Schätzungen; der Klang wurde nicht gegen echte Geräte geprüft.

| Preset | Idee |
|---|---|
| Start-Preset (Willkommen!) | ECC83 zwei Stufen, EL34 Gegentakt, Regalbox, Mix 80 %, Vorstufe +4 dB über Standard |
| Eintakt-Hi-Fi (Klasse A) | Eintakt, wenig Gegenkopplung, Übertrager mit Vormagnetisierung, Röhrengleichrichter |
| Gegentakt-Hi-Fi (Williamson-Art) | Gegentakt mit Differenz-Phasenumkehr, kräftige Gegenkopplung |
| Gegentakt Klasse AB (Hi-Fi der 1960er) | niedriger Ruhestrom, Röhrengleichrichter (Einbruch bei Lautstärke), 10 dB Gegenkopplung |
| Gitarren-Combo-Art | Gegentakt ohne Gegenkopplung, mehr Brummen und Mikrofonie |
| Kleines Röhrenradio | kleine Übertrager, Breitbänder |
| Röhrenvorstufe, sauber | Vorstufe vor einer Transistor-Endstufe |
| Warm und gesättigt | Eintakt, stark angefahren |
| Gealterter Hi-Fi-Verstärker | Alter, mehr Streuung |
| Neutral (kaum Färbung) | Kontrollpunkt, Brummen und Rauschen aus |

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
