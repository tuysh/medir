//! Historial acotado de deshacer/rehacer e indicador de cambios sin guardar.

use std::collections::VecDeque;

use super::change::Change;
use crate::domain::{Document, DomainError};

/// Entrada del historial: el cambio a aplicar y el estado al que se llega.
#[derive(Debug)]
struct Entry {
    change: Change,
    state: u64,
}

/// Cada estado del documento recibe un número único; el documento está
/// «sin modificar» si el estado actual es el que se guardó. Funciona aunque
/// se deshaga, se rehaga o se recorte el historial.
#[derive(Debug)]
pub(crate) struct History {
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    limit: usize,
    current: u64,
    next_state: u64,
    saved: Option<u64>,
    /// Grupo abierto: inversos acumulados y estado de partida. Se cierra en
    /// una sola entrada (ver [`History::end_group`]).
    group: Option<(Vec<Change>, u64)>,
}

impl History {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            limit,
            current: 0,
            next_state: 1,
            saved: Some(0),
            group: None,
        }
    }

    fn fresh_state(&mut self) -> u64 {
        let s = self.next_state;
        self.next_state = self.next_state.wrapping_add(1);
        s
    }

    fn push_undo(&mut self, entry: Entry) {
        if self.limit == 0 {
            return;
        }
        if self.undo.len() >= self.limit {
            self.undo.pop_front();
        }
        self.undo.push_back(entry);
    }

    /// Registra el inverso de un cambio recién aplicado.
    pub(crate) fn record(&mut self, inverse: Change) {
        if let Some((changes, _)) = &mut self.group {
            changes.push(inverse);
            self.current = self.fresh_state();
            return;
        }
        self.redo.clear();
        let state = self.current;
        self.push_undo(Entry {
            change: inverse,
            state,
        });
        self.current = self.fresh_state();
    }

    /// Estado actual del documento (cambia con cada modificación y vuelve
    /// a su valor anterior al deshacer).
    pub(crate) fn current(&self) -> u64 {
        self.current
    }

    pub(crate) fn in_group(&self) -> bool {
        self.group.is_some()
    }

    /// Abre un grupo: lo que se registre hasta [`History::end_group`] será
    /// un solo paso de deshacer.
    pub(crate) fn begin_group(&mut self) {
        debug_assert!(self.group.is_none(), "grupos anidados");
        self.group = Some((Vec::new(), self.current));
    }

    pub(crate) fn end_group(&mut self) {
        let Some((mut changes, state)) = self.group.take() else {
            return;
        };
        let change = match changes.len() {
            0 => return,
            1 => changes.pop().expect("un cambio"),
            _ => {
                // Deshacer el grupo es aplicar los inversos al revés.
                changes.reverse();
                Change::Batch(changes)
            }
        };
        self.redo.clear();
        self.push_undo(Entry { change, state });
    }

    /// Cierra el grupo deshaciendo lo que se aplicó en él: el documento y
    /// el estado vuelven a como estaban al abrirlo.
    pub(crate) fn abort_group(&mut self, doc: &mut Document) {
        let Some((changes, state)) = self.group.take() else {
            return;
        };
        for change in changes.into_iter().rev() {
            if change.apply(doc).is_err() {
                self.reset_after_failure();
                return;
            }
        }
        self.current = state;
    }

    /// Punto de retorno dentro del grupo abierto (para un grupo anidado):
    /// cambios acumulados hasta ahora y estado actual.
    pub(crate) fn savepoint(&self) -> Option<(usize, u64)> {
        self.group
            .as_ref()
            .map(|(changes, _)| (changes.len(), self.current))
    }

    /// Deshace lo acumulado en el grupo abierto desde `savepoint`; el grupo
    /// sigue abierto con lo anterior. Si un inverso no se puede aplicar, el
    /// historial es incoherente: se descarta entero, grupo incluido.
    pub(crate) fn rollback_to(&mut self, doc: &mut Document, savepoint: (usize, u64)) {
        let (len, state) = savepoint;
        let Some((changes, _)) = &mut self.group else {
            return;
        };
        while changes.len() > len {
            let change = changes.pop().expect("hay cambios");
            if change.apply(doc).is_err() {
                changes.clear();
                self.reset_after_failure();
                return;
            }
        }
        self.current = state;
    }

    /// Entrada que deshace la acción que dejó el documento en el estado
    /// `after`, si sigue en el historial. El estado al que lleva cada entrada
    /// es el de partida de la siguiente (o el actual, para la última).
    fn entry_leading_to(&self, after: u64) -> Option<usize> {
        let n = self.undo.len();
        if n == 0 {
            return None;
        }
        if after == self.current {
            return Some(n - 1);
        }
        (0..n - 1).rev().find(|&i| self.undo[i + 1].state == after)
    }

    /// ¿Se puede deshacer la acción que dejó el documento en el estado
    /// `after`? Si fue la última, siempre; si hubo cambios después, solo si
    /// su inverso no pisa esos cambios ([`Change::applies_out_of_order`]).
    pub(crate) fn can_undo_action(&self, doc: &Document, after: u64) -> bool {
        match self.entry_leading_to(after) {
            Some(i) if i + 1 == self.undo.len() => after == self.current,
            Some(i) => self.undo[i].change.applies_out_of_order(doc),
            None => false,
        }
    }

    /// Deshace la acción que dejó el documento en el estado `after`. Si es
    /// la última, es un deshacer normal. Si no, su inverso se aplica como un
    /// cambio nuevo (que a su vez se puede deshacer), sin tocar el resto del
    /// historial: la pila sigue siendo lineal y coherente. `Ok(false)` si ya
    /// no se puede.
    pub(crate) fn undo_action(
        &mut self,
        doc: &mut Document,
        after: u64,
    ) -> Result<bool, DomainError> {
        if !self.can_undo_action(doc, after) {
            return Ok(false);
        }
        if after == self.current {
            return self.undo(doc);
        }
        let Some(i) = self.entry_leading_to(after) else {
            return Ok(false);
        };
        let inverse = self.undo[i].change.clone().apply(doc)?;
        self.record(inverse);
        Ok(true)
    }

    /// El documento cambió sin entrada nueva (gesto de arrastre fusionado).
    /// Dentro de un grupo, rehacer no se vacía aún: lo hará el grupo al
    /// cerrarse bien; si falla, el historial debe quedar como estaba.
    pub(crate) fn touch(&mut self) {
        if self.group.is_none() {
            self.redo.clear();
        }
        self.current = self.fresh_state();
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self, doc: &mut Document) -> Result<bool, DomainError> {
        let Some(entry) = self.undo.pop_back() else {
            return Ok(false);
        };
        match entry.change.apply(doc) {
            Ok(redo) => {
                self.redo.push(Entry {
                    change: redo,
                    state: self.current,
                });
                self.current = entry.state;
                Ok(true)
            }
            Err(e) => {
                self.reset_after_failure();
                Err(e)
            }
        }
    }

    pub(crate) fn redo(&mut self, doc: &mut Document) -> Result<bool, DomainError> {
        let Some(entry) = self.redo.pop() else {
            return Ok(false);
        };
        match entry.change.apply(doc) {
            Ok(undo) => {
                let state = self.current;
                self.push_undo(Entry {
                    change: undo,
                    state,
                });
                self.current = entry.state;
                Ok(true)
            }
            Err(e) => {
                self.reset_after_failure();
                Err(e)
            }
        }
    }

    /// Un inverso que no se puede aplicar indica un historial incoherente:
    /// se descarta entero antes que arriesgar más daños.
    fn reset_after_failure(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.current = self.fresh_state();
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved = Some(self.current);
    }

    pub(crate) fn is_modified(&self) -> bool {
        self.saved != Some(self.current)
    }

    #[cfg(test)]
    pub(crate) fn undo_len(&self) -> usize {
        self.undo.len()
    }
}
