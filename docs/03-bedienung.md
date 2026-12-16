# 3  Bedienung

## 3.1  Starten

```bash
cargo run --release -p player          # aus dem Quellcode
open "dist/TIU Audio Player.app"       # macOS-App nach scripts/bundle_macos.sh
```

Beim ersten Start sind **Vinyl Stage und Tube Stage an**, und alle drei Presets (Röhre, Platte, Gesamt) stehen auf „Willkommen!“. Die Willkommensseite zeigt eine Kurzanleitung. Ein Ordner oder eine Datei lässt sich auch ins Fenster ziehen. Unterstützte Formate: MP3, M4A (AAC und ALAC), FLAC, Ogg Vorbis, WAV, AIFF (Opus bewusst nicht).

## 3.2  Aufbau des Fensters

- **Oben, erste Zeile:** in der Mitte die Schalter **„Vinyl Stage: an/aus“**, **„Tube Stage: an/aus“** und **„Bypass“** (beide Strecken zusammen aus, noch einmal drücken stellt den Zustand von vorher wieder her), das „?“ für Hilfetexte, die **CPU-Anzeige**, daneben bei Bedarf die rote Lampe **„LIMIT“** (nur solange der Ausgangs-Limiter eingreift) und rechts der Schalter für das Klang-Panel.
- **Oben, zweite Zeile:** links „Ordner öffnen …“ und „Datei öffnen …“, rechts das **Gesamt-Preset** (eine Kombination aus Platte und Röhre) mit „Speichern …“.
- **Mitte:** Titelliste (sortiert nach Album, CD-Nummer, Tracknummer; Spalten entfallen bei schmalem Fenster).
- **Grafikzeile** (folgt der gewählten Strecke, die Höhe lässt sich am Griff darüber ziehen): bei der **Röhre** Kennlinie (Eingang gegen Ausgang, gestrichelt die Referenz ohne Röhre, Pegelspitzen live), Frequenzgang (Kleinsignal) und Oberwellen (H2 bis H9 mit Klirr); bei der **Platte** Frequenzgang der Platte, Abtastverzerrung (H2) über der Plattenposition und Kanaltrennung.
- **Unten:** Wellenform (die RMS-Form, auf die lauteste Stelle des Titels skaliert, mit dem Titel als Wasserzeichen; Klick oder Ziehen springt), Zurück, Play/Pause, Weiter, Zeit.
- **Rechts:** das Klang-Panel. Oben der Umschalter **Platte | Röhre**, der die Strecke wählt (türkis = Platte, indigo = Röhre); darunter die Reiter **Klang**, **Feinheiten** und **Hörtest**. Die Grafikzeile folgt der gewählten Strecke. Die Platte ist in [Kapitel 7](07-phono.md) beschrieben.

Tastatur: Leertaste = Play/Pause, Pfeile links/rechts = 5 s springen.

## 3.3  Reiter „Klang“

Die Grundeinstellungen der gewählten Strecke.

**Röhre:**

- **Preset der gewählten Strecke** („Röhren-Preset“ oder „Platten-Preset“): Auswahl, „Speichern unter …“, „Löschen“ (nur eigene). Zeigt „(geändert)“, sobald ein Wert vom Preset abweicht. Siehe [Presets](04-presets.md).
- **Vorstufe, Endstufe, Lautsprecher:** Auswahl aus dem Katalog; der Wechsel blendet weich über.
- **Lautsprecher-Mix:** 0 % = Signal ohne Lautsprecherkurve, 100 % = voller Lautsprecher.
- **Pegel:** „Vorstufe“ (Eingangspegel) und „Endstufe“ (Pegel zwischen Vorstufe und Endröhre), je −24 bis +24 dB. Mehr Pegel = mehr Sättigung = mehr Röhrenklang und Klirr; 0 dB ist sauber.

**Platte:** das Platten-Preset, der **Tonabnehmer** (fünf Typen: MM, MM hochinduktiv, MC niedrige und mittlere Impedanz, MM mit ungeraden Oberwellen) und die **Nadelform** (sphärisch, elliptisch, Linienkontakt). Alles Weitere steht unter „Feinheiten“, jeweils mit eigenem Schalter.

## 3.4  Reiter „Feinheiten“

Alle Eigenheiten echter Geräte, in der Reihenfolge des Signals, jede einzeln abschaltbar. Bei der Röhre klingt die Grundeinstellung sauber; bei der Platte sind die Störungen anfangs an (Rumpeln −60 dB, Gleichlauf 0,1 %, Knistern 4 je Sekunde, Rillenrauschen −62 dB).

**Röhre:**

| Block | Inhalt |
|---|---|
| Rechengenauigkeit | 8-faches Oversampling (Option, doppelter Rechenaufwand) |
| Bauteilstreuung | Streuung aller Teile, „Würfeln“ für andere Zufallsreihe |
| Röhrenzustand | Alter, Aufwärmphase, „Neu aufwärmen“ |
| 1  Quelle und Eingang | Eingangsnetzwerk, Quellwiderstand |
| 2  Vorstufe | Kathodenkondensator, Heizungsbrummen, Mikrofonie |
| 3  Phasenumkehr | Phasenumkehrstufe der Gegentakt-Endstufen |
| 4  Endstufe und Netzteil | Sag, Brummen aus dem Netzteil, gemeinsames Netzteil |
| 5  Ausgangsübertrager | Kernsättigung, Höhenresonanz |
| 6  Gegenkopplung | Schalter, Stärke 0 bis 24 dB, Presence, „Wert der Endstufe“ |
| 7  Lautsprecher | Lautsprecherkabel (Auswahl) |
| 8  Störungen | Brummen, Rauschen, Netzfrequenz 50/60 Hz |
| Anzeige | Messfenster 0,1 bis 1 s, Höhen von Grafiken und Wellenform |
| Ausgang | Ausgangsreserve −12 bis 0 dB (Grundeinstellung −5 dB), True-Peak-Limiter; wirkt auf beide Strecken und den Bypass ([1.14](01-signalweg.md#114--ausgangsreserve-und-limiter-true-peak)) |

Hinweis: Streuung und Alter wirken nach dem Loslassen des Reglers, weil die Schaltung dann neu gebaut wird.

**Platte** (Einzelheiten in [Kapitel 7](07-phono.md)):

| Block | Inhalt |
|---|---|
| Bauteilstreuung | derselbe Regler wie bei der Röhre, wirkt auf beide Strecken |
| Schneiden (Mastering) | Limiter mit Schwelle, Bass mono mit Grenzfrequenz, Vertikalbegrenzung |
| Rille und Nadel | Abtastverzerrung, Plattenposition von außen nach innen, Übersprechen |
| Tonabnehmer und Arm | Klirr, Resonanz mit Last und Kabel, Abschluss (Widerstand, Kapazität), Tonarmresonanz (effektive Masse, Nachgiebigkeit) |
| Laufwerk und Rille (Störungen) | Plattenschlag, Rumpeln, Gleichlauf (Wow und Flutter), Knistern, Rillenrauschen, je mit Pegel oder Höhe |
| MC-Übertrager (nur MC) | ideal, 1:10, 1:20, 1:30; Bandgrenzen, Kernverzerrung |
| Phonovorstufe (RIAA) | Bauart (ideal, Röhre passiv, Röhre mit Gegenkopplung, Transistor); außer bei ideal Eingangskapazität, Rauschen, Verzerrung; Entzerrung mit Bauteiltoleranz |

## 3.5  Reiter „Hörtest“ (ABX)

Du wählst, was verglichen wird: **Platte**, **Röhre** oder **Platte und Röhre**. Du hörst abwechselnd ohne (A) und mit (B) die gewählte Strecke; die andere bleibt so, wie du sie eingestellt hast. X ist zufällig eines von beiden; sag, welches. Während des Tests sind „Vinyl Stage“, „Tube Stage“ und „Bypass“ gesperrt und kein Hinweis auf X sichtbar. Das Ergebnis (Treffer, Wahrscheinlichkeit durch Raten nach einseitigem Binomialtest) erscheint erst am Ende; danach wird die vorherige Einstellung wiederhergestellt. 4 bis 40 Durchgänge, Standard 12. Tipp: Erst im Reiter „Klang“ die Pegel erhöhen, bis man einen Unterschied zu hören glaubt, und dann prüfen, ob der Test das bestätigt.

## 3.6  CPU-Anzeige

Gemessen wird, wie viel Zeit das Röhren- und das Plattenmodell zusammen für die Musik brauchen, im Verhältnis zu deren Dauer, bezogen auf einen Prozessorkern. Über 100 % kommt die Berechnung nicht hinterher (Ton knackt). Grau, ab 50 % orange, ab 80 % rot. Mehr Last: Gegentakt-Endstufe, starke Gegenkopplung, zwei Vorstufen, 8× Oversampling und die Platte (alles an: etwa 11 % eines Kerns zusätzlich, mit Röhrenvorstufe bis 17 %). Bei ausgeblendeten Grafiken sinkt die Bildrate, um Rechenleistung zu sparen.

## 3.7  Gespeichert wird

Beim Beenden schreibt der Player `settings.txt`:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Gespeichert sind Klangwerte beider Strecken, Schalter, die Namen der drei Presets, ob Platte und Röhre an sind, die gewählte Strecke, die Wahl im Hörtest, Oversampling, Ausgangsreserve und Limiter, Panels, Höhen, Reiter, Fenstergröße und -lage, zuletzt geöffneter Ordner und zuletzt gespielter Titel (markiert, aber nicht gestartet). Nicht gespeichert: Abspielposition. Eine fehlerhafte Datei wird übersprungen; Löschen der Datei stellt die Start-Presets wieder her (beide Strecken an).
