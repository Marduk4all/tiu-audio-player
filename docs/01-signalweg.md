# 1  Der simulierte Signalweg

Dieses Kapitel beschreibt die **Röhrenstrecke**, von der Datei bis zum Ausgang. Wenn die Platte an ist, läuft das Signal vorher durch die Plattenstrecke (Kapitel 7) und kommt dann hier an. Jede Funktion lässt sich im Reiter „Feinheiten“ einzeln abschalten (Reihenfolge dort wie hier, von oben nach unten).

## 1.1  Überblick

```mermaid
flowchart TD
    A[Audiodatei dekodiert, 48 kHz Stereo] --> B[Eingangspegel Vorstufe]
    B --> C[Oversampling 4x oder 8x]
    C --> D[Vorstufe: Eingangsnetzwerk, Triode, Kathodenkondensator, Koppelkondensator]
    D --> E[Pegelsteller Endstufe]
    E --> F[Phasenumkehrstufe nur Gegentakt]
    F --> G[Endröhren Eintakt oder Gegentakt]
    G --> H[Ausgangsübertrager: Kernsättigung, Höhenresonanz]
    H -->|Gegenkopplung, Presence| E
    N[Netzteil: Gleichrichter, Siebkette, Sag, Brummen] -.-> G
    H --> K[Kabel, Weiche, Lautsprecher]
    K --> M[Lautsprecher-Mix, Lautheitsabgleich]
    M --> S[Störungen: Brummen, Rauschen]
    S --> T[Downsampling auf 48 kHz]
    T --> U[Ausgangsreserve, True-Peak-Limiter]
```

Beide Kanäle werden getrennt gerechnet. Jeder Kanal bekommt eigene, leicht abweichende Bauteilwerte (siehe 1.12).

**Rechenrate:** Die Röhrenstufen laufen mit dem 4- oder 8-Fachen der Abtastrate (192 kHz bei 48 kHz Wiedergabe, mit der Option 384 kHz), damit die durch die Kennlinien entstehenden Oberwellen nicht an der Nyquistfrequenz zurückfalten (Aliasing).

## 1.2  Oversampling

`Oversampler::with_factor(4|8)`: Kaiser-FIR (β = 8) mit 49·Faktor Koeffizienten. Die Gesamtverzögerung bleibt bei beiden Faktoren **48 Abtastwerte** der Grundrate, damit der Bypass (Vergleich „Röhrenklang aus“) zeitgleich bleibt.

Gemessen (Gegentakt Klasse AB, Regalbox), Unterschied zwischen 4× und 8× ohne den Grundton: 15 kHz bei Aussteuerung 0,1: −98 dBc, bei 0,95: −86 dBc; 5 kHz bei 0,95: −49 dBc; 1 kHz bei 0,95: −59 dBc. Der Unterschied liegt vor allem in den Oberwellen und wächst mit f². Als Ursache wurde die Frequenzverzerrung der bilinearen Transformation bei 192 kHz identifiziert, nicht Aliasing allein (unabhängig vom Kaiser-Parameter β, getestet mit 8 und 11). 8× braucht etwa doppelte Rechenzeit (4 s Musik: 0,63 s gegen 1,23 s). Standard bleibt 4×.

## 1.3  Vorstufe

### Triode

Die Trioden folgen der **Koren-Gleichung** (Koren, SPICE-Modelle für Röhren):

$$E_1=\frac{U_a}{k_p}\ln\left(1+e^{k_p\left(\frac{1}{\mu}+\frac{U_g}{\sqrt{k_{vb}+U_a^2}}\right)}\right),\qquad I_a=\frac{E_1^{x}}{k_{g1}}\left(1+\mathrm{sgn}(E_1)\right)$$

Katalog (`tube-dsp/presets/tubes.toml`): 12AX7, 12AU7, 12AT7 (Trioden), EL34 und 6L6GC (Pentoden, ebenfalls nach Koren). Die Parameter stammen aus Korens Tabelle und der zugehörigen Korrekturliste; die EL34-Zeile steht nur dort. Sie sind nicht am Datenblatt geprüft. Die 6550 fehlt, weil sich die Quellen widersprechen.

Die **Arbeitsgerade** wird vorab gelöst und als Kennlinientabelle abgelegt, damit zur Laufzeit nur nachgeschlagen wird. Wandernder Arbeitspunkt und Sag verschieben den Zugriff (Tabelle mit zweiter Dimension). Der Tabellenbereich reicht automatisch bis zum Sperrpunkt der Röhre. Eine weiche **Gitterstrom-Begrenzung** (`grid_limit_v`, `grid_limit_soft`) verhindert harte Kanten; ein Glattheitstest über alle Vorstufen und Aussteuerungen sichert das ab (Lehre aus einem Hörtest: harte Tabellenkanten klangen nach Störungen statt Sättigung).

### Vorstufen im Katalog

ECC83 eine Stufe (Standardpegel −22 dB), ECC83 zwei Stufen (−6 dB), ECC81 (−15 dB), ECC82 (−6 dB) und ECC83-Kathodenfolger (0 dB). Die Standardpegel sind so gewählt, dass jede Vorstufe bei einer Spitze von −6 dBFS etwa 0,5 % Klirr erzeugt, also vergleichbar anfängt zu sättigen.

### Eingangsnetzwerk und Millerkapazität

Quellwiderstand gegen Röhren- und Millerkapazität bilden einen Tiefpass erster Ordnung (bilinear) vor jeder Stufe. Die wirksame Kapazität folgt aus der Kleinsignalverstärkung A:

- invertierende Stufe: C = C<sub>gk</sub> + C<sub>ga</sub>·(1 − A)
- Kathodenfolger: C = C<sub>ga</sub> + C<sub>gk</sub>·(1 − A)

Werte (aus dem Gedächtnis nach Datenblättern, nicht dagegen geprüft): 12AX7 1,6/1,7 pF, 12AU7 1,6/1,5, 12AT7 2,2/1,5, EL34 15/1,1. Quellwiderstand der ersten Stufe 10 kΩ (einstellbar, Feinheiten Abschnitt 1), der zweiten ECC83-Stufe 40 kΩ. Ein sehr hoher Quellwiderstand (hunderte kΩ) lässt die Höhen hörbar abfallen, am stärksten bei der ECC83.

### Kathodenkondensator (Dynamik)

`cathode_cap_uf` (25 µF in den Vorstufen-, 100 µF in den Endstufen-Presets, Toleranz 20 %): Der Arbeitspunkt wandert mit dem mittleren Anodenstrom, Zeitkonstante R<sub>k</sub>·C<sub>k</sub>. Gemessen bei starker Aussteuerung: Der Pegel driftet nach einem Sprung etwa 80 ms und liegt eingeschwungen etwa 1,1 dB tiefer als ohne Dynamik; bei kleinen Signalen keine Änderung.

### Koppelkondensator

Hochpass bei 15 Hz nach jeder Vorstufe. Vor den Endröhren steht keiner; dort wirkt der letzte der Vorstufe.

### Heizungsbrummen und Mikrofonie

- **Heizungsbrummen** (nur erste Stufe): Netzfrequenz selbst (50 oder 60 Hz), Spitze am Gitter ECC83 60 µV, ECC81 50 µV, ECC82 40 µV; Stärke und Phase streuen mit der Bauteilstreuung. Gemessen ECC83 zwei Stufen ohne Signal: −100,6 dBFS rms.
- **Mikrofonie**: Der Ausgang läuft durch einen Bandpass der Güte 25 bei etwa 600 Hz (Resonanz streut 10 % je Röhre) und kommt als kleine Spannung auf das Gitter der Eingangsröhre zurück (Stärke 0,5·s², höchstens 0,6). Die Schleifenverstärkung bleibt am Resonanzpunkt unter 1, die Schleife kann nicht aufschaukeln. Gemessen: Nach einem 100-ms-Burst bei 600 Hz klingt es mit 7,6·10⁻⁵ (aus), 9,6·10⁻⁴ (Stärke 30 %) und 7,7·10⁻³ (100 %) nach.

## 1.4  Phasenumkehrstufe (nur Gegentakt)

Die Umkehrstufe wird statisch aus Röhre und Widerständen gelöst (Koren-Triode, Gitterstrombegrenzung am Eingang) und in die Kennlinientabelle der Endstufe eingerechnet. Das ergibt die Gitterspannungen beider Endröhren statt der idealen Ansteuerung (x, −x). Zwei Schaltungen:

- **Kathodyn** (`split_load`): Anoden- und Kathodenwiderstand führen denselben Strom.
- **Differenzstufe** (`long_tailed`): zwei Trioden mit Schwanzwiderstand, optional gegen negative Spannung.

Normiert auf Kleinsignalverstärkung 1; die Umkehrstufe übersteuert aber früher und bringt eigene Verzerrung und Unsymmetrie. Gemessen bei 1 kHz, Differenzstufe: H2 −70 dBc bei −30 dBFS, −52 dBc bei −12 dBFS (ohne Phasenumkehr −62 dBc). Die Unsymmetrie kommt vor allem vom endlichen Schwanzwiderstand. Bei Bauteilstreuung 100 % steigt die zweite Oberwelle in mindestens 3 von 4 Zufallsreihen.

## 1.5  Endröhren

Pentoden nach Koren, als **Eintakt** (`single_ended_power`) oder **Gegentakt** (`push_pull_power`). Der Übertrager wirkt als Wechselstromlastgerade durch den Ruhepunkt, der Arbeitspunkt wird aus dem Ruhestrom berechnet.

| Endstufe | Ruhestrom | Last |
|---|---|---|
| EL34 Eintakt, Übertrager | 60 mA bei 350 V | 3,5 kΩ |
| EL34 Gegentakt, Übertrager | 35 mA je Röhre | 8 kΩ Anode–Anode, zweite Röhre 2 % abweichend |
| EL34 Gegentakt, Klasse AB | 12 mA je Röhre | wie oben |
| EL34 Gegentakt, ideales Paar | – | ohne Phasenumkehr, ideale Ansteuerung |
| Übertrager klein/vollbandig, direkt | – | Vorstufen-Ausgänge ohne Leistungsröhre |

Gegentakt löscht die geraden Oberwellen weitgehend aus, Eintakt nicht. „Gerade Oberwellen = warm“ ist zu einfach; deshalb gibt es Eintakt und Gegentakt als getrennte Endstufen.

## 1.6  Ausgangsübertrager

- **Untere Seite:** Hochpass 2. Ordnung als Zustandsvariablenfilter. Der Magnetisierungszweig (Bandpassanteil, proportional zum Kernfluss) sättigt kubisch. Ohne Sättigung gleicht er dem Butterworth-Hochpass (Test bis 0,05 dB). Parameter: `sat_hz` (unter dieser Frequenz sättigt der Kern bei `swing_v`), `swing_v` (Bemessungsspitzenspannung), `dc_bias` (Vormagnetisierung beim Eintakt, erzeugt gerade Oberwellen).
- **Obere Seite:** `high_q`, die Güte der Resonanz aus Streuinduktivität und Wicklungskapazität (0 = glatter Abfall).

Eintakt: 40 Hz bei 200 V, `dc_bias` 0,25, Güte 0,9. Gegentakt: 22 Hz bei 300 V, Güte 0,8. Gemessen: Der Kern verzerrt tiefe Töne viel stärker als hohe (200 V: 50 Hz 5,4 %, 400 Hz 0,16 %). Eintakt-Kette 40 Hz: H2 −34 dBc ohne Kern, −26 dBc mit Kern und Vormagnetisierung. Beim Normalpegel bleibt die Sättigung klein; sie zeigt sich erst bei großen Endstufenpegeln und tiefen Tönen.

Nicht modelliert: Hysterese, Sättigung der Bandbreite im Hochton, Abhängigkeit der Höhenresonanz von der Lastimpedanz.

## 1.7  Gegenkopplung und Presence

Die Schleife umschließt die ganze Endstufe (Pegelsteller, Phasenumkehr, Endröhren, Übertrager) und wird **je Abtastwert ohne Verzögerung** gelöst. Der Endstufeneingang e folgt aus

$$e+\beta\,A(e)=(1+T)\,x$$

mit Newton-Iteration über `Stage::peek` (Ausgang für einen Eingang, ohne den Zustand zu ändern). 20·log₁₀(1 + T) ist der Wert in dB; der Pegel bleibt gleich. Ein erster Versuch mit einem Takt Verzögerung war ab etwa 10 dB instabil: Bei 192 kHz kostet die Verzögerung bei 40 kHz schon 75° Phase. Die verzögerungsfreie Lösung bleibt bis 20 dB stabil.

Gemessen (Regalbox, Endstufe +12 dB, 1 kHz): Klirr sinkt etwa um den Faktor 1 + T (PP bei −18 dBFS: 0,345 % → 0,108 % bei 10 dB → 0,034 % bei 20 dB). Der Welligkeitsbereich des Frequenzgangs durch die Boxenimpedanz fällt von 5,5 dB auf 0,7 dB bei 20 dB. Voreinstellungen: Gegentakt „Übertrager“ 6 dB, Klasse AB 10 dB, Eintakt 3 dB.

**Presence:** Ein RC-Glied im Rückkopplungszweig schwächt die Gegenkopplung oberhalb von 4 kHz bis auf 20 %. Der Rückführzweig ist F(x) = (1 − p)·x + p·TP(x) mit p = 0,8·Presence. Gemessen (EL34 Gegentakt, 12 dB, Presence 100 % gegen 0): +1,4 / +4,9 / +7,3 dB bei 3 / 8 / 15 kHz, Bass −0,2 dB. Presence 0 ist bitgleich zu vorher.

**Grenzen:** Bei Eintakt wird die Schleife ab etwa 14 dB im Bass unruhig (bei 20 dB schwingt der Bass nach, der Impuls klingt über 1 s nach). Es gibt keinen Kompensationskondensator und keine Sicherung gegen Schwingen. Geklippte Spitzen bleiben (PP bei 0 dBFS: 22 % Klirr), die Rückführung hilft dort nicht mehr.

## 1.8  Netzteil

Gebaut aus Bauteilen (`supply.rs`): Gleichrichter (Röhre mit Abfall ∝ I^(2/3) nach dem Raumladungsgesetz, oder Diode mit fast festem Abfall), Wicklungswiderstand, Ladekondensator C1, Siebglied (Drossel mit Gleichstromwiderstand oder Siebwiderstand) und C2. Das gemittelte Netzteil wird als Differentialgleichungssystem (V1, V2, Drosselstrom) alle 16 Abtastwerte mit dem Mittelstrom weitergerechnet. Dadurch hat der Spannungseinbruch (Sag) zwei Zeitkonstanten, und eine Röhre bricht anders ein als eine Diode. Gemessen nach 0,9 s Lastsprung bei Klasse AB: 0,62 dB mit Röhrengleichrichter, 0,14 dB mit Diode.

**Gemeinsames Netzteil:** Ein lauter Kanal zieht den anderen herunter (Klasse AB, 100 Hz links bei −3 dBFS: rechtes 1-kHz-Signal 0,14 dB leiser). Bei gleicher Belastung beider Kanäle ändert sich nichts (innerhalb 0,01 dB).

**Brummen aus dem Netzteil:** Der Ladekondensator lässt einen Sägezahn mit der Spitze-Spitze-Höhe I/(2·f<sub>netz</sub>·C1) stehen, das Siebglied dämpft ihn bei der doppelten Netzfrequenz mit 1/|1 − ω²·L·C2 + jωR·C2|. Gemessen ohne Signal: Eintakt −83 dBFS (Spitze bei 100 Hz), Klasse AB −100 dBFS (Gegentakt hebt das Gleichtaktbrummen auf).

Nicht modelliert: einzelne Ladeimpulse des Gleichrichters (nur Mittelwert), Einschaltverhalten, Netzspannungsschwankungen.

## 1.9  Kabel, Frequenzweiche, Lautsprecher

Die Last am Verstärker ist ein **Netzwerk** aus Kabel (Schleifenwiderstand, Schleifeninduktivität, Kapazität zwischen den Leitern), optionaler Zweiwege-Weiche und Treiber (Resonanzkreis plus Schwingspule). `speaker.rs` rechnet daraus die rationale Übertragungsfunktion, findet Nullstellen und Pole (Durand–Kerner), bildet sie bilinear ab und baut eine Kette aus Biquads. Die Röhrenendstufe wird als Spannungsquelle mit festem Innenwiderstand behandelt (3 Ω vollbandig, 5 Ω klein, 0,1 Ω direkt; mit Gegenkopplung wirksam niedriger). Das Filter folgt dem Spannungsteiler Z/(Z + R<sub>out</sub>) und ist bei 1 kHz auf 0 dB normiert, damit die Lautheit gleich bleibt.

Die Gegenprobe mit unabhängiger komplexer Rechnung stimmt im Test auf 0,15 dB (8 Frequenzen 20 Hz bis 20 kHz, drei Kabel, drei Ausgangswiderstände).

Lautsprecher: ideal, Regalbox 8 Ω, Breitbänder 8 Ω, Standbox 4 Ω, Zweiwege-Standbox 4 Ω (Impedanz 27,9 / 5,9 / 11,5 / 4,1 / 6,3 Ω bei 40 / 150 / 1000 / 2500 / 20000 Hz). Kabel: ideal, 2,5 mm² 3 m, Klingeldraht 5 m, dünn 10 m, schlecht/oxidiert 8 m.

Messung (Zweiwege-Box, Pegel gegenüber 1 kHz in dB bei 40/100/400/2500/8000/20000 Hz, Ausgangswiderstand 2 Ω): ideal +0,79 −0,73 −0,96 −1,46 −1,86 −0,34; schlechtes Kabel +1,70 −1,50 −1,87 −2,96 −3,84 −2,77. Ein schlechtes Kabel ist am Hochton messbar.

Der **Lautsprecher-Mix** (Reiter Klang) blendet zwischen dem Signal vor (0 %) und nach (100 %) den Lautsprecherstufen. So hört man, was der Lautsprecher beiträgt. Nicht modelliert: Schallabstrahlung, Laufzeit und Phase zwischen den Wegen, Erwärmung, Bi-Amping, Hauteffekt.

## 1.10  Störungen

Additiv am Ausgang der Schaltung, nur im Röhrenanteil (mit Bypass weg). **Brummen**: Netzfrequenz plus Oberwellen, zweite Oberwelle dominiert, beide Kanäle nahezu gleich. **Rauschen**: je zur Hälfte weiß und rosa, Kanäle unabhängig. Pegel als Effektivwert in dBFS (Standard −80). Vereinfachung: Der Pegel ist absolut und nicht an die Röhrenstufen gekoppelt.

## 1.11  Zeitverhalten der Röhren

- **Alterung** (Regler „Alter“): Jede Röhre altert verschieden schnell (Gewicht 0,6 bis 1,4 aus der Zufallsreihe). Bei Alter 100 % sinkt der Verstärkungsfaktor μ um 5 %, die Steilheit und der Ruhestrom der Endröhren um 30 % (jeweils mal Gewicht); das Rauschen steigt um bis zu 6 dB. Messung (ECC83 zwei Stufen, Klasse AB, −30 dBFS): neu −29,99 dB, Alter 100 % −32,6 dB.
- **Aufwärmphase** (Standard aus): Pegel steigt mit 1 − e^(−t/8 s) (95 % nach etwa 24 s), Verstärkung ∝ Aufwärmgrad^1,5. Vereinfachung: Pegelverlauf, keine wandernde Klangfarbe.

## 1.12  Bauteilstreuung

Alle Toleranzen hängen am Regler „Bauteilstreuung“ (0 bis 100 %). Bei 100 % gilt (1 σ, bei ±2 σ begrenzt): Röhren-Verstärkungsfaktor 4 %, Steilheit 8 %, Betriebsspannung und Widerstände 2,5 %, Gittervorspannung 5 %, Koppelkondensator-Eckfrequenz 10 %, Übertrager-Eckfrequenzen 8 %, Ausgangswiderstand 5 %, Lautsprecher: Widerstand 3 %, Resonanz 4 %, Güte 8 %, Induktivität 5 %, Weichenteile 3 bis 10 %; Netzteil: Abfall 15 %, Wicklung 10 %, C1 und C2 20 %. Die Werte sind reproduzierbar über den Startwert („Würfeln“ zieht einen neuen). Bei Streuung 0 sind beide Kanäle bitgleich.

## 1.13  Lautheitsabgleich und Bypass

Röhrenmodell und Bypass werden auf gleiche Lautheit abgeglichen (Abgleich bei −20 dBFS über die ganze Kette). Sonst gewinnt im Vergleich fast immer das Lautere. Der Bypass läuft mit Überblendung und Verzögerungsausgleich (48 Abtastwerte) und ist deshalb ohne Knacken umschaltbar. Die Plattenstrecke hat einen eigenen Lautheitsabgleich ([Kapitel 7](07-phono.md)).

## 1.14  Ausgangsreserve und Limiter (True Peak)

Hinter beiden Strecken sitzt als letzte Stufe ein True-Peak-Limiter, damit nichts digital übersteuert, auch nicht durch ein falsch gewähltes Preset. Er stammt aus dem TIU Audio Leveler: Die Spitzen zwischen den Abtastwerten werden mit 8-facher Interpolation erkannt, der Gain sinkt mit 5 ms Vorausschau schon vor der Spitze, die Freigabe dauert 100 ms. Die Grenze liegt bei −0,5 dBTP; bei normalen Pegeln greift er nicht ein. Die Stufe verzögert den Ton um etwa 5 ms (auch ausgeschaltet, damit sich beim Umschalten nichts verschiebt). Davor liegt eine feste Ausgangsreserve (Feinheiten, „Ausgang“, Grundeinstellung −5 dB, einstellbar von −12 bis 0 dB). Sie wirkt gleich auf Platte, Röhre und Bypass, sodass ein A/B-Vergleich bei gleicher Lautstärke bleibt und der Limiter im Normalfall nie eingreifen muss. Die Lampe ist unsichtbar, solange der Limiter nicht arbeitet. Greift er um mindestens 0,1 dB ein, erscheint oben neben der CPU-Anzeige die Lampe „LIMIT“ rot (1,5 s Haltezeit, mit der größten Absenkung in dB). Ausschalten lässt er sich in den Feinheiten unter „Ausgang“, etwa um das ungebremste Signal zu messen.
