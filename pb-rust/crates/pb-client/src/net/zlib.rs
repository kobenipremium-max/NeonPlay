//! Pure-Rust RFC 1950 (zlib) + RFC 1951 (DEFLATE) decompressor.
//! Used by `ws_pb.rs` to inflate `ShopCatalog` (`1039`, `1037`, `1075`, `1042`) payloads
//! identically on both `wasm32-unknown-unknown` and native targets without extra crate dependencies.

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_cnt: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure(&mut self, n: u8) -> Result<(), &'static str> {
        while self.bit_cnt < n {
            if self.byte_pos >= self.data.len() {
                return Err("zlib: unexpected EOF");
            }
            self.bit_buf |= (self.data[self.byte_pos] as u32) << self.bit_cnt;
            self.byte_pos += 1;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u8) -> Result<u32, &'static str> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure(n)?;
        let mask = (1u32 << n) - 1;
        let val = self.bit_buf & mask;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop_bits = self.bit_cnt & 7;
        self.bit_buf >>= drop_bits;
        self.bit_cnt -= drop_bits;
        // Rewind unused whole bytes from bit_buf back into byte_pos
        while self.bit_cnt >= 8 {
            self.bit_cnt -= 8;
            self.byte_pos = self.byte_pos.saturating_sub(1);
        }
        self.bit_buf = 0;
        self.bit_cnt = 0;
    }

    fn read_u16_le(&mut self) -> Result<u16, &'static str> {
        if self.byte_pos + 2 > self.data.len() {
            return Err("zlib: unexpected EOF in stored header");
        }
        let v = u16::from_le_bytes([self.data[self.byte_pos], self.data[self.byte_pos + 1]]);
        self.byte_pos += 2;
        Ok(v)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], &'static str> {
        if self.byte_pos + len > self.data.len() {
            return Err("zlib: unexpected EOF in stored block");
        }
        let s = &self.data[self.byte_pos..self.byte_pos + len];
        self.byte_pos += len;
        Ok(s)
    }
}

struct HuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
    max_bits: usize,
}

impl HuffTable {
    fn from_lengths(lengths: &[u8]) -> Result<Self, &'static str> {
        let mut counts = [0u16; 16];
        let mut max_bits = 0usize;
        for &l in lengths {
            let lu = l as usize;
            if lu > 15 {
                return Err("zlib: huffman length > 15");
            }
            if lu > 0 {
                counts[lu] += 1;
                if lu > max_bits {
                    max_bits = lu;
                }
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..=15 {
            offsets[bits] = total;
            total = total.saturating_add(counts[bits]);
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let idx = offsets[len as usize] as usize;
                offsets[len as usize] += 1;
                if idx >= symbols.len() {
                    return Err("zlib: huffman symbol overflow");
                }
                symbols[idx] = sym as u16;
            }
        }
        Ok(Self {
            counts,
            symbols,
            max_bits,
        })
    }

    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, &'static str> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=self.max_bits {
            code |= br.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or("zlib: invalid huffman symbol");
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("zlib: invalid huffman code")
    }
}

fn fixed_tables() -> Result<(HuffTable, HuffTable), &'static str> {
    let mut lit_len = [0u8; 288];
    for i in 0..=143 {
        lit_len[i] = 8;
    }
    for i in 144..=255 {
        lit_len[i] = 9;
    }
    for i in 256..=279 {
        lit_len[i] = 7;
    }
    for i in 280..=287 {
        lit_len[i] = 8;
    }
    let dist = [5u8; 32];
    Ok((
        HuffTable::from_lengths(&lit_len)?,
        HuffTable::from_lengths(&dist)?,
    ))
}

fn dynamic_tables(br: &mut BitReader<'_>) -> Result<(HuffTable, HuffTable), &'static str> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err("zlib: invalid huffman table counts");
    }
    let mut cl_lens = [0u8; 19];
    for i in 0..hclen {
        cl_lens[ORDER[i]] = br.read_bits(3)? as u8;
    }
    let cl_table = HuffTable::from_lengths(&cl_lens)?;
    let total = hlit + hdist;
    let mut lengths = Vec::with_capacity(total);
    while lengths.len() < total {
        let sym = cl_table.decode(br)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths.last().ok_or("zlib: repeat with no previous")?;
                let rep = 3 + br.read_bits(2)? as usize;
                for _ in 0..rep {
                    lengths.push(prev);
                }
            }
            17 => {
                let rep = 3 + br.read_bits(3)? as usize;
                lengths.resize(lengths.len() + rep, 0);
            }
            18 => {
                let rep = 11 + br.read_bits(7)? as usize;
                lengths.resize(lengths.len() + rep, 0);
            }
            _ => return Err("zlib: bad code length symbol"),
        }
    }
    if lengths.len() != total {
        return Err("zlib: length table overshoot");
    }
    Ok((
        HuffTable::from_lengths(&lengths[..hlit])?,
        HuffTable::from_lengths(&lengths[hlit..])?,
    ))
}

fn decode_huffman_block(
    br: &mut BitReader<'_>,
    lit_tab: &HuffTable,
    dist_tab: &HuffTable,
    out: &mut Vec<u8>,
) -> Result<(), &'static str> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];

    loop {
        let sym = lit_tab.decode(br)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            break;
        } else {
            let l_idx = (sym - 257) as usize;
            if l_idx >= LEN_BASE.len() {
                return Err("zlib: bad length symbol");
            }
            let len = LEN_BASE[l_idx] as usize + br.read_bits(LEN_EXTRA[l_idx])? as usize;
            let d_sym = dist_tab.decode(br)? as usize;
            if d_sym >= DIST_BASE.len() {
                return Err("zlib: bad distance symbol");
            }
            let dist = DIST_BASE[d_sym] as usize + br.read_bits(DIST_EXTRA[d_sym])? as usize;
            if dist == 0 || dist > out.len() {
                return Err("zlib: invalid back-reference distance");
            }
            for _ in 0..len {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
    Ok(())
}

/// Inflates a standard RFC 1950 zlib stream (`78 xx ...`) into raw bytes.
pub fn inflate_zlib(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    if input.len() < 6 {
        return Err("zlib: input too short");
    }
    let cmf = input[0];
    let flg = input[1];
    if (cmf & 0x0f) != 8 || (((cmf as u16) << 8 | flg as u16) % 31) != 0 {
        return Err("zlib: invalid header");
    }
    let mut start = 2usize;
    if (flg & 0x20) != 0 {
        start += 4;
    }
    if start >= input.len() {
        return Err("zlib: truncated stream");
    }

    let mut br = BitReader::new(&input[start..]);
    let mut out = Vec::with_capacity(input.len() * 3);

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_u16_le()? as usize;
                let nlen = br.read_u16_le()?;
                if (len as u16) != !nlen {
                    return Err("zlib: stored block len mismatch");
                }
                let raw = br.read_bytes(len)?;
                out.extend_from_slice(raw);
            }
            1 => {
                let (lt, dt) = fixed_tables()?;
                decode_huffman_block(&mut br, &lt, &dt, &mut out)?;
            }
            2 => {
                let (lt, dt) = dynamic_tables(&mut br)?;
                decode_huffman_block(&mut br, &lt, &dt, &mut out)?;
            }
            _ => return Err("zlib: reserved block type"),
        }
        if bfinal != 0 {
            break;
        }
    }
    Ok(out)
}
