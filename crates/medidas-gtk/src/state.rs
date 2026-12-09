//! Estado de la aplicación compartido por todos los widgets. La lógica de
//! medidas vive en `medidas_core::Editor`; aquí solo está lo que es propio
//! de la interfaz (herramienta, selección, vista).

use std::collections::HashSet;

use medidas_core::{
    Editor, GirthZone, ImageId, MeasurementId, Point, ReferenceImage, ToolInput, ToolKind,
};

use crate::hit::{Owner, Target};
use crate::paint::Raster;
use crate::sheet_guide::SheetProgress;
use crate::view::{Click, View};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Calibrate,
    Guide,
    Measure(ToolKind),
}

impl Tool {
    /// Orden de la paleta.
    pub const ALL: [Tool; 16] = [
        Tool::Select,
        Tool::Calibrate,
        Tool::Measure(ToolKind::Distance),
        Tool::Measure(ToolKind::Polyline),
        Tool::Measure(ToolKind::Angle),
        Tool::Measure(ToolKind::Height),
        Tool::Measure(ToolKind::Width),
        Tool::Measure(ToolKind::Rectangle),
        Tool::Measure(ToolKind::Circle),
        Tool::Measure(ToolKind::Ellipse),
        Tool::Measure(ToolKind::Division),
        Tool::Measure(ToolKind::HeadRuler),
        Tool::Measure(ToolKind::Sheet),
        Tool::Measure(ToolKind::Girth),
        Tool::Measure(ToolKind::Ratio),
        Tool::Guide,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "Seleccionar",
            Tool::Calibrate => "Calibrar",
            Tool::Guide => "Guía",
            Tool::Measure(k) => k.name(),
        }
    }

    /// Atajo de una sola tecla (minúscula).
    pub fn key(self) -> char {
        match self {
            Tool::Select => 'v',
            Tool::Calibrate => 'c',
            Tool::Guide => 'g',
            Tool::Measure(ToolKind::Circle) => 'i',
            Tool::Measure(ToolKind::Ellipse) => 'e',
            Tool::Measure(ToolKind::Division) => 'j',
            Tool::Measure(ToolKind::Distance) => 'd',
            Tool::Measure(ToolKind::Polyline) => 'p',
            Tool::Measure(ToolKind::Angle) => 'a',
            Tool::Measure(ToolKind::Height) => 'h',
            Tool::Measure(ToolKind::Width) => 'w',
            Tool::Measure(ToolKind::Rectangle) => 'r',
            Tool::Measure(ToolKind::HeadRuler) => 'k',
            Tool::Measure(ToolKind::Sheet) => 'f',
            Tool::Measure(ToolKind::Girth) => 'n',
            Tool::Measure(ToolKind::Ratio) => 'o',
        }
    }

    pub fn from_key(c: char) -> Option<Tool> {
        let c = c.to_lowercase().next()?;
        Tool::ALL.into_iter().find(|t| t.key() == c)
    }

    /// Cuántos puntos hacen falta; `None` si no se colocan puntos.
    pub fn points(self) -> Option<(usize, usize)> {
        match self {
            Tool::Select | Tool::Guide => None,
            Tool::Calibrate => Some((2, usize::MAX)),
            Tool::Measure(k) => match k.input() {
                ToolInput::Points { min, max } => Some((min, max)),
                // La proporción elige medidas y la ficha tiene su propio
                // flujo guiado ([`Tool::is_sheet`]): ninguna usa `pending`.
                ToolInput::TwoMeasurements | ToolInput::Landmarks => None,
            },
        }
    }

    /// Modo guiado de la ficha del personaje.
    pub fn is_sheet(self) -> bool {
        self == Tool::Measure(ToolKind::Sheet)
    }

    /// Se hacen clics que colocan puntos sobre la imagen (lupa y cruz).
    pub fn places_points(self) -> bool {
        self.points().is_some() || self.is_sheet()
    }

    /// Se coloca punto a punto y se termina con doble clic o Intro.
    pub fn is_open_path(self) -> bool {
        self.points().is_some_and(|(min, max)| max > min)
    }
}

/// Gesto de arrastre en curso sobre el lienzo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Drag {
    None,
    /// Desplaza la vista.
    Pan {
        start: View,
    },
    /// Mueve un punto de una medida o referencia.
    Handle {
        owner: Owner,
        index: usize,
        start: (f64, f64),
    },
    Guide {
        id: medidas_core::GuideId,
        position: f64,
    },
    /// Un clic en una herramienta de colocar puntos (se decide al soltar).
    Place,
}

impl Drag {
    pub fn handle(target: Target, start: (f64, f64)) -> Option<Drag> {
        match target {
            Target::Handle(owner, index) => Some(Drag::Handle {
                owner,
                index,
                start,
            }),
            Target::Body(_) => None,
        }
    }
}

pub struct State {
    pub editor: Editor,
    pub active: Option<ImageId>,
    pub tool: Tool,
    pub selection: Option<Owner>,
    /// Puntos ya colocados de la medida o calibración en curso.
    pub pending: Vec<Point>,
    /// Puntos ya resueltos de la ficha guiada en curso.
    pub sheet: SheetProgress,
    /// Primera medida elegida para una proporción.
    pub ratio_first: Option<MeasurementId>,
    pub view: View,
    /// Hay que ajustar la vista a la ventana en cuanto se conozca su tamaño.
    pub fit_pending: bool,
    /// Imagen activa decodificada y lista para pintar (la única en memoria).
    pub raster: Option<Raster>,
    /// Imágenes que no se pudieron decodificar (no se reintenta ni se
    /// repite el aviso en cada refresco).
    pub undecodable: HashSet<ImageId>,
    pub drag: Drag,
    /// Posición del cursor sobre el lienzo.
    pub cursor: Option<(f64, f64)>,
    pub space_down: bool,
    pub last_click: Option<Click>,
    /// Imágenes cuyo aviso de «sin escala» se ha descartado.
    pub banner_dismissed: HashSet<ImageId>,
    /// Ya se confirmó descartar los cambios: el cierre sigue adelante.
    pub close_confirmed: bool,
    /// Vista de partida de un gesto de pellizco.
    pub pinch_start: Option<View>,
    /// El popover de calibración está abierto: el lienzo no coloca puntos.
    pub calibration_open: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            editor: Editor::new(),
            active: None,
            tool: Tool::Select,
            selection: None,
            pending: Vec::new(),
            sheet: SheetProgress::default(),
            ratio_first: None,
            view: View::default(),
            fit_pending: false,
            raster: None,
            undecodable: HashSet::new(),
            drag: Drag::None,
            cursor: None,
            space_down: false,
            last_click: None,
            banner_dismissed: HashSet::new(),
            close_confirmed: false,
            pinch_start: None,
            calibration_open: false,
        }
    }

    pub fn active_image(&self) -> Option<&ReferenceImage> {
        self.editor.document().image(self.active?)
    }

    pub fn has_images(&self) -> bool {
        !self.editor.document().images().is_empty()
    }

    /// Tamaño de la imagen activa en píxeles.
    pub fn image_size(&self) -> Option<(f64, f64)> {
        self.active_image()
            .map(|i| (i.width() as f64, i.height() as f64))
    }

    /// ¿Hay que mostrar la lupa?
    pub fn loupe_visible(&self) -> bool {
        self.cursor.is_some()
            && match self.drag {
                Drag::Pan { .. } | Drag::Guide { .. } => false,
                Drag::Handle { .. } => true,
                Drag::None | Drag::Place => self.tool.places_points() && !self.space_down,
            }
    }
}

/// Zona de un contorno nuevo: la primera que falta en la imagen en el orden
/// busto, cintura, cadera, extremidad. Con busto, cintura y cadera ya
/// puestos (o con las cuatro) es «extremidad o cuello». Tres pares de clics,
/// de arriba abajo, dan B-C-C.
pub fn default_girth_zone(existing: impl IntoIterator<Item = GirthZone>) -> GirthZone {
    let existing: Vec<GirthZone> = existing.into_iter().collect();
    GirthZone::ALL
        .into_iter()
        .find(|z| !existing.contains(z))
        .unwrap_or(GirthZone::Limb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_girth_zone_is_the_first_missing_one() {
        use GirthZone::*;
        assert_eq!(default_girth_zone([]), Bust);
        assert_eq!(default_girth_zone([Bust]), Waist);
        assert_eq!(default_girth_zone([Bust, Waist]), Hip);
        assert_eq!(default_girth_zone([Bust, Waist, Hip]), Limb);
        assert_eq!(default_girth_zone([Bust, Waist, Hip, Limb]), Limb);
        // Falta una intermedia (se borró la cintura): se rellena.
        assert_eq!(default_girth_zone([Bust, Hip]), Waist);
        assert_eq!(default_girth_zone([Waist]), Bust);
        assert_eq!(default_girth_zone([Limb]), Bust);
    }

    #[test]
    fn tool_keys_are_unique_and_round_trip() {
        for t in Tool::ALL {
            assert_eq!(Tool::from_key(t.key()), Some(t));
            assert_eq!(Tool::from_key(t.key().to_ascii_uppercase()), Some(t));
        }
        assert_eq!(Tool::from_key('z'), None);
    }

    #[test]
    fn point_requirements() {
        assert_eq!(Tool::Select.points(), None);
        assert_eq!(Tool::Measure(ToolKind::Ratio).points(), None);
        assert_eq!(Tool::Measure(ToolKind::Angle).points(), Some((3, 3)));
        assert!(Tool::Measure(ToolKind::Polyline).is_open_path());
        assert!(Tool::Calibrate.is_open_path());
        assert!(Tool::Measure(ToolKind::Sheet).is_sheet());
        assert!(Tool::Measure(ToolKind::Sheet).places_points());
        assert!(!Tool::Measure(ToolKind::Ratio).places_points());
        assert!(!Tool::Measure(ToolKind::Sheet).is_open_path());
        assert!(!Tool::Measure(ToolKind::Distance).is_open_path());
    }
}

#[cfg(test)]
mod loupe_tests {
    use super::*;

    #[test]
    fn loupe_follows_tool_and_drag() {
        let mut st = State::new();
        st.cursor = Some((1.0, 1.0));
        assert!(!st.loupe_visible(), "con Seleccionar no hay lupa");
        st.tool = Tool::Measure(ToolKind::Distance);
        assert!(st.loupe_visible());
        st.tool = Tool::Measure(ToolKind::Sheet);
        assert!(st.loupe_visible(), "la ficha también muestra la lupa");
        st.tool = Tool::Measure(ToolKind::Distance);
        st.space_down = true;
        assert!(!st.loupe_visible());
        st.drag = Drag::Pan {
            start: View::default(),
        };
        assert!(!st.loupe_visible());
        st.cursor = None;
        st.drag = Drag::None;
        assert!(!st.loupe_visible());
    }
}
