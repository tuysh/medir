use std::path::Path;

use crate::domain::Document;

/// Puerto de persistencia del documento. Es la única frontera de E/S del
/// núcleo; la implementación real es [`crate::adapters::lum::LumStore`] y
/// los tests pueden usar una en memoria.
pub trait DocumentStore {
    type Error;

    fn load(&self, path: &Path) -> Result<Document, Self::Error>;

    fn save(&self, path: &Path, document: &Document) -> Result<(), Self::Error>;
}
