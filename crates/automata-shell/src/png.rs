//! Zero-dependency RFC 2083 PNG encoder (straight RGBA8, zlib stored blocks,
//! CRC-32, Adler-32). Produces deterministic byte-exact PNG files without adding
//! external compression dependencies.

/// Encodes straight RGBA8 pixels (`width * height * 4`) to PNG bytes.
pub(crate) fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "PNG dimensions overflow".to_string())?;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err("Invalid PNG dimensions or buffer length".to_string());
    }

    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0); // filter type: None
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    let zlib = zlib_stored(&raw);
    let mut out = Vec::with_capacity(zlib.len() + 128);
    // PNG signature
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    // IHDR
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type: RGBA
    ihdr[10] = 0; // compression: deflate
    ihdr[11] = 0; // filter: adaptive
    ihdr[12] = 0; // interlace: none
    write_chunk(&mut out, b"IHDR", &ihdr);

    // IDAT
    write_chunk(&mut out, b"IDAT", &zlib);

    // IEND
    write_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

pub(crate) fn write_rgba_png(
    path: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    let bytes = encode_rgba_png(width, height, rgba)?;
    if let Some(parent) = std::path::Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating output dir: {e}"))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("Failed writing PNG '{path}': {e}"))
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFF_u32;
    crc = crc32_update(crc, chunk_type);
    crc = crc32_update(crc, data);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let max_block = 65_535usize;
    let blocks = (data.len() / max_block) + 1;
    let mut out = Vec::with_capacity(data.len() + blocks * 5 + 6);
    // Zlib header: CM=8 (deflate), CINFO=7 (32K window), FCHECK valid
    out.push(0x78);
    out.push(0x01);

    let mut offset = 0usize;
    loop {
        let remaining = data.len() - offset;
        let len = remaining.min(max_block);
        let is_final = offset + len >= data.len();
        out.push(if is_final { 1 } else { 0 });
        let l = len as u16;
        out.extend_from_slice(&l.to_le_bytes());
        out.extend_from_slice(&(!l).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
        if is_final {
            break;
        }
    }

    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

fn adler32(bytes: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in bytes {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}
