use std::fmt;

use super::{GuideId, ImageId, Landmark, MeasurementId, ReferenceId, UnitId};

/// Errores del dominio. Ningún dato de entrada provoca un pánico: todo valor
/// inválido termina en una de estas variantes.
#[derive(Debug, Clone, PartialEq)]
pub enum DomainError {
    /// Coordenada NaN, infinita o fuera de ±[`super::MAX_COORDINATE`].
    InvalidPoint,
    /// Segmento o camino cuya longitud es nula (puntos coincidentes).
    ZeroLength,
    /// Longitud real ≤ 0, NaN, infinita o desorbitada.
    InvalidLength,
    InvalidParts,
    /// Tolerancia negativa, no finita o mayor o igual que el propio valor.
    InvalidTolerance,
    /// Error de marcado en píxeles negativo, no finito o desorbitado.
    InvalidMarkingError,
    /// Canon de proporciones con un número de cabezas no válido.
    InvalidCanon,
    /// Ancho o alto de imagen igual a cero.
    InvalidImageSize,
    /// Nombre vacío tras recortar espacios.
    EmptyName,
    /// Nombre más largo que el máximo admitido.
    NameTooLong {
        max_bytes: usize,
    },
    NotEnoughPoints {
        required: usize,
        got: usize,
    },
    TooManyPoints {
        max: usize,
        got: usize,
    },
    PointIndexOutOfRange {
        index: usize,
        len: usize,
    },
    /// La herramienta no se crea con una lista de clics sueltos (proporción,
    /// que se define con dos medidas, y ficha, con puntos con nombre).
    NotPointBased,
    /// La medida no es una longitud (se esperaba distancia, polilínea,
    /// altura/anchura, regla de cabezas o ficha).
    NotALength,
    /// Ángulo con un lado de longitud nula.
    DegenerateAngle,
    /// Regla de cabezas cuyo eje coronilla→suelo mide cero o cuyo mentón no
    /// cae entre la coronilla y el suelo.
    DegenerateHeadRuler,
    /// Ficha del personaje cuyo eje del cuerpo (coronilla→planta del pie, o
    /// coronilla→suelo sin planta) mide cero.
    DegenerateSheet,
    /// Contorno cuyo ancho mide cero o cuya profundidad no es positiva.
    DegenerateGirth,
    /// La profundidad de un contorno debe ser una medida de longitud
    /// (distancia, polilínea, altura/anchura, regla, ficha) distinta del
    /// propio contorno: no otro contorno, una proporción, un ángulo ni un
    /// rectángulo.
    InvalidGirthDepth,
    /// La operación solo vale para un contorno.
    NotAGirth,
    /// Falta un punto de la ficha: obligatorio al crearla, o el que
    /// necesita el valor pedido (p. ej. el mentón para usarla como cabeza).
    MissingLandmark(Landmark),
    /// El mismo punto de la ficha se dio dos veces.
    DuplicateLandmark(Landmark),
    /// Un punto de la ficha está mal colocado (p. ej. el mentón fuera del
    /// eje del cuerpo).
    MisplacedLandmark(Landmark),
    /// División por una medida de valor cero.
    DivisionByZero,
    /// Proporción entre magnitudes distintas (longitud frente a área...).
    DimensionMismatch,
    /// Proporción entre imágenes distintas sin calibrar ambas.
    IncomparableScales,
    /// Una proporción no puede referirse a otra proporción.
    NestedRatio,
    /// La medida a la que se refiere una proporción (o la profundidad de un
    /// contorno) ya no existe.
    MissingReference(MeasurementId),
    /// Clave de referencia predefinida desconocida.
    UnknownPreset,
    /// La referencia predefinida depende de la estatura y no se indicó.
    StatureRequired,
    UnknownImage(ImageId),
    UnknownMeasurement(MeasurementId),
    UnknownUnit(UnitId),
    UnknownReference(ReferenceId),
    /// Identificador repetido al reconstruir un documento.
    DuplicateId(u64),
    /// Contador de identificadores incoherente al reconstruir un documento.
    InvalidIdCounter,
    /// La operación necesita una imagen calibrada.
    NotCalibrated,
    /// Se agotaron los ids que el formato admite (documento con un contador
    /// de ids en su máximo).
    IdSpaceExhausted,
    /// La operación necesita dos imágenes distintas (p. ej. transferir
    /// escala de una imagen a sí misma).
    SameImage,
    /// Deshacer o rehacer mientras se ejecuta una operación agrupada
    /// ([`crate::Editor::group`]): el historial no admite saltos a medias.
    GroupInProgress,
    /// La medida ya está en la comparativa (no admite repetidos).
    AlreadyInLineup(MeasurementId),
    /// La medida no está en la comparativa.
    NotInLineup(MeasurementId),
    /// La comparativa ya tiene el máximo de entradas ([`crate::MAX_LINEUP`]).
    LineupFull,
    UnknownGuide(GuideId),
    /// Posición de una guía no finita o fuera de la imagen (`0 ..= alto`
    /// si es horizontal, `0 ..= ancho` si es vertical).
    GuideOutsideImage,
    /// El suelo solo puede ser una guía horizontal.
    GroundNotHorizontal,
    /// La imagen ya tiene suelo (al devolver una guía borrada que lo era).
    GroundAlreadySet,
    /// La imagen ya tiene el máximo de guías ([`crate::MAX_GUIDES`]).
    TooManyGuides {
        max: usize,
    },
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use DomainError::*;
        match self {
            InvalidPoint => f.write_str("punto con coordenadas no válidas"),
            ZeroLength => f.write_str("los puntos coinciden: la longitud es cero"),
            InvalidLength => f.write_str("la longitud real debe ser un número positivo"),
            InvalidParts => f.write_str("el segmento necesita entre 2 y 100 partes"),
            InvalidTolerance => f.write_str("la tolerancia debe ser positiva y menor que el valor"),
            InvalidMarkingError => f.write_str("el error de marcado no es válido"),
            InvalidCanon => f.write_str("el número de cabezas del canon no es válido"),
            InvalidImageSize => f.write_str("la imagen no puede tener tamaño cero"),
            EmptyName => f.write_str("el nombre no puede estar vacío"),
            NameTooLong { max_bytes } => {
                write!(f, "el nombre es demasiado largo (máximo {max_bytes} bytes)")
            }
            NotEnoughPoints { required, got } => {
                write!(f, "faltan puntos: se necesitan {required} y hay {got}")
            }
            TooManyPoints { max, got } => {
                write!(f, "sobran puntos: como máximo {max} y hay {got}")
            }
            PointIndexOutOfRange { index, len } => {
                write!(f, "el punto {index} no existe (hay {len})")
            }
            NotPointBased => f.write_str("esta herramienta no se crea con una lista de puntos"),
            NotALength => f.write_str("la medida no es una longitud"),
            DegenerateAngle => f.write_str("el ángulo tiene un lado de longitud cero"),
            DegenerateHeadRuler => f.write_str(
                "regla de cabezas no válida: el mentón debe quedar entre la coronilla y el suelo",
            ),
            DegenerateSheet => {
                f.write_str("ficha no válida: la coronilla coincide con el suelo o con la planta")
            }
            DegenerateGirth => {
                f.write_str("contorno no válido: el ancho o la profundidad miden cero")
            }
            InvalidGirthDepth => f.write_str(
                "la profundidad de un contorno debe ser otra medida de longitud (no un contorno ni una proporción)",
            ),
            NotAGirth => f.write_str("la medida no es un contorno"),
            MissingLandmark(l) => write!(f, "falta marcar {}", l.name()),
            DuplicateLandmark(l) => write!(f, "se ha marcado dos veces {}", l.name()),
            MisplacedLandmark(l) => {
                write!(f, "{} no está entre la coronilla y el suelo", l.name())
            }
            DivisionByZero => f.write_str("la medida del denominador vale cero"),
            DimensionMismatch => f.write_str("no se pueden comparar magnitudes distintas"),
            IncomparableScales => {
                f.write_str("para comparar medidas de imágenes distintas hay que calibrar ambas")
            }
            NestedRatio => f.write_str("una proporción no puede usar otra proporción"),
            MissingReference(id) => write!(f, "la medida {} ya no existe", id.raw()),
            UnknownPreset => f.write_str("referencia predefinida desconocida"),
            StatureRequired => f.write_str("esta referencia necesita conocer la estatura"),
            UnknownImage(id) => write!(f, "la imagen {} no existe", id.raw()),
            UnknownMeasurement(id) => write!(f, "la medida {} no existe", id.raw()),
            UnknownUnit(id) => write!(f, "la unidad {} no existe", id.raw()),
            UnknownReference(id) => write!(f, "la referencia {} no existe", id.raw()),
            DuplicateId(id) => write!(f, "identificador repetido: {id}"),
            InvalidIdCounter => f.write_str("contador de identificadores incoherente"),
            NotCalibrated => f.write_str("la imagen no está calibrada"),
            IdSpaceExhausted => f.write_str("el documento no admite más elementos"),
            SameImage => f.write_str("la imagen de origen y la de destino son la misma"),
            GroupInProgress => {
                f.write_str("no se puede deshacer ni rehacer en mitad de una operación")
            }
            AlreadyInLineup(id) => write!(f, "la medida {} ya está en la comparativa", id.raw()),
            NotInLineup(id) => write!(f, "la medida {} no está en la comparativa", id.raw()),
            LineupFull => f.write_str("la comparativa ya tiene el máximo de entradas"),
            UnknownGuide(id) => write!(f, "la guía {} no existe", id.raw()),
            GuideOutsideImage => f.write_str("la guía debe quedar dentro de la imagen"),
            GroundNotHorizontal => f.write_str("solo una guía horizontal puede ser el suelo"),
            GroundAlreadySet => f.write_str("la imagen ya tiene suelo"),
            TooManyGuides { max } => {
                write!(f, "la imagen ya tiene el máximo de guías ({max})")
            }
        }
    }
}

impl std::error::Error for DomainError {}
