//! Zwei hängende Kabel vom Album-Streifen zum Transport-Streifen, seitlich eingesteckt. Die Kabel haben eine feste
//! Länge: je größer der Abstand der Streifen (Fenstergröße), desto tiefer hängen sie durch. Der Durchhang folgt dem
//! Ziel über eine gedämpfte Feder, die Kabel schwingen also beim Ändern der Fenstergröße kurz nach.

use egui::epaint::CubicBezierShape;
use egui::{pos2, vec2, Color32, Context, CornerRadius, Id, LayerId, Order, Pos2, Rect, Stroke, StrokeKind};

use crate::strips::HEIGHT;
use crate::theme::{is_dark, pal};

/// Länge des Steckers von der Kante an (Spitze und Griff).
const PLUG: f32 = 20.0;
/// Höhe der beiden Steckplätze unter der Oberkante der Streifen (Mitte).
const JY: [f32; 2] = [22.0, 48.0];
/// Spielraum des unteren Kabels über den Abstand hinaus (Punkt).
const SLACK: f32 = 46.0;
/// Der tiefste Punkt des oberen Kabels liegt so viel unter dem des unteren.
const DEEPER: f32 = 8.0;
/// Radius der Biegung am Stecker.
const BEND: f32 = 9.0;
/// Kleinster Abstand, bei dem die Kabel noch gezeigt werden (zwei Stecker und etwas Kabel).
pub const MIN_GAP: f32 = 2.0 * PLUG + 20.0;

/// Zustand der Kabel: Durchhang und Geschwindigkeit je Kabel (oberes, unteres).
#[derive(Default)]
pub struct Cables {
    sag: [f32; 2],
    vel: [f32; 2],
    ready: bool,
}

/// Durchhang, auf den das Kabel `k` bei Abstand `gap` zuläuft: feste Länge L = d + 8 s² / (3 d), d ohne Stecker.
pub fn target_sag(gap: f32, k: usize) -> f32 {
    let d = (gap - 2.0 * PLUG).max(8.0);
    let base = (3.0 * d * SLACK / 8.0).sqrt();
    let sag = if k == 1 { base } else { base + (JY[1] - JY[0]) + DEEPER };
    sag.min(HEIGHT - JY[k] - 12.0)
}

fn colors() -> [Color32; 2] {
    if is_dark() {
        [Color32::from_rgb(0x9A, 0x33, 0x29), Color32::from_rgb(0x23, 0x5F, 0x8E)]
    } else {
        [Color32::from_rgb(0xC0, 0x39, 0x2B), Color32::from_rgb(0x2A, 0x6F, 0xB0)]
    }
}

impl Cables {
    /// Zeichnet die Kabel zwischen der rechten Kante von `album` und der linken Kante von `transport`, begrenzt auf
    /// `clip`. Gibt `true` zurück, solange sie sich noch bewegen (dann ist ein weiteres Bild nötig).
    pub fn show(&mut self, ctx: &Context, clip: Rect, album: Rect, transport: Rect) -> bool {
        let gap = transport.left() - album.right();
        if gap < MIN_GAP {
            // Zu eng für Kabel: beim nächsten Mal wieder ohne Nachschwingen einsetzen
            self.ready = false;
            return false;
        }
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        let mut moving = false;
        for k in 0..2 {
            let target = target_sag(gap, k);
            if !self.ready {
                (self.sag[k], self.vel[k]) = (target, 0.0);
            }
            // Gedämpfte Feder auf das Ziel
            let force = (target - self.sag[k]) * 90.0 - self.vel[k] * 7.0;
            self.vel[k] += force * dt;
            self.sag[k] += self.vel[k] * dt;
            moving |= (target - self.sag[k]).abs() > 0.15 || self.vel[k].abs() > 0.5;
        }
        self.ready = true;
        let painter = ctx.layer_painter(LayerId::new(Order::Middle, Id::new("cables"))).with_clip_rect(clip);
        let cable = colors();
        let ink = if is_dark() { Color32::from_gray(0x11) } else { pal().purple_dark };
        for k in 0..2 {
            let (ya, yb) = (album.top() + JY[k], transport.top() + JY[k]);
            // Schlitze in den Kanten
            let slot = |r: Rect| {
                painter.rect(r, 2.0, ink, Stroke::new(1.0, pal().knob_edge), StrokeKind::Inside);
            };
            slot(Rect::from_min_size(pos2(album.right() - 5.0, ya - 5.5), vec2(5.0, 11.0)));
            slot(Rect::from_min_size(pos2(transport.left(), yb - 5.5), vec2(5.0, 11.0)));
            // Kabel: waagerecht aus dem Stecker, kleine Biegung nach unten, durchhängen, ebenso wieder hinein
            let (x1, x2) = (album.right() + PLUG - 1.0, transport.left() - PLUG + 1.0);
            let r = BEND.min((x2 - x1) / 4.0);
            let c = 0.55 * r;
            let q = (self.sag[k] - r).max(0.0) * 4.0 / 3.0;
            let segments: [[Pos2; 4]; 3] = [
                [pos2(x1, ya), pos2(x1 + c, ya), pos2(x1 + r, ya + r - c), pos2(x1 + r, ya + r)],
                [pos2(x1 + r, ya + r), pos2(x1 + r, ya + r + q), pos2(x2 - r, yb + r + q), pos2(x2 - r, yb + r)],
                [pos2(x2 - r, yb + r), pos2(x2 - r, yb + r - c), pos2(x2 - c, yb), pos2(x2, yb)],
            ];
            for points in segments {
                painter.add(CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, Stroke::new(4.0, cable[k])));
            }
            // Stecker: Spitze steckt in der Kante, Griff mit Farbband
            let plug = |tip: Rect, body: Rect| {
                painter.rect_filled(tip, 1.0, Color32::from_rgb(0xB0, 0xB0, 0xC0));
                painter.rect(body, CornerRadius::same(3), pal().knob_edge, Stroke::new(1.0, ink), StrokeKind::Inside);
                painter.rect_filled(body.shrink2(vec2(3.0, 0.0)).with_min_y(body.top() + 2.0).with_max_y(body.top() + 4.0), 1.0, cable[k]);
            };
            plug(
                Rect::from_min_size(pos2(album.right() - 1.0, ya - 2.5), vec2(6.0, 5.0)),
                Rect::from_min_size(pos2(album.right() + 5.0, ya - 5.5), vec2(PLUG - 6.0, 11.0)),
            );
            plug(
                Rect::from_min_size(pos2(transport.left() - 5.0, yb - 2.5), vec2(6.0, 5.0)),
                Rect::from_min_size(pos2(transport.left() - PLUG + 1.0, yb - 5.5), vec2(PLUG - 6.0, 11.0)),
            );
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sag_grows_with_the_gap_and_upper_cable_hangs_lower() {
        let mut last = 0.0;
        for gap in [80.0, 150.0, 300.0, 500.0] {
            let low = JY[1] + target_sag(gap, 1);
            let high = JY[0] + target_sag(gap, 0);
            assert!(low >= last, "tiefster Punkt wächst mit dem Abstand");
            assert!(high >= low + DEEPER - 0.01 || high >= HEIGHT - 14.0, "oberes Kabel hängt tiefer: {high} gegen {low}");
            last = low;
        }
    }

    #[test]
    fn cables_stay_inside_the_strip_height() {
        for gap in [60.0, 200.0, 1000.0, 5000.0] {
            for k in 0..2 {
                assert!(JY[k] + target_sag(gap, k) <= HEIGHT - 10.0);
            }
        }
    }
}
