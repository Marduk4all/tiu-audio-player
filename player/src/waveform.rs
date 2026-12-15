//! Wellenform: Analyse im Hintergrund und die Zeile zum Anzeigen und Springen.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use symphonia::core::errors::Error as SymError;

use crate::source::Source;

/// Anzahl der Säulen, auf die die Analyse die ganze Datei verdichtet.
pub const BINS: usize = 2000;

/// Hüllkurve einer Datei: je Säule Spitze und Effektivwert (0 bis 1, beide Kanäle zusammen).
#[derive(Debug, Clone, PartialEq)]
pub struct Waveform {
    pub duration_s: f64,
    pub bins: Vec<[f32; 2]>,
}

/// Dekodiert die Datei einmal ganz und verdichtet sie. Bricht ab (`Err`), sobald `cancel` gesetzt wird.
pub fn analyze(path: &Path, cancel: &AtomicBool) -> Result<Waveform, String> {
    const CHUNK: usize = 1024;
    let mut src = Source::open(path)?;
    // Je Block von CHUNK Frames: Spitze und Quadratsumme.
    let mut chunks: Vec<(f32, f64)> = Vec::new();
    let (mut peak, mut sum, mut n) = (0.0f32, 0.0f64, 0usize);
    let (mut frames_total, mut rate) = (0u64, 0u32);
    let mut buf: Vec<f32> = Vec::new();
    let mut decoded_any = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(crate::i18n::t("abgebrochen", "cancelled").into());
        }
        let packet = match src.format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                if decoded_any {
                    break;
                }
                return Err(crate::tf!("Lesefehler: {e}", "Read error: {e}"));
            }
        };
        if packet.track_id != src.track_id {
            continue;
        }
        let audio = match src.decoder.decode(&packet) {
            Ok(a) => a,
            Err(SymError::DecodeError(_)) => continue,
            Err(_) if decoded_any => break,
            Err(e) => return Err(crate::tf!("Dekodierfehler: {e}", "Decoding error: {e}")),
        };
        decoded_any = true;
        let channels = audio.spec().channels().count().max(1);
        rate = audio.spec().rate();
        buf.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut buf);
        for frame in buf.chunks_exact(channels) {
            let mut sq = 0.0f64;
            for &s in frame {
                peak = peak.max(s.abs());
                sq += (s as f64) * (s as f64);
            }
            sum += sq / channels as f64;
            n += 1;
            frames_total += 1;
            if n == CHUNK {
                chunks.push((peak, sum));
                (peak, sum, n) = (0.0, 0.0, 0);
            }
        }
    }
    if n > 0 {
        chunks.push((peak, sum));
    }
    if !decoded_any || rate == 0 || chunks.is_empty() {
        return Err(crate::i18n::t("Keine Audiodaten dekodiert", "No audio data decoded").into());
    }
    // Auf BINS Säulen verdichten; bei kurzen Dateien bleiben es weniger.
    let bins_n = chunks.len().min(BINS);
    let mut bins = Vec::with_capacity(bins_n);
    for b in 0..bins_n {
        let (lo, hi) = (b * chunks.len() / bins_n, ((b + 1) * chunks.len() / bins_n).max(b * chunks.len() / bins_n + 1));
        let part = &chunks[lo..hi];
        let p = part.iter().fold(0.0f32, |m, c| m.max(c.0));
        let frames = ((hi - lo) * CHUNK) as f64;
        let rms = (part.iter().map(|c| c.1).sum::<f64>() / frames).sqrt() as f32;
        bins.push([p.min(1.0), rms.min(1.0)]);
    }
    Ok(Waveform { duration_s: frames_total as f64 / rate as f64, bins })
}

/// Zeit als `m:ss` (ab einer Stunde `h:mm:ss`).
pub fn format_time(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Zeichnet die Wellenform mit Abspielposition. Anklicken oder Ziehen wählt eine Stelle:
/// beim Loslassen kommt die Zeit in Sekunden zurück. `drag` merkt sich die Stelle während des Ziehens.
/// `title`: Titel des laufenden Stücks, groß, fett und mittig als blasses Wasserzeichen in der Farbe der Wellenform hinter der Wellenform.
pub fn seek_bar(ui: &mut egui::Ui, size: egui::Vec2, wave: Option<&Waveform>, duration_s: f64, position_s: f64, drag: &mut Option<f64>, title: Option<&str>) -> Option<f64> {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        // Groß, fett (mehrfach mit kleinem Versatz gezeichnet, die Schrift hat keinen Fettschnitt), mittig, blass;
        // zu lange Titel werden verkleinert, bis sie in die Breite passen.
        let mut size = (rect.height() * 0.8).clamp(24.0, 84.0);
        // Deckend vorgemischt (30 % Blau über dem Hintergrund): übereinanderliegende Kopien addieren sich so nicht
        // zu dunkleren Rändern, die wie ein Schatten aussähen.
        let (a, b) = (crate::theme::ACCENT, visuals.extreme_bg_color);
        let mix = |x: u8, y: u8| (x as f32 * 0.30 + y as f32 * 0.70).round() as u8;
        let color = egui::Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()));
        let mut galley = painter.layout_no_wrap(title.to_string(), egui::FontId::proportional(size), color);
        let avail = (rect.width() - 24.0).max(40.0);
        if galley.size().x > avail {
            size = (size * avail / galley.size().x).max(10.0);
            galley = painter.layout_no_wrap(title.to_string(), egui::FontId::proportional(size), color);
        }
        let pos = rect.center() - galley.size() * 0.5;
        let bold = (size / 30.0).clamp(0.6, 1.8); // je größer die Schrift, desto stärker der Fettdruck
        // Gleichmäßig rundherum versetzt (kein Versatz in eine Richtung, sonst wirkt es wie ein Schlagschatten).
        let d = bold * 0.707;
        for (dx, dy) in [(-bold, 0.0f32), (bold, 0.0), (0.0, -bold), (0.0, bold), (-d, -d), (d, -d), (-d, d), (d, d), (0.0, 0.0)] {
            painter.galley(egui::pos2(pos.x + dx, pos.y + dy), galley.clone(), color);
        }
    }
    let w = rect.width().max(1.0);
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 3.0;
    let shown = drag.unwrap_or(position_s).clamp(0.0, duration_s.max(0.001));
    let play_x = rect.left() + (shown / duration_s.max(0.001)) as f32 * w;
    let accent = crate::theme::ACCENT;
    let idle = visuals.widgets.noninteractive.fg_stroke.color.gamma_multiply(0.45);
    let idle_dim = idle.gamma_multiply(0.45);

    match wave {
        Some(wf) if !wf.bins.is_empty() => {
            let n = wf.bins.len();
            let columns = w.floor() as usize;
            // Auf den größten Effektivwert des ganzen Titels normiert: die lauteste Stelle füllt die volle Höhe.
            let norm = wf.bins.iter().fold(0.0f32, |m, b| m.max(b[1]));
            let norm = if norm > 1e-6 { 1.0 / norm } else { 1.0 };
            for c in 0..columns {
                let x = rect.left() + c as f32 + 0.5;
                let (lo, hi) = (c * n / columns, ((c + 1) * n / columns).max(c * n / columns + 1).min(n));
                // Nur die Effektivwertform (RMS, b[1]); die Spitzen (b[0]) werden nicht gezeichnet.
                let mut p = 0.0f32;
                for b in &wf.bins[lo.min(n - 1)..hi] {
                    p = p.max(b[1]);
                }
                let played = x <= play_x;
                let color = if played { accent } else { idle };
                // Mindestens 1 Pixel, damit auch leise Stellen eine Linie zeigen.
                let hp = (p * norm * half).clamp(1.0, half.max(1.0));
                painter.line_segment([egui::pos2(x, mid - hp), egui::pos2(x, mid + hp)], egui::Stroke::new(1.0, color));
            }
        }
        _ => {
            painter.line_segment([egui::pos2(rect.left(), mid), egui::pos2(rect.right(), mid)], egui::Stroke::new(1.0, idle_dim));
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, if duration_s > 0.0 { crate::i18n::t("Wellenform wird berechnet …", "Computing waveform …") } else { "" }, egui::FontId::proportional(13.0), visuals.weak_text_color());
        }
    }
    if duration_s > 0.0 {
        painter.line_segment([egui::pos2(play_x, rect.top()), egui::pos2(play_x, rect.bottom())], egui::Stroke::new(2.0, visuals.strong_text_color()));
    }

    // Ziel unter dem Zeiger.
    let at = |pos: egui::Pos2| ((pos.x - rect.left()) / w).clamp(0.0, 1.0) as f64 * duration_s;
    if let Some(pos) = response.hover_pos().filter(|_| duration_s > 0.0) {
        let x = pos.x.clamp(rect.left(), rect.right());
        painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], egui::Stroke::new(1.0, visuals.weak_text_color()));
        let label = format_time(at(pos));
        let anchor = if x > rect.right() - 40.0 { egui::Align2::RIGHT_TOP } else { egui::Align2::LEFT_TOP };
        painter.text(egui::pos2(x + if anchor == egui::Align2::LEFT_TOP { 4.0 } else { -4.0 }, rect.top() + 2.0), anchor, label, egui::FontId::proportional(12.0), visuals.strong_text_color());
    }
    if duration_s <= 0.0 {
        return None;
    }
    if response.dragged() {
        if let Some(pos) = response.interact_pointer_pos() {
            *drag = Some(at(pos));
        }
    }
    if response.drag_stopped() {
        return drag.take();
    }
    if response.clicked() {
        *drag = None;
        return response.interact_pointer_pos().map(at);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::test_wav;

    #[test]
    fn format_time_works() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(59.6), "1:00");
        assert_eq!(format_time(125.0), "2:05");
        assert_eq!(format_time(3725.0), "1:02:05");
        assert_eq!(format_time(-3.0), "0:00");
    }

    #[test]
    fn analyzes_duration_peak_and_rms_of_a_sine() {
        let path = test_wav("wave-sine", 44100, 2, 2.0, |t| 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * t).sin());
        let wf = analyze(&path, &AtomicBool::new(false)).unwrap();
        assert!((wf.duration_s - 2.0).abs() < 0.01, "{}", wf.duration_s);
        assert!(!wf.bins.is_empty() && wf.bins.len() <= BINS);
        let mid = wf.bins[wf.bins.len() / 2];
        assert!((mid[0] - 0.5).abs() < 0.01, "Spitze {}", mid[0]);
        assert!((mid[1] - 0.3536).abs() < 0.01, "Effektivwert {}", mid[1]);
    }

    #[test]
    fn shows_a_quiet_start_and_a_loud_end() {
        // Erste Hälfte leise, zweite laut: die Hüllkurve muss das zeigen.
        let path = test_wav("wave-steps", 22050, 1, 2.0, |t| if t < 1.0 { 0.05 } else { 0.8 } * (2.0 * std::f64::consts::PI * 440.0 * t).sin());
        let wf = analyze(&path, &AtomicBool::new(false)).unwrap();
        let n = wf.bins.len();
        assert!(wf.bins[n / 4][0] < 0.1);
        assert!(wf.bins[3 * n / 4][0] > 0.7);
    }

    #[test]
    fn can_be_cancelled_and_rejects_non_audio() {
        let path = test_wav("wave-cancel", 8000, 1, 0.5, |_| 0.1);
        assert!(analyze(&path, &AtomicBool::new(true)).is_err());
        let junk = std::env::temp_dir().join("tube-player-junk.wav");
        std::fs::write(&junk, b"das ist kein Audio").unwrap();
        assert!(analyze(&junk, &AtomicBool::new(false)).is_err());
    }
}
