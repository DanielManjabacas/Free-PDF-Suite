//! Builds new PDFs out of pages of others: this is how files are merged and split.
//!
//! Pages are copied as they are, without drawing them again. Marks and watermarks can go on top of
//! them. Only lopdf's object model is used, and only in this crate.

mod forms;
mod marks;
mod smaller;
mod watermark;
mod write_marks;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, SaveOptions, dictionary};

pub use forms::{Field, FieldId, FieldKind, FieldValue, Filled, OFF};
pub use marks::{
    Area, Color, Content, FONT, Ink, LINE_HEIGHT, Mark, NOTE_SIDE, Picture, line_width,
};
pub use smaller::Quality;
pub use watermark::{Stamp, Watermark};

use write_marks::MarkWriter;

/// A PDF from which pages can be taken.
pub struct Source {
    document: Document,
    /// The pages, in order.
    pages: Vec<ObjectId>,
}

/// A page of the new PDF.
#[derive(Clone, Debug, PartialEq)]
pub struct PageChoice {
    pub origin: PageOrigin,
    /// How many quarter turns to add, clockwise.
    pub quarter_turns: u8,
    /// What goes on top. The last ones cover the others.
    pub marks: Arc<Vec<Mark>>,
    /// What goes between the page and its marks.
    pub watermark: Option<Arc<Watermark>>,
    /// What the fields of its source say, if it is not what the file says. A field can be on several
    /// pages, so all the pages of a source must have the same.
    pub filled: Arc<Filled>,
}

/// Where a page comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageOrigin {
    Source {
        /// The index of the source, among those given to `assemble`.
        source: usize,
        /// The index of the page in its source.
        page: usize,
    },
    /// An empty page, with its size in points.
    Blank { width: u32, height: u32 },
}

impl From<PageOrigin> for PageChoice {
    fn from(origin: PageOrigin) -> Self {
        Self {
            origin,
            quarter_turns: 0,
            marks: Arc::default(),
            watermark: None,
            filled: Arc::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A source could not be read.
    Unreadable,
    /// A chosen page does not exist.
    MissingPage,
    /// The new file could not be written.
    Unwritable,
}

impl Source {
    /// Reads a PDF. The password may be empty.
    pub fn read(data: &[u8], password: &str) -> Result<Self, Error> {
        let mut options = LoadOptions::default();
        if !password.is_empty() {
            options.password = Some(password.to_owned());
        }
        let document =
            Document::load_mem_with_options(data, options).map_err(|_| Error::Unreadable)?;
        if document.is_encrypted() {
            return Err(Error::Unreadable);
        }
        let pages = document.page_iter().collect();
        Ok(Self { document, pages })
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// The fields of each page that can be filled in.
    pub fn fields(&self) -> Vec<Vec<Field>> {
        let fields = |id: &ObjectId| {
            let mut page = self.document.get_dictionary(*id).ok()?.clone();
            if !page.has(b"Annots") {
                return None;
            }
            complete(&mut page, &self.document);
            let rotation = rotation(&page, &self.document);
            Some(forms::read(&self.document, &page, rotation))
        };
        self.pages.iter().map(|id| fields(id).unwrap_or_default()).collect()
    }
}

/// Makes a PDF with the chosen pages, in that order. A page may be chosen more than once.
///
/// Links between chosen pages and form fields are kept. Bookmarks are not, and digital signatures
/// lose their validity because the document changes.
pub fn assemble(sources: &[&Source], pages: &[PageChoice]) -> Result<Vec<u8>, Error> {
    save(make(sources, pages)?.0)
}

/// Makes the same as `assemble`, but smaller, because its photos have less detail.
pub fn assemble_smaller(
    sources: &[&Source],
    pages: &[PageChoice],
    quality: Quality,
) -> Result<Vec<u8>, Error> {
    let (mut output, pages) = make(sources, pages)?;
    smaller::reduce(&mut output, &pages, quality);
    save(output)
}

fn save(mut output: Document) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    let options = SaveOptions::builder().use_object_streams(true).use_xref_streams(true).build();
    output.save_with_options(&mut data, options).map_err(|_| Error::Unwritable)?;
    Ok(data)
}

/// Makes the new document, and gives its pages too.
fn make(sources: &[&Source], pages: &[PageChoice]) -> Result<(Document, Vec<ObjectId>), Error> {
    let mut output = Document::with_version("1.7");
    let tree = output.new_object_id();

    // Reserve the page ids first, because pages can link to later ones.
    let mut copiers: Vec<Copier> = sources.iter().map(|source| Copier::new(source)).collect();
    let mut new_pages = Vec::with_capacity(pages.len());
    for choice in pages {
        let new = output.new_object_id();
        if let PageOrigin::Source { source, page } = choice.origin {
            let pages = &sources.get(source).ok_or(Error::MissingPage)?.pages;
            let old = *pages.get(page).ok_or(Error::MissingPage)?;
            copiers[source].ids.entry(old).or_insert(new);
        }
        new_pages.push((choice, new));
    }

    let mut marks = MarkWriter::new(&mut output);
    for &(choice, new) in &new_pages {
        let (mut page, rotation) = match choice.origin {
            PageOrigin::Source { source, page } => {
                copiers[source].copy_page(sources[source].pages[page], tree, &mut output)?
            }
            PageOrigin::Blank { width, height } => (blank_page(width, height, tree), 0),
        };
        if !choice.marks.is_empty() || choice.watermark.is_some() {
            marks.add(&mut page, rotation, choice, &mut output);
        }
        let rotation = rotation + 90 * i64::from(choice.quarter_turns);
        page.set("Rotate", rotation.rem_euclid(360));
        output.objects.insert(new, page.into());
    }
    let mut catalog = Dictionary::new();
    catalog.set("Type", "Catalog");
    catalog.set("Pages", tree);
    if let Some(form) = copy_forms(&mut copiers, &mut output) {
        for (source, copier) in copiers.iter().enumerate() {
            let is_filled = |choice: &&PageChoice| {
                matches!(choice.origin, PageOrigin::Source { source: it, .. } if it == source)
                    && !choice.filled.is_empty()
            };
            let Some(choice) = pages.iter().find(is_filled) else { continue };
            // Fields that are only on other pages were not copied.
            let values = choice.filled.iter();
            let values = values.filter_map(|(id, value)| Some((*copier.ids.get(id)?, value)));
            forms::fill(&mut output, &form, values, &mut marks);
        }
        catalog.set("AcroForm", form);
    }
    marks.finish(&mut output);
    let mut page_tree = Dictionary::new();
    page_tree.set("Type", "Pages");
    page_tree.set("Count", new_pages.len() as i64);
    let kids = new_pages.iter().map(|&(_, new)| Object::Reference(new)).collect::<Vec<_>>();
    page_tree.set("Kids", kids);
    output.objects.insert(tree, page_tree.into());
    let catalog = output.add_object(catalog);
    output.trailer.set("Root", catalog);

    Ok((output, new_pages.into_iter().map(|(_, new)| new).collect()))
}

fn blank_page(width: u32, height: u32, parent: ObjectId) -> Dictionary {
    dictionary! {
        "Type" => "Page",
        "Parent" => parent,
        "MediaBox" => vec![0.into(), 0.into(), i64::from(width).into(), i64::from(height).into()],
        "Resources" => Dictionary::new(),
    }
}

/// Gives a page what can come from its parents, which a new page does not have.
fn complete(page: &mut Dictionary, source: &Document) {
    for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
        if !page.has(key)
            && let Some(value) = inherited(page, key, source)
        {
            page.set(key, value);
        }
    }
}

fn inherited(page: &Dictionary, key: &[u8], source: &Document) -> Option<Object> {
    let mut seen = HashSet::new();
    let mut node = page;
    loop {
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        if !seen.insert(parent) {
            return None;
        }
        node = source.get_dictionary(parent).ok()?;
        if let Ok(value) = node.get(key) {
            return Some(value.clone());
        }
    }
}

/// How a page is turned, clockwise.
fn rotation(page: &Dictionary, source: &Document) -> i64 {
    let angle = page.get_deref(b"Rotate", source).and_then(Object::as_float);
    angle.map_or(0, |angle| angle as i64)
}

/// Copies objects of one source, each of them once.
struct Copier<'a> {
    source: &'a Document,
    /// Every page of the source. Those that are not chosen must not be dragged in by a link.
    pages: HashSet<ObjectId>,
    /// The new id of each object that has been copied or is waiting for it.
    ids: HashMap<ObjectId, ObjectId>,
    /// The topmost form fields found on the copied pages.
    fields: Vec<ObjectId>,
}

impl<'a> Copier<'a> {
    fn new(source: &'a Source) -> Self {
        Self {
            source: &source.document,
            pages: source.pages.iter().copied().collect(),
            ids: HashMap::new(),
            fields: Vec::new(),
        }
    }

    /// Returns the page, and how it is turned in its source.
    fn copy_page(
        &mut self,
        id: ObjectId,
        parent: ObjectId,
        output: &mut Document,
    ) -> Result<(Dictionary, i64), Error> {
        let mut page = self.source.get_dictionary(id).map_err(|_| Error::Unreadable)?.clone();
        complete(&mut page, self.source);
        for key in [b"Parent".as_slice(), b"StructParents", b"B"] {
            page.remove(key);
        }
        self.find_fields(&page);

        let rotation = rotation(&page, self.source);
        let mut page = Object::Dictionary(page);
        self.copy_references(&mut page, output);
        let Object::Dictionary(mut page) = page else { unreachable!("it was a dictionary") };
        page.set("Parent", parent);
        Ok((page, rotation))
    }

    /// Points every reference in `object` to a copy, and copies what is not there yet.
    fn copy_references(&mut self, object: &mut Object, output: &mut Document) {
        // The objects can form long chains, so this keeps a list instead of calling itself.
        let mut waiting = Vec::new();
        self.renumber(object, output, &mut waiting);
        while let Some((old, new)) = waiting.pop() {
            let mut copy = self.source.objects.get(&old).cloned().unwrap_or(Object::Null);
            self.renumber(&mut copy, output, &mut waiting);
            output.objects.insert(new, copy);
        }
    }

    fn renumber(
        &mut self,
        object: &mut Object,
        output: &mut Document,
        waiting: &mut Vec<(ObjectId, ObjectId)>,
    ) {
        match object {
            Object::Reference(old) => {
                if let Some(new) = self.ids.get(old) {
                    *old = *new;
                } else if self.pages.contains(old) || self.is_page_tree(*old) {
                    *object = Object::Null;
                } else {
                    let new = output.new_object_id();
                    self.ids.insert(*old, new);
                    waiting.push((*old, new));
                    *old = new;
                }
            }
            Object::Array(items) => {
                for item in items {
                    self.renumber(item, output, waiting);
                }
            }
            Object::Dictionary(dictionary) => {
                for (_, value) in dictionary.iter_mut() {
                    self.renumber(value, output, waiting);
                }
            }
            Object::Stream(stream) => {
                for (_, value) in stream.dict.iter_mut() {
                    self.renumber(value, output, waiting);
                }
            }
            _ => {}
        }
    }

    /// Whether an object leads to the whole source document.
    fn is_page_tree(&self, id: ObjectId) -> bool {
        self.source.get_dictionary(id).is_ok_and(|dictionary| {
            [b"Pages".as_slice(), b"Catalog", b"StructTreeRoot", b"StructElem"]
                .iter()
                .any(|kind| dictionary.has_type(kind))
        })
    }

    fn find_fields(&mut self, page: &Dictionary) {
        let Ok(annotations) = page.get_deref(b"Annots", self.source).and_then(Object::as_array)
        else {
            return;
        };
        for annotation in annotations {
            let Ok(mut id) = annotation.as_reference() else { continue };
            let is_widget = self.source.get_dictionary(id).is_ok_and(|annotation| {
                annotation.get(b"Subtype").and_then(Object::as_name).is_ok_and(|it| it == b"Widget")
            });
            if !is_widget {
                continue;
            }
            let mut seen = HashSet::from([id]);
            while let Ok(parent) = self
                .source
                .get_dictionary(id)
                .and_then(|field| field.get(b"Parent"))
                .and_then(Object::as_reference)
                && seen.insert(parent)
            {
                id = parent;
            }
            if !self.fields.contains(&id) {
                self.fields.push(id);
            }
        }
    }
}

/// Lists the fields on the copied pages in a form, so that they can still be filled in.
fn copy_forms(copiers: &mut [Copier<'_>], output: &mut Document) -> Option<Dictionary> {
    let mut form = Dictionary::new();
    let mut fields = Vec::new();
    for copier in copiers.iter_mut().filter(|copier| !copier.fields.is_empty()) {
        for field in copier.fields.clone() {
            let mut field = Object::Reference(field);
            copier.copy_references(&mut field, output);
            fields.push(field);
        }
        let source = copier.source;
        let Some(original) = source
            .catalog()
            .and_then(|catalog| catalog.get_deref(b"AcroForm", source))
            .and_then(Object::as_dict)
            .ok()
        else {
            continue;
        };
        // The defaults for the text of fields. If several sources have them, the first one wins.
        for key in [b"DR".as_slice(), b"DA", b"Q", b"NeedAppearances"] {
            if !form.has(key)
                && let Ok(value) = original.get(key)
            {
                let mut value = value.clone();
                copier.copy_references(&mut value, output);
                form.set(key, value);
            }
        }
    }
    if fields.is_empty() {
        return None;
    }
    form.set("Fields", fields);
    Some(form)
}
