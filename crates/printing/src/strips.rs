//! Cuts the image of a page into strips without the white around them. Windows keeps everything
//! that is sent to a printer on the disk, and most of a page tends to be white.

use engine::PageImage;

const ROWS: usize = 128;

/// A part of an image, as Windows wants it: each row takes a multiple of 4 bytes.
#[derive(Debug, PartialEq)]
pub struct Strip {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    /// One byte per pixel if it is gray, or else blue, green and red.
    pub gray: bool,
    pub pixels: Vec<u8>,
}

pub fn cut(image: &PageImage) -> impl Iterator<Item = Strip> {
    let pixels = image.rgba.as_chunks::<4>().0;
    pixels
        .chunks(ROWS * image.width)
        .enumerate()
        .filter_map(|(index, part)| strip(part, image.width, index * ROWS))
}

fn strip(pixels: &[[u8; 4]], width: usize, top: usize) -> Option<Strip> {
    let has_ink = |pixel: &[u8; 4]| pixel[..3] != [255; 3];
    let rows = || pixels.chunks_exact(width);
    let first = rows().position(|row| row.iter().any(has_ink))?;
    let last = rows().rposition(|row| row.iter().any(has_ink))?;
    let left = rows().filter_map(|row| row.iter().position(has_ink)).min()?;
    let right = rows().filter_map(|row| row.iter().rposition(has_ink)).max()?;

    let part = || rows().take(last + 1).skip(first).map(|row| &row[left..=right]);
    let gray = part().flatten().all(|&[red, green, blue, _]| red == green && green == blue);
    let mut bytes = Vec::new();
    for row in part() {
        if gray {
            bytes.extend(row.iter().map(|pixel| pixel[0]));
        } else {
            bytes.extend(row.iter().flat_map(|&[red, green, blue, _]| [blue, green, red]));
        }
        bytes.resize(bytes.len().next_multiple_of(4), 0);
    }
    let (width, height) = (right + 1 - left, last + 1 - first);
    Some(Strip { left, top: top + first, width, height, gray, pixels: bytes })
}

/// Turns an image a quarter to the right.
pub fn turn(image: &PageImage) -> PageImage {
    let pixels = image.rgba.as_chunks::<4>().0;
    let mut turned = Vec::with_capacity(image.rgba.len());
    for x in 0..image.width {
        for y in (0..image.height).rev() {
            turned.extend(pixels[y * image.width + x]);
        }
    }
    PageImage { width: image.height, height: image.width, rgba: turned }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn white(width: usize, height: usize) -> PageImage {
        PageImage { width, height, rgba: vec![255; width * height * 4] }
    }

    fn set(image: &mut PageImage, x: usize, y: usize, color: [u8; 3]) {
        let start = (y * image.width + x) * 4;
        image.rgba[start..start + 3].copy_from_slice(&color);
    }

    #[test]
    fn leaves_out_the_white() {
        let mut image = white(50, 3 * ROWS + 10);
        assert_eq!(cut(&image).count(), 0);
        set(&mut image, 10, 5, [0; 3]);
        set(&mut image, 14, 6, [9; 3]);
        set(&mut image, 49, 3 * ROWS + 9, [1, 2, 3]);
        let strips: Vec<_> = cut(&image).collect();
        assert_eq!(
            strips,
            [
                Strip {
                    left: 10,
                    top: 5,
                    width: 5,
                    height: 2,
                    gray: true,
                    pixels: vec![0, 255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 9, 0, 0, 0],
                },
                Strip {
                    left: 49,
                    top: 3 * ROWS + 9,
                    width: 1,
                    height: 1,
                    gray: false,
                    pixels: vec![3, 2, 1, 0],
                },
            ]
        );
    }

    #[test]
    fn turns_to_the_right() {
        let mut image = white(3, 2);
        set(&mut image, 0, 0, [1; 3]);
        set(&mut image, 2, 1, [2; 3]);
        let turned = turn(&image);
        assert_eq!((turned.width, turned.height), (2, 3));
        // The top left goes to the top right, and the bottom right to the bottom left.
        assert_eq!(turned.rgba[4], 1);
        assert_eq!(turned.rgba[2 * 2 * 4], 2);
    }
}
