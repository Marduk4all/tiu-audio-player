# 2  Forschung und Quellen

## 2.1  Was die Forschung sagt, und was nicht

Eine Studie, die sauber belegt „Röhren klingen wärmer, und zwar deshalb“, ist nicht bekannt. Die Literatur nennt drei Mechanismen, die je nach Gerät und Pegel unterschiedlich stark wirken:

1. **Übersteuerungsverhalten** (weiches oder hartes Begrenzen),
2. **hoher Ausgangswiderstand** (der Frequenzgang folgt der Lautsprecherimpedanz),
3. **Verzerrungen niedriger Ordnung** (vor allem ohne oder mit wenig Gegenkopplung).

Im linearen Bereich und bei gleichem Frequenzgang werden die Unterschiede sehr klein. Das Projekt behauptet deshalb nicht, „den Röhrenklang“ zu erzeugen. Es baut die drei Mechanismen einzeln nach, macht sie einzeln abschaltbar und bietet einen Blindtest, mit dem man selbst prüft, ob man den Unterschied hört.

**Wichtiger Hinweis zur Quellenlage:** Die Quellen stammen aus einer Recherche des Projektinhabers. Von den meisten AES-Arbeiten sind nur Abstracts gesehen; nichts davon wurde von uns geprüft. Die Angaben unten geben wieder, was zu den Arbeiten festgehalten wurde, nicht eine eigene Prüfung der Veröffentlichungen. Es werden keine Links oder DOI-Nummern angegeben, die nicht geprüft wurden.

## 2.2  Quellen zum Klang

| Quelle | Aussage (wie festgehalten) | Bezug im Modell |
|---|---|---|
| Hamm (1973), „Tubes versus Transistors: Is There an Audible Difference?“, *JAES* 21(4) | Bei starker Übersteuerung unterscheidet sich das Oberwellenspektrum klar | Kennlinien der Röhrenstufen, Oberwellenanzeige H2–H9 ([1.3](01-signalweg.md#13--vorstufe), [1.5](01-signalweg.md#15--endröhren)) |
| Bussey & Haigler (1981), *ICASSP* | Röhren-Ausgangswiderstand über 5 Ω gegen unter 0,1 Ω; nach Ausgleich des Frequenzgangs waren die Unterschiede subtil | Ausgangswiderstand und Lautsprecherlast als lineares Filter ([1.9](01-signalweg.md#19--kabel-frequenzweiche-lautsprecher)); Lautsprecher-Mix zum Hören des Effekts |
| Barbour (1998), „The Cool Sound of Tubes“, *IEEE Spectrum* | Niedrige Ordnung ohne Gegenkopplung, weicheres Clipping, Übertrager | Gegenkopplung 0 bis 24 dB ([1.7](01-signalweg.md#17--gegenkopplung-und-presence)), Ausgangsübertrager mit Sättigung ([1.6](01-signalweg.md#16--ausgangsübertrager)) |
| *JAES* 25(3) (1977), „Transistors Can Sound Better Than Tubes“ | Gegenprobe: röhrenähnliches Spektrum mit Transistor erzeugbar | Röhrenklang ist keine Magie; Endstufe „direkt“ (0,1 Ω) als Transistor-Gegenstück; Blindtest |
| Masters & Clark (1987), *Stereo Review* | Doppelblindtest ohne signifikante Unterschiede (Methodik umstritten) | Hörtest (ABX) im Player |
| Geddes & Lee (2003), *AES 115* | Klirrfaktor und Intermodulation sagen die Bewertung nicht voraus | Die Klirranzeige ist eine Messung, kein Qualitätsurteil |
| Tan, Moore u. a. (2003/2004) | Weiches Clipping stört wenig, hartes stark | Weiche Gitterstrombegrenzung statt harter Tabellenkanten |
| Williams & Brookes (2007), *AES 122* | „Wärme“ hängt mit dem Verhältnis der ersten drei Harmonischen zum Rest zusammen | Oberwellenanzeige (H2 bis H9) |

## 2.3  Quellen zur Modellierung

- **Koren**, Röhrenmodelle für SPICE: Triodengleichung (siehe [1.3](01-signalweg.md#13--vorstufe)) und Pentodenmodell. Die verwendeten Parameter stammen aus Table 1 und der Korrekturliste (`wdv.com/Electronics/Software/SpiceVacuumTubes/errata.txt`); die EL34-Zeile steht nur dort, nicht im Artikel. Nicht am Datenblatt geprüft; zum 6550 widersprechen sich die Quellen, daher nicht aufgenommen.
- **Pakarinen & Yeh** (2009), *Computer Music Journal*: Überblick über Modellierungsverfahren für Röhrenverstärker.
- **Dempwolf, Holters & Zölzer** (2011), *DAFx*: physikalisches Modell der 12AX7 mit Gitterstrom.
- **Ungeprüft, aus dem Gedächtnis:** Otala (1970), transiente Intermodulation; Hiraga (1977), „Amplifier Musicality“. Beide fließen nicht in Zahlen des Modells ein.

## 2.4  Wie die Literatur die Reihenfolge der Bausteine bestimmt hat

Abgeleitet aus den Quellen (nicht als Ganzes belegt):

1. Ausgangswiderstand mit Lautsprecherimpedanz als lineares Filter: der am besten belegte Effekt, deshalb zuerst gebaut.
2. Asymmetrische Kennlinie (steckt in der Triode).
3. Gitterstrom mit Arbeitspunktverschiebung und Netzteil-Sag.
4. Übertrager (zuerst nur Bandpass, später Sättigung und Streuung).
5. Gegenkopplung erst nach Übertrager, Kopplungen und Phasenumkehr, weil sie diese Teile umschließt und ihre Stabilität vom Frequenzverhalten dieser Teile abhängt.

„Gerade Oberwellen = warm“ ist zu einfach: Gegentakt-Endstufen löschen die geraden Anteile weitgehend aus. Deshalb gibt es Eintakt und Gegentakt als getrennte Endstufen.

## 2.5  Was daraus für die Bewertung folgt

- Das Modell ist ein **Werkzeug zum Ausprobieren**, kein Beweis für einen Klangunterschied.
- Wer einen Unterschied hört, sollte ihn im Hörtest bestätigen. Der Test sagt, ob man besser als Raten war (einseitiger Binomialtest; 12 von 16 reichen für p unter 5 %).
- Der Lautheitsabgleich ist Pflicht: Sonst entscheidet die Lautstärke.
- Es fehlen Referenzmessungen an echten Geräten. Ohne sie bleibt „klingt richtig“ eine Hörmeinung (siehe [Grenzen](06-grenzen.md)).
