# Röhren und Schaltungen

Alles hier sind Textdateien (TOML). Neue Röhren und Schaltungen kommen ohne Neukompilieren dazu.

Eigene Dateien legst du in einen Ordner mit diesem Aufbau und startest den Player mit
`TUBE_PRESETS=/Pfad/zum/Ordner` (oder gibst dem Kommandozeilenwerkzeug `--presets ORDNER`):

```
mein-ordner/
  tubes.toml        zusätzliche Röhren
  preamp/*.toml     zusätzliche Vorstufen
  output/*.toml     zusätzliche Endstufen
  speaker/*.toml    zusätzliche Lautsprecher
```

Ein gleicher Name ersetzt das mitgelieferte Preset.

## Röhre (`tubes.toml`)

```toml
[[tube]]
name = "12AX7"
model = "koren_triode"      # Koren-Gleichung für Trioden
mu = 100.0
ex = 1.4
kg1 = 1060.0
kp = 600.0
kvb = 300.0
note = "frei wählbarer Text"
```

Pentoden und Strahltetroden (`model = "koren_pentode"`) haben zusätzlich `kg2`; die
Schirmgitterspannung legt die Endstufe fest, nicht die Röhre:

```toml
[[tube]]
name = "EL34"
model = "koren_pentode"
mu = 11.0
ex = 1.35
kg1 = 650.0
kg2 = 4200.0
kp = 60.0
kvb = 24.0
```

## Schaltung (`preamp/*.toml`, `output/*.toml`)

Ein Steckplatz ist eine Liste von Stufen, die der Reihe nach durchlaufen werden.

```toml
name = "Meine Vorstufe"
description = "kurze Beschreibung"

[[stage]]
type = "common_cathode"     # Kathodenbasisstufe, invertiert
tube = "12AX7"
supply = 250.0              # B+ in Volt
load = 100000.0             # Anodenwiderstand in Ohm
bias = -1.5                 # Gittervorspannung in Volt

[[stage]]
type = "coupling_cap"       # Koppelkondensator, Hochpass
corner_hz = 15.0
```

| `type` | Parameter | Wirkung |
|---|---|---|
| `common_cathode` | `tube`, `supply`, `load`, `bias` | Verstärkerstufe, erzeugt vor allem zweite Oberwellen |
| `cathode_follower` | `tube`, `supply`, `cathode_resistor`, `grid_dc` | Puffer, Verstärkung knapp unter 1, sehr geringe Verzerrung |
| `attenuator` | `db` | Pegelteiler zwischen zwei Stufen |
| `coupling_cap` | `corner_hz` | Hochpass erster Ordnung |
| `transformer` | `low_hz`, `high_hz` | Ausgangsübertrager als Bandpass |
| `single_ended_power` | `tube` (Pentode), `supply`, `load`, `quiescent_ma`, optional `screen`, `grid_limit_v`, `grid_limit_soft` | Eintakt-Endstufe, Übertrager als Last (`load` = Anodenlast in Ohm); der Arbeitspunkt folgt aus dem Ruhestrom |
| `push_pull_power` | wie oben, `load` von Anode zu Anode, `quiescent_ma` je Röhre, optional `imbalance` (Standard 0,02) | Gegentakt-Endstufe; gerade Oberwellen löschen sich aus, `imbalance` ist die Abweichung der zweiten Röhre |
| `speaker` | `re`, `le_mh`, `fs_hz`, `qms`, `zmax` | Lautsprecher-Impedanz als Last; wirkt zusammen mit `output_resistance` der Endstufe (Spannungsteiler) |

Endstufen haben außerdem `output_resistance` (Ohm) im Kopf der Datei. Es gilt zusammen mit dem
Lautsprecher-Preset als Spannungsteiler `Z/(Z+R)`.

Die Gesamtverstärkung im Mittenbereich wird automatisch auf 1 normiert; Modell und
Bypass sind auf gleiche Lautheit abgeglichen.

Hinweis zu Leistungsstufen: Zwischen Vorstufe und Endstufe sitzt der Regler „Endstufe“. Die
Verstärkung der Vorstufe wird dort ausgeglichen: bei Regler 0 dB bekommt die Endstufe pro Volt
am Gitter der ersten Röhre immer 1 V (±1,5 V bei Vollaussteuerung). Ein `attenuator` am Anfang
eines Endstufen-Presets stellt die Empfindlichkeit der Endröhre ein (die EL34-Eintaktstufe
braucht −10 dB, der Gegentakt +12 dB).

Vorstufen haben im Kopf `default_drive_db`: der Eingangspegel, den der Player beim Wählen
der Vorstufe einstellt (so, dass Musik bei −6 dBFS etwa 0,5 % Klirr hat). Die GUI zeigt den Regler relativ dazu: 0 dB ist immer dieser saubere Standard.

Hinweis zu Mehrstufern: Die Eingangsspannung der ersten Stufe beträgt bei Vollaussteuerung
±1,5 V. Ein Pegelteiler (`attenuator`) zwischen zwei Verstärkerstufen sollte die Verstärkung
der ersten Stufe ausgleichen, sonst übersteuert die zweite.

## Kathodenkondensator (`cathode_cap_uf`)

`common_cathode` und `single_ended_power` kennen `cathode_cap_uf` (µF, Standard 0 = Kathode fest).
Der mittlere Anodenstrom fließt durch den Kathodenwiderstand `Rk` (aus Vorspannung und Ruhestrom
berechnet) und wird vom Kondensator mit der Zeitkonstante `Rk·Ck` geglättet. Bei lauter Musik und
unsymmetrischer Begrenzung steigt der mittlere Strom, die Kathode wird positiver, der Arbeitspunkt
wandert und fängt sich nach einigen 10 ms wieder. Kleine Signale bleiben unberührt. Im Player lässt
sich das mit dem Schalter „Dynamik“ aus- und einschalten, im CLI mit `--no-dynamics`;
`tube-dsp-cli step` zeigt die Sprungantwort.

## Netzteil-Sag (`supply_ohm`, `supply_cap_uf`)

Nur bei `single_ended_power`. Der mittlere Strom fließt durch den Innenwiderstand von Gleichrichter
und Drossel; der Ladekondensator glättet ihn mit `supply_ohm · supply_cap_uf`. Die sinkende
Betriebsspannung wird als Pegelfaktor `(U/U0)^1,5` auf den Hub der Stufe genähert. In Klasse A ist der
Strom fast konstant, der Effekt deshalb klein (etwa 0,02 dB); er schaltet mit „Dynamik“.

## Brummen und Rauschen

Sind keine Eigenschaft der Presets, sondern ein Modellparameter (`set_interference`, CLI `--hum`,
`--noise`, `--mains`; im Player zwei Regler). Beides wird als Effektivwert in dBFS am Ausgang der
Schaltung addiert und verschwindet im Bypass. Das Brummen besteht aus der Netzfrequenz und drei
Oberwellen, am stärksten bei 100 beziehungsweise 120 Hz. Das Rauschen ist je zur Hälfte weiß und
rosa. Typische Größenordnung: Brummen und Rauschen eines guten Röhrenverstärkers liegen bei etwa
−80 bis −90 dBFS, einfache Geräte bei −60 bis −70 dBFS.

## Klasse AB und Sag im Gegentakt

`push_pull_power` kennt ebenfalls `supply_ohm` und `supply_cap_uf`. Der Ruhestrom (`quiescent_ma`) legt
fest, wie weit der Klasse-A-Bereich reicht: Bei 35 mA je EL34 bleiben beide Röhren bis etwa −18 dBFS
gemeinsam aktiv, bei 12 mA (Preset „Klasse AB“) nur bei sehr kleinen Pegeln. Mit der Lautstärke
steigt der Gesamtstrom, der Sag senkt die Betriebsspannung, und laute Spitzen werden etwas weicher.
