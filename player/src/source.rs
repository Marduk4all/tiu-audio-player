//! Audiodatei öffnen, Länge ermitteln und an eine Stelle springen (symphonia).
//!
//! Gemeinsam genutzt vom Decoder-Thread (Wiedergabe) und von der Wellenform-Analyse.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::Time;

pub struct Source {
    pub format: Box<dyn FormatReader>,
    pub decoder: Box<dyn AudioDecoder>,
    pub track_id: u32,
    /// Laufzeit laut Container, falls angegeben.
    pub duration_s: Option<f64>,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self, String> {
        let unreadable = |e: std::io::Error| crate::tf!("Datei nicht lesbar: {e}", "File cannot be read: {e}");
        // Ein CD-Titel, der noch ausgelesen wird, ist eine wachsende Datei; ist er fertig, steht er unter neuem Namen
        let (path, grow) = match crate::cd::growing(path) {
            Some(Ok(grow)) => (path.to_path_buf(), Some(grow)),
            Some(Err(done)) if done.is_file() => (done, None),
            _ => (path.to_path_buf(), None),
        };
        let path = path.as_path();
        let file: Box<dyn symphonia::core::io::MediaSource> = match grow {
            Some(grow) => Box::new(crate::cd::GrowingFile::open(path, grow).map_err(unreadable)?),
            None => Box::new(File::open(path).map_err(unreadable)?),
        };
        let mss = MediaSourceStream::new(file, Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(&hint, mss, Default::default(), Default::default())
            .map_err(|e| crate::tf!("Kein unterstütztes Audioformat: {e}", "No supported audio format: {e}"))?;
        let (track_id, decoder, duration_s) = {
            let track = format.default_track(TrackType::Audio).ok_or(crate::i18n::t("Keine Audiospur gefunden", "No audio track found"))?;
            let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(crate::i18n::t("Keine Audioparameter", "No audio parameters"))?;
            let decoder = symphonia::default::get_codecs()
                .make_audio_decoder(params, &AudioDecoderOptions::default())
                .map_err(|e| crate::tf!("Decoder nicht verfügbar: {e}", "Decoder not available: {e}"))?;
            let duration_s = match (track.time_base, track.duration) {
                (Some(tb), Some(d)) => tb.calc_time(symphonia::core::units::Timestamp::new(d.get() as i64)).map(|t| t.as_nanos() as f64 / 1e9),
                _ => None,
            };
            (track.id, decoder, duration_s)
        };
        Ok(Self { format, decoder, track_id, duration_s })
    }

    /// Springt auf `secs` (so genau wie das Format erlaubt, nie dahinter) und liefert die tatsächliche Stelle in Sekunden.
    pub fn seek(&mut self, secs: f64) -> Result<f64, String> {
        let time = Time::try_from_secs_f64(secs.max(0.0)).ok_or(crate::i18n::t("Ungültige Zeit", "Invalid time"))?;
        let seeked = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|e| crate::tf!("Springen nicht möglich: {e}", "Seeking not possible: {e}"))?;
        self.decoder.reset();
        let actual = self
            .format
            .tracks()
            .iter()
            .find(|t| t.id == self.track_id)
            .and_then(|t| t.time_base)
            .and_then(|tb| tb.calc_time(seeked.actual_ts))
            .map_or(secs, |t| t.as_nanos() as f64 / 1e9);
        Ok(actual.max(0.0))
    }
}

/// Nur für Tests: schreibt eine 16-Bit-WAV-Datei mit `f(t)` auf allen Kanälen.
#[cfg(test)]
pub(crate) fn test_wav(name: &str, rate: u32, channels: u16, seconds: f64, f: impl Fn(f64) -> f64) -> std::path::PathBuf {
    let frames = (seconds * rate as f64) as usize;
    let mut data = Vec::with_capacity(frames * channels as usize * 2);
    for i in 0..frames {
        let v = (f(i as f64 / rate as f64).clamp(-1.0, 1.0) * 32767.0) as i16;
        for _ in 0..channels {
            data.extend_from_slice(&v.to_le_bytes());
        }
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    let path = std::env::temp_dir().join(format!("tube-player-{name}.wav"));
    std::fs::write(&path, out).unwrap();
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_wav_and_reports_duration() {
        let path = test_wav("src-open", 44100, 2, 1.5, |_| 0.1);
        let src = Source::open(&path).unwrap();
        let d = src.duration_s.expect("Dauer");
        assert!((d - 1.5).abs() < 0.01, "{d}");
    }

    #[test]
    fn seek_lands_at_the_requested_time() {
        // Linke Hälfte der Stütze: Der Wert steigt mit der Zeit (t/2 s), so verrät der erste Abtastwert die Stelle.
        let path = test_wav("src-seek", 44100, 1, 2.0, |t| t * 0.4);
        let mut src = Source::open(&path).unwrap();
        let actual = src.seek(1.0).unwrap();
        assert!((actual - 1.0).abs() < 0.05, "tatsächlich {actual}");
        let packet = src.format.next_packet().unwrap().unwrap();
        let audio = src.decoder.decode(&packet).unwrap();
        let mut v = vec![0.0f32; audio.samples_interleaved()];
        audio.copy_to_slice_interleaved(&mut v);
        let expect = 0.4 * actual as f32;
        assert!((v[0] - expect).abs() < 0.01, "erster Wert {} statt {expect}", v[0]);
    }

    #[test]
    fn seek_beyond_the_end_is_an_error_or_clamped() {
        let path = test_wav("src-seek-end", 44100, 1, 1.0, |_| 0.1);
        let mut src = Source::open(&path).unwrap();
        // Darf nicht abstürzen; ein Fehler ist in Ordnung.
        let _ = src.seek(99.0);
    }
}
