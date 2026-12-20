//! Structural verification of bounded PNG output from the trusted Grim helper:
//! dimensions, ordered chunks, chunk CRCs, and complete IEND. No decoder or
//! pixel interpretation; this is not a guarantee of decoded visual content.
use crate::runtime::Result;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn u32be(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().unwrap())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

pub(super) fn validate(bytes: &[u8], width: u32, height: u32) -> Result<()> {
    let mut rest = bytes
        .strip_prefix(SIGNATURE)
        .ok_or("invalid PNG signature")?;
    let mut header = false;
    let mut image_data = false;
    let mut data_ended = false;
    let mut data_bytes = 0usize;
    while rest.len() >= 12 {
        let length = u32be(&rest[..4]) as usize;
        let end = 8usize
            .checked_add(length)
            .ok_or("invalid PNG chunk length")?;
        let full_length = end.checked_add(4).ok_or("invalid PNG chunk length")?;
        if rest.len() < full_length {
            return Err("incomplete PNG chunk");
        }
        let kind = &rest[4..8];
        let data = &rest[8..end];
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || !kind[2].is_ascii_uppercase()
            || crc32(&rest[4..end]) != u32be(&rest[end..full_length])
        {
            return Err("invalid PNG chunk or CRC");
        }
        match kind {
            b"IHDR" if !header => {
                if length != 13
                    || u32be(&data[..4]) != width
                    || u32be(&data[4..8]) != height
                    || data[8] != 8
                    || !matches!(data[9], 2 | 6)
                    || data[10..] != [0, 0, 0]
                {
                    return Err("unexpected PNG dimensions or format");
                }
                header = true;
            }
            b"IDAT" if header && !data_ended => {
                image_data = true;
                data_bytes += length;
            }
            b"IEND"
                if header
                    && image_data
                    && data_bytes > 0
                    && length == 0
                    && rest.len() == full_length =>
            {
                return Ok(());
            }
            // Grim's truecolor PNG can include metadata chunks, but never
            // animation, an unknown critical chunk, or interrupted IDATs.
            _ if header
                && kind[0].is_ascii_lowercase()
                && !matches!(kind, b"acTL" | b"fcTL" | b"fdAT") =>
            {
                if image_data {
                    data_ended = true;
                }
            }
            _ => return Err("unexpected PNG chunk sequence"),
        }
        rest = &rest[full_length..];
    }
    Err("incomplete PNG output")
}
