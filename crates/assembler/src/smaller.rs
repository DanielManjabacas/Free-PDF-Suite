//! Makes new PDFs smaller, mostly by drawing their photos with fewer dots.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageFormat, ImageReader, RgbImage};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

/// How good the photos of a smaller PDF look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// Fine to print.
    High,
    /// Fine to read on a screen.
    Medium,
    /// As small as possible.
    Low,
}

impl Quality {
    /// How many dots an inch has, and the quality of JPEG images.
    fn values(self) -> (f32, u8) {
        match self {
            Self::High => (200.0, 85),
            Self::Medium => (150.0, 75),
            Self::Low => (96.0, 55),
        }
    }
}

/// Forms can have others inside, and damaged files could go on without an end.
const MAX_DEPTH: usize = 8;
/// Images with more bytes than this stay as they are, because they could use up the memory.
const MAX_BYTES: usize = 400 << 20;
/// Changing an image is only worth it if this part of it is left at most.
const WORTH: f32 = 0.9;
/// Images with fewer bytes than this stay as they are: they would lose detail and save nothing.
const MIN_BYTES: usize = 4096;

type Matrix = [f32; 6];

/// Makes a document smaller. What can't be read stays as it is.
pub fn reduce(document: &mut Document, pages: &[ObjectId], quality: Quality) {
    let mut places = Places { document, sizes: HashMap::new() };
    for page in pages {
        places.look_at_page(*page);
    }
    let sizes = places.sizes;
    let masks: HashSet<ObjectId> = document
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok()?.dict.get(b"SMask").ok()?.as_reference().ok())
        .collect();
    // Masks are about the shape of an image, which would get dirty edges.
    let images = document.objects.iter().filter(|(id, _)| !masks.contains(id));
    let images: Vec<(ObjectId, &Stream)> = images
        .filter_map(|(id, object)| Some((*id, object.as_stream().ok()?)))
        .filter(|(_, stream)| is_name(&stream.dict, b"Subtype", b"Image"))
        .collect();

    let workers = thread::available_parallelism().map_or(1, usize::from).min(8);
    let shared: &Document = document;
    let changes: Vec<(ObjectId, Change)> = thread::scope(|scope| {
        let sizes = &sizes;
        let images = &images;
        let work = move |worker: usize| {
            let own = images.iter().skip(worker).step_by(workers);
            let change = |(id, stream): &(ObjectId, &Stream)| {
                // The decoders read untrusted files. A bug in them must not stop the rest.
                let change = || smaller(shared, stream, sizes.get(id).copied(), quality);
                Some((*id, catch_unwind(AssertUnwindSafe(change)).ok().flatten()?))
            };
            own.filter_map(change).collect::<Vec<_>>()
        };
        let threads: Vec<_> =
            (0..workers).map(|worker| scope.spawn(move || work(worker))).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap_or_default()).collect()
    });
    for (id, Change { width, height, data }) in changes {
        let Some(Object::Stream(stream)) = document.objects.get_mut(&id) else { continue };
        stream.dict.set("Width", i64::from(width));
        stream.dict.set("Height", i64::from(height));
        stream.dict.set("BitsPerComponent", 8);
        stream.dict.remove(b"DecodeParms");
        stream.dict.set("Filter", "DCTDecode");
        stream.set_content(data);
    }

    // What other apps keep for themselves.
    for object in document.objects.values_mut() {
        let dictionary = match object {
            Object::Dictionary(dictionary) => dictionary,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        for key in [b"PieceInfo".as_slice(), b"Thumb"] {
            dictionary.remove(key);
        }
    }
    document.prune_objects();
    document.compress();
}

/// An image that takes less space.
struct Change {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

/// `size` is how big the image is at most, in points, if it is known.
fn smaller(
    document: &Document,
    stream: &Stream,
    size: Option<[f32; 2]>,
    quality: Quality,
) -> Option<Change> {
    if stream.content.len() < MIN_BYTES {
        return None;
    }
    let dictionary = &stream.dict;
    let has = |key: &[u8]| dictionary.has(key);
    // These say something about each dot, which would not be the same any more.
    if has(b"Decode") || has(b"Mask") || is_true(dictionary, b"ImageMask") {
        return None;
    }
    let mask = dictionary.get_deref(b"SMask", document).and_then(Object::as_stream);
    if mask.is_ok_and(|mask| mask.dict.has(b"Matte")) {
        return None;
    }
    let channels = channels(document, dictionary.get_deref(b"ColorSpace", document).ok()?)?;
    let integer =
        |key| u32::try_from(dictionary.get_deref(key, document).ok()?.as_i64().ok()?).ok();
    let (width, height) = (integer(b"Width")?, integer(b"Height")?);
    let bytes = (width as usize).checked_mul(height as usize)?.checked_mul(channels)?;
    if bytes == 0 || bytes > MAX_BYTES {
        return None;
    }
    let is_jpeg = stream.filters().is_ok_and(|filters| filters == [b"DCTDecode".as_slice()]);
    let image = if is_jpeg {
        if has(b"DecodeParms") {
            return None;
        }
        let mut reader = ImageReader::new(std::io::Cursor::new(&stream.content));
        reader.set_format(ImageFormat::Jpeg);
        let image = reader.decode().ok()?;
        let same = (image.width(), image.height()) == (width, height)
            && usize::from(image.color().channel_count()) == channels;
        same.then_some(image)?
    } else {
        if integer(b"BitsPerComponent")? != 8 {
            return None;
        }
        let mut pixels = stream.get_plain_content_with_limit(MAX_BYTES).ok()?;
        if pixels.len() < bytes {
            return None;
        }
        pixels.truncate(bytes);
        if channels == 1 {
            DynamicImage::ImageLuma8(GrayImage::from_raw(width, height, pixels)?)
        } else {
            DynamicImage::ImageRgb8(RgbImage::from_raw(width, height, pixels)?)
        }
    };

    let (density, quality) = quality.values();
    let factor = size.map_or(1.0, |size| {
        let needed = size.map(|side| side / 72.0 * density);
        (needed[0] / width as f32).max(needed[1] / height as f32)
    });
    // A few dots less would only make it blurry.
    let image = if factor < 0.85 {
        let side = |side: u32| ((side as f32 * factor).ceil() as u32).clamp(1, side);
        let (width, height) = (side(width), side(height));
        match image {
            DynamicImage::ImageLuma8(image) => {
                imageops::resize(&image, width, height, FilterType::CatmullRom).into()
            }
            image => {
                imageops::resize(&image.into_rgb8(), width, height, FilterType::CatmullRom).into()
            }
        }
    } else {
        image
    };
    let mut data = Vec::new();
    JpegEncoder::new_with_quality(&mut data, quality).encode_image(&image).ok()?;
    let worth = (data.len() as f32) < stream.content.len() as f32 * WORTH;
    worth.then(|| Change { width: image.width(), height: image.height(), data })
}

/// How many numbers each dot of an image has, if JPEG can have it with the same colors.
fn channels(document: &Document, space: &Object) -> Option<usize> {
    match space {
        Object::Name(name) => match name.as_slice() {
            b"DeviceGray" | b"CalGray" => Some(1),
            b"DeviceRGB" | b"CalRGB" => Some(3),
            _ => None,
        },
        Object::Array(space) => match space.first()?.as_name().ok()? {
            b"CalGray" => Some(1),
            b"CalRGB" => Some(3),
            b"ICCBased" => {
                let (_, profile) = document.dereference(space.get(1)?).ok()?;
                let count = profile.as_stream().ok()?.dict.get(b"N").ok()?.as_i64().ok()?;
                usize::try_from(count).ok().filter(|count| [1, 3].contains(count))
            }
            _ => None,
        },
        _ => None,
    }
}

fn is_name(dictionary: &Dictionary, key: &[u8], name: &[u8]) -> bool {
    dictionary.get(key).and_then(Object::as_name).is_ok_and(|value| value == name)
}

fn is_true(dictionary: &Dictionary, key: &[u8]) -> bool {
    dictionary.get(key).and_then(Object::as_bool).unwrap_or(false)
}

/// Finds out how big images are on the pages.
struct Places<'a> {
    document: &'a Document,
    /// The largest width and height of each image, in points.
    sizes: HashMap<ObjectId, [f32; 2]>,
}

impl Places<'_> {
    fn look_at_page(&mut self, page: ObjectId) {
        let document = self.document;
        let Ok(dictionary) = document.get_dictionary(page) else { return };
        let Ok(content) = document.get_page_content_with_limit(page, MAX_BYTES) else { return };
        let resources = dictionary.get_deref(b"Resources", document).and_then(Object::as_dict);
        if let Ok(resources) = resources {
            self.look_at(&content, resources, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0);
        }
        // What fields and notes look like. Their size on the page is often the one of the drawing.
        let annotations = dictionary.get_deref(b"Annots", document).and_then(Object::as_array);
        for annotation in annotations.into_iter().flatten() {
            let look = || {
                let (_, annotation) = document.dereference(annotation).ok()?;
                let looks = annotation.as_dict().ok()?.get_deref(b"AP", document).ok()?;
                looks.as_dict().ok()?.get_deref(b"N", document).ok()?.as_stream().ok()
            };
            if let Some(look) = look() {
                // Not exact, so better too big than too small.
                self.look_at_form(look, None, [4.0, 0.0, 0.0, 4.0, 0.0, 0.0], 0);
            }
        }
    }

    fn look_at_form(
        &mut self,
        form: &Stream,
        outer: Option<&Dictionary>,
        matrix: Matrix,
        depth: usize,
    ) {
        let document = self.document;
        let Ok(content) = form.get_plain_content_with_limit(MAX_BYTES) else { return };
        let own = form.dict.get_deref(b"Matrix", document).ok().and_then(read_matrix);
        let matrix = own.map_or(matrix, |own| product(own, matrix));
        let resources = form.dict.get_deref(b"Resources", document).and_then(Object::as_dict).ok();
        if let Some(resources) = resources.or(outer) {
            self.look_at(&content, resources, matrix, depth);
        }
    }

    fn look_at(&mut self, content: &[u8], resources: &Dictionary, start: Matrix, depth: usize) {
        let document = self.document;
        let objects = resources.get_deref(b"XObject", document).and_then(Object::as_dict);
        let Ok(objects) = objects else { return };
        let Ok(content) = Content::decode(content) else { return };
        let mut matrix = start;
        let mut waiting = Vec::new();
        for operation in &content.operations {
            match operation.operator.as_str() {
                "q" => waiting.push(matrix),
                "Q" => matrix = waiting.pop().unwrap_or(matrix),
                "cm" => {
                    if let Some(own) = matrix_of(&operation.operands) {
                        matrix = product(own, matrix);
                    }
                }
                "Do" => {
                    let id = operation.operands.first().and_then(|name| {
                        objects.get(name.as_name().ok()?).ok()?.as_reference().ok()
                    });
                    let Some(id) = id else { continue };
                    let Ok(Object::Stream(object)) = document.get_object(id) else { continue };
                    if is_name(&object.dict, b"Subtype", b"Image") {
                        let [a, b, c, d, ..] = matrix;
                        let size = self.sizes.entry(id).or_insert([0.0; 2]);
                        *size = [size[0].max(a.hypot(b)), size[1].max(c.hypot(d))];
                    } else if depth < MAX_DEPTH {
                        self.look_at_form(object, Some(resources), matrix, depth + 1);
                    }
                }
                _ => {}
            }
        }
    }
}

fn read_matrix(object: &Object) -> Option<Matrix> {
    matrix_of(object.as_array().ok()?)
}

fn matrix_of(numbers: &[Object]) -> Option<Matrix> {
    let numbers = numbers.iter().map(|number| number.as_float().ok());
    numbers.collect::<Option<Vec<_>>>()?.try_into().ok()
}

/// First `a`, and then `b`.
fn product(a: Matrix, b: Matrix) -> Matrix {
    let place = |x: f32, y: f32| [x * b[0] + y * b[2], x * b[1] + y * b[3]];
    let ([m0, m1], [m2, m3], [m4, m5]) = (place(a[0], a[1]), place(a[2], a[3]), place(a[4], a[5]));
    [m0, m1, m2, m3, m4 + b[4], m5 + b[5]]
}
