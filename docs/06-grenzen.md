# 6  Grenzen und Ausblick

## 6.1  Ehrliche Grenzen

- **Keine Referenzmessungen.** Die Bauteilwerte sind Schätzungen oder typische Datenblattwerte aus dem Gedächtnis; nichts wurde gegen ein echtes Gerät gemessen. Die Tests zeigen, dass das Modell seinen Formeln folgt, nicht, dass es wie ein bestimmter Verstärker klingt.
- **Klang nicht bewertet.** Die Presets und Standardpegel sind Schätzwerte; der Klang wurde nur vom Projektinhaber angehört, nicht systematisch bewertet.
- **Quellen nicht geprüft.** Von den meisten AES-Arbeiten sind nur Abstracts gesehen ([Forschung](02-forschung.md)).
- **Vereinfachungen im Modell:** Die Röhrenendstufe ist eine Spannungsquelle mit festem Innenwiderstand. Netzteil nur im Mittel (keine einzelnen Ladeimpulse). Alterung und Aufwärmen als Pegelverlauf, nicht als wandernde Klangfarbe. Übertrager ohne Hysterese und ohne Lastabhängigkeit der Höhenresonanz. Rauschen nicht an die Verstärkung gekoppelt.
- **Gegenkopplung:** Bei Eintakt ab etwa 14 dB im Bass unruhig; kein Kompensationskondensator, keine Schwingsicherung.
- **Lautsprecher:** gerechnet wird die Spannung an der Box, nicht der Schall (keine Abstrahlung, keine Laufzeit zwischen den Wegen).
- **Plattformen:** Getestet nur unter macOS. Die Pakete für Linux und Windows werden beim Release gebaut, aber auf echten Rechnern nicht geprüft. Die Mac-App ist nur ad hoc signiert (erster Start: Rechtsklick, „Öffnen“).
- **Server:** Der Subsonic-Client ist nur gegen einen Nachbau im Test und gegen einen Navidrome-Server des Projektinhabers geprüft, nicht gegen Airsonic oder Gonic. Titel werden vor dem Abspielen ganz geladen (kein Streamen mit Vorspulen), und Titel vom Server stehen nicht in gespeicherten Playlists.
- **Oberfläche:** Hörbarkeit und Aussehen wurden vom Projektinhaber geprüft; automatisiert getestet sind Logik und Layout-Stabilität.

## 6.2  Phono-Strecke

Die Phono-Strecke ist gebaut ([Kapitel 7](07-phono.md), dort auch ihre Grenzen). Wie bei der Röhre sind Pegel, Kennwerte und Verläufe Annahmen; belegt ist meist nur die Größenordnung (Quellen in [Forschung](02-forschung.md)). Noch nicht gebaut: Mistracking. Die Oberfläche der Phono-Strecke wurde automatisiert nur auf Logik getestet.

## 6.3  Weitere offene Punkte

- Test der Linux- und Windows-Pakete auf echten Rechnern, vor allem das Lesen der Audio-CD dort (nur auf macOS mit einem echten Laufwerk geprüft; die Systemaufrufe für Linux und Windows sind nur übersetzt, nicht gelaufen).
- CD: keine Titelnamen aus dem Netz, keine CD-Text-Auswertung; die Wellenform erscheint erst nach dem Lesen.
- Entwicklersignatur und Notarisierung der Mac-App.
- Referenzgeräte oder Messkurven zum Vergleichen festlegen.
- Weitere Röhren (6550 fehlt wegen widersprüchlicher Parameterquellen), Hysterese im Übertrager, Gleichrichter-Ladeimpulse.
