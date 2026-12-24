//! Reads the strings of a PDF that are for people, such as titles and notes.

/// Decodes a text string, which is UTF-16, UTF-8 or in an encoding of its own, close to Latin-1.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks().0.iter().map(|&pair| read(pair)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|&byte| decode_byte(byte)).collect(),
    }
}

/// The characters of PDFDocEncoding that differ from Latin-1.
fn decode_byte(byte: u8) -> char {
    const FROM_18: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const FROM_80: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚',
        '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
    ];
    match byte {
        0x18..=0x1f => FROM_18[usize::from(byte - 0x18)],
        0x80..=0xa0 => FROM_80[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn decodes_strings() {
        assert_eq!(decode(b"\xfe\xff\x00A\x00\xf1\x00o"), "Año");
        assert_eq!(decode(b"\xff\xfeA\x00\xf1\x00o\x00"), "Año");
        assert_eq!(decode(b"\xef\xbb\xbfA\xc3\xb1o"), "Año");
        assert_eq!(decode(b"A\xf1o \x84 \xa0"), "Año — €");
    }
}
