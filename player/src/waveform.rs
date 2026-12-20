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

/// Fette Schrift als Bild: der Titel in der mitgelieferten Schrift, jeder Buchstabe um einen Rand verdickt, weiß mit
/// Deckkraft als Maske (zum Einfärben beim Malen). Passt sich in der Größe der Breite `avail` (Punkte) an. Das Bild
/// wird je Titel und Größe nur einmal gebaut. `None`, wenn die Schrift ein Zeichen nicht hat.
fn bold_text(ctx: &egui::Context, text: &str, size: f32, avail: f32) -> Option<egui::TextureHandle> {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let ppp = ctx.pixels_per_point();
    let key = egui::Id::new(("bold_text", text, (size * 4.0) as i32, (avail * 4.0) as i32, (ppp * 100.0) as i32));
    if let Some(cached) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return cached;
    }
    let made = (|| {
        let defaults = egui::FontDefinitions::default();
        let bytes = &defaults.font_data.get("Ubuntu-Light")?.font;
        let font = FontRef::try_from_slice((**bytes).as_ref()).ok()?;
        let layout = |px: f32| -> Option<(Vec<(ab_glyph::Glyph, char)>, f32)> {
            let scaled = font.as_scaled(PxScale::from(px));
            let (mut x, mut last, mut out) = (0.0f32, None, Vec::new());
            for c in text.chars() {
                let id = font.glyph_id(c);
                if id.0 == 0 && !c.is_whitespace() {
                    return None;
                }
                if let Some(l) = last {
                    x += scaled.kern(l, id);
                }
                out.push((id.with_scale_and_position(PxScale::from(px), ab_glyph::point(x, scaled.ascent())), c));
                x += scaled.h_advance(id);
                last = Some(id);
            }
            Some((out, x))
        };
        // Größe in Bildpunkten; die Verdickung (Radius) wächst mit der Schrift
        let mut px = size * ppp;
        let (_, width) = layout(px)?;
        let max = avail * ppp;
        if width + px * 0.35 + 6.0 > max {
            px = (px * max / (width + px * 0.35 + 6.0)).max(10.0);
        }
        let (glyphs, width) = layout(px)?;
        let radius = (px / 16.0).max(1.0);
        let r = radius.ceil() as i32;
        let scaled = font.as_scaled(PxScale::from(px));
        let (w, h) = ((width.ceil() as i32 + 2 * r + 2).max(1) as usize, ((scaled.ascent() - scaled.descent()).ceil() as i32 + 2 * r + 2).max(1) as usize);
        let mut plain = vec![0u8; w * h];
        for (glyph, _) in glyphs {
            if let Some(outline) = font.outline_glyph(glyph) {
                let b = outline.px_bounds();
                outline.draw(|x, y, c| {
                    let (gx, gy) = (b.min.x as i32 + x as i32 + r + 1, b.min.y as i32 + y as i32 + r + 1);
                    if gx >= 0 && gy >= 0 && (gx as usize) < w && (gy as usize) < h {
                        let i = gy as usize * w + gx as usize;
                        plain[i] = plain[i].max((c * 255.0) as u8);
                    }
                });
            }
        }
        // Verdicken: jeder Bildpunkt nimmt den größten Wert in einer Kreisscheibe um sich herum
        let mut fat = vec![0u8; w * h];
        let disc: Vec<(i32, i32)> = (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|(dx, dy)| ((dx * dx + dy * dy) as f32).sqrt() <= radius + 0.25).collect();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let v = plain[y as usize * w + x as usize];
                if v == 0 {
                    continue;
                }
                for (dx, dy) in &disc {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let i = ny as usize * w + nx as usize;
                        fat[i] = fat[i].max(v);
                    }
                }
            }
        }
        let pixels = fat.iter().map(|&a| egui::Color32::from_white_alpha(a)).collect();
        let image = egui::ColorImage::new([w, h], pixels);
        Some(ctx.load_texture("watermark", image, egui::TextureOptions::NEAREST))
    })();
    ctx.data_mut(|d| d.insert_temp(key, made.clone()));
    made
}

/// Zeichnet die Wellenform mit Abspielposition. Anklicken oder Ziehen wählt eine Stelle:
/// beim Loslassen kommt die Zeit in Sekunden zurück. `drag` merkt sich die Stelle während des Ziehens.
/// `title`: Titel des laufenden Stücks, groß und mittig als durchscheinendes blaues Wasserzeichen vor der Wellenform (auch vor dem abgespielten Teil).
pub fn seek_bar(ui: &mut egui::Ui, size: egui::Vec2, wave: Option<&Waveform>, duration_s: f64, position_s: f64, drag: &mut Option<f64>, title: Option<&str>) -> Option<f64> {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let w = rect.width().max(1.0);
    let mid = rect.center().y;
    let half = rect.height() * 0.5 - 3.0;
    let shown = drag.unwrap_or(position_s).clamp(0.0, duration_s.max(0.001));
    let play_x = rect.left() + (shown / duration_s.max(0.001)) as f32 * w;
    let accent = crate::theme::accent();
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
    if let Some(title) = title.filter(|t| !t.is_empty()) {
        // Groß, fett (mehrfach mit kleinem Versatz gezeichnet, die Schrift hat keinen Fettschnitt), mittig, blass;
        // zu lange Titel werden verkleinert, bis sie in die Breite passen.
        // Durchscheinend blau: Die Wellenform bleibt darunter zu sehen. Die fette Schrift kommt als fertiges Bild mit
        // gleichmäßiger Deckkraft (siehe `bold_text`); mehrfach übereinander gezeichneter Text wirkte unscharf.
        let ppp = ui.ctx().pixels_per_point();
        let avail = (rect.width() - 24.0).max(40.0);
        let size = (rect.height() * 0.8).clamp(24.0, 84.0);
        let t = crate::theme::accent();
        let tint = egui::Color32::from_rgba_unmultiplied(t.r(), t.g(), t.b(), 90);
        // Am Wiedergabestand geteilt: Links (schon gespielt, helles Grün) im Grau der noch ungespielten Wellenform, rechts im blassen Akzent.
        let played_tint = idle.lerp_to_gamma(egui::Color32::WHITE, 0.6);
        let split = play_x.clamp(rect.left(), rect.right());
        let left = egui::Rect::from_min_max(rect.min, egui::pos2(split, rect.bottom()));
        let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.max);
        let bold = bold_text(ui.ctx(), title, size, avail);
        for (clip, color) in [(left, played_tint), (right, tint)] {
            if clip.width() <= 0.0 {
                continue;
            }
            let painter = painter.with_clip_rect(clip.intersect(rect));
            match &bold {
                Some(tex) => {
                    let shown = tex.resolution_vec2() / ppp;
                    // Auf ganze Bildschirmpunkte gelegt: ein halber Punkt Versatz verwischt die Kanten
                    let snap = |v: f32| (v * ppp).round() / ppp;
                    let min = egui::pos2(snap(rect.center().x - shown.x * 0.5), snap(rect.center().y - shown.y * 0.5));
                    painter.image(tex.id(), egui::Rect::from_min_size(min, shown), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), color);
                }
                None => {
                    // Schrift mit Zeichen, die unsere Schrift nicht hat: einfach, in der Schrift des Systems
                    let mut galley = painter.layout_no_wrap(title.to_string(), egui::FontId::proportional(size), color);
                    if galley.size().x > avail {
                        galley = painter.layout_no_wrap(title.to_string(), egui::FontId::proportional((size * avail / galley.size().x).max(10.0)), color);
                    }
                    painter.galley(rect.center() - galley.size() * 0.5, galley, color);
                }
            }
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
    fn the_bold_watermark_fits_the_width_and_falls_back_for_unknown_characters() {
        let ctx = egui::Context::default();
        let short = bold_text(&ctx, "Kilar - Dracula", 60.0, 800.0).expect("Text mit lateinischen Zeichen");
        assert!(short.resolution_vec2().x <= 800.0 && short.resolution_vec2().y > 40.0);
        // Ein sehr langer Titel wird kleiner, nicht breiter
        let long = bold_text(&ctx, &"Langer Titel ".repeat(5), 60.0, 400.0).unwrap();
        assert!(long.resolution_vec2().x <= 400.0, "{}", long.resolution_vec2().x);
        // Zeichen, die die Schrift nicht hat, übernimmt die einfache Schrift des Systems
        assert!(bold_text(&ctx, "日本語", 60.0, 800.0).is_none());
    }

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
