//! Kleine Analysewerkzeuge für Tests und das Kommandozeilenwerkzeug.

use std::f64::consts::PI;

/// Radix-2-FFT an Ort und Stelle. Die Länge muss eine Zweierpotenz sein.
pub fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

/// Amplitudenspektrum (Spitzenwert je Linie, für ein Rechteckfenster). Länge n/2.
/// Bei ganzzahligen Perioden im Fenster sind die Linien exakt.
pub fn amplitude_spectrum(signal: &[f64]) -> Vec<f64> {
    let n = signal.len();
    let mut re = signal.to_vec();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    (0..n / 2).map(|k| 2.0 * (re[k] * re[k] + im[k] * im[k]).sqrt() / n as f64).collect()
}

pub fn db(x: f64) -> f64 {
    20.0 * x.max(1e-300).log10()
}

/// Passende kohärente Frequenz: ganzzahlig viele Perioden in `n` Abtastwerten.
pub fn coherent_frequency(target: f64, fs: f64, n: usize) -> (usize, f64) {
    let bin = (target * n as f64 / fs).round().max(1.0) as usize;
    (bin, bin as f64 * fs / n as f64)
}

/// Oberwellen H2..H(count+1) in dB relativ zur Grundwelle sowie Klirrfaktor (linear).
/// `spectrum` muss zu einem kohärenten Signal mit Grundwelle in Linie `bin` gehören.
pub fn harmonics_dbc(spectrum: &[f64], bin: usize, count: usize) -> (Vec<f64>, f64) {
    let fundamental = spectrum[bin];
    let mut hs = Vec::new();
    let mut power = 0.0;
    for k in 2..count + 2 {
        let idx = bin * k;
        if idx < spectrum.len() {
            hs.push(db(spectrum[idx] / fundamental));
            power += spectrum[idx] * spectrum[idx];
        }
    }
    (hs, power.sqrt() / fundamental)
}

/// Amplitude der Grundwelle `freq` in aufeinanderfolgenden Blöcken (Korrelation mit Sinus und
/// Kosinus), in linearer Skala. Zeigt den zeitlichen Verlauf der Verstärkung, etwa nach einem
/// Pegelsprung.
pub fn block_amplitudes(y: &[f64], freq: f64, fs: f64, block: usize) -> Vec<f64> {
    y.chunks_exact(block)
        .enumerate()
        .map(|(b, chunk)| {
            let (mut s, mut c) = (0.0, 0.0);
            for (n, &v) in chunk.iter().enumerate() {
                let t = (b * block + n) as f64 / fs;
                s += v * (2.0 * std::f64::consts::PI * freq * t).sin();
                c += v * (2.0 * std::f64::consts::PI * freq * t).cos();
            }
            2.0 * (s * s + c * c).sqrt() / block as f64
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_exact_lines() {
        let n = 1024;
        let x: Vec<f64> = (0..n)
            .map(|i| 0.5 * (2.0 * PI * 32.0 * i as f64 / n as f64).sin() + 0.1 * (2.0 * PI * 96.0 * i as f64 / n as f64).cos())
            .collect();
        let s = amplitude_spectrum(&x);
        assert!((s[32] - 0.5).abs() < 1e-12);
        assert!((s[96] - 0.1).abs() < 1e-12);
        assert!(s[50] < 1e-12);
    }

    #[test]
    fn coherent_frequency_is_close_to_target() {
        let (bin, f) = coherent_frequency(1000.0, 48000.0, 65536);
        assert_eq!(bin, 1365);
        assert!((f - 1000.0).abs() < 0.5);
    }
}
