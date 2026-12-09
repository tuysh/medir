//! Cambios reversibles sobre el documento.
//!
//! Cada [`Change`] sabe aplicarse y devuelve su inverso: deshacer es aplicar
//! el inverso, que a su vez devuelve el cambio original para rehacer. Las
//! variantes `Set*` intercambian el valor guardado con el del documento.
//! Así el historial guarda solo la diferencia (nunca copias del documento),
//! y una imagen borrada viaja con sus bytes compartidos (`Arc`), sin copiar.

use crate::domain::{
    CustomUnit, Document, DomainError, Guide, GuideId, ImageId, Measurement, MeasurementId,
    Reference, ReferenceImage, Shape, Unit, UnitId, MAX_GUIDES,
};

#[derive(Debug, Clone)]
pub(crate) enum Change {
    InsertImage {
        index: usize,
        image: Box<ReferenceImage>,
    },
    RemoveImage {
        id: ImageId,
    },
    SetImageName {
        image: ImageId,
        name: String,
    },
    SetDisplayUnit {
        image: ImageId,
        unit: Unit,
    },
    SetReferences {
        image: ImageId,
        references: Vec<Reference>,
    },
    InsertUnit {
        image: ImageId,
        index: usize,
        unit: CustomUnit,
    },
    RemoveUnit {
        image: ImageId,
        id: UnitId,
    },
    InsertMeasurement {
        image: ImageId,
        index: usize,
        measurement: Measurement,
    },
    RemoveMeasurement {
        image: ImageId,
        id: MeasurementId,
    },
    SetMeasurementName {
        image: ImageId,
        id: MeasurementId,
        name: String,
    },
    SetShape {
        image: ImageId,
        id: MeasurementId,
        shape: Shape,
    },
    SetMarkingError {
        px: f64,
    },
    /// Entrada de la comparativa en `index` (recortado al final).
    InsertLineup {
        index: usize,
        id: MeasurementId,
    },
    RemoveLineup {
        id: MeasurementId,
    },
    /// Lleva una entrada de la comparativa a `index`.
    MoveInLineup {
        id: MeasurementId,
        index: usize,
    },
    /// Guía en `index` (recortado al final); con `ground`, pasa a ser el
    /// suelo de la imagen (la imagen no debe tenerlo: devolver una guía
    /// borrada que lo era).
    InsertGuide {
        image: ImageId,
        index: usize,
        guide: Guide,
        ground: bool,
    },
    /// Quita una guía; si era el suelo, la imagen se queda sin suelo y el
    /// inverso lo devuelve.
    RemoveGuide {
        image: ImageId,
        id: GuideId,
    },
    SetGuidePosition {
        image: ImageId,
        id: GuideId,
        position: f64,
    },
    SetGuideName {
        image: ImageId,
        id: GuideId,
        name: String,
    },
    SetGround {
        image: ImageId,
        ground: Option<GuideId>,
    },
    /// Varios cambios que forman un solo paso de deshacer (se aplican en
    /// orden; el inverso es la lista de inversos al revés).
    Batch(Vec<Change>),
}

impl Change {
    /// Aplica el cambio y devuelve su inverso. Si falla, el documento no se
    /// ha modificado.
    pub(crate) fn apply(self, doc: &mut Document) -> Result<Change, DomainError> {
        Ok(match self {
            Change::InsertImage { index, image } => {
                let id = image.id();
                doc.insert_image(index, *image);
                Change::RemoveImage { id }
            }
            Change::RemoveImage { id } => {
                let (index, image) = doc.remove_image(id)?;
                Change::InsertImage {
                    index,
                    image: Box::new(image),
                }
            }
            Change::SetImageName { image, name } => {
                let name = doc.image_mut(image)?.replace_name(name);
                Change::SetImageName { image, name }
            }
            Change::SetDisplayUnit { image, unit } => {
                let unit = doc.image_mut(image)?.replace_display_unit(unit);
                Change::SetDisplayUnit { image, unit }
            }
            Change::SetReferences { image, references } => {
                let references = doc.image_mut(image)?.replace_references(references);
                Change::SetReferences { image, references }
            }
            Change::InsertUnit { image, index, unit } => {
                let id = unit.id();
                doc.image_mut(image)?.insert_unit(index, unit);
                Change::RemoveUnit { image, id }
            }
            Change::RemoveUnit { image, id } => {
                let (index, unit) = doc.image_mut(image)?.remove_unit(id)?;
                Change::InsertUnit { image, index, unit }
            }
            Change::InsertMeasurement {
                image,
                index,
                measurement,
            } => {
                let id = measurement.id();
                doc.image_mut(image)?.insert_measurement(index, measurement);
                Change::RemoveMeasurement { image, id }
            }
            Change::RemoveMeasurement { image, id } => {
                let (index, measurement) = doc.image_mut(image)?.remove_measurement(id)?;
                Change::InsertMeasurement {
                    image,
                    index,
                    measurement,
                }
            }
            Change::SetMeasurementName { image, id, name } => {
                let name = doc
                    .image_mut(image)?
                    .measurement_mut(id)?
                    .replace_name(name);
                Change::SetMeasurementName { image, id, name }
            }
            Change::SetShape { image, id, shape } => {
                let shape = doc
                    .image_mut(image)?
                    .measurement_mut(id)?
                    .replace_shape(shape);
                Change::SetShape { image, id, shape }
            }
            Change::SetMarkingError { px } => Change::SetMarkingError {
                px: doc.replace_marking_error(px),
            },
            Change::InsertLineup { index, id } => {
                doc.insert_into_lineup(index, id)?;
                Change::RemoveLineup { id }
            }
            Change::RemoveLineup { id } => Change::InsertLineup {
                index: doc.remove_from_lineup(id)?,
                id,
            },
            Change::MoveInLineup { id, index } => Change::MoveInLineup {
                index: doc.move_in_lineup(id, index)?,
                id,
            },
            Change::InsertGuide {
                image,
                index,
                guide,
                ground,
            } => {
                let id = guide.id();
                doc.image_mut(image)?.insert_guide(index, guide, ground)?;
                Change::RemoveGuide { image, id }
            }
            Change::RemoveGuide { image, id } => {
                let (index, guide, ground) = doc.image_mut(image)?.remove_guide(id)?;
                Change::InsertGuide {
                    image,
                    index,
                    guide,
                    ground,
                }
            }
            Change::SetGuidePosition {
                image,
                id,
                position,
            } => {
                let position = doc
                    .image_mut(image)?
                    .guide_mut(id)?
                    .replace_position(position);
                Change::SetGuidePosition {
                    image,
                    id,
                    position,
                }
            }
            Change::SetGuideName { image, id, name } => {
                let name = doc.image_mut(image)?.guide_mut(id)?.replace_name(name);
                Change::SetGuideName { image, id, name }
            }
            Change::SetGround { image, ground } => {
                let ground = doc.image_mut(image)?.replace_ground(ground)?;
                Change::SetGround { image, ground }
            }
            Change::Batch(changes) => {
                let mut inverses = Vec::with_capacity(changes.len());
                for change in changes {
                    match change.apply(doc) {
                        Ok(inverse) => inverses.push(inverse),
                        Err(e) => {
                            // Se deja el documento como estaba. Los inversos
                            // de cambios recién aplicados no pueden fallar;
                            // si lo hicieran, el historial se descarta arriba.
                            for inverse in inverses.into_iter().rev() {
                                inverse.apply(doc)?;
                            }
                            return Err(e);
                        }
                    }
                }
                inverses.reverse();
                Change::Batch(inverses)
            }
        })
    }

    /// ¿Se puede aplicar este cambio aunque después haya habido otros (deshacer
    /// una acción concreta que ya no es la última)? Solo los que añaden o
    /// quitan un elemento entero por su id: no pisan ediciones posteriores.
    /// Los `Set*` sustituyen un valor completo y podrían deshacer cambios
    /// posteriores sin que el usuario lo pida, así que no se admiten.
    pub(crate) fn applies_out_of_order(&self, doc: &Document) -> bool {
        match self {
            Change::InsertImage { image, .. } => doc.image(image.id()).is_none(),
            Change::RemoveImage { id } => doc.image(*id).is_some(),
            Change::InsertUnit { image, unit, .. } => doc
                .image(*image)
                .is_some_and(|i| i.custom_unit(unit.id()).is_none()),
            Change::RemoveUnit { image, id } => doc
                .image(*image)
                .is_some_and(|i| i.custom_unit(*id).is_some()),
            Change::InsertMeasurement {
                image, measurement, ..
            } => doc.image(*image).is_some() && doc.find_measurement(measurement.id()).is_none(),
            Change::RemoveMeasurement { image, id } => doc
                .image(*image)
                .is_some_and(|i| i.measurement(*id).is_some()),
            Change::InsertLineup { id, .. } => !doc.lineup().contains(id),
            Change::RemoveLineup { id } => doc.lineup().contains(id),
            // Devolver una guía borrada: no debe existir, debe caber y, si
            // era el suelo, la imagen no debe haber elegido otro después.
            Change::InsertGuide {
                image,
                guide,
                ground,
                ..
            } => doc.image(*image).is_some_and(|i| {
                i.guide(guide.id()).is_none()
                    && i.guides().len() < MAX_GUIDES
                    && !(*ground && i.ground().is_some())
            }),
            Change::RemoveGuide { image, id } => {
                doc.image(*image).is_some_and(|i| i.guide(*id).is_some())
            }
            Change::Batch(changes) => changes.iter().all(|c| c.applies_out_of_order(doc)),
            Change::SetImageName { .. }
            | Change::SetDisplayUnit { .. }
            | Change::SetReferences { .. }
            | Change::SetMeasurementName { .. }
            | Change::SetShape { .. }
            | Change::SetMarkingError { .. }
            | Change::SetGuidePosition { .. }
            | Change::SetGuideName { .. }
            | Change::SetGround { .. }
            | Change::MoveInLineup { .. } => false,
        }
    }
}
