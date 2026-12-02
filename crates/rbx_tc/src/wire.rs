//! A little-endian cursor over a packet body.

use crate::Result;

pub struct Reader<'a> {
    d: &'a [u8],
    o: usize,
}

impl<'a> Reader<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        Reader { d, o: 0 }
    }

    pub fn pos(&self) -> usize {
        self.o
    }

    pub fn seek(&mut self, to: usize) {
        self.o = to;
    }

    pub fn left(&self) -> usize {
        self.d.len() - self.o
    }

    /// The bytes from `start` up to the current position.
    pub fn rest_from(&self, start: usize) -> &'a [u8] {
        &self.d[start..self.o]
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.d[self.o..]
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .o
            .checked_add(n)
            .filter(|e| *e <= self.d.len())
            .ok_or_else(|| format!("truncated at {} (+{n})", self.o))?;
        let s = &self.d[self.o..end];
        self.o = end;
        Ok(s)
    }

    pub fn peek(&self) -> Result<u8> {
        self.d
            .get(self.o)
            .copied()
            .ok_or_else(|| "truncated".into())
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    /// Unsigned LEB128.
    pub fn varint(&mut self) -> Result<u64> {
        let (mut v, mut s) = (0u64, 0u32);
        loop {
            let b = self.u8()?;
            if s < 64 {
                v |= u64::from(b & 0x7f) << s;
            }
            s += 7;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
    }

    pub fn zigzag(&mut self) -> Result<i64> {
        let v = self.varint()?;
        Ok((v >> 1) as i64 ^ -((v & 1) as i64))
    }

    pub fn varstr(&mut self) -> Result<String> {
        let n = self.varint()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
}
