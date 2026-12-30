use super::super::code::{face, sheet::sheet};
use quartz_widget::{
    Face,
    flyout::{Look, Sheet},
    graph::History,
    private::system::{Reading, grouped},
};

const GIB: u64 = 1 << 30;

fn said(sheet: &Sheet, id: &str) -> String {
    match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
        Look::Text { text, .. } => text.clone(),
        other => panic!("{id} is {other:?}"),
    }
}

fn headings(sheet: &Sheet) -> Vec<String> {
    let words = ["Processor", "Memory", "Disks", "Battery", "This PC"];
    let parts = sheet.parts.iter().filter(|part| words.contains(&part.id.as_str()));
    parts.map(|part| part.id.clone()).collect()
}

#[test]
fn it_shows_what_is_held() {
    let reading = Reading {
        memory: (19 * GIB, 32 * GIB),
        swap: Some((GIB, 8 * GIB)),
        processes: grouped([("a".into(), 0.0, GIB), ("a".into(), 0.0, GIB)]),
        ..Reading::default()
    };
    let memory = sheet(&reading, &History::default(), 14.0, 80.0);
    assert_eq!(headings(&memory), ["Memory"]);
    assert_eq!(said(&memory, "memory top 0 value"), "2.00 GiB");
    assert_eq!(said(&memory, "memory 1 value"), "1.00 GiB of 8.00 GiB");
}

#[test]
fn it_warns_from_what_is_set() {
    let face = |high| match face(80, high) {
        Face::Gauge { color, alert, .. } => (color.into_owned(), alert),
        other => panic!("{other:?}"),
    };
    assert_eq!(face(80.0), ("memory-high-usage".into(), true));
    assert_eq!(face(85.0), ("memory".into(), false));
}
