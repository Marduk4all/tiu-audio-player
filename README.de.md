# TIU Audio Player

*TIU = „Tools I Use“.*

**Ein Musikplayer, der deine Musik durch das Modell einer Schallplatte (Tonabnehmer, Nadel, RIAA, Knistern) und eines Röhrenverstärkers schickt: Vorstufenröhren, Ausgangsübertrager, Gegenkopplung, Lautsprecher und Kabel. Jeder Teil lässt sich einzeln abschalten, und ein eingebauter Blindtest zeigt dir, ob du den Unterschied wirklich hörst.**

[![Release](https://img.shields.io/github/v/release/Marduk4all/tiu-audio-player)](https://github.com/Marduk4all/tiu-audio-player/releases/latest)
[![CI](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml/badge.svg)](https://github.com/Marduk4all/tiu-audio-player/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#lizenz)
![Platforms](https://img.shields.io/badge/platform-macOS%20%7C%20Linux%20%7C%20Windows-lightgrey)

[English](README.md) · **Deutsch** · [Website](https://marduk4all.github.io/tiu-audio-player/de/)

<p align="center">
  <img src="docs/images/gui-main-de.png" width="860" alt="TIU Audio Player mit den Schaltern Vinyl Stage und Tube Stage, Gesamt-Preset, Bibliotheksspalten mit Warteschlange, Röhren-Klang-Panel, Kennlinie, Frequenzgang, Oberwellen und Wellenform">
</p>

<p align="center">
  <a href="https://github.com/Marduk4all/tiu-audio-player/releases/latest"><b>⬇ Neueste Version laden</b></a> ·
  <a href="docs/README.md">Dokumentation</a> ·
  <a href="docs/01-signalweg.md">Signalweg</a> ·
  <a href="docs/02-forschung.md">Forschung und Quellen</a> ·
  <a href="#schnellstart">Schnellstart</a>
</p>

---

## Was es tut

Du wählst einen Ordner mit Musik. Der Player spielt ihn ab und schickt den Klang auf Wunsch durch eine simulierte Schallplatte und einen simulierten Röhrenverstärker. Das Modell ist kein einzelner „Wärme“-Effekt. Es ist wie ein echter Verstärker aus Bauteilen aufgebaut, und die Teile lassen sich einzeln ein- und ausschalten:

- **Vorstufenröhren:** Trioden 12AX7, 12AU7 und 12AT7 (Koren-Modell) mit Kathodenkondensator, Koppelkondensator, Eingangsnetzwerk und Millerkapazität.
- **Endstufe:** Pentoden EL34 und 6L6GC als Eintakt, Gegentakt oder Klasse AB, mit Phasenumkehrstufe (Differenzstufe oder Kathodyn).
- **Ausgangsübertrager:** Kernsättigung, Vormagnetisierung und Höhenresonanz.
- **Gegenkopplung:** je Abtastwert ohne Verzögerung gelöst, 0 bis 24 dB, mit Presence-Regler.
- **Netzteil:** Gleichrichter, Ladekondensator und Siebkette aus Bauteilen. Einbruch bei Last, Brummen aus dem Netzteil und auf Wunsch ein gemeinsames Netzteil für beide Kanäle.
- **Kabel, Weiche und Lautsprecher:** Der Verstärker sieht ein echtes Lastnetzwerk, der Frequenzgang folgt also der Impedanz des Lautsprechers.
- **Eigenheiten echter Geräte:** Bauteilstreuung (jeder Kanal bekommt etwas andere Teile), Röhrenalter, Aufwärmphase, Heizungsbrummen, Mikrofonie, Brummen und Rauschen.
- **8-faches Oversampling** als Option, für weniger Aliasing bei harter Übersteuerung. Einstellungen für das ganze Programm (Oversampling, Anzeige, Ausgangsreserve und Limiter) stehen oben im Menü **Optionen**.
- **Phono-Strecke:** eine zuschaltbare Schallplatte vor der Röhre: Mastering-Limiter, Bass mono, Schneidkennlinie, Abtastverzerrung der Nadel, Tonabnehmer (MM und MC, mit Last und Kabel), Übersprechen, RIAA-Entzerrung (ideal oder als Röhrenvorstufe aus Bauteilen) und auf Wunsch Rumpeln, Gleichlauf (Wow und Flutter), Knistern und Rillenrauschen. Eigene Schalter, Presets und eine Grafik der Kanaltrennung, getrennt von der Röhrenseite.

## Hören, dann prüfen

- **Dateien, Bibliothek und Server:** in drei Ebenen durch Ordner stöbern (Ordner, Unterordner, Unter-Unterordner, mit Zurück-Knopf), sie in eine Bibliothek aufnehmen, die nach den Tags sortiert (Künstler, Album, Titel), mit Künstlersuche, oder sich mit einem Subsonic-/OpenSubsonic-Server wie Navidrome verbinden; dazu Warteschlange und M3U-Playlists. Die Bibliothek bleibt auf deinem Rechner, und die Anmeldung am Server speichert kein Passwort.
- **Vinyl Stage, Tube Stage und Bypass:** Platte und Röhre lassen sich getrennt ein- und ausschalten, oder beide zusammen mit **Bypass**, mit abgeglichener Lautheit in jeder Kombination (die Plattenstrecke führt langsam mit der Musik nach), damit nicht automatisch die lautere Fassung gewinnt.
- **Schutz am Ausgang:** eine feste Ausgangsreserve (Grundeinstellung −5 dB) und ein True-Peak-Limiter als letzte Stufe. Eine Warnlampe erscheint nur, solange der Limiter arbeitet.
- **Wellenform:** die RMS-Form des Titels, auf die lauteste Stelle skaliert, mit dem Titel als Wasserzeichen.
- **Blindtest (ABX):** Du wählst, ob Platte, Röhre oder beide verglichen werden. A ist ohne, B mit, X ist zufällig eines von beiden. Nach deinen Durchgängen sagt der Player, ob du besser als Raten warst.
- **Live-Grafiken:** bei der Röhre Kennlinie, Frequenzgang und die Oberwellen H2 bis H9 mit Gesamtklirr; bei der Platte Frequenzgang, Abtastverzerrung über der Plattenposition und Kanaltrennung.
- **Presets:** getrennte Presets für die Röhre (zehn) und die Platte (fünf), dazu **Gesamt-Presets**, die beide zugleich setzen (fünf). Die zehn Röhren-Presets sind mitgelieferte Klang-Presets für bekannte Bauarten (Eintakt Klasse A, Gegentakt nach Williamson-Art, Klasse-AB-Hi-Fi der 1960er, Gitarren-Combo-Art, kleines Röhrenradio, saubere Röhrenvorstufe, warm und gesättigt, gealtert, neutral) und eigene, als Textdateien gespeichert.

<p align="center">
  <img src="docs/images/gui-details-de.png" width="420" alt="Reiter Feinheiten der Plattenkette: jede Eigenheit der Platte als eigener Schalter, in der Reihenfolge des Signals, mit Grafiken zu Frequenzgang, Abtastverzerrung und Kanaltrennung">
  <img src="docs/images/gui-test-de.png" width="420" alt="Reiter Hörtest: Platte, Röhre oder beide wählen und einen Hörvergleich mit wählbarer Zahl an Durchgängen starten">
</p>

## Ehrlich gesagt, was es ist

Das ist ein **Prototyp**. Das Modell folgt seinen Formeln und ist dagegen getestet, aber die meisten Bauteilwerte sind Schätzungen nach typischen Datenblättern, und nichts wurde gegen einen echten Verstärker gemessen. Die Presets nähern **Bauarten** an, keine bestimmten Geräte. Die Literatur belegt nicht, dass Röhren aus einem klaren Grund wärmer klingen; sie nennt drei Mechanismen (Übersteuerungsverhalten, hoher Ausgangswiderstand, Verzerrungen niedriger Ordnung), und der Player bildet sie getrennt nach, damit du jeden einzeln hören kannst. Siehe [Forschung und Quellen](docs/02-forschung.md) und [Grenzen](docs/06-grenzen.md).

## Schnellstart

**macOS (Apple Silicon):** `TIU-Audio-Player-macos-arm64.zip` aus der [neuesten Version](https://github.com/Marduk4all/tiu-audio-player/releases/latest) laden, entpacken und die App öffnen. Sie ist nur ad hoc signiert: beim ersten Start Rechtsklick, dann *Öffnen*.

**Windows (64 Bit) und Linux (x86_64):** `TIU-Audio-Player-windows-x86_64.zip` oder `TIU-Audio-Player-linux-x86_64.tar.gz` vom selben Release laden und entpacken. Die Pakete sind nicht signiert (Windows warnt eventuell: *Weitere Informationen*, *Trotzdem ausführen*) und von uns auf echten Rechnern noch nicht getestet. Unter Linux ist eventuell `chmod +x tiu-audio-player` nötig.

**Aus dem Quellcode (macOS, Linux, Windows):**

```bash
cargo run --release -p player
scripts/bundle_macos.sh      # macOS-App in dist/
```

Ordner öffnen (oder ins Fenster ziehen) und in drei Ordnerebenen darin stöbern, in die **Bibliothek** aufnehmen, die nach den Tags sortiert (Künstler, Album, Titel), oder sich an einem **Server** anmelden (Subsonic/OpenSubsonic, zum Beispiel Navidrome). Einen Titel doppelklicken und **Vinyl Stage** und **Tube Stage** ein- und ausschalten. Formate: MP3, M4A (AAC/ALAC), FLAC, Ogg Vorbis, WAV, AIFF.

## Dokumentation

| | |
|---|---|
| [Signalweg](docs/01-signalweg.md) | Jede Stufe vom Eingang bis zum Lautsprecher mit Formeln, Werten und Messungen |
| [Forschung und Quellen](docs/02-forschung.md) | Die Studien hinter dem Modell und welcher Teil welche Aussage aufgreift |
| [Bedienung](docs/03-bedienung.md) | Fenster, Reiter, Regler, Blindtest |
| [Presets](docs/04-presets.md) | Röhren-, Platten- und Gesamt-Presets, eigene Presets, Dateiformat |
| [Technik und Tests](docs/05-technik.md) | Architektur, Bauen, Kommandozeilenwerkzeug |
| [Grenzen und Ausblick](docs/06-grenzen.md) | Was fehlt |
| [Phono-Strecke](docs/07-phono.md) | Die Platte vor der Röhre: Mastering, Rille, Tonabnehmer, Störungen |

Die Dokumentation gibt es auch [auf Englisch](docs/en/README.md). Den vollständigen Entwicklungsverlauf mit allen Messwerten enthält [PLAN.md](PLAN.md).

## Ausblick

Noch nicht gebaut: Springen der Nadel. Die Pakete für Linux und Windows auf echten Rechnern testen (gebaut von `.github/workflows/release.yml`, nicht signiert).

## Lizenz

Doppelt lizenziert unter [MIT](LICENSE-MIT) oder [Apache-2.0](LICENSE-APACHE), nach deiner Wahl.
