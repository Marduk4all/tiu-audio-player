# 6  Grenzen und Ausblick

## 6.1  Ehrliche Grenzen

- **Keine Referenzmessungen.** Die Bauteilwerte sind Schätzungen oder typische Datenblattwerte aus dem Gedächtnis; nichts wurde gegen ein echtes Gerät gemessen. Die Tests zeigen, dass das Modell seinen Formeln folgt, nicht, dass es wie ein bestimmter Verstärker klingt.
- **Klang nicht bewertet.** Die Presets und Standardpegel sind Schätzwerte; der Klang wurde nur vom Projektinhaber angehört, nicht systematisch bewertet.
- **Quellen nicht geprüft.** Von den meisten AES-Arbeiten sind nur Abstracts gesehen ([Forschung](02-forschung.md)).
- **Vereinfachungen im Modell:** Die Röhrenendstufe ist eine Spannungsquelle mit festem Innenwiderstand. Netzteil nur im Mittel (keine einzelnen Ladeimpulse). Alterung und Aufwärmen als Pegelverlauf, nicht als wandernde Klangfarbe. Übertrager ohne Hysterese und ohne Lastabhängigkeit der Höhenresonanz. Rauschen nicht an die Verstärkung gekoppelt.
- **Gegenkopplung:** Bei Eintakt ab etwa 14 dB im Bass unruhig; kein Kompensationskondensator, keine Schwingsicherung.
- **Lautsprecher:** gerechnet wird die Spannung an der Box, nicht der Schall (keine Abstrahlung, keine Laufzeit zwischen den Wegen).
- **Plattformen:** Gebaut und getestet nur unter macOS. Linux und Windows sind in der CI vorbereitet, aber nicht geprüft. Die Mac-App ist nur ad hoc signiert (erster Start: Rechtsklick, „Öffnen“).
- **Oberfläche:** Hörbarkeit und Aussehen wurden vom Projektinhaber geprüft; automatisiert getestet sind Logik und Layout-Stabilität.

## 6.2  Ausblick: Phono-Strecke

Geplant ist eine simulierte **Phono-Strecke** vor der Röhrenvorstufe: Tonabnehmer (Quellimpedanz, Induktivität), RIAA-Entzerrung und Phono-Vorverstärker. Das Symbol (Schallplatte mit Tonarm) ist schon darauf ausgelegt. Der Quellwiderstand und das Eingangsnetzwerk (Feinheiten, Abschnitt 1) sind die Stelle, an der sie ansetzt. Diese Funktion ist **nicht gebaut**; Umfang und Messkriterien werden vorab festgelegt, wie bei den anderen Bausteinen.

## 6.3  Weitere offene Punkte

- Test unter Linux und Windows (CI-Lauf auswerten).
- Entwicklersignatur und Notarisierung der Mac-App.
- Referenzgeräte oder Messkurven zum Vergleichen festlegen.
- Weitere Röhren (6550 fehlt wegen widersprüchlicher Parameterquellen), Hysterese im Übertrager, Gleichrichter-Ladeimpulse.
