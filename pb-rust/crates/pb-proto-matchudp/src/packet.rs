use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ShortPacketError {
    #[error("packet buffer underflow")]
    ShortPacket,
}

#[derive(Debug, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new(initial_cap: usize) -> Self {
        let cap = if initial_cap == 0 { 64 } else { initial_cap };
        Self {
            buf: Vec::with_capacity(cap),
        }
    }

    pub fn reset(&mut self) {
        self.buf.clear();
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn raw_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.buf
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn truncate(&mut self, n: usize) {
        if n <= self.buf.len() {
            self.buf.truncate(n);
        }
    }

    pub fn resize_zero(&mut self, n: usize) {
        self.buf.resize(n, 0);
    }

    pub fn write_c(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }

    pub fn write_h(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn write_i16(&mut self, v: i16) -> &mut Self {
        self.write_h(v as u16)
    }

    pub fn write_d(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn write_i32(&mut self, v: i32) -> &mut Self {
        self.write_d(v as u32)
    }

    pub fn write_q(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn write_t(&mut self, v: f32) -> &mut Self {
        self.write_d(v.to_bits())
    }

    pub fn write_b(&mut self, b: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(b);
        self
    }

    pub fn zeros(&mut self, n: usize) -> &mut Self {
        self.buf.resize(self.buf.len() + n, 0);
        self
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.buf.clone()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn set_pos(&mut self, p: usize) {
        self.pos = p;
    }

    fn need(&self, n: usize) -> Result<(), ShortPacketError> {
        if self
            .pos
            .checked_add(n)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(ShortPacketError::ShortPacket);
        }
        Ok(())
    }

    pub fn read_c(&mut self) -> Result<u8, ShortPacketError> {
        self.need(1)?;
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }

    pub fn read_h(&mut self) -> Result<u16, ShortPacketError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    pub fn read_d(&mut self) -> Result<u32, ShortPacketError> {
        self.need(4)?;
        let v = u32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    pub fn read_t(&mut self) -> Result<f32, ShortPacketError> {
        Ok(f32::from_bits(self.read_d()?))
    }

    pub fn read_b(&mut self, n: usize) -> Result<Vec<u8>, ShortPacketError> {
        self.need(n)?;
        let out = self.data[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> Result<(), ShortPacketError> {
        self.need(n)?;
        self.pos += n;
        Ok(())
    }
}
