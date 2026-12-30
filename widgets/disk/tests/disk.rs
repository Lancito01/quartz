use super::super::code::{face, sheet::sheet};
use quartz_widget::{
    Face,
    flyout::{Ink, Look, Sheet},
    private::system::Disk,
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
fn it_shows_every_drive() {
    let drives = [
        Disk { letter: "C:".into(), name: "System".into(), space: Some((50 * GIB, 1000 * GIB)) },
        Disk { letter: "E:".into(), ..Disk::default() },
    ];
    let disks = sheet(&drives, 14.0, 90.0);
    assert_eq!(headings(&disks), ["Disks"]);
    assert_eq!(said(&disks, "disk C: name"), "C: System");
    assert_eq!(said(&disks, "disk C: space"), "50.0 GiB free of 1000 GiB");
    assert_eq!(said(&disks, "disk E: space"), "Not answering");
    assert!(disks.find("disk E: meter").is_none());
    assert_eq!(disks.find("disk C: meter").unwrap().look, Look::Meter { share: 0.95, ink: Ink::Alert });
    assert_eq!(said(&sheet(&[], 14.0, 90.0), "nothing"), "No disks");
}

#[test]
fn it_warns_from_what_is_set() {
    let face = |high| match face(80, high) {
        Face::Gauge { color, alert, .. } => (color.into_owned(), alert),
        other => panic!("{other:?}"),
    };
    assert_eq!(face(80.0), ("disk-high-usage".into(), true));
    assert_eq!(face(85.0), ("disk".into(), false));
}
