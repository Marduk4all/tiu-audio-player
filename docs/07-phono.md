# 7  Phono-Strecke (Schallplatte)

Die Phono-Strecke steht **vor** der Röhrenstrecke und bildet nach, was zwischen einem digitalen Master und dem Eingang eines Verstärkers passiert, wenn die Musik über eine Schallplatte läuft. Sie lässt sich getrennt von der Röhre ein- und ausschalten, hat eigene Presets und einen eigenen Reiter. Die Datei gilt als digitaler Master; was die Platte daraus macht, ist das Modell.

Alle Zahlen und Kurven in diesem Kapitel stammen aus dem Quelltext (`phono-dsp`) und den Tests. **Pegel, Verläufe und Kennwerte der Bausteine sind Annahmen**, soweit nicht ausdrücklich eine Quelle genannt ist; Quellen und ihre Grenzen stehen in [Forschung und Quellen](02-forschung.md) (Abschnitt „Platte“).

## 7.1  Signalweg

```
Datei
  → Mastering:  Limiter
  → Schneiden:  RIAA-Vorverzerrung → Bass mono, Vertikalbegrenzung
  → Rille:      Abtastverzerrung (Nadel) → Übersprechen
  → Tonabnehmer: Klirr → Resonanz mit Last
  → Störungen eingespeist: Rumpeln, Rillenrauschen, Knistern   (Gleichlauf wirkt schon am Eingang)
  → MC-Übertrager (nur MC, wählbar)
  → Phonovorstufe: RIAA-Entzerrung
  → Röhrenstrecke
```

Die Verzerrungen sitzen zwischen Vorverzerrung und Entzerrung. Die Entzerrung hebt Tiefes an und senkt Höhen; deshalb trifft die Abtastverzerrung die angehobenen Höhen, und Störungen aus der Rille werden dunkler. Gerechnet wird mit **8-fachem Oversampling** (384 kHz bei 48 kHz): Bei 4× lag der Fehler der bilinearen Transformation bei 20 kHz bei 0,3 dB, bei 8× unter 0,1 dB. Beide Kanäle laufen gemeinsam, weil Bass mono, Vertikalbegrenzung und Übersprechen sie koppeln.

Die Strecke ist um **135 Abtastwerte** (bei 48 kHz, etwa 2,8 ms) verzögert: 48 vom Oversampler und 87 als feste Grundverzögerung für den Gleichlauf. Der Bypass ist um dieselbe Zeit verzögert und blendet in 20 ms über.

## 7.2  Bausteine

### Mastering und Schneiden

| Baustein | Was gerechnet wird | Werte (Annahmen) |
|---|---|---|
| **Limiter** | Spitzenbegrenzer vor dem Schneiden, beide Kanäle gekoppelt, ohne Vorausschau | Schwelle −12 bis 0 dB, Standard −3 dB; Einschwingzeit 0,2 ms, Rückkehr 0,15 s; Spitzen können kurz um wenige Prozent darüber liegen |
| **Schneidkennlinie** | RIAA-Vorverzerrung, exakte Umkehrung der Entzerrung | τ = 3180, 318, 75 µs |
| **Bass mono** | Differenz (L−R) unterhalb der Grenze entfernt: Butterworth-Hochpass vierter Ordnung auf L−R | 60 bis 300 Hz, Standard 150 Hz |
| **Vertikalbegrenzung** | L−R ist die senkrechte Auslenkung der Nadel; ihr Integral wird weich auf einen Höchstwert begrenzt | 30 µm, Leck bei 5 Hz |

Monosignale bleiben von Bass mono, Vertikalbegrenzung und Übersprechen unberührt (getestet: 0,3 dB, beide Kanäle gleich).

### Rille und Nadel

**Abtastverzerrung.** Die Nadel hat einen Radius und folgt der Rille nicht Punkt für Punkt. In zweiter Näherung der Parallelkurve der Rille gilt `u = v + d/dt[r·v²/(2·v_x²)]`, daher `HD2 = r·V·ω/(2·v_x²)`: wächst mit Frequenz und Pegel, fällt mit dem Quadrat der Bahngeschwindigkeit `v_x`. Die Bahngeschwindigkeit liegt außen bei etwa 51 cm/s, innen bei 21 cm/s (33⅓ min⁻¹, Rillenradius 146 bis 60 mm); die **Plattenposition** stellt von Hand ein, wo die Nadel läuft. Pegelzuordnung: 0 dBFS bei 1 kHz = 20 cm/s Spitze, −12 dBFS = 5 cm/s. Zusatz weich auf 30 % der Vollaussteuerung begrenzt; Springen der Nadel (Fehlspuren) ist nicht nachgebildet.

| Nadel | Radius |
|---|---|
| Sphärisch | 18 µm |
| Elliptisch (Standard) | 8 µm |
| Linienkontakt | 4 µm |

### Tonabnehmer

Ersatzschaltbild `H(s) = 1/(1 + R/Rl + s(L/Rl + R·C) + s²·L·C)` mit Spuleninduktivität L, Spulenwiderstand R, Lastwiderstand Rl und Kapazität C (Kabel und Eingang), bei 1 kHz auf 0 dB normiert. Beim MM bildet die Spule mit der Kapazität einen Schwingkreis (Anhebung unter dem Abfall); beim MC liegt die Resonanz weit über dem Hörbereich, die Last wirkt praktisch nur auf den Pegel.

| Typ | Spule | Standardlast | Zweite / dritte Oberwelle | Kanaltrennung 1 kHz / 10 kHz |
|---|---|---|---|---|
| MM, Standard | 500 mH, 1200 Ω | 47 kΩ, 200 pF | 0,7 % / – | 28 / 18 dB |
| MM, hochinduktiv | 700 mH, 1800 Ω | 47 kΩ, 300 pF | 0,7 % / – | 26 / 16 dB |
| MC, niedrige Impedanz | 15 µH, 6 Ω | 100 Ω | 0,4 % / – | 30 / 22 dB |
| MC, mittlere Impedanz | 100 µH, 40 Ω | 1 kΩ | 0,4 % / – | 30 / 22 dB |
| MM, ungerade Oberwellen | wie MM Standard | 47 kΩ, 200 pF | 0,05 % / 1,5 % ab 10 cm/s | 28 / 18 dB |

Die Klirrwerte beziehen sich auf 5 cm/s (zweite Oberwelle) bzw. 20 cm/s (dritte). Mit elliptischer Nadel bei −12 dBFS und 1 kHz ergibt das zusammen etwa 1 % zweite Oberwelle. Der Klirr ist ein gerader Anteil `c₂·v²` (gleichstromfrei durch einen Hochpass bei 10 Hz) und ein ungerader `c₃·v·e(v)²` mit weicher Schwelle.

**Übersprechen.** Je Zielkanal kommt ein Anteil des anderen dazu, bei 1 kHz mit dem Wert der Tabelle, zu hohen Frequenzen größer (zweiter Hochpass bei 6 kHz, der Verlauf ist eine Annahme). Die Normierung hält ein Monosignal auf gleichem Pegel. Die Grafik „Kanaltrennung“ zeigt den berechneten Verlauf je Kanal.

### MC-Übertrager

Nur beim MC, in den Feinheiten wählbar: **Ideal** (Voreinstellung, ohne Nachbildung), **1:10**, **1:20** oder **1:30**. Der Tonabnehmer sieht als Abschluss 47 kΩ/n² (470 Ω, 118 Ω, 52 Ω); der Regler „Lastwiderstand“ ruht dann. Ausgangsspannung des MC (Annahme): 0,3 mV (niedrige) und 0,5 mV (mittlere Impedanz) bei 5 cm/s. Die Vorstufe sieht die hochtransformierte Spannung: Bei der Röhrenvorstufe bringt ein größeres Verhältnis weniger Rauschen und mehr Aussteuerung.

Sekundärseite (für alle Verhältnisse gleich): 200 H, Streuinduktivität 20 mH, Wicklungskapazität 150 pF, 800 Ω; Primärwicklung 1 Ω. Alle Werte sind Annahmen.

| Schalter | Wirkung | Beispiele |
|---|---|---|
| **Bandgrenzen** | unten Hochpass aus Primärinduktivität (200 H/n²) und Widerstand davor; oben Tiefpass zweiter Ordnung aus Spule, Streuinduktivität und Kapazitäten | untere Grenze 0,5 Hz (1:10) bis 4 Hz (1:30, 6 Ω); bei 20 kHz +0,8 dB (6 Ω), bei 40 Ω +0,9 dB (1:10) und −2 dB (1:30) |
| **Kernverzerrung** | Magnetisierungsstrom wächst mit dem Quadrat des Flusses, sein Spannungsabfall ergibt ungerade Oberwellen | dritte Oberwelle bei 20 Hz und −19 dB: 0,02 % (1:10), 1,4 % (1:30); bei 200 Hz unter 0,01 % |

Mit „Abweichung der Entzerrung“ streuen Induktivitäten (10 %), Wicklungskapazität (5 %) und Widerstand (3 %) je Kanal.

### Phonovorstufe

In den Feinheiten wählbar: **Ideal** (Voreinstellung), **Röhre, passive RIAA**, **Röhre, RIAA in der Gegenkopplung** oder **Transistor**.

**Ideal.** RIAA-Entzerrung aus drei R-C-Gliedern (C = 10 nF; R = 318 kΩ, 31,8 kΩ, 7,5 kΩ), bei 1 kHz auf 0 dB normiert. Streuung am Regler „Bauteilstreuung“: Widerstände 1 %, Kondensatoren 3 %. Die Schneidkennlinie ist die exakte Umkehrung der Entzerrung mit Nennwerten. Weil eine solche Umkehrung digital einen Pol bei der halben Rechenrate hat, der nie abklingt (ein Sprung im Signal würde dort eine dauerhafte Schwingung anregen, was beim Wechsel eines Presets während der Wiedergabe die Platte dauerhaft viel zu laut machte), liegen die Wurzeln bei z = −1 in Entzerrung und Schneidkennlinie bei z = −0,999 (Abklingzeit 2,6 ms bei 384 kHz); im Hörbereich ändert das den Frequenzgang um weniger als 0,02 dB. Die Schneidkennlinie ist genau, die Entzerrung nicht; es bleibt eine kleine Abweichung von der Gegenkurve, je Kanal anders.

**Röhre.** Zwei Trioden (ECC83-ähnlich, 250 V, 100 kΩ Anodenwiderstand, −1,5 V). Der Eingang folgt aus der Vollaussteuerung der Rille: 20 cm/s Spitze entsprechen 20 mV (MM, 5 mV bei 5 cm/s). Alle Werte sind Annahmen.

| Bauart | Netzwerk (Normwerte) | Abweichung von RIAA (Nennwerte) | Zweite Oberwelle bei 5 mV, 1 kHz |
|---|---|---|---|
| **Passiv** | zwischen den Stufen: 220 kΩ längs, 30 kΩ + 10 nF und 3,6 nF gegen Masse | bis +0,3 dB (100 bis 400 Hz) | etwa 0,16 % |
| **Gegenkopplung** | vom Ausgang auf die Kathode (2,2 kΩ): 1 MΩ ‖ 3,3 nF in Reihe mit 82 kΩ ‖ 910 pF | −0,7 dB bei 40 Hz, +0,2 dB bei 16 kHz | unter 0,001 % |

Die Abweichung bei der Gegenkopplung entsteht aus der endlichen Verstärkung und daraus, dass ein nicht invertierender Verstärker nicht unter 1 fällt. Die Schleife wird je Abtastwert ohne Verzögerung gelöst.

**Transistor.** Zwei direkt gekoppelte Stufen an 24 V (Ruheströme 100 µA und 1 mA, Kollektorwiderstände 100 kΩ und 10 kΩ, Stromverstärkung 300), Entzerrung vom Ausgang auf den Emitter (390 Ω): 180 kΩ ‖ 18 nF in Reihe mit 15 kΩ ‖ 5 nF. Die Kennlinien sind exponentiell, die Schleife wird je Abtastwert gelöst. Nennwerte: −0,25 dB bei 40 Hz, +0,1 dB bei 16 kHz, zweite Oberwelle bei 5 mV und 1 kHz etwa 0,002 %. Der Ausgang begrenzt bei etwa dem Zehnfachen der Vollaussteuerung (nach oben durch Sperren, nach unten durch Sättigung), bei der Röhre an 250 V liegt die Grenze viel höher.

Drei Schalter, bei Röhren- und Transistorvorstufe:

- **Eingangskapazität der Vorstufe:** zusätzlich zur Lastkapazität (Röhre passiv etwa 105 pF, in der Gegenkopplung etwa 50 pF, Transistor 20 pF). Beim MM sinkt die Höhenresonanz.
- **Rauschen der Vorstufe:** 1,5 µV (Röhre) bzw. 0,8 µV (Transistor) effektiv am Eingang (20 kHz Bandbreite), vor der Entzerrung.
- **Verzerrung der Vorstufe:** die gekrümmten Kennlinien und beim Transistor die Aussteuerungsgrenze; aus verstärken die Stufen gerade.

Der Schalter **Abweichung der Entzerrung** gilt auch hier: Dann streuen Widerstände (1 %), Kondensatoren (3 %), Verstärkungsfaktor (4 %) und Steilheit (8 %) beider Röhren je Kanal, beim Transistor Stromverstärkung (24 %) und Ruheströme (8 %).

### Tonarm

Die effektive Masse von Arm und Tonabnehmer federt auf der Nadelaufhängung: `f₀ = 1000 / (2π·√(M·C))` mit M in g und C in µm/mN (18 g und 15 µm/mN ergeben etwa 9,7 Hz). Der Tonabnehmer gibt die Bewegung der Nadel gegen den Arm ab, das ist ein Hochpass zweiter Ordnung `s²/(s² + s·ω₀/Q + ω₀²)` mit Q = 2,5 (Annahme). Er wirkt auf alles, was die Nadel abtastet, also auf Musik und Störungen, vor der Entzerrung. Regler: effektive Masse und Nachgiebigkeit, je 5 bis 35. Mit der Bauteilstreuung streuen Masse (5 %) und Nachgiebigkeit (15 %). Bei 20 Hz hebt die Voreinstellung um etwa 2 dB an; wichtiger ist, was unter 20 Hz in die Röhrenstrecke läuft und dort den Ausgangsübertrager belastet.

### Störungen

Alle fünf sind anfangs **an** und einzeln schaltbar. Plattenschlag, Rumpeln, Rauschen und Knistern werden hinter dem Tonabnehmer und **vor** der Entzerrung eingespeist, wie sie in der Rille entstehen.

| Störung | Modell | Pegel (Annahmen) |
|---|---|---|
| **Plattenschlag** | Geschwindigkeit der Welle: Grundwelle 0,556 Hz (eine Umdrehung) und Oberwellen bis 9 Hz mit Höhe 1/k², Stärke und Phase aus dem Startwert; gegenphasig (senkrecht), zu 20 % gleichphasig | Höhe der Grundwelle 0 bis 2 mm, Standard 0,5 mm |
| **Rumpeln** | weißes Rauschen durch Bandpass 6 bis 40 Hz; 30 % der Leistung in beiden Kanälen gleich | −80 bis −30 dB, Standard −60 dB (vor der Entzerrung); am Ausgang −41 dB |
| **Gleichlauf** | zeitveränderliche Verzögerung beider Kanäle, kubisch interpoliert: Wow mit der Drehfrequenz 0,556 Hz plus 30 % doppelte Frequenz (Exzentrizität), Flutter als Rauschen um 8 Hz mit 35 % der Wow-Größe | 0 bis 0,3 % größte Geschwindigkeitsabweichung, Standard 0,1 %; der Betrag läuft in 40 ms weich auf den Wert |
| **Knistern** | zufällige Einzelimpulse (Poisson), Pegel gleichverteilt in dB über 30 dB, links, rechts oder zu 40 % in beiden | 0 bis 40 je Sekunde, Standard 4; größter Impuls −20 dBFS vor der Entzerrung |
| **Rillenrauschen** | weißes Rauschen, 30 % gleich in beiden Kanälen | −80 bis −40 dB, Standard −62 dB (vor der Entzerrung); am Ausgang −65,6 dB |

Die Zufallsfolgen hängen am Startwert der Streuung („Würfeln“ ändert sie). Rumpeln und Rauschen streuen je Kanal (20 % und 10 %).

## 7.3  Bauteilstreuung

Der Regler „Bauteilstreuung“ gilt für beide Strecken. Auf der Platte streuen: RIAA-Widerstände (1 %) und -Kondensatoren (3 %), Spuleninduktivität (5 %), Spulenwiderstand (3 %) und Kabelkapazität (5 %), Nadelradius (8 %), Klirr (15 %), Übersprechen (20 %), Rumpeln (20 %) und Rauschen (10 %); alles Annahmen. Die Reihenfolge der Zufallszahlen je Kanal ist fest, damit sich bei einem Schalter nichts anderes verschiebt.

## 7.4  Bedienung

- **Oben:** „Vinyl Stage: an/aus“ links von „Tube Stage“, daneben **Bypass** (beide aus, noch einmal drücken stellt den Zustand von vorher wieder her). Zweite Zeile: Öffnen-Knöpfe links, **Gesamt-Preset** (Platte und Röhre zusammen) rechts.
- **Seitenfeld:** Der Umschalter „Platte | Röhre“ wählt die Strecke; darunter die Reiter. In **Klang** (Platte) stehen nur Tonabnehmer und Nadelform, darunter das Platten-Preset. In **Feinheiten** stehen alle Eigenheiten in Signalreihenfolge, jede mit Schalter und, wo es einen Wert gibt, dem Regler darunter: Limiter-Schwelle, Bass-mono-Grenze, Plattenposition, Abschluss (Last), Pegel der Störungen.
- **Grafikleiste:** folgt der gewählten Strecke: Frequenzgang beider Kanäle, Abtastverzerrung über der Plattenposition und Kanaltrennung.
- **Hörtest:** vergleicht Platte, Röhre oder beide (siehe [Bedienung](03-bedienung.md)).

## 7.5  Tests

83 Tests in `phono-dsp` (plus Tests in `player`): RIAA-Gegenkurve exakt (Paar kürzt sich auf 10⁻⁹ dB), Frequenzgänge gegen die analytische Kurve (0,1 bis 0,15 dB), Abtastverzerrung gegen die Formel (8 %), Klirr gegen die Zielwerte (5 %), Kanaltrennung durch die ganze Strecke bei 1 und 8 kHz für alle Tonabnehmer, Limiter-Schwelle, Bass mono (über 30 dB bei 50 Hz gegenphasig), Vertikalbegrenzung, Mono-Durchgang, Pegel der Störungen (Rumpeln auf 1,5 dB, Rauschen auf 0,5 dB), Knisterdichte, Gleichlaufweg und Sprungfreiheit, Latenz und Bypass. Rechenaufwand (Release, alles an, 8×): etwa 11 % eines Kerns, mit Röhrenvorstufe passiv 13 %, in der Gegenkopplung 17 %, mit Transistorstufe 21 % (von Hand: `cargo test --release -p phono-dsp cpu -- --ignored --nocapture`).

## 7.6  Grenzen

- Keine gemessenen Kennwerte echter Tonabnehmer; die fünf Typen sind allgemeine Beispiele.
- Die Abtastverzerrung ist eine Näherung für kleine bis mittlere Verzerrung; Mistracking (Springen) fehlt.
- Das Schneiden ist vereinfacht: kein Höhenlimit durch das Schneidstichel-Verhalten, keine Vorabtastung des Masters, keine Rillenabstandsregelung („Advance“ und variable Rillenbreite).
- Die Tonarmresonanz hat eine feste Dämpfung und ist für beide Bewegungsrichtungen gleich. Kein Fußbodentrittschall, keine Rückkopplung vom Lautsprecher, kein Verzug oder Exzentrizität über Gleichlauf hinaus, keine elektrostatische Aufladung, keine Entzerrung nach anderen Kurven als RIAA.
- Die Transistorstufe ist vereinfacht: keine Temperaturdrift, keine Frequenzgrenzen der Transistoren, kein Stromrauschen, keine endliche Stufenrückwirkung.
- Die Röhrenvorstufe hat feste Arbeitspunkte: keine Gitterströme, kein Netzbrummen, keine Mikrofonie, kein eigenes Netzteil. Ohne gewählten Übertrager werden MC-Tonabnehmer gerechnet, als säße ein idealer davor.
- Der MC-Übertrager hat kein Eigenrauschen, keine Hysterese und keine Restmagnetisierung.
- Der Gleichlauf wirkt auf das Signal vor der Röhre wie jede andere Verzögerung; die Strecke ist nicht auf die Tonhöhe der Musik abgestimmt.

## 7.7  Lautheitsabgleich

Wie beim Röhrenmodell gleicht die Platte ihre Lautheit an den Bypass an, damit sich „Platte an“ und „aus“ bei gleicher Lautstärke vergleichen lassen. Der Abgleich ist ein fester Gain, der bei jeder Änderung neu berechnet wird (Tonabnehmer, Last, Streuung, Schalter) und weich nachläuft. Er bestimmt den Effektivwert von Musik aus dem Frequenzgang der ganzen Strecke, mit gleicher Energie je Oktave zwischen 60 Hz und 10 kHz. Eine Höhenresonanz hebt die Lautheit also etwas, und der Gain senkt sie wieder. Dazu kommt eine langsame Nachführung (Zeitkonstante etwa 4 s, höchstens ±3 dB): Sie gleicht Verluste aus, die vom Programm abhängen, vor allem das Abschwächen breiter Bässe durch Bassmono und das Übersprechen. Gemessen an echter Musik betrug dieser Verlust bis zu 0,9 dB; mit der Nachführung bleibt er unter 0,2 dB. Bei sehr leiser Musik (unter etwa −45 dBFS effektiv) ruht sie, sonst würde das Rillenrauschen mitgemessen. Nicht berücksichtigt sind Verzerrung, Rauschen, Rumpeln und Knistern sowie der Mastering-Limiter; bei −20 dBFS ist ihr Einfluss klein. Ein Test misst alle vier Kombinationen von Platte und Röhre (an/aus) mit Musik gleicher Oktavenenergie: Die Abweichung liegt unter 0,1 dB.
