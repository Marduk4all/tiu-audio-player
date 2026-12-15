//! Alle angekündigten Formate: öffnen, Länge, Wellenform und Springen (braucht ffmpeg, sonst übersprungen).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use player::library::{is_audio_file, read_track};
use player::source::Source;
use player::waveform;

/// Erzeugt mit ffmpeg 2 s Sinus (1 kHz, Amplitude 0,5, Stereo, 44,1 kHz) im Format der Endung.
fn make(ext: &str, codec_args: &[&str]) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join("tube-player-formats");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("ton.{ext}"));
    let one = "0.5*sin(2*PI*1000*t)";
    let ok = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
        .arg(format!("aevalsrc={one}|{one}:s=44100:d=2"))
        .args(codec_args)
        .arg(&path)
        .status()
        .ok()?
        .success();
    ok.then_some(path)
}

fn check(ext: &str, codec_args: &[&str], tolerance: f32) {
    let Some(path) = make(ext, codec_args) else {
        eprintln!("{ext}: ffmpeg oder Encoder fehlt – übersprungen");
        return;
    };
    assert!(is_audio_file(&path), "{ext} nicht erkannt");
    let wf = waveform::analyze(&path, &AtomicBool::new(false)).unwrap_or_else(|e| panic!("{ext}: {e}"));
    assert!((wf.duration_s - 2.0).abs() < 0.1, "{ext}: Dauer {}", wf.duration_s);
    let mid = wf.bins[wf.bins.len() / 2];
    assert!((mid[0] - 0.5).abs() < tolerance, "{ext}: Spitze {}", mid[0]);
    // Header-Dauer und Tags der Bibliothek
    let t = read_track(&path);
    if let Some(d) = t.duration_s {
        assert!((d - 2.0).abs() < 0.2, "{ext}: Dauer im Kopf {d}");
    }
    // Springen in die Mitte und danach weiterdekodieren.
    let mut src = Source::open(&path).unwrap_or_else(|e| panic!("{ext}: {e}"));
    let actual = src.seek(1.0).unwrap_or_else(|e| panic!("{ext}: Sprung {e}"));
    assert!((actual - 1.0).abs() < 0.1, "{ext}: gesprungen auf {actual}");
    let mut frames = 0usize;
    while let Ok(Some(p)) = src.format.next_packet() {
        if p.track_id != src.track_id {
            continue;
        }
        if let Ok(a) = src.decoder.decode(&p) {
            frames += a.frames();
        }
    }
    let rest = frames as f64 / 44100.0;
    assert!((rest - (2.0 - actual)).abs() < 0.15, "{ext}: nach dem Sprung {rest} s statt {}", 2.0 - actual);
}

#[test]
fn mp3() {
    check("mp3", &[], 0.05);
}
#[test]
fn wav() {
    check("wav", &[], 0.01);
}
#[test]
fn flac() {
    check("flac", &[], 0.01);
}
#[test]
fn aiff() {
    check("aiff", &[], 0.01);
}
#[test]
fn ogg_vorbis() {
    check("ogg", &["-c:a", "vorbis", "-strict", "-2"], 0.08);
}
#[test]
fn m4a_aac() {
    check("m4a", &["-c:a", "aac", "-b:a", "192k"], 0.06);
}
#[test]
fn m4a_alac() {
    check("alac.m4a", &["-c:a", "alac"], 0.01);
}
