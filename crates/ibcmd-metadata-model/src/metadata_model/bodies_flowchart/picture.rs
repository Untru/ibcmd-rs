//! Check inline picture containers without inflating pixels or executing image codecs.
//! Chunk lengths, record order and termination are part of the retained envelope.

use anyhow::{Result, ensure};

pub(super) fn validate(bytes: &[u8]) -> Result<()> {
    ensure!(
        gif_container(bytes).is_some() || png_container(bytes),
        "invalid or unsupported graphical picture"
    );
    Ok(())
}

fn color_table(bytes: &[u8], flags: u8) -> Option<&[u8]> {
    if flags & 0x80 == 0 {
        return Some(bytes);
    }
    let entries = 2usize << (flags & 7);
    bytes.get(entries * 3..)
}

fn blocks(mut rest: &[u8]) -> Option<&[u8]> {
    loop {
        let (&size, tail) = rest.split_first()?;
        if size == 0 {
            return Some(tail);
        }
        rest = tail.get(usize::from(size)..)?;
    }
}

fn gif_container(bytes: &[u8]) -> Option<()> {
    let record = bytes
        .strip_prefix(b"GIF89a")
        .or_else(|| bytes.strip_prefix(b"GIF87a"))?;
    let [w1, w2, h1, h2, flags, _, _, tail @ ..] = record else {
        return None;
    };
    let w = u16::from_le_bytes([*w1, *w2]);
    let h = u16::from_le_bytes([*h1, *h2]);
    if w == 0 || h == 0 {
        return None;
    }
    let mut rest = color_table(tail, *flags)?;
    let mut seen_frame = false;
    let mut pending_control = false;
    loop {
        match rest {
            [0x3b] if seen_frame && !pending_control => return Some(()),
            [0x21, 0xf9, 4, control, _, _, _, 0, tail @ ..]
                if !pending_control && *control & 0xe0 == 0 && (*control >> 2) <= 3 =>
            {
                pending_control = true;
                rest = tail;
            }
            [0x21, 0xff, 11, tail @ ..] => rest = blocks(tail.get(11..)?)?,
            [0x21, 0xfe, tail @ ..] => rest = blocks(tail)?,
            [0x2c, x1, x2, y1, y2, a, b, c, d, bits, tail @ ..] => {
                let x = u16::from_le_bytes([*x1, *x2]);
                let y = u16::from_le_bytes([*y1, *y2]);
                let width = u16::from_le_bytes([*a, *b]);
                let height = u16::from_le_bytes([*c, *d]);
                if width == 0
                    || height == 0
                    || x.checked_add(width)? > w
                    || y.checked_add(height)? > h
                    || (*flags | *bits) & 0x80 == 0
                    || *bits & 0x18 != 0
                {
                    return None;
                }
                let [2..=8, size @ 1..=255, data @ ..] = color_table(tail, *bits)? else {
                    return None;
                };
                rest = blocks(data.get(usize::from(*size)..)?)?;
                pending_control = false;
                seen_frame = true;
            }
            _ => return None,
        }
    }
}

fn png_container(bytes: &[u8]) -> bool {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const HEADER_CHUNK: &[u8] = b"IHDR";
    const PALETTE_CHUNK: &[u8] = b"PLTE";
    const DATA_CHUNK: &[u8] = b"IDAT";
    const END_CHUNK: &[u8] = b"IEND";
    let Some(mut rest) = bytes.strip_prefix(SIGNATURE) else {
        return false;
    };
    let mut first = true;
    let mut data = false;
    let mut ended = false;
    let mut palette = false;
    let mut palette_limit = 256;
    let mut indexed = false;
    let mut grayscale = false;
    let mut seen_data = false;
    while !rest.is_empty() {
        let Some((length, next)) = rest.split_at_checked(4) else {
            return false;
        };
        let length = u32::from_be_bytes(length.try_into().expect("four bytes")) as usize;
        let Some(chunk_size) = length.checked_add(4) else {
            return false;
        };
        let Some((chunk, next)) = next.split_at_checked(chunk_size) else {
            return false;
        };
        let Some((checksum, next)) = next.split_at_checked(4) else {
            return false;
        };
        let (kind, payload) = chunk.split_at(4);
        if !kind.iter().all(u8::is_ascii_alphabetic)
            || !matches!(kind, [_, _, b'A'..=b'Z', _])
            || length > i32::MAX as usize
        {
            return false;
        }
        let mut crc = !0u32;
        for byte in chunk {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        if !crc != u32::from_be_bytes(checksum.try_into().expect("four bytes")) {
            return false;
        }
        if first {
            let [w1, w2, w3, w4, h1, h2, h3, h4, depth, mode, 0, 0, 0..=1] = payload else {
                return false;
            };
            let width = u32::from_be_bytes([*w1, *w2, *w3, *w4]);
            let height = u32::from_be_bytes([*h1, *h2, *h3, *h4]);
            if kind != HEADER_CHUNK
                || width == 0
                || height == 0
                || width > i32::MAX as u32
                || height > i32::MAX as u32
            {
                return false;
            }

            grayscale = matches!(mode, 0 | 4);
            let valid_depth = match mode {
                0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
                2 | 4 | 6 => matches!(depth, 8 | 16),
                3 => matches!(depth, 1 | 2 | 4 | 8),
                _ => false,
            };
            if !valid_depth {
                return false;
            }
            indexed = *mode == 3;
            if indexed {
                palette_limit = 1usize << depth;
            }
            first = false;
        } else if kind == HEADER_CHUNK {
            return false;
        }
        if kind == DATA_CHUNK {
            if ended || (indexed && !palette) {
                return false;
            }
            seen_data = true;
            data |= !payload.is_empty();
        } else if seen_data {
            ended = true;
        }
        if kind == PALETTE_CHUNK {
            if palette
                || grayscale
                || seen_data
                || payload.is_empty()
                || payload.len() > 3 * palette_limit
                || !payload.len().is_multiple_of(3)
            {
                return false;
            }
            palette = true;
        } else if kind != HEADER_CHUNK
            && kind != DATA_CHUNK
            && kind != END_CHUNK
            && kind.first().is_some_and(u8::is_ascii_uppercase)
        {
            return false;
        }
        if kind == END_CHUNK {
            return payload.is_empty() && data && next.is_empty();
        }
        rest = next;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::validate;
    use ibcmd_1c_text::decode_base64_mime;

    #[test]
    fn complete_picture_containers_only() {
        // One-pixel samples from the clean-room graphical-schema-image corpus.
        let mut png = decode_base64_mime("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==").unwrap();
        let gif = decode_base64_mime("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAkQBADs=").unwrap();
        for data in [&png, &gif] {
            validate(data).unwrap();
            for n in 0..data.len() {
                assert!(validate(&data[..n]).is_err());
            }
            assert!(validate(&[data.as_slice(), &[0]].concat()).is_err());
        }
        png[42] ^= 1;
        assert!(validate(&png).is_err());
        let (head, frame) = gif.split_at(19);
        let control: &[u8] = &[0x21, 0xf9, 4, 0, 0, 0, 0, 0];
        validate(&[head, control, frame].concat()).unwrap();
        assert!(validate(&[head, control, control, frame].concat()).is_err());
        assert!(validate(&[head, &[0x3b]].concat()).is_err());
        assert!(validate(&[&gif[..gif.len() - 1], control, &[0x3b]].concat()).is_err());
        for (index, value) in [
            (6, 0),
            (20, 1),
            (24, 0),
            (28, 0x18),
            (29, 1),
            (30, 0),
            (30, 255),
        ] {
            let mut bad = gif.clone();
            bad[index] = value;
            assert!(validate(&bad).is_err(), "{index}");
        }
    }
}
