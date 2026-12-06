use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PacketError {
    #[error("pb packet underflow")]
    Underflow,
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

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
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

    pub fn write_i64(&mut self, v: i64) -> &mut Self {
        self.write_q(v as u64)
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

    /// Writes UTF-8 bytes zero-padded (or truncated) to `count` bytes.
    pub fn write_s(&mut self, text: &str, count: usize) -> &mut Self {
        let bytes = text.as_bytes();
        let take = bytes.len().min(count);
        self.write_b(&bytes[..take]);
        self.zeros(count - take)
    }

    /// Writes UTF-16LE bytes zero-padded to `count` bytes.
    pub fn write_u(&mut self, text: &str, count: usize) -> &mut Self {
        let mut out = vec![0u8; count];
        for (i, unit) in text.encode_utf16().enumerate() {
            let off = i * 2;
            if off + 1 >= count {
                break;
            }
            let le = unit.to_le_bytes();
            out[off] = le[0];
            out[off + 1] = le[1];
        }
        self.write_b(&out)
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.buf.clone()
    }
}

#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8], offset: usize) -> Self {
        Self { data, pos: offset }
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

    fn need(&self, n: usize) -> Result<(), PacketError> {
        if self
            .pos
            .checked_add(n)
            .is_none_or(|end| end > self.data.len())
        {
            return Err(PacketError::Underflow);
        }
        Ok(())
    }

    pub fn read_c(&mut self) -> Result<u8, PacketError> {
        self.need(1)?;
        let v = self.data[self.pos];
        self.pos += 1;
        Ok(v)
    }

    pub fn read_h(&mut self) -> Result<u16, PacketError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    pub fn read_d(&mut self) -> Result<u32, PacketError> {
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

    pub fn read_signed_d(&mut self) -> Result<i32, PacketError> {
        Ok(self.read_d()? as i32)
    }

    pub fn read_t(&mut self) -> Result<f32, PacketError> {
        Ok(f32::from_bits(self.read_d()?))
    }

    pub fn read_q(&mut self) -> Result<i64, PacketError> {
        self.need(8)?;
        let mut arr = [0u8; 8];
        arr.copy_from_slice(&self.data[self.pos..self.pos + 8]);
        self.pos += 8;
        Ok(i64::from_le_bytes(arr))
    }

    pub fn read_b(&mut self, n: usize) -> Result<Vec<u8>, PacketError> {
        self.need(n)?;
        let out = self.data[self.pos..self.pos + n].to_vec();
        self.pos += n;
        Ok(out)
    }

    pub fn skip(&mut self, n: usize) -> Result<(), PacketError> {
        self.need(n)?;
        self.pos += n;
        Ok(())
    }

    pub fn read_s(&mut self, n: usize) -> Result<String, PacketError> {
        let b = self.read_b(n)?;
        let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
        Ok(String::from_utf8_lossy(&b[..end]).into_owned())
    }

    pub fn read_u(&mut self, n: usize) -> Result<String, PacketError> {
        let b = self.read_b(n)?;
        let mut units = Vec::with_capacity(b.len() / 2);
        for &pair in b.as_chunks::<2>().0 {
            let c = u16::from_le_bytes([pair[0], pair[1]]);
            if c == 0 {
                break;
            }
            units.push(c);
        }
        Ok(String::from_utf16_lossy(&units))
    }
}
