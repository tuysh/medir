//! Progreso del modo guiado de la ficha del personaje: qué punto toca,
//! cuáles se marcaron o se saltaron, y atrás/saltar/terminar. Sin GTK.

use medidas_core::{Landmark, Point};

/// Un punto ya resuelto: marcado (`Some`) o saltado (`None`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    point: Option<Point>,
    /// Saltado solo, por una dependencia (codo y muñeca sin «el otro
    /// hombro»), no por el usuario.
    auto: bool,
}

/// Los `Landmark::GUIDE` ya resueltos, en orden de la guía (no el canónico).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetProgress {
    steps: Vec<Step>,
}

impl SheetProgress {
    /// El punto que toca; `None` si ya están todos resueltos.
    pub fn next(&self) -> Option<Landmark> {
        Landmark::GUIDE.get(self.steps.len()).copied()
    }

    /// Posición (1…12) del punto que toca.
    pub fn position(&self) -> usize {
        (self.steps.len() + 1).min(Landmark::GUIDE.len())
    }

    /// Marca el punto que toca. No hace nada si ya están todos.
    pub fn mark(&mut self, p: Point) {
        if self.next().is_some() {
            self.steps.push(Step {
                point: Some(p),
                auto: false,
            });
        }
    }

    pub fn can_skip(&self) -> bool {
        self.next().is_some_and(|l| !l.is_required())
    }

    /// Salta el punto que toca si es opcional. Saltar «el otro hombro»
    /// salta también codo y muñeca (no sirven sin él).
    pub fn skip(&mut self) {
        let Some(l) = self.next().filter(|l| !l.is_required()) else {
            return;
        };
        self.steps.push(Step {
            point: None,
            auto: false,
        });
        if l == Landmark::ShoulderB {
            while matches!(self.next(), Some(Landmark::Elbow | Landmark::Wrist)) {
                self.steps.push(Step {
                    point: None,
                    auto: true,
                });
            }
        }
    }

    pub fn can_back(&self) -> bool {
        !self.steps.is_empty()
    }

    /// Deshace el último paso del usuario (con los saltos automáticos que
    /// provocó).
    pub fn back(&mut self) {
        while let Some(step) = self.steps.pop() {
            if !step.auto {
                break;
            }
        }
    }

    /// Hay coronilla y suelo (los dos primeros de la guía): se puede crear
    /// la ficha.
    pub fn can_finish(&self) -> bool {
        self.steps.len() >= 2
    }

    /// Ya están todos resueltos.
    pub fn is_complete(&self) -> bool {
        self.next().is_none()
    }

    /// Los puntos marcados con su nombre, para `Shape::sheet`.
    pub fn pairs(&self) -> Vec<(Landmark, Point)> {
        Landmark::GUIDE
            .iter()
            .zip(&self.steps)
            .filter_map(|(l, s)| s.point.map(|p| (*l, p)))
            .collect()
    }

    /// Nada resuelto aún (ni marcado ni saltado).
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn clear(&mut self) {
        self.steps.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(n: f64) -> Point {
        Point::new(n, n)
    }

    #[test]
    fn asks_in_guide_order() {
        let mut g = SheetProgress::default();
        assert!(g.is_empty());
        for (i, l) in Landmark::GUIDE.into_iter().enumerate() {
            assert_eq!(g.next(), Some(l));
            assert_eq!(g.position(), i + 1);
            g.mark(pt(i as f64));
        }
        assert!(g.is_complete());
        assert_eq!(g.next(), None);
        assert_eq!(g.pairs().len(), 12);
        g.mark(pt(99.0));
        assert_eq!(g.pairs().len(), 12, "marcar de más no hace nada");
    }

    #[test]
    fn required_points_cannot_be_skipped() {
        let mut g = SheetProgress::default();
        assert!(!g.can_skip());
        g.skip();
        assert!(g.is_empty());
        g.mark(pt(0.0));
        assert!(!g.can_skip(), "el suelo es obligatorio");
        g.skip();
        assert_eq!(g.next(), Some(Landmark::Ground));
        g.mark(pt(1.0));
        assert!(g.can_skip());
        assert!(g.can_finish());
    }

    #[test]
    fn cannot_finish_without_crown_and_ground() {
        let mut g = SheetProgress::default();
        assert!(!g.can_finish());
        g.mark(pt(0.0));
        assert!(!g.can_finish());
        g.mark(pt(1.0));
        assert!(g.can_finish());
    }

    #[test]
    fn skipping_second_shoulder_skips_elbow_and_wrist() {
        let mut g = SheetProgress::default();
        g.mark(pt(0.0));
        g.mark(pt(1.0));
        g.skip(); // punto más alto
        g.skip(); // planta
        g.mark(pt(2.0)); // mentón
        g.mark(pt(3.0)); // un hombro
        assert_eq!(g.next(), Some(Landmark::ShoulderB));
        g.skip();
        assert_eq!(g.next(), Some(Landmark::Waist));
        g.mark(pt(7.0));
        let landmarks: Vec<_> = g.pairs().into_iter().map(|(l, _)| l).collect();
        assert_eq!(
            landmarks,
            [
                Landmark::Crown,
                Landmark::Ground,
                Landmark::Chin,
                Landmark::ShoulderA,
                Landmark::Waist
            ]
        );
        // Atrás deshace la cintura; otro atrás, todo el salto en cascada.
        g.back();
        assert_eq!(g.next(), Some(Landmark::Waist));
        g.back();
        assert_eq!(g.next(), Some(Landmark::ShoulderB));
        assert_eq!(g.pairs().len(), 4);
    }

    #[test]
    fn skipping_elbow_alone_is_one_step() {
        let mut g = SheetProgress::default();
        for i in 0..7 {
            g.mark(pt(i as f64));
        }
        assert_eq!(g.next(), Some(Landmark::Elbow));
        g.skip();
        assert_eq!(g.next(), Some(Landmark::Wrist));
        g.back();
        assert_eq!(g.next(), Some(Landmark::Elbow));
    }

    #[test]
    fn back_to_empty_and_clear() {
        let mut g = SheetProgress::default();
        assert!(!g.can_back());
        g.mark(pt(0.0));
        assert!(g.can_back());
        g.back();
        assert!(g.is_empty() && !g.can_back());
        g.mark(pt(0.0));
        g.mark(pt(1.0));
        g.clear();
        assert!(g.is_empty());
        assert_eq!(g.next(), Some(Landmark::Crown));
    }
}
