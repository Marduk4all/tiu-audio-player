# 3  Bedienung

## 3.1  Starten

```bash
cargo run --release -p player          # aus dem Quellcode
open "dist/TIU Audio Player.app"       # macOS-App nach scripts/bundle_macos.sh
```

Beim ersten Start sind **Vinyl Stage und Tube Stage an**, und alle drei Presets (Röhre, Platte, Gesamt) stehen auf „Willkommen!“. Die Willkommensseite zeigt eine Kurzanleitung. Ein Ordner oder eine Datei lässt sich auch ins Fenster ziehen. Unterstützte Formate: MP3, M4A (AAC und ALAC), FLAC, Ogg Vorbis, WAV, AIFF (Opus bewusst nicht).

## 3.2  Aufbau des Fensters

- **Titelzeile:** neben dem Namen das **Gesamt-Preset** (eine Kombination aus Platte und Röhre) mit „Speichern …“, **Optionen** und das „?“ für Hilfetexte; rechts Website und Sprache. Bei schmalem Fenster (unter 1320 Punkt) stehen hier stattdessen die Schalter **„Vinyl Stage: an/aus“**, **„Tube Stage: an/aus“** und **„Bypass“** (beide Strecken zusammen aus, noch einmal drücken stellt den Zustand von vorher wieder her), die **CPU-Anzeige**, bei Bedarf die rote Lampe **„LIMIT“** (nur solange der Ausgangs-Limiter eingreift), darunter Zurück, Play/Pause, Weiter, Zeit und Titel sowie das Gesamt-Preset.
- **Streifen** (ab 1320 Punkt Fensterbreite, rechts neben der Warteschlange, siehe unten): Transport, Vinyl, Röhre, Lautstärke und Limiter.
- **Mitte:** die Quellen **Dateien** und **Bibliothek** mit drei Spalten, darunter die **Warteschlange** (siehe unten).
- **Grafikzeile** (folgt der gewählten Strecke, die Höhe lässt sich am Griff darüber ziehen): bei der **Röhre** Kennlinie (Eingang gegen Ausgang, gestrichelt die Referenz ohne Röhre, Pegelspitzen live), Frequenzgang (Kleinsignal) und Oberwellen (H2 bis H9 mit Klirr); bei der **Platte** Frequenzgang der Platte, Abtastverzerrung (H2) über der Plattenposition und Kanaltrennung.
- **Unten:** Wellenform (die RMS-Form, auf die lauteste Stelle des Titels skaliert, mit „Interpret - Titel“ als Wasserzeichen; Klick oder Ziehen springt), darunter links der Schalter für die Grafiken, rechts der für das Klang-Panel, dazwischen bei Bedarf eine Meldung.
- **Rechts:** das Klang-Panel. Oben der Umschalter **Platte | Röhre**, der die Strecke wählt (türkis = Platte, indigo = Röhre); darunter die Reiter **Klang**, **Feinheiten** und **Hörtest**. Die Grafikzeile folgt der gewählten Strecke. Die Platte ist in [Kapitel 7](07-phono.md) beschrieben.

![Grafikzeile der Röhre: Kennlinie, Frequenzgang, Oberwellen](images/graphs-de.png)

Tastatur: Leertaste = Play/Pause, Pfeile links/rechts = 5 s springen.

**Spalten und Warteschlange (seit 0.4.0).** Nach „Ordner öffnen“ stehen in der Mitte drei Spalten: Ordner, Unterordner und Titel; „Alle“ fasst zusammen, tiefere Ebenen zählen zum Unterordner. Doppelklick auf einen Titel spielt ab dort und ersetzt die Warteschlange durch die angezeigte Liste. Rechtsklick: abspielen, als Nächstes, anhängen; „Alle anhängen“ nimmt die ganze Liste. Darunter die **Warteschlange**: Klick spielt (Monitor im Stil der Streifen: eine Zeile je Titel mit Nr., Titel, Interpret, Jahr und Dauer, bei breitem Fenster dazu das Album; der laufende Titel ist als Balken mit Pegelsäulen hervorgehoben, gespielte Titel sind gedimmt; rechts zeigt eine Übersichtsleiste die ganze Liste, Klick oder Ziehen darin springt; im Kopf Titelzahl und Gesamtdauer (Hinweis: die Restzeit) und die Tasten Öffnen, Speichern, Leeren; die Breite richtet sich nach dem Inhalt, die Höhe entspricht zunächst den Streifen und lässt sich über den Trenner ändern; das Jahr stammt aus dem Tag), Rechtsklick entfernt, Ziehen mit der Maus ändert die Reihenfolge (eine Linie zeigt, wohin der Titel kommt; am Rand rollt die Liste mit), „Speichern …“ und „Playlist öffnen …“ für M3U/M3U8. M3U-Dateien lassen sich auch ins Fenster ziehen. Die Warteschlange bleibt nach dem Beenden erhalten.

**Bibliothek (seit 0.4.0).** Über den Spalten wechselt man zwischen **Dateien** und **Bibliothek**; jede merkt sich ihre Auswahl. Bei „Dateien“ steht daneben „Öffnen …“ (Menü: Datei, Ordner, Playlist; eine Datei kommt allein in die Warteschlange, ein Ordner in die Spalten). „Ordner hinzufügen …“ liest die Tags aller Titel darunter; die Spalten sind dann Künstler (Albumkünstler, sonst Künstler), Album und Titel. Neben „Künstler“ sucht ein Feld in den Namen. Beim Start stehen die Spalten wieder dort, wo der zuletzt gespielte Titel liegt, und er ist markiert. „Neu einlesen“ öffnet nur neue und geänderte Dateien, „Entfernen“ nimmt einen Ordner aus der Bibliothek (die Dateien bleiben). Ein gerade nicht erreichbarer Ordner behält seine Einträge. Gemerkt wird die Bibliothek in `library.tsv` neben den Einstellungen.

**Ordner bei „Dateien“.** Die drei Spalten oben zeigen nur Ordner: Ordner, Unterordner und Unter-Unterordner. Ein Klick auf einen Ordner der dritten Spalte rückt alle Spalten eine Ebene tiefer, „‹ Zurück“ neben „Öffnen …“ wieder eine hinauf (auch über den geöffneten Ordner hinaus). Die Titel des gewählten Ordners stehen unten links neben der Warteschlange.

**Server (seit 0.5.0).** Die dritte Quelle neben „Dateien“ und „Bibliothek“ ist ein Subsonic-Server (Navidrome, Airsonic, Gonic und andere, auch OpenSubsonic). „Server“ zeigt ein Anmeldeformular: Adresse (zum Beispiel `192.168.1.10:4533` oder `http://192.168.1.10:4533`; ohne `http://` oder `https://` probiert die App beide, und eine aus dem Browser kopierte Adresse mit `/app/…` wird auf den Server gekürzt), Benutzer und Passwort. Das Passwort wird nur für die Anmeldung gelesen; gespeichert werden Adresse, Benutzer und ein Token (MD5 aus Passwort und Salz, wie das Protokoll es vorsieht), nicht das Passwort. Die Spalten sind Künstler, Album und Titel; die Suche neben „Künstler“ filtert die Namen. Ein Titel wird beim Abspielen als Originaldatei in einen Ordner `cache` neben den Einstellungen geladen und von dort gespielt, der nächste Titel der Warteschlange schon vorher (nahtlos). Der Ordner wird beim Start und beim Abmelden geleert und hält höchstens zwölf Titel. Beim Start stehen Künstler und Album wieder beim zuletzt gespielten Titel, und „Play“ spielt ihn. „Neu laden“ liest den Server neu, „Abmelden“ vergisst die Zugangsdaten. Titel vom Server stehen nicht in gespeicherten Playlists und nicht in der Warteschlange nach einem Neustart. Mit „Alle“ im Künstler ist die Titelliste leer: bei einem Server wären das alle Titel auf einmal. Unverschlüsseltes `http://` ist im eigenen Netz oder über Tailscale üblich; im offenen Netz sollte es `https://` sein.

**CD (seit 0.6.0).** Der Reiter „CD“ steht neben „Dateien“ und liest eine eingelegte Audio-CD (macOS, Windows und Linux; „Neu suchen“ sucht erneut, ⏏ wirft die CD aus). Die Titel erscheinen als Künstler „Audio-CD“, Album und Titelliste; als Titelnamen dienen die Dateinamen, die macOS auf der CD anzeigt, sonst „Titel 1, 2, …“. Es wird nichts aus dem Netz geholt. Ein Titel wird beim Abspielen sektorweise vom Laufwerk in einen Zwischenordner gelesen und von dort gespielt (direkt von der CD zu spielen ruckelt): die Wiedergabe beginnt nach etwa fünf Sekunden Vorlauf, der Rest wird im Hintergrund nachgelesen, ein ganzer Titel dauert je nach Laufwerk 20 bis 60 Sekunden. Es liest immer nur ein Titel; ein Wechsel bricht das Lesen ab. Die Wellenform erscheint erst, wenn der Titel fertig gelesen ist. Nicht lesbare Sektoren werden zu Stille (bis zu 100 je Titel). Auch CD-Dateien, die über „Öffnen …“ oder die gemerkte Warteschlange kommen, gehen diesen Weg.

**Sparmodus (Optionen → Sparmodus).** Für Laptop und Akku. **Eco** rechnet die Platte mit 4× statt 8× Oversampling, die Röhre immer mit 4× und schaltet Brummen, Mikrofonie und Netzteil-Welligkeit der Röhre sowie die Störungen der Platte (Knistern, Rumpeln, Gleichlauf, Rillenrauschen, Plattenschlag) ab; die Oberfläche zeichnet etwas seltener. Das spart gemessen (Prozessorzyklen der ganzen App, Start-Preset mit Platte) etwa ein Drittel der Rechenarbeit, der Grundklang bleibt. Neben der CPU-Anzeige erscheint dann die Marke „ECO“ bzw. „ECO+“. Die Prozentanzeige („CPU“) sinkt dabei kaum, weil der Prozessor bei weniger Arbeit langsamer taktet; der Gewinn zeigt sich im Stromverbrauch (Aktivitätsanzeige: Energie). **Eco+** schaltet zusätzlich die Gegenkopplung der Röhre ab (insgesamt etwa 43 % weniger Zyklen als ohne Sparmodus) und klingt hörbar anders: mehr Klirr, weniger Dämpfung des Lautsprechers. Die eigene Wahl der Feinheiten bleibt erhalten und gilt wieder, sobald der Sparmodus aus ist. Beim Wechsel wird die Schaltung neu gebaut, ein kurzes Knacken ist möglich.

**Dunkles Erscheinungsbild.** Unter „Optionen → Anzeige → Erscheinungsbild“ stehen **Hell** (Grundeinstellung), **Dunkel** und **System** (folgt dem Betriebssystem). Dunkel erinnert farblich an die erste Winamp-Version: mattgraues Gehäuse, schwarze Anzeigen, grüne Leuchtschrift, Pegelbalken von Grün über Gelb nach Rot. Die Wahl gilt sofort und wird gemerkt.

**Genre-Spalte (seit 0.6.0).** Unter „Optionen → Anzeige“ schaltet „Genre als zusätzliche Spalte“ bei Bibliothek und Server auf vier Spalten um: Genre, Künstler, Album, Titel. Das Genre kommt aus den Tags der Dateien (die Bibliothek muss dafür einmal neu eingelesen werden) bzw. vom Server. Die Breite aller Spalten stellt man an den Trennern per Ziehen ein; ein Doppelklick auf einen Trenner verteilt gleichmäßig. Die Breiten werden gemerkt.

### Die Streifen

![Fünf Streifen: Transport, Vinyl, Röhre, Lautstärke, Limiter](images/strips-de.png)

Wie die Kanalzüge eines Mischpults sitzen fünf Streifen mit fester Höhe rechts neben der Warteschlange. Die Zeile der Warteschlange lässt sich weiter in der Höhe ziehen; ein **Doppelklick auf den Trenner** darüber stellt sie so ein, dass die Streifen ganz zu sehen sind. Alle Streifen haben eine fette Überschrift und, wo es etwas auszuschalten gibt, einen kleinen AN/AUS-Schalter.

![Der Transport-Streifen](images/transport-de.png)

- **Transport:** Oben ein Zeigerinstrument für die **CPU-Last** (grau, ab 50 % gelb, ab 80 % rot). Darunter das grüne Titelfenster: zuerst der **Interpret**, dann der Titel (passt der Text nicht hinein, läuft er als Lauftext), eine Zeile mit **Quelle** (CD, Server, Bibliothek oder Datei), **Dateiformat** und **Datenrate** samt einem gemalten **Kanalsymbol** (ein Kreis = Mono, zwei = Stereo; Abtastrate und Bit-Tiefe stehen im Tooltip), dazu die Zeit mit Fortschrittsbalken. Darunter Zurück, Play/Pause und Weiter, **Repeat** (aus, alle, ein Titel), **Shuffle** (Zufallsreihenfolge) und **Bypass Simulation** (Platte und Röhre zusammen aus; noch einmal drücken stellt den Zustand von vorher wieder her).
- **Vinyl:** AN/AUS, die Platte mit dem Tonarm (die Nadel folgt dem Regler **Position**: außen nach innen), das Platten-Preset, die Regler **Position** und **Mastering** (Begrenzer vor dem Schnitt), Tonabnehmer und Nadel als Kurzangabe. **EDIT ▸ Vinyl** öffnet das Klang-Panel bei der Platte.
- **Röhre:** AN/AUS, die beiden Röhren (sie glühen mit dem Pegel), das Röhren-Preset, die Regler **Vorstufe** und **Endstufe**, der aktuelle **Klirrfaktor (THD)** mit den Oberwellen H2 bis H6. **EDIT ▸ Tube** öffnet das Klang-Panel bei der Röhre.
- **Lautstärke:** wie unten beschrieben.
- **Limiter:** AN/AUS, zwei senkrechte Anzeigen (links die Absenkung, rechts der True-Peak-Pegel der beiden Kanäle), die Regler **Ceiling** (Grenze, −6 bis 0 dBTP) und **Release** (Erholzeit, 10 bis 1000 ms) und darunter eine Anzeige mit Absenkung (GR) und Spitzenpegel (TP).

**Lautstärke (seit 0.6.0).** Als vierter Streifen steht ein vertikaler Fader mit Stereo-Pegelanzeige (nach Fader und Limiter, Verlauf von Türkis zu Rosa, dazu Spitzenmarke), Mute und Balance. Der Fader reicht von +10 dB bis −∞ dB; Ziehen oder Mausrad ändern ihn, ein Doppelklick setzt auf 0 dB. Der Balance-Regler wird gezogen, ein Doppelklick stellt die Mitte ein. Mute lässt den Fader stehen. Eine Lampe über den Balken leuchtet bei Übersteuerung oder wenn der Limiter eingreift. Der Fader wirkt gleich auf Platte, Röhre und Bypass und wird gemerkt. Die Warteschlange zeigt Dateinamen ohne Endung, Zahlen in Namen sortieren als Zahlen (2 vor 10).

 „Klang“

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

**Optionen (⚙ ganz oben, hinter „Bypass“):** Alles, was für das ganze Programm gilt, steht in diesem Menü und nicht in den Reitern: Sparmodus (Aus, Eco, Eco+), Rechengenauigkeit (8-faches Oversampling), Anzeige (Erscheinungsbild, Messfenster, Hinweis zu den Höhen) und Ausgang (Ausgangsreserve, True-Peak-Limiter).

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

Gemessen wird die **Rechenzeit des ganzen Programms** (Klang, Dekodieren und Oberfläche), wie in der Aktivitätsanzeige des Computers: 100 % ist ein voller Prozessorkern. Sie wird alle halbe Sekunde ermittelt und leicht geglättet (unter Windows zeigt die Anzeige nur die Last des Klangzweigs). Für den Klang gilt: Kommt die Berechnung nicht hinterher, knackt der Ton. Grau, ab 50 % gelb, ab 80 % rot. Im Bypass sinkt die Last: Die Platte rechnet sofort nicht mehr mit, das Röhrenmodell nach zehn Sekunden (kürzeres Umschalten zum Vergleichen lässt es warm); beim Zurückschalten läuft es nach einem kurzen, unhörbaren Einschwingen wieder an. Mehr Last: Gegentakt-Endstufe, starke Gegenkopplung, zwei Vorstufen, 8× Oversampling und die Platte. Die Oberfläche zeichnet in der Pause und im Leerlauf nur zweimal pro Sekunde, bei Wiedergabe etwa 25 Bilder pro Sekunde; bei ausgeblendeten Grafiken noch seltener.

## 3.7  Gespeichert wird

Beim Beenden schreibt der Player `settings.txt`:

- macOS: `~/Library/Application Support/AudioTubePlayer/`
- Linux: `~/.config/AudioTubePlayer/`
- Windows: `%APPDATA%\AudioTubePlayer\`

Gespeichert sind Klangwerte beider Strecken, Schalter, die Namen der drei Presets, ob Platte und Röhre an sind, die gewählte Strecke, die Wahl im Hörtest, Oversampling, Ausgangsreserve und Limiter, Panels, Höhen, Reiter, Fenstergröße und -lage, die gewählte Quelle, zuletzt geöffneter Ordner und zuletzt gespielter Titel (markiert, aber nicht gestartet). Daneben liegen die Warteschlange (`queue.m3u`) und die Bibliothek (`library.tsv`). Nicht gespeichert: Abspielposition. Eine fehlerhafte Datei wird übersprungen; Löschen der Datei stellt die Start-Presets wieder her (beide Strecken an).
