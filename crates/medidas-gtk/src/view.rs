//! Transformación de vista (zoom y desplazamiento) y conversión
//! pantalla ↔ imagen. Funciones puras: no tocan GTK.

use medidas_core::Point;

pub const MIN_ZOOM: f64 = 0.02;
pub const MAX_ZOOM: f64 = 64.0;
/// Píxeles de imagen que como mínimo deben seguir a la vista al desplazar.
const KEEP_VISIBLE_PX: f64 = 64.0;
/// Tiempo máximo entre dos clics para contarlos como doble clic.
pub const DOUBLE_CLICK_MS: u32 = 400;
/// Distancia máxima (px de pantalla) entre dos clics de un doble clic.
pub const DOUBLE_CLICK_DISTANCE: f64 = 5.0;

/// `pantalla = imagen * zoom + desplazamiento`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub offset_x: f64,
    pub offset_y: f64,
}

impl Default for View {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
        }
    }
}

impl View {
    pub fn to_screen(self, p: Point) -> (f64, f64) {
        (
            p.x * self.zoom + self.offset_x,
            p.y * self.zoom + self.offset_y,
        )
    }

    pub fn to_image(self, x: f64, y: f64) -> Point {
        Point::new(
            (x - self.offset_x) / self.zoom,
            (y - self.offset_y) / self.zoom,
        )
    }

    /// Cabe entera en la vista, centrada y con un margen.
    pub fn fit(image: (f64, f64), viewport: (f64, f64)) -> View {
        const MARGIN: f64 = 24.0;
        let avail_w = (viewport.0 - 2.0 * MARGIN).max(1.0);
        let avail_h = (viewport.1 - 2.0 * MARGIN).max(1.0);
        let zoom = (avail_w / image.0).min(avail_h / image.1);
        Self::centered(zoom.clamp(MIN_ZOOM, MAX_ZOOM), image, viewport)
    }

    /// Un píxel de imagen por píxel de pantalla, centrada.
    pub fn actual_size(image: (f64, f64), viewport: (f64, f64)) -> View {
        Self::centered(1.0, image, viewport)
    }

    fn centered(zoom: f64, image: (f64, f64), viewport: (f64, f64)) -> View {
        View {
            zoom,
            offset_x: (viewport.0 - image.0 * zoom) / 2.0,
            offset_y: (viewport.1 - image.1 * zoom) / 2.0,
        }
    }

    /// Multiplica el zoom manteniendo fijo el punto de pantalla `anchor`.
    pub fn zoom_about(&self, factor: f64, anchor: (f64, f64)) -> View {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let k = zoom / self.zoom;
        View {
            zoom,
            offset_x: anchor.0 - (anchor.0 - self.offset_x) * k,
            offset_y: anchor.1 - (anchor.1 - self.offset_y) * k,
        }
    }

    pub fn panned(&self, dx: f64, dy: f64) -> View {
        View {
            offset_x: self.offset_x + dx,
            offset_y: self.offset_y + dy,
            ..*self
        }
    }

    /// Evita que la imagen se pierda por completo fuera de la vista.
    pub fn keep_visible(&self, image: (f64, f64), viewport: (f64, f64)) -> View {
        let keep = |off: f64, size: f64, view: f64| {
            let keep = KEEP_VISIBLE_PX.min(size).min(view);
            off.clamp(keep - size, view - keep)
        };
        View {
            offset_x: keep(self.offset_x, image.0 * self.zoom, viewport.0),
            offset_y: keep(self.offset_y, image.1 * self.zoom, viewport.1),
            ..*self
        }
    }
}

/// Limita un punto a los píxeles de la imagen.
pub fn clamp_to_image(p: Point, width: u32, height: u32) -> Point {
    Point::new(p.x.clamp(0.0, width as f64), p.y.clamp(0.0, height as f64))
}

/// Último clic colocado (para detectar el doble clic sin depender de la
/// secuencia de eventos de GTK).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Click {
    pub time_ms: u32,
    pub x: f64,
    pub y: f64,
}

pub fn is_double_click(prev: Option<Click>, now: Click) -> bool {
    prev.is_some_and(|p| {
        now.time_ms.wrapping_sub(p.time_ms) <= DOUBLE_CLICK_MS
            && (now.x - p.x).hypot(now.y - p.y) <= DOUBLE_CLICK_DISTANCE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn screen_image_round_trip() {
        let v = View {
            zoom: 2.5,
            offset_x: 13.0,
            offset_y: -40.0,
        };
        let p = Point::new(120.5, 33.25);
        let (sx, sy) = v.to_screen(p);
        let q = v.to_image(sx, sy);
        assert!(close(p.x, q.x) && close(p.y, q.y));
    }

    #[test]
    fn fit_centers_and_contains_image() {
        let v = View::fit((1000.0, 500.0), (548.0, 400.0));
        assert!(close(v.zoom, 0.5));
        let (x0, y0) = v.to_screen(Point::new(0.0, 0.0));
        let (x1, y1) = v.to_screen(Point::new(1000.0, 500.0));
        assert!(close(x0 + x1, 548.0) && close(y0 + y1, 400.0));
        assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= 548.0 && y1 <= 400.0);
    }

    #[test]
    fn actual_size_is_one_to_one_and_centered() {
        let v = View::actual_size((100.0, 100.0), (300.0, 200.0));
        assert_eq!(v.zoom, 1.0);
        assert!(close(v.offset_x, 100.0) && close(v.offset_y, 50.0));
    }

    #[test]
    fn zoom_keeps_point_under_cursor_fixed() {
        let v = View {
            zoom: 1.0,
            offset_x: 30.0,
            offset_y: 10.0,
        };
        let anchor = (200.0, 150.0);
        let before = v.to_image(anchor.0, anchor.1);
        let z = v.zoom_about(3.0, anchor);
        let after = z.to_image(anchor.0, anchor.1);
        assert!(close(before.x, after.x) && close(before.y, after.y));
        assert!(close(z.zoom, 3.0));
    }

    #[test]
    fn zoom_is_clamped() {
        let v = View::default();
        assert_eq!(v.zoom_about(1e9, (0.0, 0.0)).zoom, MAX_ZOOM);
        assert_eq!(v.zoom_about(1e-9, (0.0, 0.0)).zoom, MIN_ZOOM);
    }

    #[test]
    fn pan_cannot_lose_the_image() {
        let v = View::default().panned(-10_000.0, 10_000.0);
        let k = v.keep_visible((500.0, 500.0), (800.0, 600.0));
        assert!(k.offset_x + 500.0 >= KEEP_VISIBLE_PX - 1e-9);
        assert!(k.offset_y <= 600.0 - KEEP_VISIBLE_PX + 1e-9);
        // Una posición razonable no cambia.
        let ok = View {
            zoom: 1.0,
            offset_x: 100.0,
            offset_y: 50.0,
        };
        assert_eq!(ok.keep_visible((500.0, 500.0), (800.0, 600.0)), ok);
    }

    #[test]
    fn clamp_to_image_bounds() {
        let p = clamp_to_image(Point::new(-5.0, 900.0), 640, 480);
        assert_eq!((p.x, p.y), (0.0, 480.0));
    }

    #[test]
    fn double_click_detection() {
        let a = Click {
            time_ms: 1000,
            x: 10.0,
            y: 10.0,
        };
        assert!(is_double_click(
            Some(a),
            Click {
                time_ms: 1300,
                x: 12.0,
                y: 11.0
            }
        ));
        assert!(!is_double_click(
            Some(a),
            Click {
                time_ms: 1500,
                x: 10.0,
                y: 10.0
            }
        ));
        assert!(!is_double_click(
            Some(a),
            Click {
                time_ms: 1100,
                x: 40.0,
                y: 10.0
            }
        ));
        assert!(!is_double_click(None, a));
    }
}

#[cfg(test)]
mod extreme_tests {
    use super::*;

    #[test]
    fn fit_handles_tiny_image_and_zero_viewport() {
        let v = View::fit((1.0, 1.0), (800.0, 600.0));
        assert_eq!(v.zoom, MAX_ZOOM);
        let v = View::fit((4000.0, 3000.0), (0.0, 0.0));
        assert!(v.zoom.is_finite() && v.zoom >= MIN_ZOOM);
        let v = View::fit((100_000.0, 100_000.0), (800.0, 600.0));
        assert_eq!(v.zoom, MIN_ZOOM);
    }

    #[test]
    fn keep_visible_never_panics_with_degenerate_sizes() {
        // `f64::clamp` entra en pánico si min > max: probar combinaciones.
        for &(img, view) in &[
            ((0.5, 0.5), (0.0, 0.0)),
            ((1.0, 1.0), (1.0, 1.0)),
            ((10_000.0, 10.0), (3.0, 2000.0)),
            ((1.0, 1.0), (5000.0, 5000.0)),
        ] {
            for zoom in [MIN_ZOOM, 1.0, MAX_ZOOM] {
                for off in [-1e7, 0.0, 1e7] {
                    let v = View {
                        zoom,
                        offset_x: off,
                        offset_y: -off,
                    }
                    .keep_visible(img, view);
                    assert!(v.offset_x.is_finite() && v.offset_y.is_finite());
                }
            }
        }
    }

    #[test]
    fn zoom_about_extreme_factors_stays_in_range() {
        let v = View::default();
        for f in [0.0, f64::MIN_POSITIVE, 1e300, f64::INFINITY] {
            let z = v.zoom_about(f, (10.0, 10.0));
            assert!((MIN_ZOOM..=MAX_ZOOM).contains(&z.zoom));
            assert!(z.offset_x.is_finite());
        }
    }

    #[test]
    fn double_click_survives_timestamp_wraparound() {
        let a = Click {
            time_ms: u32::MAX - 100,
            x: 0.0,
            y: 0.0,
        };
        let b = Click {
            time_ms: 100,
            x: 1.0,
            y: 1.0,
        };
        assert!(is_double_click(Some(a), b));
        // Un reloj que retrocede no cuenta como doble clic.
        assert!(!is_double_click(Some(b), a));
    }
}
