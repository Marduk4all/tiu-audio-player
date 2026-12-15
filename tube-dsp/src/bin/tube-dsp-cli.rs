//! Rechnet Testsignale durch das Röhrenmodell und gibt Messwerte aus.
//!
//! ```text
//! tube-dsp-cli list
//! tube-dsp-cli harmonics [--freq 1000] [--level -12] [--drive 0] [--rate 48000]
//! tube-dsp-cli response  [--level -40] [--drive 0] [--rate 48000]
//! tube-dsp-cli alias     [--freq 15000] [--level -6] [--drive 12] [--rate 48000]
//! tube-dsp-cli compare   --in test.f32 --ref referenz.f32   (zeitlich ausgerichtet, Fehler in dB)
//! tube-dsp-cli process   --in roh.f32 --out roh.f32 [--drive 0] [--rate 48000]   (Stereo, f32 little endian)
//! ```
//! `--level` ist der Spitzenpegel in dBFS, `--drive` die Aussteuerung in dB.
//! Mit `--preamp NAME` und `--output NAME` wählst du Vorstufe und Endstufe (siehe `list`),
//! mit `--presets ORDNER` lädst du eigene Röhren und Schaltungen dazu.

use std::f64::consts::PI;

use tube_dsp::analysis::{amplitude_spectrum, block_amplitudes, coherent_frequency, db, harmonics_dbc};
use tube_dsp::{Catalog, Slot, TableCache, TubeModel};

const N: usize = 65536;
const WARMUP: usize = 24000;

struct Opts {
    freq: f64,
    level: f64,
    drive: f64,
    rate: f64,
    preamp: Option<String>,
    speaker: Option<String>,
    tolerance: f64,
    seed: u64,
    stage_drive: f64,
    output: Option<String>,
    presets: Option<String>,
    input: Option<String>,
    output_file: Option<String>,
    reference: Option<String>,
    dynamics: bool,
    hum: Option<f64>,
    noise: Option<f64>,
    mains: f64,
}

impl Opts {
    fn catalog(&self) -> Result<Catalog, String> {
        let mut catalog = Catalog::builtin();
        if let Some(dir) = &self.presets {
            catalog.add_dir(std::path::Path::new(dir))?;
        }
        Ok(catalog)
    }

    /// Baut das gewählte Modell (ohne Wahl: erste Vorstufe und erste Endstufe).
    fn model(&self) -> Result<TubeModel, String> {
        let catalog = self.catalog()?;
        let first = |slot| catalog.sections(slot).first().map(|s| s.name.clone()).unwrap_or_default();
        let preamp = self.preamp.clone().unwrap_or_else(|| first(Slot::Preamp));
        let output = self.output.clone().unwrap_or_else(|| first(Slot::Output));
        let mut model = TubeModel::build_full(self.rate as f32, &catalog, &preamp, &output, self.speaker.as_deref(), tube_dsp::Tolerance::new(self.tolerance, self.seed), &mut TableCache::default())?;
        model.set_drive_db(self.drive);
        model.set_stage_drive_db(self.stage_drive);
        model.set_dynamics(self.dynamics);
        model.set_interference(self.hum, self.noise, self.mains);
        Ok(model)
    }

    fn describe(&self, model: &TubeModel) -> String {
        match model.speaker_name() {
            Some(s) => format!("{} + {} an {s}", model.preamp_name(), model.output_name()),
            None => format!("{} + {}", model.preamp_name(), model.output_name()),
        }
    }
}

fn parse(args: &[String], freq: f64, level: f64, drive: f64) -> Result<Opts, String> {
    let mut o = Opts { freq, level, drive, rate: 48000.0, preamp: None, speaker: None, tolerance: 0.0, seed: 1, stage_drive: 0.0, output: None, presets: None, input: None, output_file: None, reference: None, dynamics: true, hum: None, noise: None, mains: 50.0 };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| -> Result<f64, String> {
            it.next()
                .ok_or(format!("{name} braucht einen Wert"))?
                .parse::<f64>()
                .map_err(|_| format!("{name}: keine Zahl"))
        };
        match a.as_str() {
            "--freq" => o.freq = value("--freq")?,
            "--level" => o.level = value("--level")?,
            "--drive" => o.drive = value("--drive")?,
            "--rate" => o.rate = value("--rate")?,
            "--stage-drive" => o.stage_drive = value("--stage-drive")?,
            "--tolerance" => o.tolerance = value("--tolerance")?,
            "--seed" => o.seed = it.next().ok_or("--seed braucht eine Zahl")?.parse().map_err(|_| "--seed: keine ganze Zahl".to_string())?,
            "--no-dynamics" => o.dynamics = false,
            "--hum" => o.hum = Some(value("--hum")?),
            "--noise" => o.noise = Some(value("--noise")?),
            "--mains" => o.mains = value("--mains")?,
            "--speaker" => o.speaker = Some(it.next().ok_or("--speaker braucht einen Namen")?.clone()),
            "--preamp" => o.preamp = Some(it.next().ok_or("--preamp braucht einen Namen")?.clone()),
            "--output" => o.output = Some(it.next().ok_or("--output braucht einen Namen")?.clone()),
            "--in" => o.input = Some(it.next().ok_or("--in braucht eine Datei")?.clone()),
            "--out" => o.output_file = Some(it.next().ok_or("--out braucht eine Datei")?.clone()),
            "--ref" => o.reference = Some(it.next().ok_or("--ref braucht eine Datei")?.clone()),
            "--presets" => o.presets = Some(it.next().ok_or("--presets braucht einen Ordner")?.clone()),
            other => return Err(format!("Unbekannte Option {other}")),
        }
    }
    Ok(o)
}

/// Sinus mit ganzzahlig vielen Perioden; liefert (Signal, Linie, genaue Frequenz).
fn sine(fs: f64, target: f64, level_db: f64, len: usize) -> (Vec<f64>, usize, f64) {
    let (bin, f) = coherent_frequency(target, fs, N);
    let amp = 10f64.powf(level_db / 20.0);
    let x = (0..len).map(|n| amp * (2.0 * PI * f * n as f64 / fs).sin()).collect();
    (x, bin, f)
}

/// Lässt ein Signal durch das Modell laufen (Stereo, nur links ausgewertet).
fn run_model(model: &mut TubeModel, x: &[f64]) -> Vec<f64> {
    let mut buf: Vec<f32> = x.iter().flat_map(|&v| [v as f32, v as f32]).collect();
    model.process_interleaved(&mut buf);
    buf.chunks_exact(2).map(|f| f[0] as f64).collect()
}

fn harmonics(args: &[String]) -> Result<(), String> {
    let o = parse(args, 1000.0, -12.0, 0.0)?;
    let mut model = o.model()?;
    let (x, bin, f) = sine(o.rate, o.freq, o.level, WARMUP + N);
    let y = run_model(&mut model, &x);
    let spectrum = amplitude_spectrum(&y[WARMUP..]);
    let (hs, thd) = harmonics_dbc(&spectrum, bin, 8);
    println!("{}", o.describe(&model));
    println!("{f:.1} Hz, {:.1} dBFS Spitze, Aussteuerung {:+.1} dB, Rate {} Hz", o.level, o.drive, o.rate);
    println!("Grundwelle: {:.2} dBFS (Eingang {:.2} dBFS)", db(spectrum[bin]), o.level);
    for (i, h) in hs.iter().enumerate() {
        println!("  H{}: {h:7.1} dBc", i + 2);
    }
    println!("Klirrfaktor (H2 bis H9): {:.3} %  ({:.1} dB)", thd * 100.0, db(thd));
    Ok(())
}

/// Vergleicht linken und rechten Kanal: Pegel und Oberwellen bei identischem Eingang.
fn channels(args: &[String]) -> Result<(), String> {
    let o = parse(args, 1000.0, -12.0, 0.0)?;
    let mut model = o.model()?;
    let (x, bin, f) = sine(o.rate, o.freq, o.level, WARMUP + N);
    let mut buf: Vec<f32> = x.iter().flat_map(|&v| [v as f32, v as f32]).collect();
    model.process_interleaved(&mut buf);
    println!("{}", o.describe(&model));
    println!("{f:.1} Hz, {:.1} dBFS, Aussteuerung {:+.1} dB, Toleranz {:.0} %, Startwert {}", o.level, o.drive, o.tolerance * 100.0, o.seed);
    let mut levels = [0.0; 2];
    for ch in 0..2 {
        let y: Vec<f64> = buf.chunks_exact(2).skip(WARMUP).map(|fr| fr[ch] as f64).collect();
        let spectrum = amplitude_spectrum(&y);
        let (hs, thd) = harmonics_dbc(&spectrum, bin, 3);
        levels[ch] = db(spectrum[bin]);
        println!("  {}: Grundwelle {:7.2} dBFS, H2 {:6.1} dBc, H3 {:6.1} dBc, Klirr {:.2} %", ["links ", "rechts"][ch], levels[ch], hs[0], hs[1], thd * 100.0);
    }
    println!("  Pegelunterschied rechts gegen links: {:+.2} dB", levels[1] - levels[0]);
    Ok(())
}

fn response(args: &[String]) -> Result<(), String> {
    let o = parse(args, 0.0, -40.0, 0.0)?;
    println!("{}", o.describe(&o.model()?));
    println!("Frequenzgang bei {:.1} dBFS Spitze, Aussteuerung {:+.1} dB (0 dB = Eingangspegel)", o.level, o.drive);
    for target in [10.0, 20.0, 31.5, 50.0, 100.0, 250.0, 1000.0, 4000.0, 8000.0, 12000.0, 16000.0, 20000.0] {
        let mut model = o.model()?;
        let (x, bin, f) = sine(o.rate, target, o.level, WARMUP + N);
        let y = run_model(&mut model, &x);
        let spectrum = amplitude_spectrum(&y[WARMUP..]);
        println!("  {f:8.1} Hz: {:+6.2} dB", db(spectrum[bin]) - o.level);
    }
    Ok(())
}

fn alias(args: &[String]) -> Result<(), String> {
    let o = parse(args, 15000.0, -6.0, 12.0)?;
    let (x, bin, f) = sine(o.rate, o.freq, o.level, WARMUP + N);

    let mut model = o.model()?;
    let y = run_model(&mut model, &x);
    let with_os = amplitude_spectrum(&y[WARMUP..]);

    // Vergleich: dieselbe Kennlinie ohne Oversampling und ohne Filter
    let naive: Vec<f64> = x[WARMUP..].iter().map(|&v| model.static_transfer(v)).collect();
    let mut naive_spec = amplitude_spectrum(&naive);
    naive_spec[0] = 0.0;

    let worst = |s: &[f64]| {
        let (idx, v) = s
            .iter()
            .enumerate()
            .skip(1)
            .filter(|(k, _)| k % bin != 0) // Grundwelle und echte Oberwellen sind kein Alias
            .fold((0, 0.0f64), |a, (k, &v)| if v > a.1 { (k, v) } else { a });
        (idx as f64 * o.rate / N as f64, db(v / s[bin]))
    };
    println!("{f:.1} Hz, {:.1} dBFS Spitze, Aussteuerung {:+.1} dB", o.level, o.drive);
    let (fa, la) = worst(&naive_spec);
    println!("  ohne Oversampling: stärkster Alias {la:6.1} dBc bei {fa:.0} Hz");
    let (fb, lb) = worst(&with_os);
    println!("  mit 4× Oversampling: stärkster Alias {lb:6.1} dBc bei {fb:.0} Hz");
    Ok(())
}

/// Rechnet eine Rohdatei (Stereo, f32 little endian) durch das Modell.
fn process(args: &[String]) -> Result<(), String> {
    let o = parse(args, 0.0, 0.0, 0.0)?;
    let (Some(input), Some(output)) = (&o.input, &o.output_file) else {
        return Err("process braucht --in und --out".into());
    };
    let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;
    let mut samples: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let mut model = o.model()?;
    // in Blöcken wie im Player
    for block in samples.chunks_mut(4096) {
        let n = block.len() & !1;
        model.process_interleaved(&mut block[..n]);
    }
    let out: Vec<u8> = samples.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(output, out).map_err(|e| format!("{output}: {e}"))?;
    Ok(())
}

fn read_raw(path: &str) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
}

/// Vergleicht Prüfling und Referenz (beide Stereo, gleiche Rate): richtet sie über die
/// Kreuzkorrelation aus und gibt den Fehler relativ zum Referenzpegel aus.
fn compare(args: &[String]) -> Result<(), String> {
    let o = parse(args, 0.0, 0.0, 0.0)?;
    let (Some(a), Some(b)) = (&o.input, &o.reference) else { return Err("compare braucht --in und --ref".into()) };
    let (test, reference) = (read_raw(a)?, read_raw(b)?);
    let left = |v: &[f32]| v.iter().step_by(2).map(|&x| x as f64).collect::<Vec<f64>>();
    let (t, r) = (left(&test), left(&reference));
    let n = t.len().min(r.len());
    let (lo, hi) = (n / 4, (n / 4 + 200_000).min(n - 200));
    let mut best = (0i64, f64::MIN);
    for lag in -150i64..=150 {
        let c: f64 = (lo..hi).step_by(3).map(|i| t[(i as i64 + lag) as usize] * r[i]).sum();
        if c > best.1 {
            best = (lag, c);
        }
    }
    let lag = best.0;
    let (mut err, mut sig, mut peak, mut clipped, mut count) = (0.0, 0.0, 0.0f64, 0usize, 0usize);
    for i in 200..n - 200 {
        let y = t[(i as i64 + lag) as usize];
        err += (y - r[i]) * (y - r[i]);
        sig += r[i] * r[i];
        peak = peak.max(y.abs());
        clipped += (y.abs() >= 0.99) as usize;
        count += 1;
    }
    println!("Versatz {lag} Abtastwerte, Prüfling: Spitze {peak:.3}, {:.3} % der Werte >= 0,99", 100.0 * clipped as f64 / count as f64);
    // Anteil unterhalb von 15 Hz (Gleichanteil-Pumpen durch asymmetrische Verzerrung)
    let low = |v: &[f64]| {
        let mut lp = tube_dsp::filters::Biquad::lowpass(o.rate, 15.0, std::f64::consts::FRAC_1_SQRT_2);
        let mut acc = 0.0;
        for &x in &v[2000..] {
            let y = lp.process(x);
            acc += y * y;
        }
        db((acc / (v.len() - 2000) as f64).sqrt())
    };
    println!("Anteil unter 15 Hz: Prüfling {:.1} dBFS, Referenz {:.1} dBFS", low(&t), low(&r));
    println!("Fehler gegen Referenz: {:.1} dB (Referenzpegel RMS {:.1} dBFS)", db((err / sig).sqrt()), db((sig / count as f64).sqrt()));
    Ok(())
}

fn list(args: &[String]) -> Result<(), String> {
    let catalog = parse(args, 0.0, 0.0, 0.0)?.catalog()?;
    println!("Röhren: {}", catalog.tube_names().join(", "));
    println!("Vorstufen (--preamp):");
    for s in catalog.sections(Slot::Preamp) {
        println!("  {}  –  {}", s.name, s.description);
    }
    println!("Endstufen (--output):");
    for s in catalog.sections(Slot::Output) {
        println!("  {}  –  {}  [Ausgangswiderstand {} Ω]", s.name, s.description, s.output_resistance);
    }
    println!("Lautsprecher (--speaker):");
    for s in catalog.sections(Slot::Speaker) {
        println!("  {}  –  {}", s.name, s.description);
    }
    Ok(())
}

/// Sprungantwort: 0,3 s leise (30 dB unter `--level`), dann 0,6 s mit `--level`, dann wieder leise.
/// Gedruckt wird die Grundwelle je 20-ms-Block. Mit Kathodenkondensatoren wandert der
/// Arbeitspunkt und die Verstärkung rastet erst nach einigen 10 ms ein (`--no-dynamics` zum Vergleich).
fn step(args: &[String]) -> Result<(), String> {
    let o = parse(args, 1000.0, -6.0, 0.0)?;
    let mut model = o.model()?;
    let block = (o.rate * 0.02) as usize;
    let (quiet, loud) = (0.3, 0.6);
    let n_quiet = (quiet * o.rate) as usize / block * block;
    let n_loud = (loud * o.rate) as usize / block * block;
    let (hi, lo) = (10f64.powf(o.level / 20.0), 10f64.powf((o.level - 30.0) / 20.0));
    let x: Vec<f64> = (0..n_quiet + n_loud + n_quiet)
        .map(|n| {
            let amp = if (n_quiet..n_quiet + n_loud).contains(&n) { hi } else { lo };
            amp * (2.0 * PI * o.freq * n as f64 / o.rate).sin()
        })
        .collect();
    let y = run_model(&mut model, &x);
    let amps = block_amplitudes(&y, o.freq, o.rate, block);
    println!("{}, Dynamik {}", o.describe(&model), if o.dynamics { "an" } else { "aus" });
    println!("{:.0} Hz: leise {:.0} dBFS, laut {:.0} dBFS; Zeilen je 20 ms, Verstärkung gegen Eingang", o.freq, o.level - 30.0, o.level);
    let ins: Vec<f64> = (0..amps.len()).map(|b| if (n_quiet / block..(n_quiet + n_loud) / block).contains(&b) { hi } else { lo }).collect();
    for (b, (a, i)) in amps.iter().zip(&ins).enumerate() {
        println!("{:5.0} ms  Ausgang {:7.2} dBFS  Verstärkung {:+.2} dB", b as f64 * 20.0, db(*a), db(a / i));
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("list") => list(&args[1..]),
        Some("process") => process(&args[1..]),
        Some("compare") => compare(&args[1..]),
        Some("channels") => channels(&args[1..]),
        Some("harmonics") => harmonics(&args[1..]),
        Some("response") => response(&args[1..]),
        Some("alias") => alias(&args[1..]),
        Some("step") => step(&args[1..]),
        _ => Err("Benutzung: tube-dsp-cli list|harmonics|response|alias|channels|step [--no-dynamics] [--hum dBFS] [--noise dBFS] [--mains 50|60] [--tolerance 0..1] [--seed N] [--freq Hz] [--level dBFS] [--drive dB] [--stage-drive dB] [--rate Hz] [--preamp NAME] [--output NAME] [--speaker NAME] [--presets ORDNER]".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
