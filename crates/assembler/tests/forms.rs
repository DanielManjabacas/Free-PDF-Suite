use std::sync::Arc;

use assembler::{
    Field, FieldKind, FieldValue, Filled, Mark, OFF, PageChoice, PageOrigin, Source, assemble,
};

const FORM: &[u8] = include_bytes!("../../engine/tests/samples/form.pdf");
const THREE_PAGES: &[u8] = include_bytes!("../../engine/tests/samples/three-pages.pdf");

fn page(source: usize, page: usize) -> PageChoice {
    PageOrigin::Source { source, page }.into()
}

fn fields(data: &[u8]) -> Vec<Field> {
    Source::read(data, "").unwrap().fields().swap_remove(0)
}

fn field<'a>(fields: &'a [Field], name: &str) -> &'a Field {
    fields.iter().find(|field| field.name == name).unwrap()
}

fn text(text: &str) -> FieldValue {
    FieldValue::Text(text.to_owned())
}

fn state(name: &str) -> FieldValue {
    FieldValue::State(name.to_owned())
}

fn filled(data: &[u8], values: &[(&str, FieldValue)]) -> PageChoice {
    let fields = fields(data);
    let values = values.iter().map(|(name, value)| (field(&fields, name).id, value.clone()));
    PageChoice { filled: Arc::new(values.collect::<Filled>()), ..page(0, 0) }
}

/// The colors of a part of the first page, as the engine of the apps draws it.
fn look(data: &[u8], [left, top, right, bottom]: [f32; 4]) -> Vec<[u8; 3]> {
    let image = engine::open(data.to_vec(), "").unwrap().render(0, 1.0, 10_000);
    let (columns, rows) =
        (left as usize + 2..right as usize - 2, top as usize + 2..bottom as usize - 2);
    let pixel = |x: usize, y: usize| {
        let start = 4 * (y * image.width + x);
        [0, 1, 2].map(|part| image.rgba[start + part])
    };
    rows.flat_map(|y| columns.clone().map(move |x| (x, y))).map(|(x, y)| pixel(x, y)).collect()
}

/// How many pixels are dark.
fn ink(data: &[u8], area: [f32; 4]) -> usize {
    look(data, area).iter().filter(|color| color.iter().all(|part| *part < 128)).count()
}

#[test]
fn reads_the_fields_that_can_be_filled_in() {
    let fields = fields(FORM);
    let names: Vec<_> = fields.iter().map(|field| &*field.name).collect();
    // The last one of the file is only to read.
    let expected = [
        "Name",
        "Postal code",
        "Comments",
        "Newsletter",
        "Size",
        "Size",
        "Size",
        "Country",
        "Color",
    ];
    assert_eq!(names, expected);
    let name = field(&fields, "Name");
    let kind = FieldKind::Text { multiline: false, max_length: Some(100) };
    assert_eq!((&name.kind, &name.value), (&kind, &text("Ana")));
    assert_eq!((name.size, name.alignment), (Some(12.0), 0));
    // From the top of a page that is 595 points high.
    assert_eq!(name.area, [140.0, 81.0, 360.0, 103.0]);
    let kind = FieldKind::Text { multiline: true, max_length: Some(100) };
    assert_eq!(field(&fields, "Comments").kind, kind);
    assert_eq!(field(&fields, "Newsletter").value, state(OFF));
    let sizes: Vec<_> = fields.iter().filter(|field| field.name == "Size").collect();
    for (field, own) in sizes.iter().zip(["S", "M", "L"]) {
        assert_eq!(field.kind, FieldKind::Check { state: own.to_owned(), radio: true });
        assert_eq!((field.id, &field.value), (sizes[0].id, &state("M")));
    }
    let FieldKind::Choice { options, editable: false } = &field(&fields, "Country").kind else {
        panic!("it is a list")
    };
    assert_eq!(options.len(), 3);
    assert_eq!(field(&fields, "Country").value, text("Spain"));
    assert!(Source::read(THREE_PAGES, "").unwrap().fields().iter().all(Vec::is_empty));
}

#[test]
fn fills_in_every_kind_of_field() {
    let source = Source::read(FORM, "").unwrap();
    let values = [
        ("Name", text("Łucja Ñandú")),
        ("Postal code", text("28001")),
        ("Comments", text("Two\nlines")),
        ("Newsletter", state("Yes")),
        ("Size", state("L")),
        ("Country", text("Italy")),
        ("Color", text("Blue")),
    ];
    let result = assemble(&[&source], &[filled(FORM, &values), page(0, 1)]).unwrap();
    // The new file says it, and still has a form.
    let (old, new) = (fields(FORM), fields(&result));
    assert_eq!(new.len(), old.len());
    for (name, value) in &values {
        assert_eq!(&field(&new, name).value, value);
    }
    // And it can be seen.
    for name in ["Name", "Postal code", "Comments", "Newsletter", "Country", "Color"] {
        let area = field(&old, name).area;
        assert!(look(FORM, area) != look(&result, area), "{name}");
        assert!(ink(&result, area) > 15, "{name}: {}", ink(&result, area));
    }
    let inks = |data| {
        let sizes = old.iter().filter(|field| field.name == "Size");
        sizes.map(|field| ink(data, field.area)).collect::<Vec<_>>()
    };
    let (before, after) = (inks(FORM), inks(&result));
    assert!(before[1] > before[2] && after[1] < after[2], "{before:?} {after:?}");
    assert_eq!(before[0], after[0]);
}

#[test]
fn leaves_the_other_fields_as_they_were() {
    let source = Source::read(FORM, "").unwrap();
    let result = assemble(&[&source], &[filled(FORM, &[("Name", text(""))])]).unwrap();
    let (old, new) = (fields(FORM), fields(&result));
    assert_eq!(field(&new, "Name").value, text(""));
    assert_eq!(ink(&result, field(&old, "Name").area), 0);
    for (old, new) in old.iter().zip(&new).skip(1) {
        assert_eq!((&old.value, &old.kind), (&new.value, &new.kind));
        assert!(look(FORM, old.area) == look(&result, old.area), "{}", old.name);
    }
    // The fields of a page that is not in the new file are of no use.
    let without = PageChoice { origin: page(0, 1).origin, ..filled(FORM, &[("Name", text("A"))]) };
    assert!(assemble(&[&source], &[without]).is_ok());
}

#[test]
fn finds_the_fields_of_turned_pages() {
    let source = Source::read(FORM, "").unwrap();
    for quarter_turns in 1..4 {
        let turned = PageChoice { quarter_turns, ..page(0, 0) };
        let turned = assemble(&[&source], &[turned]).unwrap();
        let area = field(&fields(&turned), "Name").area;
        let [left, top, right, bottom] = area;
        let size = if quarter_turns == 2 { (220.0, 22.0) } else { (22.0, 220.0) };
        assert_eq!((right - left, bottom - top), size);
        let source = Source::read(&turned, "").unwrap();
        let result = assemble(&[&source], &[filled(&turned, &[("Name", text(""))])]).unwrap();
        assert!(ink(&turned, area) > 0);
        assert_eq!(ink(&result, area), 0);
    }
}

#[test]
fn highlights_without_hiding_what_is_below() {
    let source = Source::read(THREE_PAGES, "").unwrap();
    let title = engine::open(THREE_PAGES.to_vec(), "").unwrap().text(0).find("Página uno")[0][0];
    let area = [title.left, title.top, title.right, title.bottom];
    for quarter_turns in 0..4 {
        let turned = PageChoice { quarter_turns, ..page(0, 0) };
        let turned = Source::read(&assemble(&[&source], &[turned]).unwrap(), "").unwrap();
        let mark = Mark::highlight(vec![area], [255, 230, 0]).unwrap();
        assert_eq!(mark.size(), (area[2] - area[0], area[3] - area[1]));
        let choice = PageChoice { marks: Arc::new(vec![mark]), ..page(0, 0) };
        let result = assemble(&[&turned], &[choice]).unwrap();
        let colors = look(&result, area);
        assert!(colors.iter().all(|color| color[2] < 3), "no white is left");
        assert!(colors.contains(&[255, 230, 0]));
        if quarter_turns == 0 {
            assert_eq!(ink(&result, area), ink(THREE_PAGES, area));
            assert!(ink(&result, area) > 20);
        }
    }
    assert!(Mark::highlight(vec![[5.0, 5.0, 5.0, 9.0]], [0; 3]).is_none());
}
