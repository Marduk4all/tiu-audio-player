# Bedienung

Der TIU Audio Player spielt Musik durch eine Simulation: erst eine **Schallplatte** (Tonabnehmer, Nadel, Entzerrung), dann eine **Röhrenanlage** (Vorstufe, Endstufe, Übertrager, Lautsprecher). Jedes Teil lässt sich einzeln abschalten. Wie das gerechnet wird, steht in der [Technik](technik.md).

![Das Hauptfenster mit Bibliothek, Warteschlange, Album, Streifen, Klang-Panel und Wellenform](images/gui-main-de.png)

## Kurzstart

1. **Starten.** Die fertige App gibt es unter [Releases](https://github.com/Marduk4all/tiu-audio-player/releases/latest) (macOS, Windows, Linux). Aus dem Quellcode: `cargo run --release -p player`.
2. **Musik holen.** Einen Ordner, eine Datei oder eine M3U-Playlist einfach ins Fenster ziehen. Oder oben bei **Quelle** wählen: *Dateien*, *CD*, *Bibliothek* oder *Server*.
3. **Abspielen.** Doppelklick auf einen Titel. Er und alles darunter landen in der **Warteschlange**.
4. **Hören, was die Simulation tut.** Der Schalter **Pure Direct** im Transport-Streifen schaltet Platte, Röhre, EQ und Loudness zusammen ab; ein zweiter Druck stellt den Stand von vorher wieder her. Wechsle zwischen beiden Zuständen, am besten mit dem [Hörtest](#hörtest-abx).
5. **Klang verändern.** Unten rechts **Klang-Panel einblenden**, dann oben **Platte** oder **Röhre** wählen und ein Preset aussuchen.

Beim ersten Start sind Platte und Röhre an, die Hilfetexte, das Klang-Panel und die Grafiken ausgeblendet, und das Erscheinungsbild folgt dem System. Unterstützte Formate: MP3, M4A (AAC und ALAC), FLAC, Ogg Vorbis, WAV, AIFF.

Beim ersten Start bietet der Bildschirm die vier Quellen direkt an (Ordner öffnen, Bibliothek anlegen, Musikserver einrichten, Audio-CD abspielen).

Tastatur: **Leertaste** = Play/Pause, **← →** = 5 Sekunden springen.

## Das Fenster

Von oben nach unten:

- **Kopfzeile.** Links Name und Version, in der Mitte das **Gesamt-Preset** (Platte, Röhre und alle Streifen zusammen) mit *Speichern …*, *Optionen* und **?** (Hilfetexte an/aus). Rechts die Links **Technik**, **Handbuch** und **Website** und der Sprachschalter DE/EN. Wird der Platz knapp, fallen Streifen weg, in dieser Reihenfolge: zuerst das Album, dann der Limiter, dann Vinyl und Röhre (ihre Schalter und der Bypass stehen dann oben in der Titelzeile), zuletzt Loudness und EQ. Transport und Lautstärke bleiben nach Möglichkeit stehen, die Warteschlange behält immer ihre Breite. Reicht der Platz nicht einmal dafür (schmales Fenster oder breites Klang-Panel), stehen die Tasten von Transport und Lautstärke wie früher oben.
- **Quelle.** Spalten zum Auswählen (siehe [Quellen](#quellen)).
- **Warteschlange und Streifen.** Eine Reihe aus Warteschlange, Album, Transport, Vinyl, Röhre, Lautstärke und Limiter.
- **Grafiken** (einblendbar). Sie folgen der gewählten Strecke: bei der Röhre Kennlinie, Frequenzgang und Oberwellen, bei der Platte Frequenzgang, Abtastverzerrung und Kanaltrennung. Die Höhe lässt sich am Griff darüber ziehen.
- **Wellenform.** Die Lautstärke-Form des Titels mit dem Namen als Wasserzeichen. Klick oder Ziehen springt.
- **Audioausgang** (ganz unten in der Mitte). Wählt das Ausgabegerät und zeigt Verbindungsart und Abtastrate. *Systemstandard* folgt dem Betriebssystem; ein eigenes Gerät wird gespeichert. Linux nennt meist keine Verbindungsart. AirPlay wählst du unter macOS im Kontrollzentrum.
- **Klang-Panel** (einblendbar, rechts). Oben **Platte | Röhre**, darunter die Reiter *Klang*, *Feinheiten* und *Hörtest*.

![Grafikzeile der Röhre: Kennlinie, Frequenzgang, Oberwellen](images/graphs-de.png)

## Quellen

Der Schalter oben links wählt die Quelle. Jede Quelle merkt sich ihre Auswahl.

**Dateien.** Drei Spalten zeigen Ordner, Unterordner und Unter-Unterordner; die Titel des gewählten Ordners stehen rechts. Ein Klick in der dritten Spalte rückt alle Spalten eine Ebene tiefer, *‹ Zurück* wieder hinauf. *Öffnen …* nimmt Datei, Ordner oder Playlist.

**Bibliothek.** *Ordner hinzufügen …* liest die Tags aller Titel darunter. Die Spalten sind Künstler, Album und Titel, auf Wunsch davor das Genre (*Optionen → Anzeige*). Das Suchfeld neben *Künstler* filtert die Namen. *Neu einlesen* öffnet nur neue und geänderte Dateien, *Entfernen* nimmt einen Ordner aus der Bibliothek (die Dateien bleiben). Die Spaltenbreiten lassen sich an den Trennern ziehen; ein Doppelklick verteilt gleichmäßig.

**Server.** Ein Subsonic-Server (Navidrome, Airsonic, Gonic und andere, auch OpenSubsonic). Eingegeben werden Adresse, Benutzer und Passwort. Gespeichert werden nur Adresse, Benutzer und ein Token (MD5 aus Passwort und Salz, wie es das Protokoll vorsieht), nicht das Passwort. Ein Titel wird beim Abspielen als Originaldatei in einen Zwischenordner geladen (der nächste schon vorher, damit es nahtlos bleibt). Unverschlüsseltes `http://` ist im eigenen Netz üblich; im offenen Netz gehört `https://` davor.

**CD.** Liest eine eingelegte Audio-CD. Ein Titel wird sektorweise in einen Zwischenordner gelesen; die Wiedergabe beginnt nach etwa fünf Sekunden Vorlauf. Das Lesen eines ganzen Titels dauert je nach Laufwerk 20 bis 60 Sekunden. Nicht lesbare Sektoren werden zu Stille. Es wird nichts aus dem Netz geholt; die Titel heißen so, wie das System sie zeigt.

**Titel auswählen.** Doppelklick spielt ab diesem Titel und ersetzt die Warteschlange durch die angezeigte Liste. Rechtsklick: *abspielen*, *als Nächstes*, *anhängen*. *Alle anhängen* nimmt die ganze Liste. In der Titelspalte steht nur der Titel; der Interpret erscheint, wenn man mit der Maus darüber bleibt.

## Warteschlange

Eine Zeile je Titel mit Nummer, Titel, Interpret, Album, Jahr und Dauer. Die Spalten richten sich nach dem Inhalt. Der laufende Titel ist als Balken mit Pegelsäulen hervorgehoben, gespielte Titel sind gedimmt. Rechts zeigt eine schmale Leiste die ganze Liste; Klick oder Ziehen darin springt.

- Im Kopf steht die **noch offene Laufzeit** der Warteschlange (Rest des laufenden Titels plus alle folgenden). Der Tooltip nennt zusätzlich die Zahl der Titel und die Gesamtdauer.
- **Öffnen**, **Speichern**, **Leeren** im Kopf; Playlists sind M3U/M3U8. M3U-Dateien lassen sich auch ins Fenster ziehen.
- **Ziehen** ändert die Reihenfolge (eine Linie zeigt, wohin der Titel kommt), **Rechtsklick** entfernt.
- Die Warteschlange bleibt nach dem Beenden erhalten, mit Ausnahme von Titeln vom Server.
- Die Höhe der Reihe lässt sich am Trenner darüber ändern; ein **Doppelklick** darauf zeigt die Streifen ganz.

## Die Streifen

![Warteschlange, Album, Transport, Vinyl, Röhre, Lautstärke und Limiter](images/strips-de.png)

Wie die Kanalzüge eines Mischpults sitzen die Streifen in einer Reihe. Jeder hat oben eine Überschrift und, wo es etwas abzuschalten gibt, einen kleinen **AN/AUS**-Schalter mit dem Ein/Aus-Symbol (grün, wenn an).

**Album.** Erscheint rechts neben der Warteschlange, sobald genug Platz bleibt (er fällt als erster Streifen weg). Es zeigt das Cover (eingebettetes Bild, eine Bilddatei im Ordner wie `cover.jpg` oder `folder.jpg`, beim Server das Cover vom Server), darunter Interpret, Album, Jahr, Titelzahl und Spieldauer. Zwei Kabel verbinden das Album mit dem Transport und schwingen nach, wenn man das Fenster in der Größe ändert; sie sind reine Dekoration.

**Transport.** Oben ein Zeigerinstrument für die **CPU-Last**. Darunter das Titelfenster: Interpret und Titel (zu lang = Lauftext), Quelle, Format und Datenrate mit einem Symbol für Mono (ein Kreis) oder Stereo (zwei), Zeit mit Fortschrittsbalken. Darunter Zurück, Play/Pause, Weiter, **Repeat** (aus, alle, ein Titel), **Shuffle** und **Bypass Simulation** (Platte und Röhre zusammen aus; noch einmal drücken stellt den Zustand von vorher wieder her).

**Vinyl.** Die Platte mit Tonarm, das Platten-Preset, die Regler **Position** (Nadel von außen nach innen) und **Mastering** (Begrenzer vor dem Schnitt) und eine Kurzangabe zu Tonabnehmer und Nadel. **EDIT ▸ Platte** öffnet das Klang-Panel bei der Platte.

**Röhre.** Die zwei Röhren glühen mit dem Pegel. Dazu das Röhren-Preset, die Regler **Vorstufe** und **Endstufe**, der aktuelle **Klirrfaktor (THD)** mit den Oberwellen H2 bis H6 und **EDIT ▸ Röhre**.

**Lautstärke.** Ein Fader von +10 dB bis −∞ mit Stereo-Pegelanzeige und Spitzenmarke, dazu **Mute** und **Balance** (ein kleiner waagerechter Fader oben). Ziehen oder Mausrad ändern, Doppelklick setzt auf 0 dB bzw. Mitte. Eine Lampe zeigt Übersteuerung. Der Fader wirkt gleich auf Platte, Röhre und Bypass.

**EQ.** Ein einfacher Klangregler, sehr schmal, hinter der Röhre und vor der Lautstärke, standardmäßig aus: **Bass** und **Höhen** als zwei Regler übereinander, je ±10 dB mit sanfter Flanke, in der Mitte gerade (Doppelklick setzt 0 dB). Das Fenster zeigt den Frequenzgang; die Eckfrequenzen (Standard 200 Hz und 6 kHz) sind im Reiter EQ des Klang-Panels einstellbar (Bass 100 bis 400 Hz, Höhen 2 bis 8 kHz). Dazu kommt ein kleiner dritter Regler **Air**: eine sehr flache Höhenanhebung nach dem Vorbild des Air Bands vom Maag EQ4, nur anhebend, 0 bis +17 dB. Seine Eckfrequenz (2,5 · 5 · 10 · 15 · 20 · 40 kHz, Standard 40 kHz) wählst du im Reiter EQ. Aus heißt unverändert. Als Vorbild dienten die Angaben der Harman-Kardon-Verstärker der PM6-Reihe (Bass und Höhen je ±10 dB, Eckfrequenzen 200 oder 400 Hz und 2 oder 6 kHz); zum PM635i selbst gibt es keine veröffentlichte Schaltung.

**Loudness.** Eine adaptive Loudness hinter der Lautstärke, standardmäßig aus. Sie misst den Pegel, der hinter dem Fader ankommt, und hebt bei leiserer Wiedergabe Bass und hohe Höhen an, so wie das Ohr sie dann schwächer hört (Kurven gleicher Lautstärke, ISO 226). Das Fenster zeigt die Kurve von 20 Hz bis 20 kHz: durchgezogen, was wirkt, gestrichelt, was die Kurven ohne Grenze verlangen; oben rechts die Anhebung bei 100 Hz und 10 kHz. Darunter steht der geschätzte Pegel **am Ohr** in phon. Regler **Stärke** (0 bis 150 %) und **Grenze** (größte Basswinkung, +6 bis +18 dB). **REF. SETZEN**: Stell die Lautstärke ein, bei der es für dich richtig klingt, und drück die Taste, während Musik läuft; dieser Pegel gilt als 80 phon, dort tut die Stufe nichts. Die Taste blinkt dabei kurz grün. **EDIT ▸ Loudness** öffnet den Reiter *Loudness* im Klang-Panel (Referenz, Stärke, Grenze und Glättung der Messung, im Reiter Feinheiten der Schalter). Während eines Blindtests ist der Schalter gesperrt. Statt die Referenz zu messen, lässt sie sich auch von Hand einrichten: Der kleine Regler „Offset“ unter den beiden Reglern (±12 dB) verschiebt die Referenz. Nach rechts gilt der Pegel als weiter unter der Referenz, es wird auch bei schon leisen Stücken mehr angehoben; nach links weniger. „Ref. setzen“ stellt den Offset auf 0 zurück.

**Limiter.** Ein True-Peak-Begrenzer am Ende der Kette: links die Absenkung, rechts der Spitzenpegel beider Kanäle, dazu **Ceiling** (−6 bis 0 dBTP) und **Release** (10 bis 1000 ms).

## Klang-Panel

Oben wählt **Platte | Röhre**, welche Strecke bearbeitet wird; die Grafiken folgen. Die Presets der Strecke stehen im Reiter *Klang*.

### Reiter Klang

| Röhre | Platte |
|---|---|
| ![Klang-Reiter der Röhre](images/sound-tube-de.png) | ![Klang-Reiter der Platte](images/sound-vinyl-de.png) |

- **Preset:** Auswahl, *Speichern unter …*, *Löschen* (nur eigene). *(geändert)* erscheint, sobald ein Wert vom Preset abweicht.
- **Röhre:** Vorstufe, Endstufe und Lautsprecher aus dem Katalog; **Lautsprecher-Mix** (0 % = ohne Lautsprecherkurve, 100 % = voller Lautsprecher); **Pegel** der Vorstufe und der Endstufe (je −24 bis +24 dB). Mehr Pegel heißt mehr Sättigung, mehr Röhrenklang und mehr Klirr; 0 dB ist sauber.
- **Platte:** Tonabnehmer (MM, MM hochinduktiv, MC niedrige und mittlere Impedanz, MM mit ungeraden Oberwellen) und Nadelform (sphärisch, elliptisch, Linienkontakt).

### Reiter Feinheiten

Alle Eigenheiten echter Geräte, **in der Reihenfolge des Signals und jede einzeln abschaltbar**. Oben steht die **Bauteilstreuung** (Toleranz aller Teile; „Würfeln“ ändert die Zufallsreihe), bei der Röhre außerdem Alter und Aufwärmphase. Streuung und Alter wirken nach dem Loslassen des Reglers, weil die Schaltung dann neu gebaut wird.

| Röhre | Platte |
|---|---|
| ![Feinheiten der Röhre](images/details-tube-de.png) | ![Feinheiten der Platte](images/details-vinyl-de.png) |

- **Röhre:** 1 Quelle und Eingang · 2 Vorstufe (Kathodenkondensator, Heizungsbrummen, Mikrofonie) · 3 Phasenumkehr · 4 Endstufe und Netzteil (Einbruch bei Last, Brummen, gemeinsames Netzteil) · 5 Ausgangsübertrager · 6 Gegenkopplung und Presence · 7 Lautsprecherkabel · 8 Störungen (Brummen, Rauschen, 50/60 Hz).
- **Platte:** Schneiden (Limiter, Bass mono, Vertikalbegrenzung) · Rille und Nadel (Abtastverzerrung, Plattenposition) · Tonabnehmer und Arm (Übersprechen, Klirr, Resonanz mit Last, Tonarmresonanz) · Laufwerk und Rille (Plattenschlag, Rumpeln, Gleichlauf, Knistern, Rillenrauschen) · MC-Übertrager (nur MC) · Phonovorstufe mit RIAA-Entzerrung.

Bei der Röhre klingt die Grundeinstellung sauber. Bei der Platte sind die Störungen anfangs an (Rumpeln −60 dB, Gleichlauf 0,1 %, Knistern 4 je Sekunde, Rillenrauschen −62 dB).

### Raumkorrektur

Die Taste **Raumkorrektur** unter der Streckenwahl öffnet fünf Glockenfilter gegen dröhnende Töne im Raum. Jedes Band lässt sich einzeln schalten und hat **Frequenz** (20 Hz bis 20 kHz), **Gain** (−15 bis +20 dB) und **Bandbreite** (0,05 bis 3 Oktaven). Eine Kurve zeigt das Ergebnis. Die Filter sitzen hinter Lautstärke und Loudness, direkt vor dem Limiter.

So findest du Resonanzen: Am Hörplatz sitzen, **Rosa Rauschen** leise einschalten (es ersetzt die Musik), ein Band mit schmaler Bandbreite anheben und die Frequenz langsam durchdrehen. Wo es deutlich stärker dröhnt als daneben, das Band absenken. Am meisten bringt das unterhalb von etwa 300 Hz. Das Rauschen endet, wenn du einen Titel startest oder das Feld verlässt.

**Pure Direct** lässt die Raumkorrektur an. Sie wird mit den Einstellungen gespeichert, gehört aber zu keinem Preset.

### Hörtest (ABX)

![Der Reiter Hörtest](images/test-de.png)

Du wählst, was verglichen wird: **Platte**, **Röhre** oder **Platte und Röhre**. Du hörst abwechselnd ohne (A) und mit (B) die gewählte Strecke; X ist zufällig eines von beiden, und du sagst, welches. Während des Tests sind die Schalter für Platte, Röhre und Bypass gesperrt. Das Ergebnis (Treffer und die Wahrscheinlichkeit, so viele durch Raten zu erreichen, nach einseitigem Binomialtest) erscheint erst am Ende; danach wird die vorherige Einstellung wiederhergestellt. 4 bis 40 Durchgänge, Standard 12. Tipp: Erst im Reiter *Klang* die Pegel erhöhen, bis man einen Unterschied zu hören glaubt, und dann prüfen, ob der Test das bestätigt.

## Presets

Ein Preset fasst alle Klangeinstellungen einer Strecke unter einem Namen zusammen. Es gibt drei Arten:

| Art | Inhalt | Mitgeliefert |
|---|---|---|
| **Röhre** | Vorstufe, Endstufe, Lautsprecher, Kabel, Streuung, Alter, Pegel, Gegenkopplung, alle Schalter der Feinheiten | 10, von *Neutral* über *Eintakt-Hi-Fi*, *Gegentakt-Hi-Fi*, *Gitarren-Combo-Art* und *Kleines Röhrenradio* bis *Gealterter Hi-Fi-Verstärker* |
| **Platte** | Tonabnehmer, Nadel, Plattenposition, Limiter, Bass mono, Last, Phonovorstufe, Schalter und Pegel der Störungen | 11, von *Platte neutral* über *Typisches MM-System* und *Feines MC-System* bis *Verzogene Platte, schwerer Arm* |
| **Gesamt** | beide zusammen | 6, darunter *Digital pur*, *Hi-Fi-Anlage der 1960er mit Platte* und *Warmer Plattenabend* |

Das **Gesamt-Preset** nimmt zusätzlich alle Streifen auf: Schalter (Platte, Röhre, EQ, Loudness, Limiter) und die Stellung aller Regler und Fader (EQ mit Air, Loudness mit Offset, Limiter mit Ceiling und Release, Ausgangsreserve, Lautstärke, Balance und Stumm). Die mitgelieferten Gesamt-Presets lassen die Streifen unverändert. Nicht in Presets stehen: Bypass, Oversampling und Anzeigeeinstellungen. Wählst du ein Einzelpreset, steht das Gesamt-Preset auf *(eigene Einstellung)*, und umgekehrt.

Die mitgelieferten Presets sind **Annäherungen an Bauarten**, keine Nachbildungen bestimmter Geräte; ihre Werte sind Schätzungen.

**Eigene Presets.** Gibt es den Namen schon als eigenes Preset, warnt das Programm zuerst; erst ein zweiter Druck auf *Überschreiben* ersetzt es. Mitgelieferte Presets lassen sich nicht überschreiben. *Speichern unter …* legt eine Textdatei (`schlüssel = wert`, eine Zeile pro Wert) im Einstellungsordner ab: `presets` für die Röhre, `presets_phono` für die Platte, `presets_total` für Gesamt-Presets. Beispiel:

```text
name = Gegentakt Klasse AB (Hi-Fi der 1960er)
preamp = ECC83, zwei Stufen
output = EL34 Gegentakt, Klasse AB
speaker = Zweiwege-Standbox 4 Ω
tolerance = 0.4
age = 0.3
feedback_db = -1
feat_feedback = true
```

**Eigene Röhren und Schaltungen** sind Daten (TOML), keine Programmteile. Mit `TUBE_PRESETS=/Pfad/zum/Ordner` gestartet, liest der Player sie ohne Neukompilieren; das Format steht in [`tube-dsp/presets/README.md`](../tube-dsp/presets/README.md).

## Optionen

![Das Optionen-Menü](images/gui-options-de.png)

- **Sparmodus** (für Laptop und Akku). *Eco* rechnet die Platte mit 4× statt 8× Oversampling und schaltet Brummen, Mikrofonie und Netzteil-Welligkeit der Röhre sowie die Störungen der Platte ab. Das spart etwa ein Drittel der Rechenarbeit, der Grundklang bleibt. *Eco+* schaltet zusätzlich die Gegenkopplung ab (etwa 43 % weniger Rechenarbeit) und klingt hörbar anders: mehr Klirr, weniger Dämpfung des Lautsprechers. Die CPU-Prozentanzeige sinkt dabei kaum, weil der Prozessor bei weniger Arbeit langsamer taktet; der Gewinn zeigt sich im Stromverbrauch. Die eigene Wahl der Feinheiten bleibt erhalten.
- **Rechengenauigkeit.** 8-faches statt 4-faches Oversampling.
- **Anzeige.** Messfenster der Klirranzeige, **Erscheinungsbild** (Hell, Dunkel, System) und die Genre-Spalte.
- **Ausgang.** Ausgangsreserve (Grundwert −5 dB) und True-Peak-Limiter (−0,5 dBTP).

![Hell: das Hauptfenster im hellen Erscheinungsbild](images/light/gui-main-de.png)

### Die CPU-Anzeige

Sie zeigt die Rechenzeit des ganzen Programms (Klang, Dekodieren und Oberfläche) wie die Aktivitätsanzeige des Computers: 100 % ist ein voller Prozessorkern. Grau, ab 50 % gelb, ab 80 % rot. Kommt die Klangberechnung nicht hinterher, knackt der Ton. Im Bypass sinkt die Last: Die Platte rechnet sofort nicht mehr mit, das Röhrenmodell nach zehn Sekunden. Am meisten kosten Gegentakt-Endstufe, starke Gegenkopplung, zwei Vorstufen, 8× Oversampling und die Platte.

## Was gespeichert wird

Beim Beenden schreibt der Player `settings.txt` in den Einstellungsordner:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Gespeichert sind alle Klangwerte, Schalter, Presets, die gewählte Strecke, Panels, Fenstergröße und -lage, Quelle, zuletzt geöffneter Ordner und zuletzt gespielter Titel (markiert, aber nicht gestartet). Daneben liegen die Warteschlange (`queue.m3u`), die Bibliothek (`library.tsv`) und die eigenen Presets. Nicht gespeichert wird die Abspielposition. Löschen von `settings.txt` stellt die Start-Einstellungen wieder her.
