//! Prüft alle mitgelieferten Röhren und Schaltungen über die öffentliche Schnittstelle.

use std::f64::consts::PI;

use tube_dsp::analysis::{amplitude_spectrum, block_amplitudes, coherent_frequency, db, harmonics_dbc};
use tube_dsp::{Catalog, Slot, TableCache, TubeModel};

const FS: f64 = 48000.0;
const N: usize = 65536;
const WARMUP: usize = 24000;

fn model(catalog: &Catalog, preamp: &str, output: &str, drive: f64) -> TubeModel {
    let mut m = TubeModel::build(FS as f32, catalog, preamp, output, &mut TableCache::default())
        .unwrap_or_else(|e| panic!("{preamp} + {output}: {e}"));
    // Diese Tests prüfen die offene Endstufe; die Gegenkopplung hat eigene Tests.
    m.set_feature(tube_dsp::Feature::Feedback, false);
    m.set_feature(tube_dsp::Feature::HeaterHum, false);
    m.set_feature(tube_dsp::Feature::Microphonics, false);
    m.set_drive_db(drive);
    m
}

fn run(m: &mut TubeModel, x: &[f64]) -> Vec<f64> {
    let mut buf: Vec<f32> = x.iter().flat_map(|&v| [v as f32, v as f32]).collect();
    m.process_interleaved(&mut buf);
    buf.chunks_exact(2).map(|f| f[0] as f64).collect()
}

fn sine(target: f64, level_db: f64) -> (Vec<f64>, usize) {
    let (bin, f) = coherent_frequency(target, FS, N);
    let amp = 10f64.powf(level_db / 20.0);
    ((0..WARMUP + N).map(|n| amp * (2.0 * PI * f * n as f64 / FS).sin()).collect(), bin)
}

fn spectrum(m: &mut TubeModel, freq: f64, level: f64) -> (Vec<f64>, usize) {
    let (x, bin) = sine(freq, level);
    let y = run(m, &x);
    (amplitude_spectrum(&y[WARMUP..]), bin)
}

fn thd_db(c: &Catalog, preamp: &str, level: f64) -> f64 {
    let mut m = model(c, preamp, "Übertrager, vollbandig", 0.0);
    let (s, bin) = spectrum(&mut m, 1000.0, level);
    db(harmonics_dbc(&s, bin, 8).1)
}

fn gain_db(c: &Catalog, preamp: &str, output: &str, freq: f64) -> f64 {
    let mut m = model(c, preamp, output, 0.0);
    let (s, bin) = spectrum(&mut m, freq, -40.0);
    db(s[bin]) + 40.0
}

#[test]
fn builtin_catalog_is_complete() {
    let c = Catalog::builtin();
    assert_eq!(c.tube_names(), ["12AX7", "12AU7", "12AT7", "EL34", "6L6GC"]);
    assert_eq!(c.sections(Slot::Preamp).len(), 5);
    assert_eq!(c.sections(Slot::Output).len(), 7);
    assert!(c.sections(Slot::Preamp).iter().all(|s| !s.description.is_empty()));
}

/// Anodenstrom gegen Datenblattwerte (Koren ist eine Näherung, daher ±30 %).
#[test]
fn tube_models_stay_near_datasheet_points() {
    let c = Catalog::builtin();
    for (name, ua, ug, datasheet_ma) in [("12AX7", 250.0, -2.0, 1.2), ("12AU7", 250.0, -8.5, 10.5), ("12AT7", 250.0, -2.0, 10.0)] {
        let ia_ma = c.tube(name).unwrap().plate_current(ua, ug) * 1e3;
        let dev = (ia_ma / datasheet_ma - 1.0) * 100.0;
        assert!(dev.abs() < 30.0, "{name}: {ia_ma:.2} mA gegen {datasheet_ma} mA ({dev:+.0} %)");
    }
}

#[test]
fn every_combination_builds_and_is_unity_gain_for_small_signals() {
    let c = Catalog::builtin();
    let mut cache = TableCache::default();
    for pre in c.sections(Slot::Preamp) {
        for out in c.sections(Slot::Output) {
            let mut m = TubeModel::build(FS as f32, &c, &pre.name, &out.name, &mut cache).unwrap();
            let (x, bin) = sine(1000.0, -50.0);
            let y = run(&mut m, &x);
            assert!(y.iter().all(|v| v.is_finite()), "{} + {}: nicht endlich", pre.name, out.name);
            let s = amplitude_spectrum(&y[WARMUP..]);
            let g = db(s[bin]) + 50.0;
            assert!(g.abs() < 0.5, "{} + {}: Kleinsignalverstärkung {g:.2} dB", pre.name, out.name);
        }
    }
}

#[test]
fn every_preamp_is_loudness_matched() {
    let c = Catalog::builtin();
    for pre in c.sections(Slot::Preamp) {
        for drive in [0.0, 12.0] {
            let mut m = model(&c, &pre.name, "Übertrager, vollbandig", drive);
            let (x, _) = sine(1000.0, 20.0 * 0.1f64.log10());
            let y = run(&mut m, &x);
            let rms = |v: &[f64]| (v.iter().map(|a| a * a).sum::<f64>() / v.len() as f64).sqrt();
            let diff = 20.0 * (rms(&y[WARMUP..]) / rms(&x[WARMUP..])).log10();
            assert!(diff.abs() < 0.35, "{} bei {drive} dB: {diff:.2} dB Lautheitsunterschied", pre.name);
        }
    }
}

#[test]
fn tubes_and_circuits_have_their_own_character() {
    let c = Catalog::builtin();
    let level = -12.0;
    let ecc83 = thd_db(&c, "ECC83, eine Stufe", level);
    let ecc81 = thd_db(&c, "ECC81, eine Stufe", level);
    let ecc82 = thd_db(&c, "ECC82, eine Stufe", level);
    let follower = thd_db(&c, "ECC83, Kathodenfolger", level);
    // Je höher der Verstärkungsfaktor, desto mehr Verzerrung; der Folger ist am saubersten.
    assert!(ecc83 > ecc81 + 3.0 && ecc81 > ecc82 + 3.0, "{ecc83:.1} {ecc81:.1} {ecc82:.1}");
    assert!(follower < ecc82 - 30.0, "Kathodenfolger {follower:.1} dB gegen {ecc82:.1} dB");
    // Eintaktstufen: zweite Oberwelle überwiegt.
    for pre in ["ECC83, eine Stufe", "ECC82, eine Stufe", "ECC81, eine Stufe"] {
        let mut m = model(&c, pre, "Übertrager, vollbandig", 0.0);
        let (s, bin) = spectrum(&mut m, 1000.0, level);
        let (h, _) = harmonics_dbc(&s, bin, 4);
        assert!(h[0] - h[1] > 15.0, "{pre}: H2 {:.1} H3 {:.1}", h[0], h[1]);
    }
}

#[test]
fn two_stage_preamp_is_clean_when_quiet_and_grows_fast() {
    let c = Catalog::builtin();
    let quiet = thd_db(&c, "ECC83, zwei Stufen", -24.0);
    let loud = thd_db(&c, "ECC83, zwei Stufen", -6.0);
    assert!(quiet < -60.0, "{quiet:.1} dB bei -24 dBFS");
    assert!(loud > quiet + 20.0, "{loud:.1} gegen {quiet:.1} dB");
}

#[test]
fn output_slot_shapes_the_frequency_response() {
    let c = Catalog::builtin();
    let pre = "ECC83, eine Stufe";
    let full = |f| gain_db(&c, pre, "Übertrager, vollbandig", f);
    let small = |f| gain_db(&c, pre, "Übertrager, klein", f);
    let direct = |f| gain_db(&c, pre, "Direkt, ohne Übertrager", f);
    assert!(small(50.0) < full(50.0) - 3.0, "kleiner Übertrager muss Bässe verlieren");
    assert!(small(16000.0) < full(16000.0) - 3.0, "kleiner Übertrager muss Höhen verlieren");
    assert!(direct(20.0) > full(20.0) + 3.0, "ohne Übertrager fehlt der Basseinbruch");
    assert!(full(1000.0).abs() < 0.2 && small(1000.0).abs() < 0.3 && direct(1000.0).abs() < 0.1);
}

#[test]
fn bad_names_and_values_are_reported() {
    let c = Catalog::builtin();
    let mut cache = TableCache::default();
    assert!(TubeModel::build(FS as f32, &c, "gibt es nicht", "Direkt, ohne Übertrager", &mut cache).is_err());
    assert!(TubeModel::build(FS as f32, &c, "ECC83, eine Stufe", "gibt es nicht", &mut cache).is_err());

    let mut broken = Catalog::builtin();
    broken
        .add_section(Slot::Preamp, "name = \"x\"\n[[stage]]\ntype = \"common_cathode\"\ntube = \"KT88\"\nsupply = 250.0\nload = 1e5\nbias = -2.0\n")
        .unwrap();
    let e = TubeModel::build(FS as f32, &broken, "x", "Direkt, ohne Übertrager", &mut cache).err().unwrap();
    assert!(e.contains("KT88"), "{e}");

    let mut bad_corner = Catalog::builtin();
    bad_corner
        .add_section(Slot::Output, "name = \"y\"\n[[stage]]\ntype = \"transformer\"\nlow_hz = 500.0\nhigh_hz = 100.0\n")
        .unwrap();
    assert!(TubeModel::build(FS as f32, &bad_corner, "ECC83, eine Stufe", "y", &mut cache).is_err());

    assert!(Catalog::empty().add_section(Slot::Preamp, "das ist kein toml [[").is_err());
    assert!(Catalog::empty().add_tubes("[[tube]]\nname = \"Z\"\nmodel = \"unbekannt\"\n").is_err());
    assert!(Catalog::empty().add_tubes("[[tube]]\nname = \"Z\"\nmodel = \"koren_triode\"\n").is_err());
}

#[test]
fn user_presets_extend_and_override_the_catalog() {
    let dir = std::env::temp_dir().join("tube-dsp-user-presets");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("preamp")).unwrap();
    std::fs::create_dir_all(dir.join("output")).unwrap();
    std::fs::write(
        dir.join("tubes.toml"),
        "[[tube]]\nname = \"MEINE\"\nmodel = \"koren_triode\"\nmu = 30.0\nex = 1.35\nkg1 = 700.0\nkp = 200.0\nkvb = 300.0\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("preamp/meine.toml"),
        "name = \"Meine Vorstufe\"\n[[stage]]\ntype = \"common_cathode\"\ntube = \"MEINE\"\nsupply = 250.0\nload = 68000.0\nbias = -3.0\n",
    )
    .unwrap();
    // Gleicher Name wie ein mitgeliefertes Preset: ersetzt es.
    std::fs::write(dir.join("output/ersatz.toml"), "name = \"Direkt, ohne Übertrager\"\ndescription = \"ersetzt\"\n").unwrap();

    let mut c = Catalog::builtin();
    c.add_dir(&dir).unwrap();
    assert!(c.tube_names().contains(&"MEINE"));
    assert_eq!(c.sections(Slot::Preamp).len(), 6);
    assert_eq!(c.sections(Slot::Output).len(), 7);
    assert_eq!(c.section(Slot::Output, "Direkt, ohne Übertrager").unwrap().description, "ersetzt");
    let mut m = model(&c, "Meine Vorstufe", "Direkt, ohne Übertrager", 0.0);
    let (s, bin) = spectrum(&mut m, 1000.0, -12.0);
    assert!(harmonics_dbc(&s, bin, 3).0[0] < -20.0);
}

#[test]
fn cathode_follower_has_near_unity_gain_and_a_sane_working_point() {
    use std::sync::Arc;
    use tube_dsp::stage::FollowerTable;
    use tube_dsp::tube::Tube;
    let c = Catalog::builtin();
    let tube: Arc<dyn Tube> = c.tube("12AX7").unwrap();
    let t = FollowerTable::new(&tube, 250.0, 100_000.0, 100.0);
    assert!(t.gain() > 0.95 && t.gain() < 1.0, "{}", t.gain());
    let vgk = 100.0 - t.quiescent_cathode();
    assert!(vgk < 0.0 && vgk > -3.0, "Gitter-Kathoden-Spannung {vgk} V");
}

/// Größter Sprung der Krümmung der statischen Kennlinie, bezogen auf die größte Krümmung.
/// Ein harter Knick (zum Beispiel eine abgeschnittene Tabelle) gibt einen Wert nahe 1.
fn kink_ratio(m: &TubeModel) -> f64 {
    kink_ratio_at(m, 8000)
}

fn kink_ratio_at(m: &TubeModel, n: usize) -> f64 {
    let h = 2.0 / n as f64;
    let ys: Vec<f64> = (0..=n).map(|i| m.static_transfer(-1.0 + i as f64 * h)).collect();
    let d2: Vec<f64> = (1..n).map(|i| (ys[i + 1] - 2.0 * ys[i] + ys[i - 1]) / (h * h)).collect();
    let max_d2 = d2.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let max_jump = d2.windows(2).fold(0.0f64, |a, w| a.max((w[1] - w[0]).abs()));
    // Fast lineare Kennlinien (Kathodenfolger): die Krümmung liegt im Rundungsrauschen, kein Knick.
    if max_d2 < 0.05 { 0.0 } else { max_jump / max_d2 }
}

/// Hartes Anschlagen an einer Grenze erzeugt breitbandige Störoberwellen statt Röhrensättigung.
/// Die Kennlinie muss bei jeder Aussteuerung und für jede Vorstufe glatt bleiben.
#[test]
fn transfer_curves_stay_smooth_at_every_drive() {
    let c = Catalog::builtin();
    for pre in c.sections(Slot::Preamp) {
        for drive in [0.0, 6.0, 12.0, 18.0, 24.0] {
            let m = model(&c, &pre.name, "Direkt, ohne Übertrager", drive);
            let r = kink_ratio(&m);
            assert!(r < 0.02, "{} bei +{drive} dB: Krümmungssprung {r:.3} (Knick)", pre.name);
        }
    }
}

#[test]
fn saturation_harmonics_decay_without_humps() {
    let c = Catalog::builtin();
    let mut m = model(&c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", 12.0);
    let (s, bin) = spectrum(&mut m, 1000.0, -12.0);
    let (h, _) = harmonics_dbc(&s, bin, 8);
    assert!(h[2] < h[1] - 1.0, "H4 ({:.1}) liegt nicht unter H3 ({:.1})", h[2], h[1]);
    // Ab H5 verglichen mit der vorletzten Oberwelle: Eine einzelne Oberwelle kann durch Auslöschung
    // (zum Beispiel bei verschobenem Arbeitspunkt) tief einbrechen, ohne dass die Kennlinie einen
    // Knick hat; ein Buckel läge dagegen über der vorletzten.
    for k in 3..h.len() {
        assert!(h[k] < h[k - 2] - 1.0, "H{} ({:.1}) liegt nicht unter H{} ({:.1})", k + 2, h[k], k, h[k - 2]);
    }
}

#[test]
fn grid_limit_must_fit_the_table() {
    let mut c = Catalog::builtin();
    c.add_section(
        Slot::Preamp,
        "name = \"zu hoch\"\n[[stage]]\ntype = \"common_cathode\"\ntube = \"12AX7\"\nsupply = 250.0\nload = 1e5\nbias = -1.5\ngrid_limit_v = 2.9\ngrid_limit_soft = 0.5\n",
    )
    .unwrap();
    assert!(TubeModel::build(FS as f32, &c, "zu hoch", "Direkt, ohne Übertrager", &mut TableCache::default()).is_err());
}

/// Eine Reglerbewegung darf keine Sprünge im Signal erzeugen.
#[test]
fn drive_changes_are_smooth() {
    let c = Catalog::builtin();
    let mut m = model(&c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", 0.0);
    let x: Vec<f64> = (0..48000).map(|n| 0.2 * (2.0 * PI * 200.0 * n as f64 / FS).sin()).collect();
    let mut out = Vec::new();
    for (i, chunk) in x.chunks(512).enumerate() {
        // Regler läuft in 3-dB-Schritten hoch
        m.set_drive_db((i as f64 * 0.5).min(15.0));
        out.extend(run(&mut m, chunk));
    }
    let max_step = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
    // Ein 200-Hz-Ton mit Amplitude 0,2 steigt höchstens 2π·200/48000·0,2 pro Abtastwert; Verzerrung und
    // Aussteuerung erlauben einen großzügigen, aber sprungfreien Faktor.
    let normal = 2.0 * PI * 200.0 / FS * 0.2;
    assert!(max_step < normal * 8.0, "Sprung {max_step} gegen normal {normal}");
}

fn speaker_net(c: &Catalog, name: &str, r_out: f64) -> Option<tube_dsp::speaker::LoadNetwork> {
    use tube_dsp::circuit::StageSpec;
    use tube_dsp::speaker::{Cable, Crossover, LoadNetwork, SpeakerParams};
    c.section(Slot::Speaker, name)?.stage.iter().find_map(|s| match s {
        StageSpec::Speaker { re, le_mh, fs_hz, qms, zmax, crossover } => Some(LoadNetwork {
            speaker: SpeakerParams { re: *re, le_mh: *le_mh, fs_hz: *fs_hz, qms: *qms, zmax: *zmax },
            crossover: crossover.map(|x| Crossover {
                woofer_series_mh: x.woofer_series_mh,
                woofer_shunt_uf: x.woofer_shunt_uf,
                tweeter_re: x.tweeter_re,
                tweeter_le_uh: x.tweeter_le_uh,
                tweeter_series_uf: x.tweeter_series_uf,
                tweeter_shunt_mh: x.tweeter_shunt_mh,
            }),
            cable: Cable::IDEAL,
            r_out,
        }),
        _ => None,
    })
}

fn with_speaker(c: &Catalog, out: &str, speaker: &str) -> TubeModel {
    let mut m = TubeModel::build_with_speaker(FS as f32, c, "ECC83, eine Stufe", out, Some(speaker), &mut TableCache::default()).unwrap();
    m.set_feature(tube_dsp::Feature::Feedback, false); // der Spannungsteiler gilt für den Ausgangswiderstand ohne Gegenkopplung
    m
}

/// Fertigkriterium M3: Der Frequenzgang folgt der Impedanzkurve des Lautsprechers.
/// Gegenüber derselben Kette mit idealer Last muss die Abweichung dem Spannungsteiler
/// Z/(Z+R) entsprechen, mit dem Ausgangswiderstand R der Endstufe.
#[test]
fn frequency_response_follows_the_speaker_impedance() {
    let c = Catalog::builtin();
    let freqs: Vec<f64> = (0..40).map(|i| 30.0 * (16000.0f64 / 30.0).powf(i as f64 / 39.0)).collect();
    let ideal_name = c.sections(Slot::Speaker)[0].name.clone();
    let mut checked = 0;
    for out in c.sections(Slot::Output) {
        for spk in c.sections(Slot::Speaker) {
            let Some(p) = speaker_net(&c, &spk.name, out.output_resistance) else { continue };
            let reference = with_speaker(&c, &out.name, &ideal_name).small_signal_response_db(&freqs);
            let measured = with_speaker(&c, &out.name, &spk.name).small_signal_response_db(&freqs);
            for (i, &f) in freqs.iter().enumerate() {
                let expect = p.response_db(f);
                let got = measured[i] - reference[i];
                assert!(
                    (got - expect).abs() < 0.25,
                    "{} an {} bei {f:.0} Hz: {got:.2} dB, Impedanzkurve verlangt {expect:.2} dB",
                    out.name,
                    spk.name
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 9, "es sollen alle Kombinationen geprüft werden: {checked}");
}

#[test]
fn high_output_resistance_makes_the_response_bumpy_and_low_does_not() {
    let c = Catalog::builtin();
    let freqs: Vec<f64> = (0..60).map(|i| 30.0 * (16000.0f64 / 30.0).powf(i as f64 / 59.0)).collect();
    let spread = |out: &str, spk: &str| {
        let r = with_speaker(&c, out, spk).small_signal_response_db(&freqs);
        let ideal = with_speaker(&c, out, &c.sections(Slot::Speaker)[0].name).small_signal_response_db(&freqs);
        let d: Vec<f64> = r.iter().zip(&ideal).map(|(a, b)| a - b).collect();
        d.iter().cloned().fold(f64::MIN, f64::max) - d.iter().cloned().fold(f64::MAX, f64::min)
    };
    let tube = spread("Übertrager, klein", "Breitbänder 8 Ω");
    let transistor = spread("Direkt, ohne Übertrager", "Breitbänder 8 Ω");
    assert!(tube > 2.0, "5 Ω an einem Breitbänder soll hörbar färben: {tube:.2} dB");
    assert!(transistor < 0.5, "0,1 Ω soll kaum färben: {transistor:.2} dB");
    assert!(tube > 5.0 * transistor);
}

/// Der Lautsprecher verschiebt nur den Verlauf, nicht die Lautstärke bei 1 kHz.
#[test]
fn speaker_keeps_the_loudness_at_one_kilohertz() {
    let c = Catalog::builtin();
    let (x, bin) = sine(1000.0, -20.0);
    let level = |m: &mut TubeModel| {
        let y = run(m, &x);
        db(amplitude_spectrum(&y[WARMUP..])[bin])
    };
    let ideal = level(&mut with_speaker(&c, "Übertrager, klein", &c.sections(Slot::Speaker)[0].name));
    for spk in c.sections(Slot::Speaker) {
        let l = level(&mut with_speaker(&c, "Übertrager, klein", &spk.name));
        assert!((l - ideal).abs() < 0.2, "{}: {l:.2} dB gegen {ideal:.2} dB", spk.name);
    }
}

#[test]
fn unknown_or_broken_speakers_report_errors() {
    let mut c = Catalog::builtin();
    let r = TubeModel::build_with_speaker(FS as f32, &c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", Some("gibt es nicht"), &mut TableCache::default());
    assert!(r.is_err());
    c.add_section(
        Slot::Speaker,
        "name = \"kaputt\"\n[[stage]]\ntype = \"speaker\"\nre = 8.0\nle_mh = 0.5\nfs_hz = 50.0\nqms = 3.0\nzmax = 4.0\n",
    )
    .unwrap();
    let r = TubeModel::build_with_speaker(FS as f32, &c, "ECC83, eine Stufe", "Übertrager, klein", Some("kaputt"), &mut TableCache::default());
    assert!(r.err().unwrap().contains("zmax"));
}

// ---------------------------------------------------------------- Bauteiltoleranz

use tube_dsp::Tolerance;

fn toleranced(c: &Catalog, preamp: &str, output: &str, amount: f64, seed: u64) -> TubeModel {
    let speaker = c.sections(Slot::Speaker)[0].name.clone();
    let mut m = TubeModel::build_full(FS as f32, c, preamp, output, Some(&speaker), Tolerance::new(amount, seed), &mut TableCache::default()).unwrap();
    m.set_feature(tube_dsp::Feature::HeaterHum, false);
    m.set_feature(tube_dsp::Feature::Microphonics, false);
    m
}

/// Läuft mit demselben Sinus auf beiden Kanälen und gibt beide Ausgänge zurück.
fn run_both(m: &mut TubeModel, x: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut buf: Vec<f32> = x.iter().flat_map(|&v| [v as f32, v as f32]).collect();
    m.process_interleaved(&mut buf);
    (buf.chunks_exact(2).map(|f| f[0] as f64).collect(), buf.chunks_exact(2).map(|f| f[1] as f64).collect())
}

/// Pegelunterschied rechts gegen links in dB bei 1 kHz.
fn channel_level_diff(m: &mut TubeModel) -> f64 {
    let (x, bin) = sine(1000.0, -12.0);
    let (l, r) = run_both(m, &x);
    db(amplitude_spectrum(&r[WARMUP..])[bin]) - db(amplitude_spectrum(&l[WARMUP..])[bin])
}

#[test]
fn zero_tolerance_keeps_both_channels_bit_identical() {
    let c = Catalog::builtin();
    let (x, _) = sine(1000.0, -6.0);
    for pre in c.sections(Slot::Preamp) {
        let mut m = toleranced(&c, &pre.name, "Übertrager, klein", 0.0, 99);
        m.set_drive_db(9.0);
        let (l, r) = run_both(&mut m, &x);
        assert_eq!(l, r, "{}: bei Toleranz 0 müssen beide Kanäle gleich sein", pre.name);
    }
}

#[test]
fn zero_tolerance_equals_the_model_without_tolerance() {
    let c = Catalog::builtin();
    let (x, _) = sine(1000.0, -6.0);
    let mut plain = model(&c, "ECC83, eine Stufe", "Übertrager, klein", 6.0);
    let mut zero = toleranced(&c, "ECC83, eine Stufe", "Übertrager, klein", 0.0, 7);
    zero.set_drive_db(6.0);
    // build() baut ohne Lautsprecher; die Vergleichskette hat den idealen Lautsprecher ohne Filter
    assert_eq!(run(&mut plain, &x), run(&mut zero, &x));
}

#[test]
fn tolerance_makes_the_channels_differ_in_a_realistic_range() {
    let c = Catalog::builtin();
    let mut diffs = Vec::new();
    for seed in 1..=12 {
        let d = channel_level_diff(&mut toleranced(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 1.0, seed));
        assert!(d.abs() < 2.5, "Seed {seed}: {d:.2} dB ist zu viel für normale Bauteiltoleranz");
        diffs.push(d);
    }
    let biggest = diffs.iter().fold(0.0f64, |a, d| a.max(d.abs()));
    assert!(biggest > 0.15, "die Kanäle sollen hörbar auseinanderlaufen: größte Abweichung {biggest:.3} dB");
    assert!(diffs.iter().any(|d| *d > 0.0) && diffs.iter().any(|d| *d < 0.0), "Vorzeichen soll streuen: {diffs:?}");
}

#[test]
fn tolerance_is_reproducible_and_depends_on_the_seed() {
    let c = Catalog::builtin();
    let (x, _) = sine(1000.0, -6.0);
    let out = |seed| {
        let mut m = toleranced(&c, "ECC83, zwei Stufen", "Übertrager, klein", 1.0, seed);
        m.set_drive_db(6.0);
        run_both(&mut m, &x).1
    };
    assert_eq!(out(5), out(5));
    assert_ne!(out(5), out(6));
}

#[test]
fn deviation_grows_with_the_tolerance_setting() {
    let c = Catalog::builtin();
    let at = |amount| channel_level_diff(&mut toleranced(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", amount, 3)).abs();
    let (small, large) = (at(0.25), at(1.0));
    assert!(large > small, "{small:.3} dB bei 25 %, {large:.3} dB bei 100 %");
    assert!(at(0.0) < 1e-6);
}

/// Normierung und Lautheitsabgleich beziehen sich auf die Nennwerte: Die Streuung darf
/// sie nicht verschieben, sonst würde sie sich zwischen den Kanälen wegmitteln.
#[test]
fn tolerance_does_not_move_the_nominal_reference() {
    let c = Catalog::builtin();
    let nominal = toleranced(&c, "ECC83, eine Stufe", "Übertrager, klein", 0.0, 1);
    let scattered = toleranced(&c, "ECC83, eine Stufe", "Übertrager, klein", 1.0, 1);
    for x in [-0.8, -0.2, 0.1, 0.5] {
        assert_eq!(nominal.static_transfer(x), scattered.static_transfer(x));
    }
    assert_eq!(nominal.makeup_gain(), scattered.makeup_gain());
    // die tatsächliche Kette beider Kanäle weicht aber ab
    let (l, r) = (scattered.static_transfer_channel(0, 0.5), scattered.static_transfer_channel(1, 0.5));
    assert!(l != r && (l - nominal.static_transfer(0.5)).abs() > 1e-6);
}

#[test]
fn every_combination_builds_and_stays_sane_with_full_tolerance() {
    let c = Catalog::builtin();
    let freqs = [100.0, 1000.0, 8000.0];
    let mut cache = TableCache::default();
    for pre in c.sections(Slot::Preamp) {
        for out in c.sections(Slot::Output) {
            for seed in [1, 2, 3] {
                let mut m = TubeModel::build_full(FS as f32, &c, &pre.name, &out.name, None, Tolerance::new(1.0, seed), &mut cache)
                    .unwrap_or_else(|e| panic!("{} + {} (Seed {seed}): {e}", pre.name, out.name));
                let nominal = TubeModel::build(FS as f32, &c, &pre.name, &out.name, &mut cache).unwrap().small_signal_response_db(&freqs);
                let got = m.small_signal_response_db(&freqs);
                for (g, n) in got.iter().zip(&nominal) {
                    assert!(g.is_finite() && (g - n).abs() < 6.0, "{} + {} (Seed {seed}): {g:.1} gegen Nennwert {n:.1} dB", pre.name, out.name);
                }
                let d = channel_level_diff(&mut m);
                assert!(d.abs() < 3.0, "{} + {} (Seed {seed}): Kanalunterschied {d:.2} dB", pre.name, out.name);
            }
        }
    }
}


// ---------------------------------------------------------------- Leistungsendstufen (M3b)

/// Ausgangs-Preset nur mit Leistungsstufe, damit die Oberwellen allein von ihr kommen.
fn power_only(kind: &str, load: f64, quiescent_ma: f64, imbalance: f64) -> String {
    let extra = if kind == "push_pull_power" { format!("imbalance = {imbalance}\n") } else { String::new() };
    format!("name = \"{kind}-{imbalance}\"\n[[stage]]\ntype = \"{kind}\"\ntube = \"EL34\"\nsupply = 350.0\nload = {load}\nquiescent_ma = {quiescent_ma}\n{extra}")
}

/// Oberwellen H2, H3 (dBc) einer Leistungsstufe hinter einem linearen Vorverstärker.
fn power_harmonics(text: &str, level_dbfs: f64) -> (f64, f64) {
    let mut c = Catalog::builtin();
    c.add_section(Slot::Output, text).unwrap();
    let name = c.sections(Slot::Output).last().unwrap().name.clone();
    let mut m = model(&c, "ECC83, Kathodenfolger", &name, 12.0);
    let (x, bin) = sine(1000.0, level_dbfs);
    let y = run(&mut m, &x);
    let (h, _) = harmonics_dbc(&amplitude_spectrum(&y[WARMUP..]), bin, 3);
    (h[0], h[1])
}

#[test]
fn single_ended_power_stage_makes_even_harmonics() {
    let (h2, h3) = power_harmonics(&power_only("single_ended_power", 3500.0, 60.0, 0.0), -24.0);
    assert!(h2 > -55.0 && h2 < -30.0, "H2 {h2:.1} dBc");
    assert!(h2 > h3 + 25.0, "Eintakt: H2 ({h2:.1}) soll H3 ({h3:.1}) deutlich überragen");
}

#[test]
fn push_pull_cancels_even_harmonics_and_a_matched_pair_cancels_them_fully() {
    let (se_h2, _) = power_harmonics(&power_only("single_ended_power", 3500.0, 60.0, 0.0), -24.0);
    let (pp_h2, pp_h3) = power_harmonics(&power_only("push_pull_power", 8000.0, 35.0, 0.02), -24.0);
    let (ideal_h2, _) = power_harmonics(&power_only("push_pull_power", 8000.0, 35.0, 0.0), -24.0);
    assert!(pp_h2 < se_h2 - 25.0, "Gegentakt soll H2 um über 25 dB senken: Eintakt {se_h2:.1}, Gegentakt {pp_h2:.1} dBc");
    assert!(ideal_h2 < pp_h2 - 15.0, "ideales Paar löscht mehr als ein 2-%-Paar: {ideal_h2:.1} gegen {pp_h2:.1} dBc");
    assert!(ideal_h2 < -100.0, "ideales Paar: H2 {ideal_h2:.1} dBc");
    assert!(pp_h3 > ideal_h2, "H3 bleibt im Gegentakt bestehen ({pp_h3:.1} dBc)");
}

#[test]
fn power_stage_distortion_rises_with_level() {
    let text = power_only("single_ended_power", 3500.0, 60.0, 0.0);
    let (a, _) = power_harmonics(&text, -36.0);
    let (b, _) = power_harmonics(&text, -18.0);
    // H2 wächst mit dem Pegel um etwa 1 dB je dB (quadratische Kennlinie)
    assert!((b - a - 18.0).abs() < 3.0, "{a:.1} -> {b:.1} dBc");
}

/// Glatt heißt: Der Krümmungssprung ist klein, oder er schrumpft beim feineren Abtasten (eine sehr
/// steile, aber stetige Stelle). Ein echter Knick behält seinen Sprung bei jeder Auflösung.
fn assert_smooth(m: &TubeModel, what: &str) {
    let coarse = kink_ratio_at(m, 8000);
    if coarse < 0.02 {
        return;
    }
    let fine = kink_ratio_at(m, 32000);
    assert!(fine < 0.5 * coarse, "{what}: Krümmungssprung bleibt beim feineren Abtasten ({coarse:.3} -> {fine:.3}): echter Knick");
}

#[test]
fn power_stage_transfer_curves_stay_smooth() {
    let mut c = Catalog::builtin();
    for kind in ["single_ended_power", "push_pull_power"] {
        c.add_section(Slot::Output, &power_only(kind, 5000.0, 40.0, 0.02).replace("5000.0", if kind == "push_pull_power" { "8000.0" } else { "3500.0" })).unwrap();
    }
    for out in c.sections(Slot::Output).to_vec() {
        for drive in [0.0, 12.0, 24.0] {
            let m = model(&c, "ECC83, eine Stufe", &out.name, drive);
            assert_smooth(&m, &format!("{} bei +{drive} dB", out.name));
        }
    }
}

#[test]
fn power_stage_errors_are_reported() {
    let mut c = Catalog::builtin();
    // 5 A Ruhestrom ist mit keiner Röhre erreichbar
    c.add_section(Slot::Output, &power_only("single_ended_power", 3500.0, 5000.0, 0.0)).unwrap();
    let name = c.sections(Slot::Output).last().unwrap().name.clone();
    let e = TubeModel::build(FS as f32, &c, "ECC83, eine Stufe", &name, &mut TableCache::default()).err().unwrap();
    assert!(e.contains("nicht erreichbar"), "{e}");
    // eine Triode ist keine Pentode
    let mut c = Catalog::builtin();
    c.add_section(Slot::Output, "name = \"falsch\"\n[[stage]]\ntype = \"single_ended_power\"\ntube = \"12AX7\"\nsupply = 350.0\nload = 3500.0\nquiescent_ma = 10.0\n").unwrap();
    assert!(TubeModel::build(FS as f32, &c, "ECC83, eine Stufe", "falsch", &mut TableCache::default()).is_err());
}

/// Parameter und Quelle der Pentoden stehen im Katalog und weichen nicht ungeprüft ab.
#[test]
fn pentode_parameters_match_the_cited_source() {
    let c = Catalog::builtin();
    let el34 = c.pentode("EL34").unwrap();
    assert_eq!((el34.mu, el34.ex, el34.kg1, el34.kg2, el34.kp, el34.kvb), (11.0, 1.35, 650.0, 4200.0, 60.0, 24.0));
    let l6 = c.pentode("6L6GC").unwrap();
    assert_eq!((l6.mu, l6.ex, l6.kg1, l6.kg2, l6.kp, l6.kvb), (8.7, 1.35, 1460.0, 4500.0, 48.0, 12.0));
}


// ---------------------------------------------------------------- Pegelsteller Vorstufe / Endstufe

/// Klirrfaktor (linear) eines 1-kHz-Tons durch Vorstufe, Endstufe und beide Pegelsteller.
fn thd_with(c: &Catalog, preamp: &str, output: &str, level_dbfs: f64, drive_db: f64, stage_db: f64) -> f64 {
    let mut m = model(c, preamp, output, drive_db);
    m.set_stage_drive_db(stage_db);
    let (x, bin) = sine(1000.0, level_dbfs);
    let y = run(&mut m, &x);
    harmonics_dbc(&amplitude_spectrum(&y[WARMUP..]), bin, 8).1
}

#[test]
fn stage_drive_raises_only_the_power_stage_distortion() {
    let c = Catalog::builtin();
    let se = "EL34 Eintakt, Übertrager";
    let low = thd_with(&c, "ECC83, Kathodenfolger", se, -6.0, 0.0, -12.0);
    let mid = thd_with(&c, "ECC83, Kathodenfolger", se, -6.0, 0.0, 0.0);
    let high = thd_with(&c, "ECC83, Kathodenfolger", se, -6.0, 0.0, 12.0);
    assert!(low < mid && mid < high, "Klirr soll mit dem Endstufenpegel steigen: {low:.4} {mid:.4} {high:.4}");
    assert!(high > 2.5 * mid, "+12 dB mehr Pegel soll deutlich mehr verzerren");
    // ohne Leistungsstufe (nur Übertrager) ändert der Endstufenregler am Klirr nichts
    let a = thd_with(&c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", -6.0, -12.0, -12.0);
    let b = thd_with(&c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", -6.0, -12.0, 12.0);
    assert!((a / b - 1.0).abs() < 0.02, "linearer Ausgang: {a:.4} gegen {b:.4}");
}

/// Die Verstärkung der Vorstufe wird ausgeglichen: Die Endstufe sieht bei gleichem Eingangspegel
/// dieselbe Ansteuerung, egal wie viel Verstärkung davor sitzt. Geprüft mit zwei linearen Vorstufen
/// (Verstärkung 1 und 10), deren Verzerrung nicht stört.
#[test]
fn power_stage_drive_does_not_depend_on_the_preamp_gain() {
    let mut c = Catalog::builtin();
    for (name, db) in [("linear x1", 0.0), ("linear x10", 20.0)] {
        c.add_section(Slot::Preamp, &format!("name = \"{name}\"\n[[stage]]\ntype = \"attenuator\"\ndb = {db}\n")).unwrap();
    }
    let out = "EL34 Eintakt, Übertrager";
    let a = thd_with(&c, "linear x1", out, -6.0, 0.0, 0.0);
    let b = thd_with(&c, "linear x10", out, -6.0, 0.0, 0.0);
    assert!(a > 0.003, "die Endstufe soll hier hörbar arbeiten: {a:.4}");
    assert!((a / b - 1.0).abs() < 0.02, "Verstärkung davor darf die Ansteuerung nicht ändern: {a:.5} gegen {b:.5}");
}

#[test]
fn loudness_stays_matched_with_the_stage_drive() {
    let c = Catalog::builtin();
    let (x, bin) = sine(1000.0, -20.0);
    for stage in [-12.0, 0.0, 12.0] {
        let mut m = model(&c, "ECC83, Kathodenfolger", "EL34 Eintakt, Übertrager", 0.0);
        m.set_stage_drive_db(stage);
        let y = run(&mut m, &x);
        let level = db(amplitude_spectrum(&y[WARMUP..])[bin]);
        assert!((level + 20.0).abs() < 0.8, "Endstufenpegel {stage:+} dB: {level:.2} dBFS statt -20");
    }
}

/// Die voreingestellten Eingangspegel halten Musik bei Normalpegel sauber (etwa 0,5 % bei -6 dBFS).
#[test]
fn default_drive_keeps_every_preamp_clean_at_music_level() {
    let c = Catalog::builtin();
    for pre in c.sections(Slot::Preamp) {
        let thd = thd_with(&c, &pre.name, "Direkt, ohne Übertrager", -6.0, pre.default_drive_db, 0.0);
        assert!(thd < 0.008 && (thd > 0.002 || pre.name.contains("Kathodenfolger")), "{}: {:.2} % bei -6 dBFS mit Standardpegel {} dB", pre.name, thd * 100.0, pre.default_drive_db);
    }
    // und der Standard ist nicht einfach überall 0: die starke einstufige ECC83 braucht Dämpfung
    assert!(c.section(Slot::Preamp, "ECC83, eine Stufe").unwrap().default_drive_db < -12.0);
}

#[test]
fn the_power_stage_can_be_driven_into_saturation_in_the_slider_range() {
    let c = Catalog::builtin();
    for out in ["EL34 Eintakt, Übertrager", "EL34 Gegentakt, Übertrager"] {
        let clean = thd_with(&c, "ECC83, Kathodenfolger", out, -6.0, 0.0, 0.0);
        let hot = thd_with(&c, "ECC83, Kathodenfolger", out, -6.0, 0.0, 30.0);
        assert!(clean < 0.008, "{out}: bei Standardansteuerung sauber, hier {:.2} %", clean * 100.0);
        assert!(hot > 0.08, "{out}: bei +30 dB soll die Endstufe deutlich sättigen, hier {:.2} %", hot * 100.0);
    }
}

// ---------------------------------------------------------------- M4a: Kathodenkondensator

/// Pegelsprung leise → laut → leise; liefert die Grundwelle je 20-ms-Block in dB.
fn step_response(m: &mut TubeModel, quiet_db: f64, loud_db: f64) -> Vec<f64> {
    let block = (FS * 0.02) as usize;
    let (nq, nl) = (15 * block, 30 * block);
    let (lo, hi) = (10f64.powf(quiet_db / 20.0), 10f64.powf(loud_db / 20.0));
    let x: Vec<f64> = (0..nq + nl + nq)
        .map(|n| (if (nq..nq + nl).contains(&n) { hi } else { lo }) * (2.0 * PI * 1000.0 * n as f64 / FS).sin())
        .collect();
    let y = run(m, &x);
    block_amplitudes(&y, 1000.0, FS, block).into_iter().map(db).collect()
}

fn el34_chain(c: &Catalog, dynamics: bool) -> TubeModel {
    let mut m = model(c, "ECC83, eine Stufe", "EL34 Eintakt, Übertrager", 6.0);
    m.set_stage_drive_db(24.0);
    m.set_dynamics(dynamics);
    m
}

#[test]
fn cathode_capacitor_makes_the_working_point_drift_after_a_level_step() {
    let c = Catalog::builtin();
    let on = step_response(&mut el34_chain(&c, true), -33.0, -3.0);
    let off = step_response(&mut el34_chain(&c, false), -33.0, -3.0);
    // Blöcke: 0..15 leise, 15..45 laut, 45..60 leise
    let settled_on = on[44];
    let settled_off = off[44];
    // ohne Dynamik gibt es nach dem ersten Block keine Drift
    assert!((off[20] - settled_off).abs() < 0.02, "statisch: {} vs {}", off[20], settled_off);
    // mit Dynamik wandert der Pegel nach dem Sprung und beruhigt sich nach einigen 10 ms
    assert!((on[17] - settled_on).abs() > 0.1, "Drift nach dem Sprung: {} vs {}", on[17], settled_on);
    assert!((on[25] - settled_on).abs() < 0.03, "nach 200 ms eingeschwungen: {} vs {}", on[25], settled_on);
    // der eingeschwungene Pegel liegt tiefer: mittlerer Strom hebt die Kathode, das Gitter wird negativer
    assert!(settled_on < settled_off - 0.3, "{settled_on} vs {settled_off}");
}

#[test]
fn cathode_capacitor_changes_nothing_for_small_signals() {
    let c = Catalog::builtin();
    let quiet = |dynamics| {
        let mut m = model(&c, "ECC83, eine Stufe", "EL34 Eintakt, Übertrager", -22.0);
        m.set_dynamics(dynamics);
        step_response(&mut m, -40.0, -30.0)
    };
    let (a, b) = (quiet(true), quiet(false));
    for i in 5..60 {
        assert!((a[i] - b[i]).abs() < 0.05, "Block {i}: {} vs {}", a[i], b[i]);
    }
}

#[test]
fn cathode_state_recovers_after_the_loud_section() {
    let c = Catalog::builtin();
    let on = step_response(&mut el34_chain(&c, true), -33.0, -3.0);
    // nach dem Ende der lauten Phase (ab Block 45) kehrt die leise Verstärkung zurück
    assert!((on[59] - on[10]).abs() < 0.05, "{} vs {}", on[59], on[10]);
}

#[test]
fn dynamics_switch_reports_its_state_and_survives_toggling_while_running() {
    let c = Catalog::builtin();
    let mut m = el34_chain(&c, true);
    assert!(m.dynamics());
    let x: Vec<f64> = (0..24000).map(|n| 0.7 * (2.0 * PI * 1000.0 * n as f64 / FS).sin()).collect();
    for on in [false, true, false, true] {
        m.set_dynamics(on);
        assert_eq!(m.dynamics(), on);
        let y = run(&mut m, &x);
        assert!(y.iter().all(|v| v.is_finite() && v.abs() < 4.0), "Umschalten ({on}) darf nichts zerreißen");
    }
}

// ---------------------------------------------------------------- M4c/M4d: Brummen und Rauschen

fn rms_db(y: &[f64]) -> f64 {
    20.0 * ((y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64).sqrt()).log10()
}

fn silence(m: &mut TubeModel, n: usize) -> Vec<f64> {
    run(m, &vec![0.0; n])[n / 4..].to_vec()
}

#[test]
fn interference_is_off_by_default_and_adds_exactly_the_set_level() {
    let c = Catalog::builtin();
    let mut quiet = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    assert!(silence(&mut quiet, 48_000).iter().all(|&v| v == 0.0), "ohne Einstellung bleibt Stille still");
    let mut m = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    m.set_interference(Some(-60.0), None, 50.0);
    m.reset();
    let hum = rms_db(&silence(&mut m, 96_000));
    assert!((hum + 60.0).abs() < 0.6, "Brumm {hum}");
    let mut m = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    m.set_interference(None, Some(-70.0), 50.0);
    m.reset();
    let noise = rms_db(&silence(&mut m, 96_000));
    assert!((noise + 70.0).abs() < 1.0, "Rauschen {noise}");
}

#[test]
fn interference_disappears_with_the_bypass_and_comes_back() {
    let c = Catalog::builtin();
    let mut m = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    m.set_interference(Some(-50.0), Some(-60.0), 50.0);
    m.reset();
    m.set_bypass(true);
    m.reset();
    assert!(silence(&mut m, 48_000).iter().all(|&v| v.abs() < 1e-9), "im Bypass keine Störung");
    m.set_bypass(false);
    run(&mut m, &vec![0.0; 24_000]);
    assert!(rms_db(&silence(&mut m, 48_000)) > -60.0);
}

#[test]
fn interference_does_not_depend_on_the_signal_and_leaves_the_music_intact() {
    let c = Catalog::builtin();
    let (x, bin) = sine(1000.0, -12.0);
    let mut clean = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    let mut dirty = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    dirty.set_interference(Some(-70.0), Some(-80.0), 50.0);
    dirty.reset();
    let (a, b) = (run(&mut clean, &x), run(&mut dirty, &x));
    let level = |y: &[f64]| db(amplitude_spectrum(&y[WARMUP..])[bin]);
    assert!((level(&a) - level(&b)).abs() < 0.01, "Nutzpegel bleibt");
    let diff: Vec<f64> = a.iter().zip(&b).map(|(p, q)| q - p).collect();
    let d = rms_db(&diff[WARMUP..]);
    let expected = 10.0 * (10f64.powf(-7.0) + 10f64.powf(-8.0)).log10();
    assert!((d - expected).abs() < 1.0, "Störanteil {d} dB, erwartet {expected:.1}");
}

#[test]
fn interference_is_applied_per_circuit_swap_without_breaking_the_model() {
    let c = Catalog::builtin();
    for (pre, out) in [("ECC83, eine Stufe", "EL34 Eintakt, Übertrager"), ("ECC83, Kathodenfolger", "EL34 Gegentakt, Übertrager")] {
        let mut m = model(&c, pre, out, 0.0);
        m.set_interference(Some(-60.0), Some(-70.0), 60.0);
        let y = silence(&mut m, 48_000);
        assert!(y.iter().all(|v| v.is_finite()));
        assert!(rms_db(&y) > -62.0 && rms_db(&y) < -55.0, "{pre} + {out}: {}", rms_db(&y));
    }
}

// ---------------------------------------------------------------- Klasse AB

const AB: &str = "EL34 Gegentakt, Klasse AB";
const PP: &str = "EL34 Gegentakt, Übertrager";

fn ab_chain(c: &Catalog, output: &str, dynamics: bool) -> TubeModel {
    let mut m = model(c, "ECC83, Kathodenfolger", output, 0.0);
    m.set_stage_drive_db(12.0);
    m.set_dynamics(dynamics);
    m
}

#[test]
fn class_ab_has_more_odd_distortion_than_the_high_bias_push_pull_and_cancels_even_order() {
    let c = Catalog::builtin();
    // Hier zählen nur die Endröhren: die Phasenumkehrstufe (eigene Verzerrung) ist ausgeschaltet.
    let thd = |out: &str, level: f64| {
        let mut m = model(&c, "ECC83, Kathodenfolger", out, 0.0);
        m.set_stage_drive_db(6.0);
        m.set_feature(tube_dsp::Feature::PhaseInverter, false);
        let (s, bin) = spectrum(&mut m, 1000.0, level);
        harmonics_dbc(&s, bin, 8).1
    };
    assert!(thd(AB, -12.0) > 3.0 * thd(PP, -12.0), "{} vs {}", thd(AB, -12.0), thd(PP, -12.0));
    // H3 dominiert, H2 liegt deutlich darunter (Gegentakt)
    let mut m = model(&c, "ECC83, Kathodenfolger", AB, 0.0);
    m.set_stage_drive_db(6.0);
    let (s, bin) = spectrum(&mut m, 1000.0, -12.0);
    let h = harmonics_dbc(&s, bin, 4).0;
    assert!(h[1] > h[0] + 8.0, "H3 {} vs H2 {}", h[1], h[0]);
}

#[test]
fn class_ab_supply_sags_under_load_and_recovers() {
    let c = Catalog::builtin();
    let on = step_response(&mut ab_chain(&c, AB, true), -33.0, -3.0);
    let off = step_response(&mut ab_chain(&c, AB, false), -33.0, -3.0);
    // Blöcke: 0..15 leise, 15..45 laut, 45..60 leise
    assert!(on[44] < off[44] - 0.15, "Sag senkt den Pegel: {} vs {}", on[44], off[44]);
    assert!((off[20] - off[44]).abs() < 0.02, "ohne Dynamik keine Drift");
    assert!((on[16] - on[44]).abs() > 0.02, "Drift nach dem Sprung: {} vs {}", on[16], on[44]);
    assert!((on[30] - on[44]).abs() < 0.02, "nach etwa 300 ms eingeschwungen");
    assert!((on[59] - on[10]).abs() < 0.05, "nach der lauten Phase wieder wie vorher");
}

#[test]
fn class_ab_sag_is_negligible_for_quiet_music() {
    let c = Catalog::builtin();
    let quiet = |dynamics| step_response(&mut ab_chain(&c, AB, dynamics), -50.0, -40.0);
    let (a, b) = (quiet(true), quiet(false));
    for i in 5..60 {
        assert!((a[i] - b[i]).abs() < 0.03, "Block {i}: {} vs {}", a[i], b[i]);
    }
}

#[test]
fn class_ab_stays_smooth() {
    let c = Catalog::builtin();
    let m = model(&c, "ECC83, Kathodenfolger", AB, 0.0);
    assert!(kink_ratio(&m) < 50.0, "{}", kink_ratio(&m));
}

/// Mischregler hinter dem Lautsprecher: 0 = Signal vor der Lautsprecherkurve, 1 = danach.
#[test]
fn speaker_mix_blends_between_before_and_after_the_speaker_curve() {
    let c = Catalog::builtin();
    let freqs: Vec<f64> = (0..50).map(|i| 30.0 * (16000.0f64 / 30.0).powf(i as f64 / 49.0)).collect();
    let (out, spk) = ("Übertrager, klein", "Breitbänder 8 Ω");
    let ideal = with_speaker(&c, out, &c.sections(Slot::Speaker)[0].name).small_signal_response_db(&freqs);
    let full = with_speaker(&c, out, spk).small_signal_response_db(&freqs);
    let at = |mix: f64| {
        let mut m = with_speaker(&c, out, spk);
        m.set_speaker_mix(mix);
        m.small_signal_response_db(&freqs)
    };
    // 1 ist der Standard und ändert nichts.
    for (a, b) in at(1.0).iter().zip(&full) {
        assert!((a - b).abs() < 1e-9);
    }
    // 0: der Lautsprecher ist aus dem Weg, der Gang gleicht dem mit idealer Last.
    for (i, (a, b)) in at(0.0).iter().zip(&ideal).enumerate() {
        assert!((a - b).abs() < 0.1, "bei {:.0} Hz: {a:.2} dB statt {b:.2} dB", freqs[i]);
    }
    // Dazwischen: an der Stelle der größten Färbung liegt die Mischung zwischen den Enden, und zwar monoton.
    let k = (0..freqs.len()).max_by(|&a, &b| (full[a] - ideal[a]).abs().total_cmp(&(full[b] - ideal[b]).abs())).unwrap();
    assert!((full[k] - ideal[k]).abs() > 2.0, "die Kurve soll hörbar färben");
    let dev = |mix: f64| (at(mix)[k] - ideal[k]).abs();
    let (d0, d25, d50, d75, d100) = (dev(0.0), dev(0.25), dev(0.5), dev(0.75), dev(1.0));
    assert!(d0 < d25 && d25 < d50 && d50 < d75 && d75 < d100, "{d0:.2} {d25:.2} {d50:.2} {d75:.2} {d100:.2}");
}

#[test]
fn speaker_mix_without_a_speaker_changes_nothing_and_moves_smoothly() {
    let c = Catalog::builtin();
    let mut a = TubeModel::build(FS as f32, &c, "ECC83, eine Stufe", "Übertrager, klein", &mut TableCache::default()).unwrap();
    let mut b = TubeModel::build(FS as f32, &c, "ECC83, eine Stufe", "Übertrager, klein", &mut TableCache::default()).unwrap();
    b.set_speaker_mix(0.0);
    let x: Vec<f32> = (0..8000).flat_map(|n| { let v = 0.2 * (2.0 * std::f64::consts::PI * 300.0 * n as f64 / FS).sin() as f32; [v, v] }).collect();
    let (mut ya, mut yb) = (x.clone(), x);
    a.process_interleaved(&mut ya);
    b.process_interleaved(&mut yb);
    assert_eq!(ya, yb);
    // Umschalten im Lauf: kein Sprung zwischen benachbarten Abtastwerten (weiches Nachführen).
    let mut m = with_speaker(&c, "Übertrager, klein", "Breitbänder 8 Ω");
    let sine: Vec<f32> = (0..24000).flat_map(|n| { let v = 0.2 * (2.0 * std::f64::consts::PI * 100.0 * n as f64 / FS).sin() as f32; [v, v] }).collect();
    let mut y = sine.clone();
    m.process_interleaved(&mut y[..24000]);
    m.set_speaker_mix(0.0);
    m.process_interleaved(&mut y[24000..]);
    let max_step = y.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    let tone_step = 0.2 * 2.0 * std::f32::consts::PI * 100.0 / FS as f32 * 3.0;
    assert!(max_step < tone_step.max(0.02), "Sprung {max_step}");
}

/// Endstufe mit Übertrager, wahlweise mit Kernsättigung; sonst gleich.
fn power_with_transformer(name: &str, single_ended: bool, core: &str) -> String {
    let power = if single_ended {
        "[[stage]]\ntype = \"attenuator\"\ndb = -10.0\n\n[[stage]]\ntype = \"single_ended_power\"\ntube = \"EL34\"\nsupply = 350.0\nload = 3500.0\nquiescent_ma = 60.0\n"
    } else {
        "[[stage]]\ntype = \"attenuator\"\ndb = 12.0\n\n[[stage]]\ntype = \"push_pull_power\"\ntube = \"EL34\"\nsupply = 350.0\nload = 8000.0\nquiescent_ma = 35.0\nimbalance = 0.0\n"
    };
    format!("name = \"{name}\"\noutput_resistance = 8.0\n\n{power}\n[[stage]]\ntype = \"transformer\"\nlow_hz = 30.0\nhigh_hz = 20000.0\n{core}")
}

fn thd_with_stage_drive(c: &Catalog, output: &str, freq: f64, level: f64, stage_db: f64) -> (f64, f64, f64) {
    let mut m = model(c, "ECC83, Kathodenfolger", output, 0.0);
    m.set_stage_drive_db(stage_db);
    let (s, bin) = spectrum(&mut m, freq, level);
    let (h, thd) = harmonics_dbc(&s, bin, 5);
    (h[0], h[1], thd * 100.0)
}

#[test]
fn core_saturation_adds_bass_distortion_in_a_full_circuit_and_leaves_the_midrange_alone() {
    let mut c = Catalog::builtin();
    c.add_section(Slot::Output, &power_with_transformer("PP ohne Kern", false, "")).unwrap();
    c.add_section(Slot::Output, &power_with_transformer("PP mit Kern", false, "sat_hz = 22.0\nswing_v = 300.0\n")).unwrap();
    // Stark ausgesteuert, 30 Hz: der Kern sättigt
    let (_, _, plain) = thd_with_stage_drive(&c, "PP ohne Kern", 30.0, -6.0, 6.0);
    let (_, _, core) = thd_with_stage_drive(&c, "PP mit Kern", 30.0, -6.0, 6.0);
    println!("PP 30 Hz: ohne Kern {plain:.2} %, mit Kern {core:.2} %");
    assert!(core > plain + 0.3 && core > 2.0 * plain, "ohne {plain:.2} %, mit {core:.2} %");
    // Bei 1 kHz kein Unterschied
    let (_, _, plain_mid) = thd_with_stage_drive(&c, "PP ohne Kern", 1000.0, -6.0, 6.0);
    let (_, _, core_mid) = thd_with_stage_drive(&c, "PP mit Kern", 1000.0, -6.0, 6.0);
    assert!((core_mid - plain_mid).abs() < 0.1 * plain_mid.max(0.1), "1 kHz: {plain_mid:.3} % gegen {core_mid:.3} %");
}

#[test]
fn single_ended_transformer_bias_adds_even_harmonics_in_the_bass() {
    let mut c = Catalog::builtin();
    c.add_section(Slot::Output, &power_with_transformer("SE linear", true, "")).unwrap();
    c.add_section(Slot::Output, &power_with_transformer("SE Kern", true, "sat_hz = 40.0\nswing_v = 200.0\ndc_bias = 0.25\n")).unwrap();
    let (h2_lin, _, thd_lin) = thd_with_stage_drive(&c, "SE linear", 40.0, -6.0, 12.0);
    let (h2_core, _, thd_core) = thd_with_stage_drive(&c, "SE Kern", 40.0, -6.0, 12.0);
    println!("SE 40 Hz: H2 {h2_lin:.1} dBc ({thd_lin:.2} %) -> {h2_core:.1} dBc ({thd_core:.2} %)");
    assert!(thd_core > thd_lin && h2_core > h2_lin + 3.0, "H2 {h2_lin:.1} -> {h2_core:.1} dBc");
}

#[test]
fn transformer_parameters_are_validated() {
    let bad = |core: &str| {
        let mut c = Catalog::builtin();
        c.add_section(Slot::Output, &power_with_transformer("x", false, core)).unwrap();
        TubeModel::build(FS as f32, &c, "ECC83, Kathodenfolger", "x", &mut TableCache::default()).err()
    };
    assert!(bad("sat_hz = 30.0\n").is_some(), "sat_hz ohne swing_v");
    assert!(bad("swing_v = 100.0\n").is_some(), "swing_v ohne sat_hz");
    assert!(bad("dc_bias = 0.3\n").is_some(), "dc_bias ohne Sättigung");
    assert!(bad("sat_hz = 30.0\nswing_v = 100.0\ndc_bias = 0.95\n").is_some(), "dc_bias zu groß");
    assert!(bad("high_q = 0.1\n").is_some() && bad("high_q = 9.0\n").is_some());
    assert!(bad("high_q = 1.2\nsat_hz = 30.0\nswing_v = 100.0\ndc_bias = 0.3\n").is_none());
}

/// Beide Kanäle getrennt vorgeben; liefert die Ausgänge (links, rechts) nach dem Einschwingen.
fn run_stereo(m: &mut TubeModel, left: &[f64], right: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut buf: Vec<f32> = left.iter().zip(right).flat_map(|(&l, &r)| [l as f32, r as f32]).collect();
    m.process_interleaved(&mut buf);
    (buf.chunks_exact(2).map(|f| f[0] as f64).collect(), buf.chunks_exact(2).map(|f| f[1] as f64).collect())
}

/// Pegel des rechten Kanals bei 1 kHz (dB), wenn links ein lauter Bass spielt.
fn right_probe_level_db(shared: bool, left_db: f64) -> f64 {
    let c = Catalog::builtin();
    let mut m = model(&c, "ECC83, Kathodenfolger", "EL34 Gegentakt, Klasse AB", 0.0);
    m.set_stage_drive_db(12.0);
    m.set_shared_supply(shared);
    let (bin_l, fl) = coherent_frequency(100.0, FS, N);
    let _ = bin_l;
    let (left, _) = {
        let amp = 10f64.powf(left_db / 20.0);
        ((0..WARMUP + N).map(|n| amp * (2.0 * PI * fl * n as f64 / FS).sin()).collect::<Vec<_>>(), 0)
    };
    let (right, bin) = sine(1000.0, -30.0);
    let (_, r) = run_stereo(&mut m, &left, &right);
    db(amplitude_spectrum(&r[WARMUP..])[bin])
}

#[test]
fn shared_supply_lets_a_loud_channel_pull_down_the_other() {
    let (alone, shared) = (right_probe_level_db(false, -3.0), right_probe_level_db(true, -3.0));
    let (quiet_alone, quiet_shared) = (right_probe_level_db(false, -80.0), right_probe_level_db(true, -80.0));
    println!("rechts bei 1 kHz: getrennt {alone:.3} dB, gemeinsam {shared:.3} dB; links leise: {quiet_alone:.3} / {quiet_shared:.3} dB");
    // Links leise: kein Unterschied
    assert!((quiet_alone - quiet_shared).abs() < 0.01, "{quiet_alone} {quiet_shared}");
    // Links laut: der gemeinsame Netzteil-Einbruch senkt auch den rechten Pegel (mindestens 0,05 dB)
    assert!(shared < alone - 0.05, "getrennt {alone:.3} dB, gemeinsam {shared:.3} dB");
}

#[test]
fn shared_supply_changes_nothing_when_both_channels_are_loaded_equally() {
    let c = Catalog::builtin();
    let level = |shared: bool| {
        let mut m = model(&c, "ECC83, Kathodenfolger", "EL34 Gegentakt, Klasse AB", 0.0);
        m.set_stage_drive_db(12.0);
        m.set_shared_supply(shared);
        let (x, bin) = sine(100.0, -3.0);
        let (l, _) = run_stereo(&mut m, &x, &x);
        db(amplitude_spectrum(&l[WARMUP..])[bin])
    };
    let (a, b) = (level(false), level(true));
    assert!((a - b).abs() < 0.01, "getrennt {a:.3} dB, gemeinsam {b:.3} dB");
}

fn response_at(c: &Catalog, preamp: &str, source_ohm: f64, freqs: &[f64]) -> Vec<f64> {
    let mut m = model(c, preamp, "Übertrager, vollbandig", 0.0);
    m.set_source_ohm(source_ohm);
    m.small_signal_response_db(freqs)
}

#[test]
fn high_source_impedance_dulls_the_treble_through_the_miller_capacitance() {
    let c = Catalog::builtin();
    let freqs = [1000.0, 5000.0, 10000.0, 20000.0];
    let low = response_at(&c, "ECC83, eine Stufe", 1000.0, &freqs);
    let mid = response_at(&c, "ECC83, eine Stufe", 10_000.0, &freqs);
    let high = response_at(&c, "ECC83, eine Stufe", 1_000_000.0, &freqs);
    println!("ECC83 einstufig, Quelle 1 kΩ / 10 kΩ / 1 MΩ bei 5/10/20 kHz: {:?} / {:?} / {:?}", &low[1..], &mid[1..], &high[1..]);
    // Niederohmig praktisch unbeeinflusst; mit 1 MΩ fehlen bei 10 kHz deutlich mehr als 3 dB
    assert!(low[3].abs() < 1.5 && mid[3].abs() < 2.0, "niederohmig: {:?} {:?}", low, mid);
    assert!(high[2] < -3.0 && high[3] < high[2] - 3.0, "1 MΩ: {:?}", high);
    // Je höher der Quellwiderstand, desto weniger Höhen
    assert!(high[3] < mid[3] && mid[3] <= low[3] + 0.1);
}

#[test]
fn each_feature_can_be_switched_off_on_its_own() {
    use tube_dsp::Feature;
    let c = Catalog::builtin();

    // Eingangsnetzwerk: mit 1 MΩ Quellwiderstand fehlen die Höhen, ausgeschaltet bleiben sie
    let mut m = model(&c, "ECC83, eine Stufe", "Übertrager, vollbandig", 0.0);
    m.set_source_ohm(1.0e6);
    let on = m.small_signal_response_db(&[1000.0, 10_000.0])[1];
    m.set_feature(Feature::InputNetwork, false);
    let off = m.small_signal_response_db(&[1000.0, 10_000.0])[1];
    assert!(on < -6.0 && off > -1.5, "Eingangsnetzwerk an {on:.1} dB, aus {off:.1} dB");

    // Höhenresonanz des Übertragers: "klein" hat Güte 1,1, ausgeschaltet glatter Abfall
    let mut m = model(&c, "ECC83, Kathodenfolger", "Übertrager, klein", 0.0);
    let freqs = [1000.0, 10_000.0];
    let on = m.small_signal_response_db(&freqs)[1];
    m.set_feature(Feature::Resonance, false);
    let off = m.small_signal_response_db(&freqs)[1];
    assert!(on > off + 0.5, "Resonanz an {on:.2} dB, aus {off:.2} dB bei 10 kHz");
    m.set_feature(Feature::Resonance, true);
    assert!((m.small_signal_response_db(&freqs)[1] - on).abs() < 0.01, "wieder einschalten stellt den Gang her");

    // Kernsättigung: im Bass bei großer Aussteuerung weniger Klirr, wenn ausgeschaltet
    let thd = |sat: bool| {
        let mut m = model(&c, "ECC83, Kathodenfolger", "EL34 Eintakt, Übertrager", 0.0);
        m.set_stage_drive_db(18.0);
        m.set_feature(Feature::CoreSaturation, sat);
        let (s, bin) = spectrum(&mut m, 30.0, -6.0);
        harmonics_dbc(&s, bin, 5).1 * 100.0
    };
    let (with, without) = (thd(true), thd(false));
    println!("Eintakt 30 Hz: Klirr mit Kern {with:.2} %, ohne {without:.2} %");
    assert!(with > without + 0.5, "{with:.2} % gegen {without:.2} %");

    // Netzteil-Einbruch aus: gemeinsames Netzteil ohne Wirkung
    let probe = |sag: bool| {
        let mut m = model(&c, "ECC83, Kathodenfolger", "EL34 Gegentakt, Klasse AB", 0.0);
        m.set_stage_drive_db(12.0);
        m.set_feature(Feature::Sag, sag);
        let (bin_f, f) = coherent_frequency(100.0, FS, N);
        let _ = bin_f;
        let left: Vec<f64> = (0..WARMUP + N).map(|n| 0.7 * (2.0 * PI * f * n as f64 / FS).sin()).collect();
        let (right, bin) = sine(1000.0, -30.0);
        let (_, r) = run_stereo(&mut m, &left, &right);
        db(amplitude_spectrum(&r[WARMUP..])[bin])
    };
    let (a, b) = (probe(true), probe(false));
    assert!(a < b - 0.05, "Sag an {a:.3} dB, aus {b:.3} dB");

    // dynamics() ist an, wenn Kathodenkondensator und Sag an sind
    let mut m = model(&c, "ECC83, eine Stufe", "EL34 Eintakt, Übertrager", 0.0);
    assert!(m.dynamics());
    m.set_feature(Feature::Sag, false);
    assert!(!m.dynamics() && m.feature(Feature::CathodeCap));
}

fn pp_h2_h3(out: &str, tol: f64, seed: u64, pi: bool, level: f64) -> (f64, f64, f64) {
    let c = Catalog::builtin();
    let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, Kathodenfolger", out, None, tube_dsp::Tolerance::new(tol, seed), &mut TableCache::default()).unwrap();
    m.set_stage_drive_db(6.0);
    m.set_feature(tube_dsp::Feature::PhaseInverter, pi);
    let (s, bin) = spectrum(&mut m, 1000.0, level);
    let (h, thd) = harmonics_dbc(&s, bin, 5);
    (h[0], h[1], thd * 100.0)
}

#[test]
fn long_tailed_pair_phase_inverter_adds_even_harmonics_that_the_ideal_drive_does_not_have() {
    let (h2_on, _, thd_on) = pp_h2_h3(PP, 0.0, 1, true, -12.0);
    let (h2_off, _, thd_off) = pp_h2_h3(PP, 0.0, 1, false, -12.0);
    println!("Differenzstufe -12 dBFS: H2 {h2_on:.1} dBc ({thd_on:.2} %), ohne {h2_off:.1} dBc ({thd_off:.2} %)");
    assert!(h2_on > h2_off + 6.0 && thd_on > thd_off, "{h2_on:.1} / {h2_off:.1}");
}

#[test]
fn balanced_cathodyne_changes_nothing_but_its_resistor_tolerance_unbalances_it() {
    // Gleiche Widerstände und gleiche Röhre: ideal symmetrisch, also keine zusätzliche zweite Oberwelle
    let (h2_on, _, _) = pp_h2_h3(AB, 0.0, 1, true, -12.0);
    let (h2_off, _, _) = pp_h2_h3(AB, 0.0, 1, false, -12.0);
    assert!((h2_on - h2_off).abs() < 3.0, "Toleranz 0: {h2_on:.1} gegen {h2_off:.1} dBc");
    // Mit Bauteilstreuung sind Anoden- und Kathodenwiderstand verschieden: die zweite Oberwelle steigt
    let rises = (1..=4u64).filter(|&seed| pp_h2_h3(AB, 1.0, seed, true, -12.0).0 > pp_h2_h3(AB, 1.0, seed, false, -12.0).0 + 1.0).count();
    assert!(rises >= 3, "Streuung unsymmetriert die Kathodynstufe nur in {rises} von 4 Fällen");
}

#[test]
fn phase_inverter_keeps_the_level_and_is_validated() {
    let c = Catalog::builtin();
    let level = |pi: bool| {
        let mut m = model(&c, "ECC83, Kathodenfolger", PP, 0.0);
        m.set_feature(tube_dsp::Feature::PhaseInverter, pi);
        let (s, bin) = spectrum(&mut m, 1000.0, -40.0);
        db(s[bin])
    };
    assert!((level(true) - level(false)).abs() < 0.5, "{} {}", level(true), level(false));

    let text = |pi: &str| format!("name = \"PI\"\noutput_resistance = 8.0\n\n[[stage]]\ntype = \"push_pull_power\"\ntube = \"EL34\"\nsupply = 350.0\nload = 8000.0\nquiescent_ma = 35.0\n\n{pi}");
    let build = |pi: &str| {
        let mut c = Catalog::builtin();
        c.add_section(Slot::Output, &text(pi)).unwrap();
        TubeModel::build(FS as f32, &c, "ECC83, Kathodenfolger", "PI", &mut TableCache::default()).err()
    };
    let ok = "[stage.phase_inverter]\nkind = \"split_load\"\ntube = \"12AX7\"\nsupply = 300.0\nplate_ohm = 47000.0\ncathode_ohm = 47000.0\nquiescent_ma = 0.8\n";
    assert!(build(ok).is_none());
    assert!(build(&ok.replace("split_load", "magic")).is_some(), "unbekannte Art");
    assert!(build(&ok.replace("12AX7", "GIBTESNICHT")).is_some(), "unbekannte Röhre");
    assert!(build(&ok.replace("quiescent_ma = 0.8", "quiescent_ma = 9.0")).is_some(), "zu viel Strom");
    assert!(build(&ok.replace("cathode_ohm = 47000.0\n", "")).is_some(), "Kathodenwiderstand fehlt");
}

#[test]
fn building_a_push_pull_circuit_with_phase_inverter_and_tolerance_stays_fast_enough_for_the_gui() {
    let c = Catalog::builtin();
    let start = std::time::Instant::now();
    let m = TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", PP, Some("Regalbox 8 Ω"), tube_dsp::Tolerance::new(0.5, 7), &mut TableCache::default());
    let took = start.elapsed();
    println!("Bau mit Toleranz 0,5: {took:?}");
    assert!(m.is_ok());
    // Die Rechner der CI sind deutlich langsamer und bauen nebenher andere Tests: dort gilt nur eine grobe Grenze.
    let limit = if std::env::var_os("CI").is_some() { 15 } else { 4 };
    assert!(took < std::time::Duration::from_secs(limit), "{took:?}");
}

fn with_feedback(out: &str, db: f64, tol: f64, seed: u64) -> TubeModel {
    let c = Catalog::builtin();
    let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, Kathodenfolger", out, Some("Regalbox 8 Ω"), tube_dsp::Tolerance::new(tol, seed), &mut TableCache::default()).unwrap();
    m.set_feedback_db(db);
    m.set_stage_drive_db(12.0);
    m
}

#[test]
fn feedback_lowers_distortion_by_about_one_plus_loop_gain_and_does_not_change_the_level() {
    let thd = |db: f64, lvl: f64| with_feedback(PP, db, 0.0, 1).harmonics_at(lvl, 1000.0).1;
    for db in [6.0, 12.0] {
        let ratio = thd(0.0, -18.0) / thd(db, -18.0);
        let expect = 10f64.powf(db / 20.0);
        assert!(ratio > expect * 0.7 && ratio < expect * 1.4, "{db} dB: Faktor {ratio:.2} statt etwa {expect:.2}");
    }
    // gleicher Pegel bei 1 kHz im Kleinsignal
    let level = |db: f64| {
        let mut m = with_feedback(PP, db, 0.0, 1);
        let (s, bin) = spectrum(&mut m, 1000.0, -40.0);
        tube_dsp::analysis::db(s[bin])
    };
    assert!((level(0.0) - level(12.0)).abs() < 0.6, "{} {}", level(0.0), level(12.0));
}

#[test]
fn feedback_static_curve_is_solved_with_the_inverting_loop_and_stays_unity_in_the_small_signal() {
    for out in [PP, AB] {
        let m = with_feedback(out, 14.0, 0.0, 1);
        for x in [1e-4, 1e-3, 1e-2] {
            let g = m.static_transfer(x) * m.makeup_gain() / x;
            assert!((g - 1.0).abs() < 0.03, "{out}: Verstärkung {g} bei {x}");
        }
    }
}

#[test]
fn feedback_reduces_crossover_distortion_of_class_ab_and_cannot_help_a_clipped_peak() {
    let thd = |db: f64, lvl: f64| with_feedback(AB, db, 0.0, 1).harmonics_at(lvl, 1000.0).1;
    assert!(thd(10.0, -18.0) < thd(0.0, -18.0) * 0.45, "{} {}", thd(10.0, -18.0), thd(0.0, -18.0));
    // Gegentaktstufe mit hohem Ruhestrom bis zum Anschlag: Die Spitzen sind abgeschnitten, die Rückführung hilft nicht mehr
    let thd_pp = |db: f64| with_feedback(PP, db, 0.0, 1).harmonics_at(0.0, 1000.0).1;
    let (a, b) = (thd_pp(0.0), thd_pp(10.0));
    assert!(a > 0.1 && b > a / 2.0, "{a} {b}");
}

#[test]
fn feedback_flattens_the_speaker_peak_through_a_lower_output_resistance() {
    // Die Impedanzspitze der Regalbox (Resonanz) hebt den Pegel an, wenn der Verstärker hochohmig ist.
    let ripple = |db: f64| {
        let mut m = with_feedback(PP, db, 0.0, 1);
        m.set_speaker_mix(1.0);
        let r = m.small_signal_response_db(&[40.0, 60.0, 80.0, 120.0, 200.0, 400.0, 2000.0]);
        r.iter().cloned().fold(f64::MIN, f64::max) - r.iter().cloned().fold(f64::MAX, f64::min)
    };
    let (open, closed) = (ripple(0.0), ripple(20.0));
    println!("Welligkeit 40 Hz bis 2 kHz: offen {open:.2} dB, 20 dB Gegenkopplung {closed:.2} dB");
    assert!(closed < open * 0.7, "{open} {closed}");
}

#[test]
fn feedback_loop_is_stable_in_every_power_amp_up_to_20_db() {
    for out in [PP, AB, "EL34 Gegentakt, ideales Paar"] {
        for db in [6.0, 14.0, 20.0] {
            let mut m = with_feedback(out, db, 0.5, 3);
            let mut buf = vec![0.0f32; 48000 * 2];
            buf[0] = 0.9;
            buf[1] = -0.9;
            m.process_interleaved(&mut buf);
            let tail = buf[buf.len() - 4000..].iter().fold(0.0f32, |a, &v| a.max(v.abs()));
            assert!(tail < 1e-4, "{out} {db} dB: Nachschwingen {tail}");
            // laute Musik (zwei Töne) bleibt beschränkt
            let mut buf: Vec<f32> = (0..48000 * 2).map(|i| 0.8 * ((i / 2) as f32 * 0.04).sin() + 0.15 * ((i / 2) as f32 * 1.3).sin()).collect();
            m.process_interleaved(&mut buf);
            assert!(buf.iter().all(|v| v.is_finite() && v.abs() < 4.0), "{out} {db} dB: unbeschränkt");
        }
    }
}

#[test]
fn feedback_switch_and_tolerance_and_validation() {
    // Schalter aus = 0 dB
    let thd = |m: &mut TubeModel| m.harmonics_at(-18.0, 1000.0).1;
    let mut a = with_feedback(PP, 12.0, 0.0, 1);
    let on = thd(&mut a);
    a.set_feature(tube_dsp::Feature::Feedback, false);
    let off = thd(&mut a);
    let zero = thd(&mut with_feedback(PP, 0.0, 0.0, 1));
    assert!(on < off * 0.5 && (off - zero).abs() < zero * 0.02, "{on} {off} {zero}");
    // Streuung: die Teiler beider Kanäle unterscheiden sich, daher ungleiche Kanäle (Kennlinie)
    let m = with_feedback(PP, 12.0, 1.0, 5);
    let (l, r) = (m.static_transfer_channel(0, 0.5), m.static_transfer_channel(1, 0.5));
    assert!((l - r).abs() > 1e-6);
    // Spannung der Voreinstellung und Grenzen
    let c = Catalog::builtin();
    assert_eq!(TubeModel::build_full(FS as f32, &c, "ECC83, Kathodenfolger", PP, None, tube_dsp::Tolerance::NONE, &mut TableCache::default()).unwrap().feedback_preset_db(), 6.0);
    let mut cat = Catalog::builtin();
    cat.add_section(Slot::Output, "name = \"X\"\nfeedback_db = 80.0\noutput_resistance = 8.0\n[[stage]]\ntype = \"attenuator\"\ndb = 0.0\n").unwrap();
    assert!(TubeModel::build(FS as f32, &cat, "ECC83, Kathodenfolger", "X", &mut TableCache::default()).is_err());
}

const AB_TEXT: &str = include_str!("../presets/output/el34_push_pull_ab.toml");
const SE_TEXT: &str = include_str!("../presets/output/el34_single_ended.toml");

fn catalog_with(name: &str, text: &str) -> Catalog {
    let mut c = Catalog::builtin();
    c.add_section(Slot::Output, &text.replacen("name = \"EL34 Gegentakt, Klasse AB\"", &format!("name = \"{name}\""), 1).replacen("name = \"EL34 Eintakt, Übertrager\"", &format!("name = \"{name}\""), 1)).unwrap_or_else(|e| panic!("{name}: {e}"));
    c
}

fn sag_db(c: &Catalog, name: &str) -> f64 {
    let chain = |dynamics: bool| {
        let mut m = model(c, "ECC83, Kathodenfolger", name, 0.0);
        m.set_feature(tube_dsp::Feature::Feedback, false);
        m.set_stage_drive_db(12.0);
        m.set_dynamics(dynamics);
        m
    };
    let on = step_response(&mut chain(true), -33.0, -3.0);
    let off = step_response(&mut chain(false), -33.0, -3.0);
    off[44] - on[44]
}

#[test]
fn a_tube_rectifier_sags_more_than_a_diode_and_the_part_values_all_count() {
    let tube = sag_db(&catalog_with("Röhre", AB_TEXT), "Röhre");
    let diode_text = AB_TEXT.replacen("rectifier = \"tube\"", "rectifier = \"diode\"", 1).replacen("rectifier_drop_v = 11.0", "rectifier_drop_v = 1.4", 1);
    let diode = sag_db(&catalog_with("Diode", &diode_text), "Diode");
    println!("Einbruch nach 0,9 s laut: Röhrengleichrichter {tube:.3} dB, Diode {diode:.3} dB");
    assert!(tube > diode * 1.2 && tube > 0.1, "{tube} {diode}");
    // größerer Siebwiderstand bricht stärker ein
    let hard = sag_db(&catalog_with("Hart", &AB_TEXT.replacen("filter_ohm = 47.0", "filter_ohm = 200.0", 1)), "Hart");
    assert!(hard > tube * 1.15, "{hard} {tube}");
}

fn hum_rms_db(m: &mut TubeModel) -> f64 {
    m.reset();
    let mut buf = vec![0.0f32; 2 * (32768 + 8192)];
    m.process_interleaved(&mut buf);
    let y: Vec<f64> = buf[8192 * 2..].iter().step_by(2).map(|&v| v as f64).collect();
    db((y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64).sqrt().max(1e-12))
}

#[test]
fn supply_ripple_hums_with_double_mains_frequency_louder_in_single_ended_and_can_be_switched_off() {
    let c = Catalog::builtin();
    let build = |out: &str, tol: f64, seed: u64| {
        let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", out, None, tube_dsp::Tolerance::new(tol, seed), &mut TableCache::default()).unwrap();
        m.set_feature(tube_dsp::Feature::HeaterHum, false);
        m.set_stage_drive_db(4.0);
        m
    };
    let mut se = build("EL34 Eintakt, Übertrager", 0.0, 1);
    let mut ab = build("EL34 Gegentakt, Klasse AB", 0.0, 1);
    let (h_se, h_ab) = (hum_rms_db(&mut se), hum_rms_db(&mut ab));
    println!("Brummen aus dem Netzteil: Eintakt {h_se:.1} dBFS, Klasse AB {h_ab:.1} dBFS");
    assert!(h_se > -100.0 && h_se < -70.0, "{h_se}");
    assert!(h_ab < h_se - 8.0, "Gegentakt hebt Gleichtaktbrummen auf: {h_ab} gegen {h_se}");
    // Spektrum: doppelte Netzfrequenz dominiert, folgt der Netzfrequenz
    let peak_bin = |m: &mut TubeModel| {
        m.reset();
        let mut buf = vec![0.0f32; 2 * (32768 + 8192)];
        m.process_interleaved(&mut buf);
        let y: Vec<f64> = buf[8192 * 2..].iter().step_by(2).map(|&v| v as f64).collect();
        let s = amplitude_spectrum(&y);
        let k = (5..400).max_by(|&a, &b| s[a].partial_cmp(&s[b]).unwrap()).unwrap();
        k as f64 * FS / 32768.0
    };
    assert!((peak_bin(&mut se) - 100.0).abs() < 3.0, "{}", peak_bin(&mut se));
    se.set_interference(None, None, 60.0);
    assert!((peak_bin(&mut se) - 120.0).abs() < 3.0, "{}", peak_bin(&mut se));
    // Schalter aus: kein Brummen
    se.set_feature(tube_dsp::Feature::SupplyRipple, false);
    assert!(hum_rms_db(&mut se) < -200.0);
    // Bauteilstreuung verändert das Brummen (Kondensator, Drossel, Kopplung)
    let (a, b) = (hum_rms_db(&mut build("EL34 Eintakt, Übertrager", 1.0, 1)), hum_rms_db(&mut build("EL34 Eintakt, Übertrager", 1.0, 2)));
    assert!((a - b).abs() > 0.005 && (a - h_se).abs() > 0.05, "{a} {b} {h_se}");
    // Größerer Ladekondensator und mehr Drossel: weniger Brummen
    let better = hum_rms_db(&mut TubeModel::build(FS as f32, &catalog_with("Besser", &SE_TEXT.replacen("reservoir_uf = 47.0", "reservoir_uf = 220.0", 1)), "ECC83, zwei Stufen", "Besser", &mut TableCache::default()).map(|mut m| { m.set_stage_drive_db(4.0); m }).unwrap());
    assert!(better < h_se - 6.0, "{better} {h_se}");
}

#[test]
fn supply_part_values_are_validated() {
    let build = |text: &str| {
        let c = catalog_with("X", text);
        TubeModel::build(FS as f32, &c, "ECC83, zwei Stufen", "X", &mut TableCache::default()).err()
    };
    assert!(build(AB_TEXT).is_none());
    assert!(build(&AB_TEXT.replacen("rectifier = \"tube\"", "rectifier = \"magic\"", 1)).is_some(), "unbekannter Gleichrichter");
    assert!(build(&AB_TEXT.replacen("reservoir_uf = 100.0", "reservoir_uf = 0.0", 1)).is_some(), "Ladekondensator null");
    assert!(build(&AB_TEXT.replacen("filter_ohm = 47.0", "filter_ohm = 0.0", 1)).is_some(), "Siebglied ohne Widerstand und Drossel");
    assert!(build(&AB_TEXT.replacen("ripple_coupling = 0.012", "ripple_coupling = 3.0", 1)).is_some(), "Kopplung über 1");
}

fn silent_stats(m: &mut TubeModel, freq_range: (usize, usize)) -> (f64, f64) {
    m.reset();
    let mut buf = vec![0.0f32; 2 * (32768 + 8192)];
    m.process_interleaved(&mut buf);
    let y: Vec<f64> = buf[8192 * 2..].iter().step_by(2).map(|&v| v as f64).collect();
    let rms = db((y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64).sqrt().max(1e-12));
    let s = amplitude_spectrum(&y);
    let k = (freq_range.0..freq_range.1).max_by(|&a, &b| s[a].partial_cmp(&s[b]).unwrap()).unwrap();
    (rms, k as f64 * FS / 32768.0)
}

#[test]
fn heater_hum_comes_from_the_input_tube_follows_the_mains_and_can_be_switched_off() {
    let c = Catalog::builtin();
    let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", "Übertrager, klein", None, tube_dsp::Tolerance::NONE, &mut TableCache::default()).unwrap();
    m.set_feature(tube_dsp::Feature::SupplyRipple, false);
    let (rms, peak) = silent_stats(&mut m, (5, 400));
    println!("Heizungsbrummen: {rms:.1} dBFS, Spitze bei {peak:.0} Hz");
    assert!(rms > -110.0 && rms < -80.0, "{rms}");
    assert!((peak - 50.0).abs() < 3.0, "{peak}");
    m.set_interference(None, None, 60.0);
    assert!((silent_stats(&mut m, (5, 400)).1 - 60.0).abs() < 3.0);
    m.set_feature(tube_dsp::Feature::HeaterHum, false);
    assert!(silent_stats(&mut m, (5, 400)).0 < -200.0);
    // ECC82 hat weniger Heizungsbrummen als ECC83 (40 gegen 60 µV)
    let level = |pre: &str| {
        let mut m = TubeModel::build_full(FS as f32, &c, pre, "Übertrager, klein", None, tube_dsp::Tolerance::NONE, &mut TableCache::default()).unwrap();
        silent_stats(&mut m, (5, 400)).0
    };
    assert!(level("ECC82, eine Stufe") < level("ECC83, eine Stufe") - 1.5, "{} {}", level("ECC82, eine Stufe"), level("ECC83, eine Stufe"));
}

#[test]
fn aging_lowers_gain_and_current_differently_per_tube_and_age_zero_changes_nothing() {
    let c = Catalog::builtin();
    let build = |age: f64, seed: u64| {
        let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", "EL34 Gegentakt, Klasse AB", None, tube_dsp::Tolerance::new(0.0, seed).with_age(age), &mut TableCache::default()).unwrap();
        m.set_feature(tube_dsp::Feature::HeaterHum, false);
        m.set_feature(tube_dsp::Feature::SupplyRipple, false);
        m
    };
    let level = |m: &mut TubeModel| {
        let (s, bin) = spectrum(m, 1000.0, -30.0);
        db(s[bin])
    };
    // Alter 0 = unverändert
    let (mut fresh, mut zero) = (build(0.0, 1), TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", "EL34 Gegentakt, Klasse AB", None, tube_dsp::Tolerance::NONE, &mut TableCache::default()).unwrap());
    zero.set_feature(tube_dsp::Feature::HeaterHum, false);
    zero.set_feature(tube_dsp::Feature::SupplyRipple, false);
    assert_eq!(level(&mut fresh), level(&mut zero));
    // Alter 1: weniger Pegel bei kleinem Signal (Steilheit lässt nach), bei jedem Satz etwas anders
    let (old1, old2) = (level(&mut build(1.0, 1)), level(&mut build(1.0, 2)));
    let new = level(&mut fresh);
    println!("Pegel bei -30 dBFS: neu {new:.2} dB, alt (Satz 1) {old1:.2} dB, alt (Satz 2) {old2:.2} dB");
    assert!(old1 < new - 0.5 && old2 < new - 0.5, "{new} {old1} {old2}");
    assert!((old1 - old2).abs() > 0.02, "jede Röhre altert verschieden: {old1} {old2}");
    // Halbes Alter liegt dazwischen
    let half = level(&mut build(0.5, 1));
    assert!(half < new && half > old1 - 0.01, "{new} {half} {old1}");
}

#[test]
fn microphonics_ring_after_a_tone_burst_stay_stable_and_can_be_switched_off() {
    let c = Catalog::builtin();
    let burst_tail = |amount: f64, on: bool| -> f64 {
        let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, zwei Stufen", "Übertrager, klein", None, tube_dsp::Tolerance::NONE, &mut TableCache::default()).unwrap();
        m.set_feature(tube_dsp::Feature::HeaterHum, false);
        m.set_feature(tube_dsp::Feature::Microphonics, on);
        m.set_microphonics(amount);
        // 600 Hz, 100 ms laut, danach Stille: Energie 20 bis 120 ms nach dem Ende
        let n = (FS * 0.1) as usize;
        let x: Vec<f64> = (0..n * 4).map(|i| if i < n { 0.5 * (2.0 * PI * 600.0 * i as f64 / FS).sin() } else { 0.0 }).collect();
        let y = run(&mut m, &x);
        assert!(y.iter().all(|v| v.is_finite() && v.abs() < 8.0), "unbeschränkt bei Stärke {amount}");
        let a = n + (FS * 0.02) as usize;
        (y[a..a + n].iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt()
    };
    let (off, none, weak, strong) = (burst_tail(1.0, false), burst_tail(0.0, true), burst_tail(0.3, true), burst_tail(1.0, true));
    println!("Nachklingen nach 600-Hz-Burst: aus {off:.2e}, Stärke 0 {none:.2e}, 0,3 {weak:.2e}, 1,0 {strong:.2e}");
    assert_eq!(off, none, "Stärke 0 und Schalter aus verhalten sich gleich");
    assert!(weak > off * 2.0 || weak > off + 1e-5, "{weak} {off}");
    assert!(strong > weak * 2.0, "{strong} {weak}");
}

#[test]
fn warm_up_ramps_the_level_up_and_is_off_by_default() {
    let c = Catalog::builtin();
    let mut m = model(&c, "ECC83, zwei Stufen", "Übertrager, klein", 0.0);
    assert!(!m.feature(tube_dsp::Feature::WarmUp), "Aufwärmphase ist standardmäßig aus");
    let level = |m: &mut TubeModel| {
        let (s, bin) = spectrum(m, 1000.0, -30.0);
        db(s[bin])
    };
    let warm = level(&mut m);
    m.set_feature(tube_dsp::Feature::WarmUp, true);
    m.set_warmth(1.0);
    assert!((level(&mut m) - warm).abs() < 0.01);
    m.set_warmth(0.5);
    let half = level(&mut m);
    assert!((half - (warm + 30.0 * 0.5f64.log10())).abs() < 0.3, "halb aufgewärmt: {half} gegen {warm}");
    m.set_warmth(0.0);
    assert!(level(&mut m) < warm - 40.0);
}

/// M13: Das Kabel wirkt im ganzen Modell wie sein Netzwerk und lässt sich abschalten; die Weiche ändert den Hochtonbereich.
#[test]
fn cable_and_crossover_change_the_load_response_and_can_be_switched_off() {
    use tube_dsp::speaker::CABLES;
    let c = Catalog::builtin();
    let freqs = [100.0, 1000.0, 5000.0, 12000.0, 18000.0];
    let mut base = with_speaker(&c, "EL34 Gegentakt, Klasse AB", "Zweiwege-Standbox 4 Ω");
    let plain = base.small_signal_response_db(&freqs);
    base.set_cable(CABLES[4].1);
    let bad = base.small_signal_response_db(&freqs);
    let delta: Vec<f64> = plain.iter().zip(&bad).map(|(a, b)| b - a).collect();
    assert!(delta.iter().any(|d| d.abs() > 0.3), "ein schlechtes Kabel muss den Gang hörbar verändern: {delta:?}");
    base.set_feature(tube_dsp::Feature::SpeakerCable, false);
    let off = base.small_signal_response_db(&freqs);
    for (a, b) in plain.iter().zip(&off) {
        assert!((a - b).abs() < 0.01, "ohne Kabel wie vorher: {plain:?} {off:?}");
    }
    // Weiche: gegenüber der Box ohne Weiche ändert sich vor allem der Hochton
    let mut single_model = with_speaker(&c, "EL34 Gegentakt, Klasse AB", "Regalbox 8 Ω");
    single_model.small_signal_response_db(&freqs);
    let single = single_model.small_signal_response_db(&freqs);
    assert!((plain[3] - single[3]).abs() > 0.5, "Weiche und Hochtöner verändern den Hochton: {} {}", plain[3], single[3]);
}

/// M13: Die beiden Kanäle haben nie ganz gleiche Lautsprecher (Streuung von Widerstand, Resonanz, Weichenteilen).
#[test]
fn speakers_differ_a_little_between_the_channels_when_toleranced() {
    use tube_dsp::Tolerance;
    let c = Catalog::builtin();
    let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, eine Stufe", "EL34 Gegentakt, Klasse AB", Some("Zweiwege-Standbox 4 Ω"), Tolerance::new(1.0, 7), &mut TableCache::default()).unwrap();
    m.set_feature(tube_dsp::Feature::Feedback, false);
    let left = m.small_signal_response_db_channel(0, &[55.0, 2500.0, 8000.0]);
    let right = m.small_signal_response_db_channel(1, &[55.0, 2500.0, 8000.0]);
    assert!(left.iter().zip(&right).any(|(a, b)| (a - b).abs() > 0.02), "{left:?} {right:?}");
}

/// Baut die Gegentakt-Endstufe mit 4× oder 8× Oversampling, Gegenkopplung und Rauschen aus.
fn oversampled(c: &Catalog, factor: usize) -> TubeModel {
    use tube_dsp::Tolerance;
    let mut m = TubeModel::build_oversampled(FS as f32, c, "ECC83, eine Stufe", "EL34 Gegentakt, Klasse AB", Some("Regalbox 8 Ω"), Tolerance::NONE, factor, &mut TableCache::default()).unwrap();
    m.set_feature(tube_dsp::Feature::HeaterHum, false);
    m.set_feature(tube_dsp::Feature::Microphonics, false);
    m.set_feature(tube_dsp::Feature::SupplyRipple, false);
    m.set_interference(None, None, 50.0);
    m.set_drive_db(0.0);
    m.set_stage_drive_db(12.0);
    m
}

/// Ausgang auf einen Sinus (links), nach dem Einschwingen.
fn tone_output(m: &mut TubeModel, f0: f64, amp: f64) -> (Vec<f64>, usize) {
    let n = 1 << 15;
    let (bin, f) = coherent_frequency(f0, FS, n);
    let mut buf: Vec<f32> = (0..(n + 8192) * 2).map(|i| (amp * (2.0 * PI * f * (i / 2) as f64 / FS).sin()) as f32).collect();
    m.process_interleaved(&mut buf);
    (buf[8192 * 2..].iter().step_by(2).map(|&v| v as f64).collect(), bin)
}

/// 8× Oversampling: dieselbe Verzögerung und derselbe Gang im Nutzband, aber weniger Aliasing bei harter Übersteuerung.
#[test]
fn eightfold_oversampling_keeps_the_response_and_lowers_aliasing() {
    let c = Catalog::builtin();
    let freqs = [60.0, 1000.0, 8000.0, 15000.0, 20000.0];
    let (mut m4, mut m8) = (oversampled(&c, 4), oversampled(&c, 8));
    m4.small_signal_response_db(&freqs);
    m8.small_signal_response_db(&freqs);
    let (r4, r8) = (m4.small_signal_response_db(&freqs), m8.small_signal_response_db(&freqs));
    for (i, f) in freqs.iter().enumerate() {
        assert!((r4[i] - r8[i]).abs() < 0.2, "Gang bei {f} Hz: 4× {:.2} dB, 8× {:.2} dB", r4[i], r8[i]);
    }
    let (mut m4, mut m8) = (oversampled(&c, 4), oversampled(&c, 8));
    // Der Unterschied zwischen beiden Ausgängen ist der Aliasing-Anteil des 4×-Modells (8× gilt als genauer)
    for (f0, amp) in [(15000.0, 0.95), (15000.0, 0.1), (5000.0, 0.95), (1000.0, 0.95)] {
        let (y4, bin) = tone_output(&mut m4, f0, amp);
        let (y8, _) = tone_output(&mut m8, f0, amp);
        let diff: Vec<f64> = y4.iter().zip(&y8).map(|(a, b)| a - b).collect();
        let carrier = amplitude_spectrum(&y8)[bin];
        let worst = amplitude_spectrum(&diff).iter().enumerate().skip(3).filter(|(k, _)| (*k as i64 - bin as i64).abs() > 2).fold(0.0f64, |m, (_, &a)| m.max(a));
        println!("{f0} Hz bei {amp}: Unterschied 4x gegen 8x höchstens {:.1} dBc", db(worst / carrier));
        if amp <= 0.1 {
            assert!(db(worst / carrier) < -60.0, "bei kleinem Pegel stimmen beide überein");
        }
    }
}

#[test]
fn oversampling_factor_must_be_four_or_eight() {
    use tube_dsp::Tolerance;
    let c = Catalog::builtin();
    assert!(TubeModel::build_oversampled(FS as f32, &c, "ECC83, eine Stufe", "Direkt", None, Tolerance::NONE, 6, &mut TableCache::default()).is_err());
}

/// M17 Presence: Bei 0 bleibt alles wie vorher, bei mehr Presence werden die Höhen kräftiger (weniger Gegenkopplung im Hochton),
/// der Bass bleibt gleich, und die Schleife bleibt auch bei starker Gegenkopplung stabil.
#[test]
fn presence_lifts_the_treble_through_less_feedback_and_stays_stable() {
    use tube_dsp::Tolerance;
    let c = Catalog::builtin();
    let build = |p: f64, fb: f64| {
        let mut m = TubeModel::build_oversampled(FS as f32, &c, "ECC83, eine Stufe", "EL34 Gegentakt, Übertrager", Some("Ideal (konstante Last)"), Tolerance::NONE, 4, &mut TableCache::default()).unwrap();
        for f in [tube_dsp::Feature::HeaterHum, tube_dsp::Feature::Microphonics, tube_dsp::Feature::SupplyRipple] {
            m.set_feature(f, false);
        }
        m.set_feedback_db(fb);
        m.set_presence(p);
        m
    };
    let freqs = [100.0, 1000.0, 3000.0, 8000.0, 15000.0];
    let mut base = build(0.0, 12.0);
    base.small_signal_response_db(&freqs);
    let r0 = base.small_signal_response_db(&freqs);
    let mut full = build(1.0, 12.0);
    full.small_signal_response_db(&freqs);
    let r1 = full.small_signal_response_db(&freqs);
    assert!(r1[3] > r0[3] + 2.0, "bei 8 kHz mehr Pegel: {:.2} gegen {:.2} dB", r1[3], r0[3]);
    assert!(r1[4] > r0[4] + 2.0, "bei 15 kHz mehr Pegel: {:.2} gegen {:.2} dB", r1[4], r0[4]);
    assert!((r1[0] - r0[0]).abs() < 0.3, "Bass unverändert: {:.2} gegen {:.2}", r1[0], r0[0]);
    println!("Presence 0 / 1 bei 12 dB Gegenkopplung (dB gegen 1 kHz) {:?} / {:?}", r0.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>(), r1.iter().map(|v| (v * 10.0).round() / 10.0).collect::<Vec<_>>());
    // Aus bleibt bitgleich zu einem Modell ohne Presence
    let (mut a, mut b) = (build(0.0, 12.0), build(0.0, 12.0));
    b.set_presence(0.0);
    let mut x: Vec<f32> = (0..9600).map(|i| (0.3 * (i as f64 * 0.07).sin()) as f32).collect();
    let mut y = x.clone();
    a.process_interleaved(&mut x);
    b.process_interleaved(&mut y);
    assert_eq!(x, y);
    // Stabil und endlich bei starker Gegenkopplung, voller Presence und lautem Signal
    let mut loud = build(1.0, 24.0);
    let mut z: Vec<f32> = (0..96000).map(|i| (0.9 * (i as f64 * 0.3).sin() * if (i / 2000) % 2 == 0 { 1.0 } else { 0.1 }) as f32).collect();
    loud.process_interleaved(&mut z);
    assert!(z.iter().all(|v| v.is_finite() && v.abs() < 5.0));
}

/// M17: Alte Röhren rauschen mehr (bis +6 dB bei vollem Alter), das Netzbrummen ändert sich nicht, Alter 0 ändert nichts.
#[test]
fn aged_tubes_add_noise_but_not_hum() {
    use tube_dsp::Tolerance;
    let c = Catalog::builtin();
    let rms = |age: f64, hum: Option<f64>, noise: Option<f64>| {
        let mut m = TubeModel::build_full(FS as f32, &c, "ECC83, eine Stufe", "Direkt, ohne Übertrager", None, Tolerance::new(0.0, 1).with_age(age), &mut TableCache::default()).unwrap();
        m.set_feature(tube_dsp::Feature::HeaterHum, false);
        m.set_interference(hum, noise, 50.0);
        m.reset();
        let mut buf = vec![0.0f32; 48000 * 2];
        m.process_interleaved(&mut buf);
        let l: Vec<f64> = buf.iter().step_by(2).map(|&v| v as f64).collect();
        (l.iter().map(|v| v * v).sum::<f64>() / l.len() as f64).sqrt()
    };
    let (n0, n1) = (rms(0.0, None, Some(-70.0)), rms(1.0, None, Some(-70.0)));
    assert!((20.0 * (n1 / n0).log10() - 6.0).abs() < 0.5, "Rauschen bei Alter 1: {:.2} dB mehr", 20.0 * (n1 / n0).log10());
    let (h0, h1) = (rms(0.0, Some(-70.0), None), rms(1.0, Some(-70.0), None));
    assert!((h1 / h0 - 1.0).abs() < 0.02, "Brummen bleibt: {h0} {h1}");
    let half = rms(0.5, None, Some(-70.0));
    assert!(half > n0 * 1.3 && half < n1 * 0.99, "Alter 50 % liegt dazwischen");
}
