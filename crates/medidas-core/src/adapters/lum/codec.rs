//! Lectura y escritura de primitivas con límites y CRC incremental.

use std::io::{Read, Write};

use super::crc::Crc32;
use super::LumError;

/// Lector que nunca reserva más memoria de la que el propio archivo puede
/// contener: cada longitud o recuento declarado se contrasta con los bytes
/// que quedan antes de reservar nada.
pub(super) struct Input<R> {
    inner: R,
    /// Bytes del cuerpo que quedan (sin contar el CRC final).
    remaining: u64,
    crc: Crc32,
}

impl<R: Read> Input<R> {
    pub(super) fn new(inner: R, body_len: u64, crc: Crc32) -> Self {
        Self {
            inner,
            remaining: body_len,
            crc,
        }
    }

    fn take(&mut self, n: u64) -> Result<(), LumError> {
        if n > self.remaining {
            return Err(LumError::Truncated);
        }
        self.remaining -= n;
        Ok(())
    }

    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N], LumError> {
        self.take(N as u64)?;
        let mut buf = [0u8; N];
        self.inner.read_exact(&mut buf)?;
        self.crc.update(&buf);
        Ok(buf)
    }

    pub(super) fn u8(&mut self) -> Result<u8, LumError> {
        Ok(self.array::<1>()?[0])
    }

    pub(super) fn u16(&mut self) -> Result<u16, LumError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub(super) fn u32(&mut self) -> Result<u32, LumError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub(super) fn u64(&mut self) -> Result<u64, LumError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub(super) fn f64(&mut self) -> Result<f64, LumError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    /// Recuento de elementos de al menos `min_bytes` cada uno, con tope
    /// `max`. Devuelve también una capacidad inicial prudente para el `Vec`.
    pub(super) fn count(&mut self, max: u32, min_bytes: u64) -> Result<usize, LumError> {
        let n = self.u32()?;
        if n > max {
            return Err(LumError::Corrupt("recuento desorbitado"));
        }
        if u64::from(n) * min_bytes > self.remaining {
            return Err(LumError::Truncated);
        }
        usize::try_from(n).map_err(|_| LumError::Corrupt("recuento desorbitado"))
    }

    /// Cadena UTF-8 con prefijo de longitud u32.
    pub(super) fn string(&mut self, max_bytes: usize) -> Result<String, LumError> {
        let len = self.u32()?;
        if len as usize > max_bytes {
            return Err(LumError::Corrupt("texto demasiado largo"));
        }
        let bytes = self.bytes(u64::from(len))?;
        String::from_utf8(bytes).map_err(|_| LumError::Corrupt("texto no UTF-8"))
    }

    /// Bloque de `len` bytes leído directamente en su `Vec` definitivo (sin
    /// búferes intermedios).
    pub(super) fn bytes(&mut self, len: u64) -> Result<Vec<u8>, LumError> {
        self.take(len)?;
        let len = usize::try_from(len).map_err(|_| LumError::Corrupt("bloque demasiado grande"))?;
        let mut buf = vec![0u8; len];
        self.inner.read_exact(&mut buf)?;
        self.crc.update(&buf);
        Ok(buf)
    }

    pub(super) fn remaining(&self) -> u64 {
        self.remaining
    }

    /// Comprueba que no sobra nada y que el CRC final coincide.
    pub(super) fn finish(mut self) -> Result<(), LumError> {
        if self.remaining != 0 {
            return Err(LumError::Corrupt("datos sobrantes"));
        }
        let mut stored = [0u8; 4];
        self.inner.read_exact(&mut stored)?;
        if u32::from_le_bytes(stored) != self.crc.finish() {
            return Err(LumError::ChecksumMismatch);
        }
        Ok(())
    }
}

/// Escritor con CRC incremental. Los bloques grandes (imágenes) se escriben
/// directamente desde su búfer original.
pub(super) struct Output<W> {
    inner: W,
    crc: Crc32,
}

impl<W: Write> Output<W> {
    pub(super) fn new(inner: W) -> Self {
        Self {
            inner,
            crc: Crc32::new(),
        }
    }

    pub(super) fn put(&mut self, bytes: &[u8]) -> Result<(), LumError> {
        self.crc.update(bytes);
        self.inner.write_all(bytes)?;
        Ok(())
    }

    pub(super) fn u8(&mut self, v: u8) -> Result<(), LumError> {
        self.put(&[v])
    }

    pub(super) fn u16(&mut self, v: u16) -> Result<(), LumError> {
        self.put(&v.to_le_bytes())
    }

    pub(super) fn u32(&mut self, v: u32) -> Result<(), LumError> {
        self.put(&v.to_le_bytes())
    }

    pub(super) fn u64(&mut self, v: u64) -> Result<(), LumError> {
        self.put(&v.to_le_bytes())
    }

    pub(super) fn f64(&mut self, v: f64) -> Result<(), LumError> {
        self.put(&v.to_le_bytes())
    }

    pub(super) fn count(&mut self, n: usize) -> Result<(), LumError> {
        let n = u32::try_from(n).map_err(|_| LumError::TooLarge)?;
        self.u32(n)
    }

    /// Recuento con el mismo tope que aplica el lector.
    pub(super) fn count_max(&mut self, n: usize, max: u32) -> Result<(), LumError> {
        if n > max as usize {
            return Err(LumError::TooLarge);
        }
        self.count(n)
    }

    pub(super) fn string(&mut self, s: &str) -> Result<(), LumError> {
        self.count(s.len())?;
        self.put(s.as_bytes())
    }

    /// Escribe el CRC final y devuelve el escritor.
    pub(super) fn finish(mut self) -> Result<W, LumError> {
        let crc = self.crc.finish();
        self.inner.write_all(&crc.to_le_bytes())?;
        Ok(self.inner)
    }
}
