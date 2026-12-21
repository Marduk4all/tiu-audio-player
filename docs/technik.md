# Technik

Dieses Kapitel führt einmal durch die **ganze Signalkette**, von der Audiodatei bis zum Ausgang: erst die Schallplatte, dann die Röhrenanlage. Zu jeder Stufe steht, was in echten Geräten passiert, woher das Wissen darüber stammt, wie der Player es nachbildet und was die Tests messen. Wie man das Programm bedient, steht in der [Bedienung](bedienung.md).

## Ehrlicher Stand

- **Das Modell folgt seinen Formeln, nicht einem bestimmten Gerät.** Die Tests zeigen, dass jede Stufe die Rechnung trifft, die ihr zugrunde liegt. Es gibt **keine Referenzmessungen an echten Verstärkern, Tonabnehmern oder Platten.** Bauteilwerte sind Schätzungen oder typische Datenblattwerte; wo ein Wert aus einer Quelle stammt, steht das dabei.
- **Das Programm wurde ausgiebig gehört.** Es lief inzwischen auf mehreren Rechnern und Systemen (macOS, Windows, Linux) im Dauerbetrieb und wurde dabei abgehört, getestet und von Fehlern befreit. Das ist ein Praxistest für Stabilität und Hörbarkeit, **keine Bewertung gegen echte Geräte**.
- **Die Quellen sind nur zum Teil gelesen.** Von den meisten AES-Arbeiten wurden nur die Abstracts gesehen; nichts davon haben wir nachgeprüft. Die Tabellen geben wieder, was zu den Arbeiten festgehalten wurde. Es werden keine Links oder DOI-Nummern genannt, die nicht geprüft sind.
- **Der Maßstab ist das Hören.** Wer einen Unterschied hört, bestätigt ihn im [Hörtest](bedienung.md#hörtest-abx).

## Was die Forschung sagt

Eine Studie, die sauber belegt „Röhren klingen wärmer, und zwar deshalb“, ist nicht bekannt. Die Literatur nennt drei Mechanismen, die je nach Gerät und Pegel unterschiedlich stark wirken:

1. **Übersteuerungsverhalten** (weiches oder hartes Begrenzen),
2. **hoher Ausgangswiderstand** (der Frequenzgang folgt der Lautsprecherimpedanz),
3. **Verzerrungen niedriger Ordnung** (vor allem ohne oder mit wenig Gegenkopplung).

Im linearen Bereich und bei gleichem Frequenzgang werden die Unterschiede sehr klein. Das Projekt behauptet deshalb nicht, „den Röhrenklang“ zu erzeugen. Es baut die Mechanismen einzeln nach, macht jeden einzeln abschaltbar und bietet einen Blindtest, mit dem man selbst prüft, ob man den Unterschied hört. Für die Platte gilt dasselbe: Die Quellen belegen meist die **Größenordnung** einer Wirkung, nicht die Zahlen im Modell.

## Die Signalkette

```mermaid
flowchart TD
    A[Audiodatei, dekodiert, 48 kHz Stereo] --> P1
    subgraph Platte [Platte, 8x Oversampling]
    P1[Mastering-Limiter] --> P2[Schneiden: RIAA-Vorverzerrung, Bass mono, Vertikalbegrenzung]
    P2 --> P3[Rille: Abtastverzerrung der Nadel, Übersprechen]
    P3 --> P4[Tonabnehmer: Klirr, Resonanz mit Last, Tonarm]
    P4 --> P5[Störungen: Rumpeln, Rillenrauschen, Knistern, Gleichlauf]
    P5 --> P6[MC-Übertrager, nur MC]
    P6 --> P7[Phonovorstufe: RIAA-Entzerrung]
    end
    P7 --> B[Eingangspegel Vorstufe]
    B --> C
    subgraph Röhre [Röhre, 4x oder 8x Oversampling]
    C[Eingangsnetzwerk, Miller-Kapazität] --> D[Triode, Kathoden- und Koppelkondensator]
    D --> E[Phasenumkehr, nur Gegentakt]
    E --> F[Endröhren]
    F --> G[Ausgangsübertrager]
    G -->|Gegenkopplung, Presence| E
    N[Netzteil: Gleichrichter, Siebung, Sag, Brummen] -.-> F
    G --> K[Kabel, Weiche, Lautsprecher]
    K --> S[Störungen: Brummen, Rauschen]
    end
    S --> T[Lautheitsabgleich, Downsampling auf 48 kHz]
    T --> U[Ausgangsreserve, True-Peak-Limiter]
```

Beide Kanäle werden getrennt gerechnet und bekommen eigene, leicht abweichende Bauteilwerte. Platte und Röhre lassen sich einzeln abschalten; der **Bypass** umgeht beide und ist auf gleiche Lautheit und gleiche Laufzeit abgeglichen. Jede der unten beschriebenen Eigenheiten hat im Reiter *Feinheiten* einen eigenen Schalter, in derselben Reihenfolge wie hier.

---

# Teil 1: Die Platte

Die Platte steht vor der Röhre und bildet nach, was zwischen einem digitalen Master und dem Eingang eines Verstärkers passiert. Die Datei gilt als digitaler Master; was die Platte daraus macht, ist das Modell. Gerechnet wird mit **8-fachem Oversampling** (384 kHz bei 48 kHz): Bei 4× lag der Fehler der bilinearen Transformation bei 20 kHz bei 0,3 dB, bei 8× unter 0,1 dB. Beide Kanäle laufen gemeinsam, weil Bass mono, Vertikalbegrenzung und Übersprechen sie koppeln. Die Strecke ist um 135 Abtastwerte (etwa 2,8 ms) verzögert; der Bypass gleicht das aus.

Die Verzerrungen sitzen zwischen Vorverzerrung und Entzerrung. Die Entzerrung hebt Tiefes an und senkt Höhen; deshalb trifft die Abtastverzerrung die angehobenen Höhen, und Störungen aus der Rille werden dunkler, genau wie bei einer echten Platte.

## 1.1  Mastering: Limiter

**Hintergrund.** Wer eine Platte schneidet, muss laute Spitzen begrenzen, sonst springt die Nadel aus der Rille (Sound on Sound; Frayne und Davis).
**Modell.** Spitzenbegrenzer vor dem Schneiden, beide Kanäle gekoppelt, ohne Vorausschau: Schwelle −12 bis 0 dB (Standard −3 dB), Einschwingzeit 0,2 ms, Rückkehr 0,15 s. Spitzen können kurz um wenige Prozent darüber liegen. Handeinstellung: Ein Offset (±12 dB) wird auf den Referenzpegel aufgeschlagen; „Referenz setzen“ stellt ihn auf null zurück.

## 1.2  Schneiden: RIAA, Bass mono, Vertikalbegrenzung

**RIAA-Vorverzerrung.** Beim Schneiden werden Bässe abgesenkt (sonst wären die Rillen zu breit) und Höhen angehoben (um das Rillenrauschen zu übertönen); beim Abspielen kehrt die Entzerrung das um. Die Kurve ist durch drei Zeitkonstanten festgelegt: 3180, 318 und 75 µs. Das Modell schneidet mit der exakten Umkehrung der Entzerrung mit Nennwerten.

**Bass mono.** Starke gegenphasige Bässe bewegen die Nadel senkrecht und sind schwer zu schneiden; deshalb werden Bässe im Studio oft mono geschnitten. Modell: die Differenz L−R wird unterhalb einer Grenze entfernt (Butterworth-Hochpass vierter Ordnung auf L−R, 60 bis 300 Hz, Standard 150 Hz).

**Vertikalbegrenzung.** L−R ist die senkrechte Auslenkung der Nadel; der senkrechte Schneidwinkel begrenzt den Pegel (Bastiaans: 10° entsprechen −3 dB). Modell: das Integral von L−R wird weich auf 30 µm begrenzt (Leck bei 5 Hz).

Monosignale bleiben von Bass mono, Vertikalbegrenzung und Übersprechen unberührt (getestet auf 0,3 dB, beide Kanäle gleich).

## 1.3  Rille und Nadel: Abtastverzerrung

**Hintergrund.** Die Nadel hat einen Radius und folgt der Rille nicht Punkt für Punkt. Das erzeugt Verzerrung, die mit Frequenz und Pegel wächst und zur Innenrille hin zunimmt, weil die Bahngeschwindigkeit dort sinkt (Jovanovic 2023, Tracing Distortion).
**Modell.** In zweiter Näherung der Parallelkurve der Rille gilt `u = v + d/dt[r·v²/(2·v_x²)]`, daraus `HD2 = r·V·ω/(2·v_x²)`: Die Verzerrung wächst mit Frequenz und Pegel und fällt mit dem Quadrat der Bahngeschwindigkeit `v_x`. Diese liegt außen bei etwa 51 cm/s, innen bei 21 cm/s (33⅓ min⁻¹, Rillenradius 146 bis 60 mm); die **Plattenposition** stellt ein, wo die Nadel läuft. Pegelzuordnung: 0 dBFS bei 1 kHz = 20 cm/s Spitze. Der Zusatz ist weich auf 30 % der Vollaussteuerung begrenzt.

| Nadel | Radius |
|---|---|
| Sphärisch | 18 µm |
| Elliptisch (Standard) | 8 µm |
| Linienkontakt | 4 µm |

**Nicht nachgebildet:** Springen der Nadel (Mistracking).

## 1.4  Tonabnehmer

**Hintergrund.** Ein Tonabnehmer ist elektrisch ein Netzwerk aus Spuleninduktivität, Spulenwiderstand, Lastwiderstand und Kapazität von Kabel und Eingang; sein Frequenzgang hängt von Last und Kabel ab (Elliott; audioXpress). Beim MC hat die Last praktisch keinen Einfluss auf den Frequenzgang (Stereophile). Tonabnehmer klirren, vor allem in der zweiten Oberwelle, im Mittel etwa 1 % (Hi-Fi World, Messungen); manche Systeme zeigen ungerade Oberwellen oberhalb von etwa 10 cm/s (Stereophile, Decca).

**Modell.** Ersatzschaltbild `H(s) = 1/(1 + R/Rl + s(L/Rl + R·C) + s²·L·C)`, bei 1 kHz auf 0 dB normiert. Beim MM bildet die Spule mit der Kapazität einen Schwingkreis (Anhebung unter dem Abfall); beim MC liegt die Resonanz weit über dem Hörbereich, die Last wirkt praktisch nur auf den Pegel.

| Typ | Spule | Standardlast | Zweite / dritte Oberwelle | Kanaltrennung 1 kHz / 10 kHz |
|---|---|---|---|---|
| MM, Standard | 500 mH, 1200 Ω | 47 kΩ, 200 pF | 0,7 % / – | 28 / 18 dB |
| MM, hochinduktiv | 700 mH, 1800 Ω | 47 kΩ, 300 pF | 0,7 % / – | 26 / 16 dB |
| MC, niedrige Impedanz | 15 µH, 6 Ω | 100 Ω | 0,4 % / – | 30 / 22 dB |
| MC, mittlere Impedanz | 100 µH, 40 Ω | 1 kΩ | 0,4 % / – | 30 / 22 dB |
| MM, ungerade Oberwellen | wie MM Standard | 47 kΩ, 200 pF | 0,05 % / 1,5 % ab 10 cm/s | 28 / 18 dB |

Die Klirrwerte beziehen sich auf 5 cm/s (zweite) bzw. 20 cm/s (dritte Oberwelle). Mit elliptischer Nadel bei −12 dBFS und 1 kHz ergibt das zusammen etwa 1 % zweite Oberwelle. Der Klirr ist ein gerader Anteil `c₂·v²` (gleichstromfrei durch einen Hochpass bei 10 Hz) und ein ungerader `c₃·v·e(v)²` mit weicher Schwelle.

**Übersprechen.** Die Kanaltrennung einer Platte beträgt höchstens etwa 30 dB (phys.org: etwa 70 dB Dynamik). Je Zielkanal kommt ein Anteil des anderen dazu, bei 1 kHz mit dem Wert der Tabelle, zu hohen Frequenzen größer (zweiter Hochpass bei 6 kHz; der Verlauf ist eine Annahme). Die Normierung hält ein Monosignal auf gleichem Pegel.

## 1.5  Tonarm

**Hintergrund.** Die effektive Masse von Arm und Tonabnehmer federt auf der Nadelaufhängung und bildet eine Resonanz im Bass, die man bei 8 bis 12 Hz haben möchte.
**Modell.** `f₀ = 1000 / (2π·√(M·C))` mit M in g und C in µm/mN (18 g und 15 µm/mN ergeben etwa 9,7 Hz). Der Tonabnehmer gibt die Bewegung der Nadel gegen den Arm ab, das ist ein Hochpass zweiter Ordnung `s²/(s² + s·ω₀/Q + ω₀²)` mit Q = 2,5 (Annahme). Er wirkt auf alles, was die Nadel abtastet, also auf Musik und Störungen, vor der Entzerrung. Bei 20 Hz hebt die Voreinstellung um etwa 2 dB an; wichtiger ist, was unter 20 Hz in die Röhrenstrecke läuft und dort den Ausgangsübertrager belastet.

## 1.6  Störungen der Platte

Alle fünf sind anfangs **an** und einzeln schaltbar. Sie werden hinter dem Tonabnehmer und **vor** der Entzerrung eingespeist, wie sie in der Rille entstehen. Die Pegel sind Annahmen.

| Störung | Modell | Pegel |
|---|---|---|
| **Plattenschlag** | Geschwindigkeit der Welle: Grundwelle 0,556 Hz (eine Umdrehung) und Oberwellen bis 9 Hz mit Höhe 1/k²; gegenphasig (senkrecht), zu 20 % gleichphasig | Grundwelle 0 bis 2 mm, Standard 0,5 mm |
| **Rumpeln** | weißes Rauschen durch Bandpass 6 bis 40 Hz; 30 % der Leistung in beiden Kanälen gleich | −80 bis −30 dB, Standard −60 dB (vor der Entzerrung; am Ausgang −41 dB) |
| **Gleichlauf** | zeitveränderliche Verzögerung beider Kanäle, kubisch interpoliert: Wow mit der Drehfrequenz 0,556 Hz plus 30 % doppelte Frequenz (Exzentrizität), Flutter als Rauschen um 8 Hz mit 35 % der Wow-Größe | 0 bis 0,3 % größte Geschwindigkeitsabweichung, Standard 0,1 % |
| **Knistern** | zufällige Einzelimpulse (Poisson), Pegel gleichverteilt in dB über 30 dB, links, rechts oder zu 40 % in beiden | 0 bis 40 je Sekunde, Standard 4; größter Impuls −20 dBFS |
| **Rillenrauschen** | weißes Rauschen, 30 % gleich in beiden Kanälen | −80 bis −40 dB, Standard −62 dB (am Ausgang −65,6 dB) |

Die Zufallsfolgen hängen am Startwert der Streuung („Würfeln“ ändert sie).

## 1.7  MC-Übertrager (nur MC)

**Hintergrund.** Ein MC liefert nur wenige Zehntel Millivolt; ein Übertrager hebt das vor der Vorstufe an. Er bringt eigene Bandgrenzen und Kernverzerrung mit.
**Modell.** Wählbar: **Ideal**, **1:10**, **1:20**, **1:30**. Der Tonabnehmer sieht als Abschluss 47 kΩ/n² (470 Ω, 118 Ω, 52 Ω). Ausgangsspannung des MC (Annahme): 0,3 mV (niedrige) und 0,5 mV (mittlere Impedanz) bei 5 cm/s. Sekundärseite (für alle Verhältnisse gleich): 200 H, Streuinduktivität 20 mH, Wicklungskapazität 150 pF, 800 Ω; Primärwicklung 1 Ω.

| Schalter | Wirkung | Beispiele |
|---|---|---|
| **Bandgrenzen** | unten Hochpass aus Primärinduktivität (200 H/n²) und Widerstand davor; oben Tiefpass zweiter Ordnung aus Spule, Streuinduktivität und Kapazitäten | untere Grenze 0,5 Hz (1:10) bis 4 Hz (1:30, 6 Ω); bei 20 kHz +0,8 dB (6 Ω) |
| **Kernverzerrung** | Magnetisierungsstrom wächst mit dem Quadrat des Flusses, sein Spannungsabfall ergibt ungerade Oberwellen | dritte Oberwelle bei 20 Hz und −19 dB: 0,02 % (1:10), 1,4 % (1:30); bei 200 Hz unter 0,01 % |

Nicht nachgebildet: Eigenrauschen, Hysterese und Restmagnetisierung.

## 1.8  Phonovorstufe und RIAA-Entzerrung

**Hintergrund.** Die Vorstufe verstärkt die winzige Spannung und kehrt die RIAA-Vorverzerrung um. Es gibt zwei Wege, die Kurve zu bauen: passiv zwischen zwei Stufen oder in der Gegenkopplung; beide weichen in Nennwerten leicht von der idealen Kurve ab. Für die Hörbarkeit der RIAA-Entzerrung selbst wurde keine belastbare Studie gefunden; im Modell beeinflusst nur die Bauteiltoleranz sie.

**Ideal.** Drei R-C-Glieder (C = 10 nF; R = 318 kΩ, 31,8 kΩ, 7,5 kΩ), bei 1 kHz auf 0 dB normiert; Streuung Widerstände 1 %, Kondensatoren 3 %. Eine exakte digitale Umkehrung hätte einen Pol bei der halben Rechenrate, der nie abklingt (ein Sprung beim Wechsel eines Presets würde dauerhaft schwingen). Deshalb liegen die Wurzeln bei z = −0,999 statt −1 (Abklingzeit 2,6 ms bei 384 kHz); im Hörbereich ändert das den Frequenzgang um weniger als 0,02 dB.

**Röhre.** Zwei Trioden (ECC83-ähnlich, 250 V, 100 kΩ Anodenwiderstand). 20 cm/s Spitze entsprechen 20 mV (MM, 5 mV bei 5 cm/s).

| Bauart | Netzwerk | Abweichung von RIAA | Zweite Oberwelle (5 mV, 1 kHz) |
|---|---|---|---|
| **Passiv** | zwischen den Stufen: 220 kΩ längs, 30 kΩ + 10 nF und 3,6 nF gegen Masse | bis +0,3 dB (100 bis 400 Hz) | etwa 0,16 % |
| **Gegenkopplung** | vom Ausgang auf die Kathode (2,2 kΩ): 1 MΩ ‖ 3,3 nF in Reihe mit 82 kΩ ‖ 910 pF | −0,7 dB bei 40 Hz, +0,2 dB bei 16 kHz | unter 0,001 % |

**Transistor.** Zwei direkt gekoppelte Stufen an 24 V (Ruheströme 100 µA und 1 mA, Stromverstärkung 300), Entzerrung vom Ausgang auf den Emitter (390 Ω). Die Kennlinien sind exponentiell, die Schleife wird je Abtastwert gelöst. Nennwerte: −0,25 dB bei 40 Hz, +0,1 dB bei 16 kHz, zweite Oberwelle etwa 0,002 %. Der Ausgang begrenzt bei etwa dem Zehnfachen der Vollaussteuerung, bei der Röhre an 250 V liegt die Grenze viel höher.

Drei Schalter (Röhre und Transistor): **Eingangskapazität** der Vorstufe (zusätzlich zur Last; beim MM sinkt die Höhenresonanz), **Rauschen** (1,5 µV Röhre, 0,8 µV Transistor am Eingang, 20 kHz Bandbreite) und **Verzerrung** (die gekrümmten Kennlinien; aus verstärken die Stufen gerade). Die **Abweichung der Entzerrung** lässt Widerstände (1 %), Kondensatoren (3 %), Verstärkungsfaktor (4 %) und Steilheit (8 %) je Kanal streuen, beim Transistor Stromverstärkung (24 %) und Ruheströme (8 %).

## 1.9  Lautheitsabgleich der Platte

Wie bei der Röhre gleicht die Platte ihre Lautheit an den Bypass an, damit sich „an“ und „aus“ bei gleicher Lautstärke vergleichen lassen (sonst gewinnt fast immer das Lautere). Der Abgleich ist ein fester Gain, der bei jeder Änderung neu berechnet wird und weich nachläuft. Er bestimmt den Effektivwert von Musik aus dem Frequenzgang der ganzen Strecke, mit gleicher Energie je Oktave zwischen 60 Hz und 10 kHz. Dazu kommt eine langsame Nachführung (Zeitkonstante etwa 4 s, höchstens ±3 dB) für Verluste, die vom Programm abhängen, vor allem Bass mono und Übersprechen: An echter Musik betrug dieser Verlust bis zu 0,9 dB, mit der Nachführung bleibt er unter 0,2 dB. Ein Test misst alle vier Kombinationen von Platte und Röhre mit Musik gleicher Oktavenenergie: Die Abweichung liegt unter 0,1 dB.

---

# Teil 2: Die Röhrenanlage

## 2.1  Oversampling

Die Röhrenstufen laufen mit dem 4- oder 8-Fachen der Abtastrate (192 kHz bei 48 kHz Wiedergabe, mit der Option 384 kHz), damit die durch die Kennlinien entstehenden Oberwellen nicht an der Nyquistfrequenz zurückfalten (Aliasing). Umgesetzt mit einem Kaiser-FIR (β = 8) mit 49·Faktor Koeffizienten; die Gesamtverzögerung bleibt bei beiden Faktoren **48 Abtastwerte**, damit der Bypass zeitgleich bleibt.

Gemessen (Gegentakt Klasse AB, Regalbox), Unterschied zwischen 4× und 8× ohne den Grundton: 15 kHz bei Aussteuerung 0,1: −98 dBc, bei 0,95: −86 dBc; 5 kHz bei 0,95: −49 dBc; 1 kHz bei 0,95: −59 dBc. Der Unterschied liegt vor allem in den Oberwellen und wächst mit f². Als Ursache wurde die Frequenzverzerrung der bilinearen Transformation bei 192 kHz identifiziert, nicht Aliasing allein. 8× braucht etwa doppelte Rechenzeit; Standard bleibt 4×.

## 2.2  Die Triode: Koren-Modell

**Hintergrund.** Die Röhre ist die Quelle der Verzerrung niedriger Ordnung und des weichen Übersteuerns (Hamm 1973; Barbour 1998). Für das Gerät braucht man ein Modell, das die Kennlinie genau genug und glatt beschreibt. Koren hat dafür Gleichungen für SPICE veröffentlicht.
**Modell.**

$$E_1=\frac{U_a}{k_p}\ln\left(1+e^{k_p\left(\frac{1}{\mu}+\frac{U_g}{\sqrt{k_{vb}+U_a^2}}\right)}\right),\qquad I_a=\frac{E_1^{x}}{k_{g1}}\left(1+\mathrm{sgn}(E_1)\right)$$

Katalog (`tube-dsp/presets/tubes.toml`): 12AX7, 12AU7, 12AT7 (Trioden), EL34 und 6L6GC (Pentoden, ebenfalls nach Koren). Die Parameter stammen aus Korens Tabelle und der zugehörigen Korrekturliste; die EL34-Zeile steht nur dort. Sie sind nicht am Datenblatt geprüft. Die 6550 fehlt, weil sich die Quellen widersprechen.

Die **Arbeitsgerade** wird vorab gelöst und als Kennlinientabelle abgelegt, damit zur Laufzeit nur nachgeschlagen wird. Wandernder Arbeitspunkt und Sag verschieben den Zugriff (Tabelle mit zweiter Dimension). Eine weiche **Gitterstrom-Begrenzung** verhindert harte Kanten; ein Glattheitstest über alle Vorstufen und Aussteuerungen sichert das ab. Die Lehre aus einem Hörtest: Harte Tabellenkanten klangen nach Störungen statt nach Sättigung, passend zu den Befunden, dass weiches Clipping wenig stört und hartes stark (Tan, Moore u. a. 2003/04).

**Vorstufen im Katalog:** ECC83 eine Stufe (Standardpegel −22 dB), ECC83 zwei Stufen (−6 dB), ECC81 (−15 dB), ECC82 (−6 dB), ECC83-Kathodenfolger (0 dB). Die Standardpegel sind so gewählt, dass jede Vorstufe bei einer Spitze von −6 dBFS etwa 0,5 % Klirr erzeugt, also vergleichbar anfängt zu sättigen.

## 2.3  Eingangsnetzwerk und Miller-Kapazität

**Hintergrund.** Die Gitter-Anoden-Kapazität erscheint am Eingang um die Verstärkung vergrößert (Miller-Effekt). Mit dem Quellwiderstand bildet sie einen Tiefpass.
**Modell.** Ein Tiefpass erster Ordnung (bilinear) vor jeder Stufe. Die wirksame Kapazität folgt aus der Kleinsignalverstärkung A:

- invertierende Stufe: C = C<sub>gk</sub> + C<sub>ga</sub>·(1 − A)
- Kathodenfolger: C = C<sub>ga</sub> + C<sub>gk</sub>·(1 − A)

Röhrenkapazitäten (aus dem Gedächtnis nach Datenblättern, nicht geprüft): 12AX7 1,6/1,7 pF, 12AU7 1,6/1,5, 12AT7 2,2/1,5, EL34 15/1,1. Quellwiderstand der ersten Stufe 10 kΩ (einstellbar), der zweiten ECC83-Stufe 40 kΩ. Ein sehr hoher Quellwiderstand (hunderte kΩ) lässt die Höhen hörbar abfallen, am stärksten bei der ECC83.

## 2.4  Kathodenkondensator, Koppelkondensator

**Kathodenkondensator.** Der Arbeitspunkt wandert mit dem mittleren Anodenstrom, Zeitkonstante R<sub>k</sub>·C<sub>k</sub> (25 µF in den Vorstufen-, 100 µF in den Endstufen-Presets, Toleranz 20 %). Gemessen bei starker Aussteuerung: Der Pegel driftet nach einem Sprung etwa 80 ms und liegt eingeschwungen etwa 1,1 dB tiefer; bei kleinen Signalen keine Änderung.

**Koppelkondensator.** Hochpass bei 15 Hz nach jeder Vorstufe. Vor den Endröhren steht keiner; dort wirkt der letzte der Vorstufe.

## 2.5  Heizungsbrummen und Mikrofonie

- **Heizungsbrummen** (nur erste Stufe): Netzfrequenz (50 oder 60 Hz), Spitze am Gitter ECC83 60 µV, ECC81 50 µV, ECC82 40 µV; Stärke und Phase streuen. Gemessen ECC83 zwei Stufen ohne Signal: −100,6 dBFS rms.
- **Mikrofonie:** Der Ausgang läuft durch einen Bandpass der Güte 25 bei etwa 600 Hz (Resonanz streut 10 % je Röhre) und kommt als kleine Spannung auf das Gitter der Eingangsröhre zurück (Stärke 0,5·s², höchstens 0,6). Die Schleifenverstärkung bleibt am Resonanzpunkt unter 1, die Schleife kann nicht aufschaukeln. Gemessen: Nach einem 100-ms-Burst bei 600 Hz klingt es mit 7,6·10⁻⁵ (aus), 9,6·10⁻⁴ (Stärke 30 %) und 7,7·10⁻³ (100 %) nach.

## 2.6  Phasenumkehrstufe (nur Gegentakt)

**Hintergrund.** Eine Gegentakt-Endstufe braucht zwei gegenphasige Signale. Die Umkehrstufe liefert sie, übersteuert aber früher und bringt eigene Verzerrung und Unsymmetrie.
**Modell.** Die Stufe wird statisch aus Röhre und Widerständen gelöst (Koren-Triode, Gitterstrombegrenzung am Eingang) und in die Kennlinientabelle der Endstufe eingerechnet. Das ergibt die Gitterspannungen beider Endröhren statt der idealen Ansteuerung (x, −x). Zwei Schaltungen:

- **Kathodyn** (`split_load`): Anoden- und Kathodenwiderstand führen denselben Strom.
- **Differenzstufe** (`long_tailed`): zwei Trioden mit Schwanzwiderstand, optional gegen negative Spannung.

Gemessen bei 1 kHz, Differenzstufe: H2 −70 dBc bei −30 dBFS, −52 dBc bei −12 dBFS (ohne Phasenumkehr −62 dBc). Die Unsymmetrie kommt vor allem vom endlichen Schwanzwiderstand. Bei Bauteilstreuung 100 % steigt die zweite Oberwelle in mindestens 3 von 4 Zufallsreihen.

## 2.7  Endröhren

**Hintergrund.** „Gerade Oberwellen = warm“ ist zu einfach: Gegentakt-Endstufen löschen die geraden Anteile weitgehend aus, Eintakt nicht (Barbour 1998). Deshalb sind beide Bauarten getrennte Endstufen.
**Modell.** Pentoden nach Koren, als **Eintakt** (`single_ended_power`) oder **Gegentakt** (`push_pull_power`). Der Übertrager wirkt als Wechselstromlastgerade durch den Ruhepunkt; der Arbeitspunkt wird aus dem Ruhestrom berechnet.

| Endstufe | Ruhestrom | Last |
|---|---|---|
| EL34 Eintakt, Übertrager | 60 mA bei 350 V | 3,5 kΩ |
| EL34 Gegentakt, Übertrager | 35 mA je Röhre | 8 kΩ Anode–Anode, zweite Röhre 2 % abweichend |
| EL34 Gegentakt, Klasse AB | 12 mA je Röhre | wie oben |
| EL34 Gegentakt, ideales Paar | – | ohne Phasenumkehr, ideale Ansteuerung |
| Übertrager klein/vollbandig, direkt | – | Vorstufen-Ausgänge ohne Leistungsröhre |

## 2.8  Ausgangsübertrager

**Hintergrund.** Der Übertrager passt die hochohmige Röhre an die niederohmige Box an. Unten sättigt der Kern, oben bestimmen Streuinduktivität und Wicklungskapazität eine Resonanz (Barbour 1998).
**Modell.**

- **Untere Seite:** Hochpass 2. Ordnung als Zustandsvariablenfilter. Der Magnetisierungszweig (proportional zum Kernfluss) sättigt kubisch. Ohne Sättigung gleicht er dem Butterworth-Hochpass (Test bis 0,05 dB). Parameter: `sat_hz` (unter dieser Frequenz sättigt der Kern bei `swing_v`), `swing_v`, `dc_bias` (Vormagnetisierung beim Eintakt, erzeugt gerade Oberwellen).
- **Obere Seite:** `high_q`, die Güte der Resonanz (0 = glatter Abfall).

Eintakt: 40 Hz bei 200 V, `dc_bias` 0,25, Güte 0,9. Gegentakt: 22 Hz bei 300 V, Güte 0,8. Gemessen: Der Kern verzerrt tiefe Töne viel stärker als hohe (200 V: 50 Hz 5,4 %, 400 Hz 0,16 %). Eintakt-Kette 40 Hz: H2 −34 dBc ohne Kern, −26 dBc mit Kern und Vormagnetisierung. Bei Normalpegel bleibt die Sättigung klein; sie zeigt sich erst bei großen Pegeln und tiefen Tönen.

**Nicht nachgebildet:** Hysterese, Lastabhängigkeit der Höhenresonanz.

## 2.9  Gegenkopplung und Presence

**Hintergrund.** Gegenkopplung senkt Klirr und Ausgangswiderstand. Ohne sie (oder mit wenig) bleiben die Verzerrungen niedriger Ordnung, und der Frequenzgang folgt der Lautsprecherimpedanz (Bussey & Haigler 1981; Barbour 1998).
**Modell.** Die Schleife umschließt die ganze Endstufe (Pegelsteller, Phasenumkehr, Endröhren, Übertrager) und wird **je Abtastwert ohne Verzögerung** gelöst. Der Endstufeneingang e folgt aus

$$e+\beta\,A(e)=(1+T)\,x$$

mit Newton-Iteration. 20·log₁₀(1 + T) ist der Wert in dB; der Pegel bleibt gleich. Ein erster Versuch mit einem Takt Verzögerung war ab etwa 10 dB instabil: Bei 192 kHz kostet die Verzögerung bei 40 kHz schon 75° Phase. Die verzögerungsfreie Lösung bleibt bis 20 dB stabil.

Gemessen (Regalbox, Endstufe +12 dB, 1 kHz): Klirr sinkt etwa um den Faktor 1 + T (Gegentakt bei −18 dBFS: 0,345 % → 0,108 % bei 10 dB → 0,034 % bei 20 dB). Der Welligkeitsbereich des Frequenzgangs durch die Boxenimpedanz fällt von 5,5 dB auf 0,7 dB bei 20 dB. Voreinstellungen: Gegentakt „Übertrager“ 6 dB, Klasse AB 10 dB, Eintakt 3 dB.

**Presence.** Ein RC-Glied im Rückkopplungszweig schwächt die Gegenkopplung oberhalb von 4 kHz bis auf 20 %: Rückführzweig F(x) = (1 − p)·x + p·TP(x) mit p = 0,8·Presence. Gemessen (EL34 Gegentakt, 12 dB, Presence 100 % gegen 0): +1,4 / +4,9 / +7,3 dB bei 3 / 8 / 15 kHz, Bass −0,2 dB.

**Grenzen.** Bei Eintakt wird die Schleife ab etwa 14 dB im Bass unruhig (bei 20 dB schwingt der Bass nach). Es gibt keinen Kompensationskondensator und keine Schwingsicherung. Geklippte Spitzen bleiben (Gegentakt bei 0 dBFS: 22 % Klirr), die Rückführung hilft dort nicht mehr.

## 2.10  Netzteil

**Hintergrund.** Unter Last bricht die Versorgungsspannung ein (Sag), je nach Gleichrichter verschieden; die Siebung lässt Restbrummen bei der doppelten Netzfrequenz stehen.
**Modell.** Gebaut aus Bauteilen (`supply.rs`): Gleichrichter (Röhre mit Abfall ∝ I^(2/3) nach dem Raumladungsgesetz, oder Diode mit fast festem Abfall), Wicklungswiderstand, Ladekondensator C1, Siebglied (Drossel oder Widerstand) und C2. Das gemittelte Netzteil wird als Differentialgleichungssystem alle 16 Abtastwerte mit dem Mittelstrom weitergerechnet. Dadurch hat der Einbruch zwei Zeitkonstanten, und eine Röhre bricht anders ein als eine Diode (nach 0,9 s Lastsprung bei Klasse AB: 0,62 dB mit Röhrengleichrichter, 0,14 dB mit Diode).

**Gemeinsames Netzteil.** Ein lauter Kanal zieht den anderen herunter (100 Hz links bei −3 dBFS: rechtes 1-kHz-Signal 0,14 dB leiser). Bei gleicher Belastung ändert sich nichts.

**Brummen aus dem Netzteil.** Der Ladekondensator lässt einen Sägezahn mit der Höhe I/(2·f<sub>netz</sub>·C1) stehen, das Siebglied dämpft ihn bei der doppelten Netzfrequenz mit 1/|1 − ω²·L·C2 + jωR·C2|. Gemessen ohne Signal: Eintakt −83 dBFS (Spitze bei 100 Hz), Klasse AB −100 dBFS (Gegentakt hebt das Gleichtaktbrummen auf).

**Nicht nachgebildet:** einzelne Ladeimpulse des Gleichrichters (nur Mittelwert), Einschaltverhalten, Netzspannungsschwankungen.

## 2.11  Kabel, Weiche und Lautsprecher

**Hintergrund.** Eine Röhrenendstufe hat einen hohen Ausgangswiderstand (Bussey & Haigler 1981: über 5 Ω gegen unter 0,1 Ω beim Transistor). Der Lautsprecher ist keine ohmsche Last, seine Impedanz schwankt stark; mit hohem Ausgangswiderstand folgt der Pegel dieser Kurve. Nach Ausgleich des Frequenzgangs waren die Unterschiede in jener Untersuchung subtil. Dieser Effekt ist der am besten belegte und wurde deshalb zuerst gebaut.
**Modell.** Die Last am Verstärker ist ein **Netzwerk** aus Kabel (Schleifenwiderstand, Induktivität, Kapazität), optionaler Zweiwege-Weiche und Treiber (Resonanzkreis plus Schwingspule). `speaker.rs` rechnet daraus die Übertragungsfunktion, findet Nullstellen und Pole (Durand–Kerner), bildet sie bilinear ab und baut eine Kette aus Biquads. Die Endstufe ist eine Spannungsquelle mit festem Innenwiderstand (3 Ω vollbandig, 5 Ω klein, 0,1 Ω direkt; mit Gegenkopplung wirksam niedriger). Das Filter folgt dem Spannungsteiler Z/(Z + R<sub>out</sub>) und ist bei 1 kHz auf 0 dB normiert. Eine Gegenprobe mit unabhängiger komplexer Rechnung stimmt im Test auf 0,15 dB (8 Frequenzen, drei Kabel, drei Ausgangswiderstände).

Lautsprecher: ideal, Regalbox 8 Ω, Breitbänder 8 Ω, Standbox 4 Ω, Zweiwege-Standbox 4 Ω (Impedanz 27,9 / 5,9 / 11,5 / 4,1 / 6,3 Ω bei 40 / 150 / 1000 / 2500 / 20000 Hz). Kabel: ideal, 2,5 mm² 3 m, Klingeldraht 5 m, dünn 10 m, schlecht/oxidiert 8 m.

Messung (Zweiwege-Box, Pegel gegenüber 1 kHz bei 40/100/400/2500/8000/20000 Hz, Ausgangswiderstand 2 Ω): ideal +0,79 −0,73 −0,96 −1,46 −1,86 −0,34 dB; schlechtes Kabel +1,70 −1,50 −1,87 −2,96 −3,84 −2,77 dB.

Der **Lautsprecher-Mix** blendet zwischen dem Signal vor (0 %) und nach (100 %) den Lautsprecherstufen, damit man hört, was der Lautsprecher beiträgt. Gerechnet wird die Spannung an der Box, nicht der Schall (keine Abstrahlung, keine Laufzeit zwischen den Wegen, keine Erwärmung).

## 2.12  Störungen der Röhre

Additiv am Ausgang der Schaltung, nur im Röhrenanteil. **Brummen:** Netzfrequenz plus Oberwellen, zweite Oberwelle dominiert, beide Kanäle nahezu gleich. **Rauschen:** je zur Hälfte weiß und rosa, Kanäle unabhängig. Pegel als Effektivwert in dBFS (Standard −80). Vereinfachung: Der Pegel ist absolut und nicht an die Röhrenstufen gekoppelt.

## 2.13  Alterung und Aufwärmen

- **Alterung** („Alter“): Jede Röhre altert verschieden schnell (Gewicht 0,6 bis 1,4 aus der Zufallsreihe). Bei 100 % sinkt der Verstärkungsfaktor μ um 5 %, Steilheit und Ruhestrom der Endröhren um 30 % (mal Gewicht); das Rauschen steigt um bis zu 6 dB. Messung (ECC83 zwei Stufen, Klasse AB, −30 dBFS): neu −29,99 dB, Alter 100 % −32,6 dB.
- **Aufwärmphase** (Standard aus): Pegel steigt mit 1 − e^(−t/8 s) (95 % nach etwa 24 s), Verstärkung ∝ Aufwärmgrad^1,5. Vereinfachung: Pegelverlauf, keine wandernde Klangfarbe.

## 2.14  Bauteilstreuung

Alle Toleranzen hängen am Regler „Bauteilstreuung“ (0 bis 100 %) und gelten für Platte und Röhre. Bei 100 % gilt (1 σ, bei ±2 σ begrenzt):

| Bereich | Streuung |
|---|---|
| Röhren | Verstärkungsfaktor 4 %, Steilheit 8 %, Betriebsspannung und Widerstände 2,5 %, Gittervorspannung 5 % |
| Koppelung, Übertrager | Koppelkondensator-Eckfrequenz 10 %, Übertrager-Eckfrequenzen 8 %, Ausgangswiderstand 5 % |
| Lautsprecher | Widerstand 3 %, Resonanz 4 %, Güte 8 %, Induktivität 5 %, Weichenteile 3 bis 10 % |
| Netzteil | Abfall 15 %, Wicklung 10 %, C1 und C2 20 % |
| Platte | RIAA-Widerstände 1 %, -Kondensatoren 3 %, Spuleninduktivität 5 %, Spulenwiderstand 3 %, Kabelkapazität 5 %, Nadelradius 8 %, Klirr 15 %, Übersprechen 20 %, Rumpeln 20 %, Rauschen 10 %, Tonarm: Masse 5 %, Nachgiebigkeit 15 % |

Die Werte sind reproduzierbar über den Startwert („Würfeln“ zieht einen neuen); die Reihenfolge der Zufallszahlen je Kanal ist fest, damit sich bei einem Schalter nichts anderes verschiebt. Bei Streuung 0 sind beide Kanäle bitgleich.

## 2.15  Lautheitsabgleich und Bypass

Röhrenmodell und Bypass werden auf gleiche Lautheit abgeglichen (bei −20 dBFS über die ganze Kette). Sonst gewinnt im Vergleich fast immer das Lautere; dieser Abgleich ist bei Vergleichstests Pflicht (Masters & Clark 1987). Der Bypass läuft mit Überblendung und Verzögerungsausgleich und ist deshalb ohne Knacken umschaltbar.

---

# Teil 3: Ausgang

## 3.1  Ausgangsreserve und True-Peak-Limiter

Hinter beiden Strecken sitzt als letzte Stufe ein True-Peak-Limiter, damit nichts digital übersteuert, auch nicht durch ein falsch gewähltes Preset. Er stammt aus dem TIU Audio Leveler: Die Spitzen zwischen den Abtastwerten werden mit 8-facher Interpolation erkannt, der Gain sinkt mit 5 ms Vorausschau schon vor der Spitze, die Freigabe dauert 100 ms. Die Grenze liegt bei −0,5 dBTP; bei normalen Pegeln greift er nicht ein. Die Stufe verzögert den Ton um etwa 5 ms (auch ausgeschaltet, damit sich beim Umschalten nichts verschiebt).

Davor liegt eine feste **Ausgangsreserve** (Grundeinstellung −5 dB, einstellbar von −12 bis 0 dB). Sie wirkt gleich auf Platte, Röhre und Bypass, sodass ein A/B-Vergleich bei gleicher Lautstärke bleibt und der Limiter im Normalfall nicht eingreifen muss. Greift er um mindestens 0,1 dB ein, leuchtet im Streifen die Lampe rot. Ausschalten lässt er sich in den Optionen, etwa um das ungebremste Signal zu messen.

## 3.2  EQ (Bass und Höhen)

Zwischen Röhre und Lautstärke (`player/src/eq.rs`) sitzt ein einfacher Klangregler: ein Tiefenfilter (Low-Shelf, Eckfrequenz 100 bis 400 Hz, Standard 200 Hz) und ein Höhenfilter (High-Shelf, 2 bis 8 kHz, Standard 6 kHz), beide Biquads nach dem Audio-EQ-Kochbuch mit Güte 0,5 (flache, sanfte Flanke wie bei einem passiven Baxandall-Netz) und ±10 dB Stellbereich. Die Gewinne laufen je Block sanft nach, damit beim Drehen nichts knackt; bei 0 dB und bei „Aus“ wird das Signal gar nicht angefasst (Bypass). **Quellenlage:** zum Harman Kardon PM635i fand sich online keine Schaltung und keine Messung. Das PM655 nennt „Bass 200 Hz / 400 Hz, 10 dB, Höhen 2 kHz / 6 kHz, 10 dB“ und einen Direktbetrieb (Defeat), das PM645 beschreibt den Bassregler als Pegelregler der tiefen Frequenzen mit gerader Mittelstellung. Ob die Eckfrequenzen dort schaltbar sind und ob die Filter Kuhschwanz- oder Glockenform haben, ist offen; die Nachbildung ist eine begründete Annahme.

**Air (Maag EQ4).** Zusätzlich gibt es eine nur anhebende, sehr flache Höhenanhebung (0 bis +17 dB, Eckfrequenz 2,5 bis 40 kHz). Belegt (Sound-on-Sound-Test des EQ4M, Herstellerangaben): Stellbereich +17 dB, Eckfrequenzen 2,5 / 5 / 10 / (15) / 20 / 40 kHz, Flanke „etwa 2 dB je Oktave“, insgesamt etwa +4 dB Pegelanstieg bei Maximum, unter Stellung 5 weniger als 1 dB Änderung unter dem Shelf. Das Schaltbild des Air-Netzwerks ist nicht veröffentlicht; die Form ist eine **Annahme**: Wunschkurve g / (1 + (Eck/f)^0,6), nachgebildet mit vier Höhenfiltern (Güte 0,5, Ecken im Zweioktavabstand um die gewählte Eckfrequenz, höchstens 0,42 der Abtastrate), deren Anhebungen per Kleinste-Quadrate-Anpassung bis 0,45 der Abtastrate bestimmt werden (nur Anteile ≥ 0). Eine Ecke bei 40 kHz liegt über der halben Abtastrate; die Kurve steigt dann bis zur Bandgrenze weiter, wie es beim Vorbild in Foren beschrieben wird. Offene Punkte: Messkurven je Eckfrequenz fehlen; Verzerrung wird nicht nachgebildet (laut Test 0,001 %).

## 3.3  Adaptive Loudness

**Hintergrund.** Bei leiser Wiedergabe hört das Ohr Bass und hohe Höhen schwächer als die Mitten (Fletcher und Munson 1933; heute ISO 226:2023, die gegenüber 2003 nur um höchstens 0,6 dB abweicht). Ein klassischer Loudness-Regler hebt beides fest oder nach Reglerstellung an; Yamaha beschreibt bei der A-S-Serie einen stufenlosen analogen Regler, der vor allem die Mitten absenkt. Die Kurven gelten für reine Töne und junge Hörer; im Bass streuen die Messungen stark. Eine Studie, die zeigt, dass Musik mit solcher Kompensation besser gefällt, haben wir nicht gefunden. Die Arbeit von Fierro, Rämö und Välimäki (SMC 2019) behandelt adaptive Loudness mit Pegelkalibrierung; gelesen wurde nur das Abstract.
**Modell.** Hinter dem Fader (`player/src/loudness.rs`) misst die Stufe den Effektivwert beider Kanäle (Hochpass 80 Hz, Zeitkonstante 1 bis 15 s, Standard 4 s, Stille unter −70 dBFS hält die Messung an). Absolute Schalldruckpegel kennt der Player nicht: Der Nutzer legt mit „Referenz setzen“ den gemessenen Pegel fest, der als 80 phon gilt; jedes dB darunter zählt als ein phon weniger, lauter bleibt neutral. Die Anhebung bei der Frequenz `f` ist `D(f, Pegel) − D(f, 80 phon)` mit `D = Lp(f, phon) − phon` aus der Formel der Norm (Test: gleiche Werte wie die 40-phon-Kurve bei 20 Hz, 100 Hz, 500 Hz und 2,5 kHz auf 0,1 dB). Umgesetzt wird sie mit drei Biquads (Tiefen-Shelf 120 Hz, Glocke 3,5 kHz, Höhen-Shelf 7 kHz), deren Verstärkungen per Kleinste-Quadrate-Anpassung zur Zielkurve passen (Fehler unter 2,5 dB effektiv bis 20 dB unter der Referenz). **Stärke** skaliert, **Grenze** deckelt (Bass: Grenze, Höhen: 45 % davon, Glocke ±3 dB). Die Verstärkungen folgen dem Ziel in etwa 100 ms.
**Warum hinter dem Fader.** Nur dort kennt man den Pegel, der ankommt, und die Anhebung entsteht nur bei leisem Pegel, wo genug Reserve ist; der Limiter dahinter fängt den Rest ab.
**Offen.** Der gemessene Pegel hängt am Titel (laute und leise Aufnahmen) und braucht nach einem Titelwechsel einige Sekunden. Ob die Kompensation für Musik besser klingt, ist nicht belegt; der Maßstab ist das Hören, zum Beispiel Stufe an und aus bei gleicher Lautstärke.

---

# Architektur und Tests

## Aufbau

Der Workspace hat drei Crates: **`tube-dsp`** (Röhrenrechnung, ohne Ein- und Ausgabe), **`phono-dsp`** (Platte; nutzt Oversampler, Streuung und Filter aus `tube-dsp`) und **`player`** (Oberfläche, Dekodierung, Audioausgabe).

| Aufgabe | Bibliothek |
|---|---|
| Oberfläche | eframe / egui 0.38 |
| Ordnerdialog | rfd |
| Metadaten und Cover | lofty |
| Cover dekodieren | image (JPEG, PNG) |
| Audiodekodierung | symphonia |
| Abtastratenwandlung | rubato |
| Puffer zwischen Threads | rtrb |
| Audioausgabe | cpal |
| Server (Subsonic) | ureq (HTTP, rustls), serde_json, md-5 |

**Threads.** Der GUI-Thread bedient Oberfläche und Titelliste. Der Decoder-Thread dekodiert, passt die Abtastrate an, rechnet die Platte, die Röhre, die Ausgangsreserve und den Limiter und füllt den Puffer. Der Audio-Callback liest nur aus dem Puffer, ohne Sperren, Speicheranforderungen oder Dateizugriffe. Ein kleiner Puffer sorgt dafür, dass Regler schnell hörbar wirken. Alle Netzzugriffe (Server) und das Laden der Cover laufen in eigenen Threads.

**Schlafmodus.** Steht der Bypass länger als zehn Sekunden, rechnet das Röhrenmodell nicht mehr mit; nur die Verzögerung läuft weiter. Beim Zurückschalten wird es geleert, läuft 0,12 s unhörbar mit und wird eingeblendet.

**`tube-dsp`:** `tube.rs`, `triode.rs`, `table.rs` (Koren-Gleichungen, Kennlinientabellen) · `stage.rs` (Stufen und `Feature`-Schalter) · `phase.rs` · `supply.rs` · `speaker.rs` · `interference.rs` · `tolerance.rs` · `oversample.rs` · `model.rs` (Gesamtkette, Gegenkopplung, Pegelabgleich) · `circuit.rs` (Schaltungen aus TOML) · `analysis.rs`. Jede Funktion ist ein eigener `Feature`-Schalter, damit sie sich einzeln abschalten lässt.

**`phono-dsp`:** `model.rs` (Gesamtkette, Schalter, Latenz, Bypass) · `cutside.rs` (Limiter, Bass mono, Vertikalbegrenzung, Übersprechen) · `groove.rs` · `cartridge.rs` · `sut.rs` (MC-Übertrager) · `preamp.rs` · `riaa.rs` · `disturb.rs` · `biquad.rs`; Tonabnehmer und Nadeln liegen als TOML-Daten vor.

## Bauen und testen

```bash
cargo build --release
cargo test --release --workspace      # dauert über 100 s, Preset-Tests etwa 50 s
cargo test --release -p phono-dsp cpu -- --ignored --nocapture   # Rechenlast der Platte
scripts/bundle_macos.sh               # dist/TIU Audio Player.app
```

Die Tests prüfen Messwerte gegen erwartete Werte: Frequenzgang gegen Spannungsteiler auf 0,25 dB, Gegenprobe mit komplexer Rechnung auf 0,15 dB, RIAA-Gegenkurve (das Paar kürzt sich auf 10⁻⁹ dB), Abtastverzerrung gegen die Formel (8 %), Klirr gegen die Zielwerte (5 %), Kanaltrennung durch die ganze Strecke, Glattheit der Kennlinien, Stabilität der Gegenkopplung mit Impuls und lauter Musik, Pegel der Störungen, Latenz, Bypass und Bitgleichheit bei ausgeschalteten Funktionen. Format-Tests mit echten Dateien brauchen `ffmpeg`. Stand: 83 Tests in `phono-dsp`, 78 und 80 in `tube-dsp` (Bibliothek und Presets), 97 in der Player-Bibliothek, 28 im Programm, 7 Formattests. Die CI (`.github/workflows/ci.yml`) baut und testet auf macOS, Linux und Windows; beim Setzen eines Tags `v*` baut `release.yml` die Programme für macOS (Apple Silicon), Linux und Windows und hängt sie ans Release (nicht signiert; die Mac-App nur ad hoc).

Rechenaufwand der Platte (Release, alles an, 8×): etwa 11 % eines Kerns, mit Röhrenvorstufe passiv 13 %, in der Gegenkopplung 17 %, mit Transistorstufe 21 %.

## Kommandozeilenwerkzeug

`tube-dsp-cli` rechnet Testsignale durch das Modell und gibt Messwerte aus:

```bash
cargo run --release -p tube-dsp --bin tube-dsp-cli -- list
cargo run --release -p tube-dsp --bin tube-dsp-cli -- harmonics --freq 1000 --level -12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- response --level -40
cargo run --release -p tube-dsp --bin tube-dsp-cli -- alias --freq 15000 --level -6 --drive 12
cargo run --release -p tube-dsp --bin tube-dsp-cli -- step
cargo run --release -p tube-dsp --bin tube-dsp-cli -- channels
```

`--preamp`, `--output`, `--speaker` wählen Bausteine, `--tolerance` und `--seed` die Streuung, `--hum`, `--noise`, `--mains` die Störungen, `--presets ORDNER` lädt eigene Daten.

## Vorgehen je Funktion

Für jede Funktion gilt dasselbe: vorab eine Messung mit Zahl festlegen, die Funktion als Daten statt im Code verankern, Regler und Erklärtext in der Oberfläche, Tests im Muster der bisherigen, Eintrag in die Bauteilstreuung, Zeitmessung gegen die Echtzeitgrenze und ein ABX-Durchlauf zum Hören. Der ausführliche Entwicklungsverlauf mit allen Messwerten steht in [`PLAN.md`](../PLAN.md).

---

# Grenzen

- **Keine Referenzmessungen.** Bauteilwerte sind Schätzungen oder typische Datenblattwerte; nichts wurde gegen ein echtes Gerät gemessen. Presets und Standardpegel sind Annäherungen an Bauarten, keine Nachbildungen bestimmter Geräte.
- **Klang nicht systematisch bewertet.** Das Programm wurde an mehreren Systemen ausgiebig gehört, aber nicht in einer kontrollierten Studie bewertet.
- **Quellen nicht geprüft** (siehe oben): meist nur Abstracts.
- **Vereinfachungen der Röhre:** Die Endstufe ist eine Spannungsquelle mit festem Innenwiderstand. Netzteil nur im Mittel. Alterung und Aufwärmen als Pegelverlauf, nicht als wandernde Klangfarbe. Übertrager ohne Hysterese und ohne Lastabhängigkeit der Höhenresonanz. Rauschen nicht an die Verstärkung gekoppelt. Gegenkopplung: bei Eintakt ab etwa 14 dB im Bass unruhig, keine Schwingsicherung. Lautsprecher: Spannung an der Box, nicht der Schall.
- **Vereinfachungen der Platte:** Die fünf Tonabnehmer sind allgemeine Beispiele ohne gemessene Kennwerte. Abtastverzerrung ist eine Näherung für kleine bis mittlere Verzerrung; Mistracking fehlt. Das Schneiden ist vereinfacht (kein Höhenlimit durch den Schneidstichel, keine Vorabtastung des Masters, keine Rillenabstandsregelung). Die Tonarmresonanz hat eine feste Dämpfung. Kein Fußbodentrittschall, keine Rückkopplung vom Lautsprecher, keine elektrostatische Aufladung, keine anderen Entzerrkurven als RIAA. Die Transistorstufe ohne Temperaturdrift und Frequenzgrenzen der Transistoren. Die Röhrenvorstufe der Platte hat feste Arbeitspunkte (keine Gitterströme, kein Netzbrummen, keine Mikrofonie). Ohne gewählten Übertrager werden MC-Tonabnehmer gerechnet, als säße ein idealer davor.
- **Server und CD:** Der Subsonic-Client ist gegen einen Nachbau im Test und gegen einen Navidrome-Server geprüft, nicht gegen Airsonic oder Gonic. Titel werden vor dem Abspielen ganz geladen (kein Streamen mit Vorspulen). Die CD wurde nur unter macOS mit einem echten Laufwerk geprüft; die Systemaufrufe für Linux und Windows sind übersetzt, aber nicht auf echten Laufwerken gelaufen. Keine Titelnamen aus dem Netz, keine CD-Text-Auswertung.
- **Plattformen:** Die Mac-App ist nur ad hoc signiert (erster Start: Rechtsklick, „Öffnen“). Entwicklersignatur und Notarisierung fehlen.
- **Offen:** Referenzgeräte oder Messkurven zum Vergleichen festlegen; weitere Röhren (6550 fehlt wegen widersprüchlicher Parameterquellen); Hysterese im Übertrager; Ladeimpulse des Gleichrichters; Mistracking.

---

# Quellen

Die Angaben sind so wiedergegeben, wie sie zu den Arbeiten festgehalten wurden; gesehen wurden meist nur Abstracts. Links oder DOI-Nummern werden bewusst nicht genannt.

## Klang der Röhre

| Quelle | Aussage | Bezug im Modell |
|---|---|---|
| Hamm (1973), „Tubes versus Transistors: Is There an Audible Difference?“, *JAES* 21(4) | Bei starker Übersteuerung unterscheidet sich das Oberwellenspektrum klar | Kennlinien der Röhrenstufen, Oberwellenanzeige H2 bis H9 |
| Bussey & Haigler (1981), *ICASSP* | Röhren-Ausgangswiderstand über 5 Ω gegen unter 0,1 Ω; nach Ausgleich des Frequenzgangs waren die Unterschiede subtil | Ausgangswiderstand und Lautsprecherlast als lineares Filter; Lautsprecher-Mix |
| Barbour (1998), „The Cool Sound of Tubes“, *IEEE Spectrum* | Niedrige Ordnung ohne Gegenkopplung, weicheres Clipping, Übertrager | Gegenkopplung 0 bis 24 dB, Ausgangsübertrager mit Sättigung |
| *JAES* 25(3) (1977), „Transistors Can Sound Better Than Tubes“ | Gegenprobe: röhrenähnliches Spektrum mit Transistor erzeugbar | Endstufe „direkt“ (0,1 Ω) als Transistor-Gegenstück; Blindtest |
| Masters & Clark (1987), *Stereo Review* | Doppelblindtest ohne signifikante Unterschiede (Methodik umstritten) | Hörtest (ABX); Lautheitsabgleich |
| Geddes & Lee (2003), *AES 115* | Klirrfaktor und Intermodulation sagen die Bewertung nicht voraus | Die Klirranzeige ist eine Messung, kein Qualitätsurteil |
| Tan, Moore u. a. (2003/2004) | Weiches Clipping stört wenig, hartes stark | Weiche Gitterstrombegrenzung statt harter Tabellenkanten |
| Williams & Brookes (2007), *AES 122* | „Wärme“ hängt mit dem Verhältnis der ersten drei Harmonischen zum Rest zusammen | Oberwellenanzeige |

## Modellierung

- **Koren**, Röhrenmodelle für SPICE: Triodengleichung und Pentodenmodell. Die Parameter stammen aus Table 1 und der Korrekturliste des Autors; die EL34-Zeile steht nur dort. Nicht am Datenblatt geprüft.
- **Pakarinen & Yeh** (2009), *Computer Music Journal*: Überblick über Modellierungsverfahren für Röhrenverstärker.
- **Dempwolf, Holters & Zölzer** (2011), *DAFx*: physikalisches Modell der 12AX7 mit Gitterstrom.
- Ungeprüft, aus dem Gedächtnis (fließen nicht in Zahlen ein): Otala (1970), transiente Intermodulation; Hiraga (1977), „Amplifier Musicality“.

## Platte

| Aussage | Quelle | Bezug im Modell |
|---|---|---|
| Abtastverzerrung durch die Nadelgeometrie, wächst mit Frequenz, Pegel und Richtung Innenrille | Jovanovic 2023 (Tracing Distortion) | Abtastverzerrung, Plattenposition, Nadelform |
| Tonabnehmer klirren, vor allem zweite Oberwelle, im Mittel etwa 1 % | Hi-Fi World (Messungen) | Klirr, Standardwerte |
| Manche Systeme zeigen ungerade Oberwellen oberhalb von etwa 10 cm/s | Stereophile (Decca) | Tonabnehmer „MM, ungerade Oberwellen“ |
| Tonabnehmer als LCR-Netz, Frequenzgang hängt von Last und Kabel ab | Elliott; audioXpress | Resonanz mit Last, Abschluss |
| Beim MC hat die Last praktisch keinen Einfluss auf den Frequenzgang | Stereophile | MC-Typen, Lastregler |
| Schallplatte: etwa 70 dB Dynamik, Kanaltrennung höchstens etwa 30 dB | phys.org | Rillenrauschen, Limiter, Übersprechen |
| Beim Schneiden begrenzen Limiter und Mono-Bass; der senkrechte Schneidwinkel begrenzt den Pegel | Sound on Sound; Frayne und Davis; Bastiaans (10° gleich −3 dB) | Limiter, Bass mono, Vertikalbegrenzung |
| Eine Schleife durch CD-Qualität (16 Bit, 44,1 kHz) war in Blindtests nicht hörbar | Meyer und Moran | Hörtest (Platte und Röhre getrennt prüfbar) |
| RIAA-Entzerrung | keine belastbare Hörstudie gefunden | Bauteiltoleranz als einziger Einfluss |

**Offen:** Ob die Eigenheiten der Platte hörbar sind, sagen diese Quellen nicht; dafür gibt es den Hörtest. Pegel und Verläufe von Rumpeln, Gleichlauf, Knistern, Rauschen und Übersprechen sind Annahmen.

## Was daraus für die Bewertung folgt

- Das Modell ist ein **Werkzeug zum Ausprobieren**, kein Beweis für einen Klangunterschied.
- Der Hörtest sagt, ob man besser als Raten war (einseitiger Binomialtest; 12 von 16 reichen für p unter 5 %).
- Der Lautheitsabgleich ist Pflicht: Sonst entscheidet die Lautstärke.
- Ohne Referenzmessungen an echten Geräten bleibt „klingt richtig“ eine Hörmeinung.
