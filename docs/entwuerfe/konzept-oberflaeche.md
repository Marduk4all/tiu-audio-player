# Konzept: Oberfläche mit Quellen und drei Spalten

Entwurf vom 16. Dez. 2026. Gebaut sind Bauschritt 1 (Spalten und Warteschlange für „Dateien“, M3U), aus Schritt 3 die Bibliothek nach Tags mit Quellenumschalter und Künstlersuche und Schritt 4 als Subsonic-Client „Server“ (Navidrome und Verwandte; Stand 0.5.0). Bei „Dateien“ sind die drei Spalten inzwischen drei Ordnerebenen und die Titel stehen unten neben der Warteschlange. Noch ohne Radio, ⌘-Tasten, Pfeiltasten in den Spalten und Suche über alle Spalten.

## Grundidee

Eine Oberfläche für alle Quellen: Die Quelle wird oben gewählt, darunter stehen immer dieselben drei Spalten (grob → fein → Titel). Wiedergabe, Warteschlange und Klang sind quellenunabhängig.

```
┌──────────────────────────────────────────────────────────────┐
│ ⏮ ▶ ⏭  Titel – Künstler · Quelle      Wellenform      2:14   │  Wiedergabe (immer)
├──────────────────────────────────────────────────────────────┤
│ [Dateien] [Bibliothek] [Navidrome] [Radio]     Status  Suche │  Quelle
├──────────────┬──────────────┬─────────────────────┬──────────┤
│ Spalte 1     │ Spalte 2     │ Spalte 3 (Titel)    │ Klang    │
│ Künstler     │ Album        │                     │ (rechts, │
├──────────────┴──────────────┴─────────────────────┤ einklapp-│
│ Warteschlange (quellenübergreifend)               │ bar)     │
├───────────────────────────────────────────────────┴──────────┤
│ Grafiken (einklappbar)                                       │
└──────────────────────────────────────────────────────────────┘
```

Die „drei Fenster“ sind die drei Spalten in einem Programmfenster, nicht drei Fenster des Betriebssystems.

## Die Spalten je Quelle

| Quelle | Spalte 1 | Spalte 2 | Spalte 3 |
|---|---|---|---|
| Dateien | Ordner | Unterordner | Titel |
| Bibliothek | Künstler | Album | Titel |
| Navidrome | Künstler | Album | Titel |
| Radio | Gruppe | Sender | Verlauf der gespielten Titel |
| Podcasts (später) | Podcast | Folge | Beschreibung |

In Bibliothek und Navidrome lässt sich Spalte 1 umschalten: Künstler, Genre, Jahr, Playlists. „Alle“ steht oben in Spalte 1 und 2.

## Klare Trennung

- Jede Quelle merkt sich Auswahl, Suche und Scrollposition. Der Wechsel unterbricht die Wiedergabe nicht.
- Statuszeile rechts neben den Quellen: verbunden, offline, lädt, Zahl der Titel.
- Eine nicht erreichbare Quelle zeigt das in ihrer Ansicht und bietet „Erneut verbinden“; die anderen laufen weiter.
- Vermischt wird nur in der Warteschlange; jeder Eintrag nennt seine Quelle.

## Bedienung

- Doppelklick: sofort spielen (ersetzt die Warteschlange durch die Auswahl ab diesem Titel).
- Enter bzw. Kontextmenü: an die Warteschlange anhängen oder als Nächstes spielen.
- ⌘1 bis ⌘4 (Windows/Linux: Strg): Quelle wechseln. ⌘F: Suche in der Quelle, mit Haken „überall“ (Treffer nach Quellen gruppiert).
- Pfeiltasten: zwischen Zeilen und Spalten.
- Schmales Fenster: erst klappt der Klang ein, dann werden aus drei Spalten zwei (1 und 2 übereinander).

## Technik

- Trait `Quelle`: `gruppen()`, `untergruppen(gruppe)`, `titel(untergruppe)`, `suche(text)`, `oeffnen(titel)`; dazu Spaltenüberschriften und Status.
- Ein Spalten-Widget für alle Quellen. Eine neue Quelle braucht nur den Trait.
- Netzabfragen laufen in eigenen Threads; die Oberfläche wartet nie.
- Die Warteschlange speichert je Eintrag Quelle und Kennung statt nur eines Dateipfads (Gapless muss damit umgehen).

## Bauschritte

1. Drei Spalten und Warteschlange für „Dateien“ (mit Unterordnern) samt Trait, M3U.
2. Radio und URL.
3. Bibliothek (SQLite), Suche.
4. Navidrome (gebaut als Subsonic-Client, siehe [Bedienung](../bedienung.md)).

## Offen

- Warteschlange unten (wie oben) oder als vierte Spalte bei breitem Fenster?
- Soll es einen Mini-Modus geben (nur die Wiedergabeleiste, wie das kleine Winamp-Fenster)?
