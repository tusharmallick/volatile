//! Zero-dependency QR Code encoder (Byte mode, Error Correction Level M,
//! Versions 1..=10) producing a deterministic module matrix.

use automata_shapes::Color;

/// Generated QR code matrix (`modules[y * size + x] == true` means dark module).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrCode {
    pub version: u8,
    pub size: usize,
    pub modules: Vec<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrError {
    PayloadTooLarge,
}

// (data_codewords, ec_codewords_per_block, blocks, alignment_centers)
const VERSION_M: [(usize, usize, usize, &[usize]); 10] = [
    (16, 10, 1, &[]),
    (28, 16, 1, &[6, 18]),
    (44, 26, 1, &[6, 22]),
    (64, 18, 2, &[6, 26]),
    (86, 24, 2, &[6, 30]),
    (108, 16, 4, &[6, 34]),
    (124, 18, 4, &[6, 22, 38]),
    (154, 22, 4, &[6, 24, 42]),
    (182, 22, 5, &[6, 26, 46]),
    (216, 26, 5, &[6, 28, 50]),
];

// Handle uneven group-2 blocks for versions 7..10 cleanly via explicit counts.
fn version_capacity_bytes(ver_idx: usize) -> usize {
    let data_cw = VERSION_M[ver_idx].0;
    let header_bits = if ver_idx < 9 { 4 + 8 } else { 4 + 16 };
    (data_cw * 8 - header_bits) / 8
}

impl QrCode {
    /// Encodes arbitrary UTF-8/byte data into a QR code (Level M, Versions 1..=10).
    pub fn encode_bytes(payload: &[u8]) -> Result<Self, QrError> {
        let mut chosen = None;
        for v in 0..VERSION_M.len() {
            if payload.len() <= version_capacity_bytes(v) {
                chosen = Some(v);
                break;
            }
        }
        let ver_idx = chosen.ok_or(QrError::PayloadTooLarge)?;
        let version = (ver_idx + 1) as u8;
        let size = 17 + (version as usize) * 4;
        let (data_cw, ec_cw, num_blocks, align) = VERSION_M[ver_idx];

        // Build byte-mode bit stream.
        let mut bits = BitBuf::new();
        bits.push(0b0100, 4); // Byte mode indicator
        if version <= 9 {
            bits.push(payload.len() as u32, 8);
        } else {
            bits.push(payload.len() as u32, 16);
        }
        for &b in payload {
            bits.push(b as u32, 8);
        }
        let total_data_bits = data_cw * 8;
        let terminator = (total_data_bits.saturating_sub(bits.len())).min(4);
        bits.push(0, terminator);
        while bits.len() % 8 != 0 {
            bits.push(0, 1);
        }
        let mut data = bits.into_bytes();
        let pad_bytes = [0xECu8, 0x11u8];
        let mut p = 0;
        while data.len() < data_cw {
            data.push(pad_bytes[p % 2]);
            p += 1;
        }

        // Split into blocks (for Level M V1..=6 all blocks equal; V7..=10 split group1/group2).
        let base_len = data_cw / num_blocks;
        let extra = data_cw % num_blocks;
        let group1 = num_blocks - extra;
        let mut offset = 0usize;
        let mut data_blocks: Vec<Vec<u8>> = Vec::with_capacity(num_blocks);
        let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(num_blocks);
        for b in 0..num_blocks {
            let blen = if b < group1 { base_len } else { base_len + 1 };
            let slice = data[offset..offset + blen].to_vec();
            offset += blen;
            let ec = rs_encode(&slice, ec_cw);
            data_blocks.push(slice);
            ec_blocks.push(ec);
        }

        // Interleave data codewords then EC codewords.
        let mut stream = Vec::with_capacity(data_cw + ec_cw * num_blocks);
        let max_data_len = data_blocks.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..max_data_len {
            for blk in &data_blocks {
                if i < blk.len() {
                    stream.push(blk[i]);
                }
            }
        }
        for i in 0..ec_cw {
            for blk in &ec_blocks {
                if i < blk.len() {
                    stream.push(blk[i]);
                }
            }
        }

        // Place function patterns.
        let mut base = vec![false; size * size];
        let mut reserved = vec![false; size * size];
        place_finder(&mut base, &mut reserved, size, 0, 0);
        place_finder(&mut base, &mut reserved, size, size - 7, 0);
        place_finder(&mut base, &mut reserved, size, 0, size - 7);
        place_timing(&mut base, &mut reserved, size);
        place_alignment(&mut base, &mut reserved, size, align);
        reserve_format_and_dark(&mut base, &mut reserved, size, version);
        if version >= 7 {
            place_version_info(&mut base, &mut reserved, size, version);
        }

        // Place data bits in upward/downward zigzag columns.
        let mut bit_idx = 0usize;
        let total_bits = stream.len() * 8;
        let mut x = size as isize - 1;
        let mut going_up = true;
        while x > 0 {
            if x == 6 {
                x -= 1; // skip vertical timing column
            }
            for step in 0..size {
                let y = if going_up { size - 1 - step } else { step };
                for dx in 0..2 {
                    let cx = (x - dx) as usize;
                    let idx = y * size + cx;
                    if !reserved[idx] {
                        let bit = if bit_idx < total_bits {
                            let byte = stream[bit_idx / 8];
                            ((byte >> (7 - (bit_idx % 8))) & 1) == 1
                        } else {
                            false
                        };
                        base[idx] = bit;
                        bit_idx += 1;
                    }
                }
            }
            going_up = !going_up;
            x -= 2;
        }

        // Pick lowest-penalty mask pattern (0..=7).
        let mut best_modules = base.clone();
        let mut best_penalty = u32::MAX;
        for mask in 0u8..8 {
            let mut candidate = base.clone();
            for y in 0..size {
                for x in 0..size {
                    let idx = y * size + x;
                    if !reserved[idx] && mask_bit(mask, x, y) {
                        candidate[idx] = !candidate[idx];
                    }
                }
            }
            write_format_info(&mut candidate, size, mask);
            let penalty = score_penalty(&candidate, size);
            if penalty < best_penalty {
                best_penalty = penalty;
                best_modules = candidate;
            }
        }

        Ok(Self {
            version,
            size,
            modules: best_modules,
        })
    }

    pub fn encode_text(text: &str) -> Result<Self, QrError> {
        Self::encode_bytes(text.as_bytes())
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x < self.size && y < self.size {
            self.modules[y * self.size + x]
        } else {
            false
        }
    }

    /// Rasterizes the QR code with a quiet zone into straight RGBA bytes.
    pub fn render_rgba(
        &self,
        scale: usize,
        quiet_zone: usize,
        fg: Color,
        bg: Color,
    ) -> (usize, Vec<u8>) {
        let s = scale.max(1);
        let side_modules = self.size + quiet_zone * 2;
        let dim = side_modules * s;
        let mut buf = vec![0u8; dim * dim * 4];
        for y in 0..dim {
            let my = y / s;
            for x in 0..dim {
                let mx = x / s;
                let dark = my >= quiet_zone
                    && mx >= quiet_zone
                    && my < quiet_zone + self.size
                    && mx < quiet_zone + self.size
                    && self.get(mx - quiet_zone, my - quiet_zone);
                let c = if dark { fg } else { bg };
                let p = (y * dim + x) * 4;
                buf[p] = c.r;
                buf[p + 1] = c.g;
                buf[p + 2] = c.b;
                buf[p + 3] = c.a;
            }
        }
        (dim, buf)
    }
}

struct BitBuf {
    bytes: Vec<u8>,
    bit_len: usize,
}

impl BitBuf {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            bit_len: 0,
        }
    }

    fn len(&self) -> usize {
        self.bit_len
    }

    fn push(&mut self, value: u32, bits: usize) {
        for i in (0..bits).rev() {
            let b = ((value >> i) & 1) as u8;
            if self.bit_len.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if b == 1 {
                let idx = self.bit_len / 8;
                self.bytes[idx] |= 1 << (7 - (self.bit_len % 8));
            }
            self.bit_len += 1;
        }
    }

    fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut res = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            res ^= a;
        }
        let hi = (a & 0x80) != 0;
        a <<= 1;
        if hi {
            a ^= 0x1D; // primitive poly x^8 + x^4 + x^3 + x^2 + 1
        }
        b >>= 1;
    }
    res
}

fn gf_pow2(exp: usize) -> u8 {
    let mut v = 1u8;
    for _ in 0..exp {
        v = gf_mul(v, 2);
    }
    v
}

fn rs_generator(degree: usize) -> Vec<u8> {
    let mut g = vec![1u8];
    for i in 0..degree {
        let root = gf_pow2(i);
        let mut next = vec![0u8; g.len() + 1];
        for (j, &c) in g.iter().enumerate() {
            next[j] ^= c;
            next[j + 1] ^= gf_mul(c, root);
        }
        g = next;
    }
    g
}

fn rs_encode(data: &[u8], ec_len: usize) -> Vec<u8> {
    let generator = rs_generator(ec_len);
    let mut rem = vec![0u8; ec_len];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.rotate_left(1);
        rem[ec_len - 1] = 0;
        for j in 0..ec_len {
            rem[j] ^= gf_mul(generator[j + 1], factor);
        }
    }
    rem
}

fn set_func(grid: &mut [bool], res: &mut [bool], size: usize, x: usize, y: usize, val: bool) {
    if x < size && y < size {
        let i = y * size + x;
        grid[i] = val;
        res[i] = true;
    }
}

fn place_finder(grid: &mut [bool], res: &mut [bool], size: usize, x0: usize, y0: usize) {
    for dy in -1i32..=7 {
        for dx in -1i32..=7 {
            let x = x0 as i32 + dx;
            let y = y0 as i32 + dy;
            if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 {
                continue;
            }
            let dark = (0..=6).contains(&dx)
                && (0..=6).contains(&dy)
                && (dx == 0
                    || dx == 6
                    || dy == 0
                    || dy == 6
                    || ((2..=4).contains(&dx) && (2..=4).contains(&dy)));
            set_func(grid, res, size, x as usize, y as usize, dark);
        }
    }
}

fn place_timing(grid: &mut [bool], res: &mut [bool], size: usize) {
    for i in 8..size - 8 {
        let dark = i % 2 == 0;
        set_func(grid, res, size, i, 6, dark);
        set_func(grid, res, size, 6, i, dark);
    }
}

fn place_alignment(grid: &mut [bool], res: &mut [bool], size: usize, centers: &[usize]) {
    for &cy in centers {
        for &cx in centers {
            // Skip corners overlapped by finder patterns.
            if (cx <= 8 && cy <= 8) || (cx >= size - 9 && cy <= 8) || (cx <= 8 && cy >= size - 9) {
                continue;
            }
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let dist = dx.abs().max(dy.abs());
                    let dark = dist == 0 || dist == 2;
                    set_func(
                        grid,
                        res,
                        size,
                        (cx as i32 + dx) as usize,
                        (cy as i32 + dy) as usize,
                        dark,
                    );
                }
            }
        }
    }
}

fn reserve_format_and_dark(grid: &mut [bool], res: &mut [bool], size: usize, version: u8) {
    for i in 0..=8 {
        if i != 6 {
            set_func(grid, res, size, i, 8, false);
            set_func(grid, res, size, 8, i, false);
        }
    }
    for i in 0..8 {
        set_func(grid, res, size, size - 1 - i, 8, false);
        if i < 7 {
            set_func(grid, res, size, 8, size - 1 - i, false);
        }
    }
    // Always-dark module at (8, 4 * version + 9)
    set_func(grid, res, size, 8, (4 * version + 9) as usize, true);
}

fn place_version_info(grid: &mut [bool], res: &mut [bool], size: usize, version: u8) {
    let mut rem = (version as u32) << 12;
    for i in (0..6).rev() {
        if ((rem >> (i + 12)) & 1) != 0 {
            rem ^= 0x1F25 << i;
        }
    }
    let bits = ((version as u32) << 12) | rem;
    for i in 0..18 {
        let dark = ((bits >> i) & 1) != 0;
        let a = size - 11 + (i % 3);
        let b = i / 3;
        set_func(grid, res, size, a, b, dark);
        set_func(grid, res, size, b, a, dark);
    }
}

fn write_format_info(grid: &mut [bool], size: usize, mask: u8) {
    // EC Level M = 0b00
    let data = mask as u32;
    let mut rem = data << 10;
    for i in (0..5).rev() {
        if ((rem >> (i + 10)) & 1) != 0 {
            rem ^= 0x537 << i;
        }
    }
    let bits = ((data << 10) | rem) ^ 0x5412;

    for i in 0..15 {
        let dark = ((bits >> i) & 1) != 0;
        // Top-left copy
        if i < 6 {
            grid[i * size + 8] = dark;
        } else if i < 8 {
            grid[(i + 1) * size + 8] = dark;
        } else {
            grid[8 * size + (14 - i)] = dark;
        }
        // Other two edges
        if i < 8 {
            grid[8 * size + (size - 1 - i)] = dark;
        } else {
            grid[(size - 15 + i) * size + 8] = dark;
        }
    }
}

fn mask_bit(mask: u8, x: usize, y: usize) -> bool {
    match mask {
        0 => (x + y).is_multiple_of(2),
        1 => y.is_multiple_of(2),
        2 => x.is_multiple_of(3),
        3 => (x + y).is_multiple_of(3),
        4 => (y / 2 + x / 3).is_multiple_of(2),
        5 => (x * y) % 2 + (x * y) % 3 == 0,
        6 => ((x * y) % 2 + (x * y) % 3).is_multiple_of(2),
        _ => ((x + y) % 2 + (x * y) % 3).is_multiple_of(2),
    }
}

fn score_penalty(grid: &[bool], size: usize) -> u32 {
    let mut penalty = 0u32;
    // Rule 1: 5+ consecutive same-color modules in rows and columns.
    for y in 0..size {
        let mut run = 1u32;
        for x in 1..size {
            if grid[y * size + x] == grid[y * size + x - 1] {
                run += 1;
            } else {
                if run >= 5 {
                    penalty += 3 + (run - 5);
                }
                run = 1;
            }
        }
        if run >= 5 {
            penalty += 3 + (run - 5);
        }
    }
    for x in 0..size {
        let mut run = 1u32;
        for y in 1..size {
            if grid[y * size + x] == grid[(y - 1) * size + x] {
                run += 1;
            } else {
                if run >= 5 {
                    penalty += 3 + (run - 5);
                }
                run = 1;
            }
        }
        if run >= 5 {
            penalty += 3 + (run - 5);
        }
    }
    // Rule 2: 2x2 solid blocks.
    for y in 0..size - 1 {
        for x in 0..size - 1 {
            let v = grid[y * size + x];
            if grid[y * size + x + 1] == v
                && grid[(y + 1) * size + x] == v
                && grid[(y + 1) * size + x + 1] == v
            {
                penalty += 3;
            }
        }
    }
    // Rule 4: dark ratio balance.
    let dark = grid.iter().filter(|&&b| b).count() as i32;
    let total = (size * size) as i32;
    let pct = (dark * 100) / total;
    penalty += ((pct - 50).abs() / 5) as u32 * 10;
    penalty
}
