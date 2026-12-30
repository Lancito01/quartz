use super::super::code::{face, sheet::sheet};
use quartz_widget::{
    Face,
    flyout::{Ink, Look, Sheet},
    graph::History,
    private::system::{Reading, grouped},
};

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
fn it_shows_the_processor_and_the_pc() {
    let reading = Reading {
        speed: Some(3500),
        cores: 48,
        threads: 96,
        processes: grouped([("a".into(), 12.0, 1), ("a".into(), 0.25, 1)]),
        name: "A-PC".into(),
        system: "Windows".into(),
        uptime: 7_500,
        ..Reading::default()
    };
    let mut used = History::default();
    used.push(1.0, [85.0, 0.0]);
    let cpu = sheet(&reading, &used, 14.0, 80.0);
    assert_eq!(headings(&cpu), ["Processor", "This PC"]);
    assert_eq!(said(&cpu, "cpu use"), "85%");
    assert!(matches!(cpu.find("cpu use").unwrap().look, Look::Text { ink: Ink::Alert, .. }));
    assert_eq!(said(&cpu, "cpu speed"), "3.50 GHz");
    assert_eq!(said(&cpu, "cores 0 value"), "48 cores, 96 threads");
    assert_eq!(said(&cpu, "cpu top 0 label"), "a ×2");
    assert_eq!(said(&cpu, "cpu top 0 value"), "12%");
    assert_eq!(said(&cpu, "pc 2 value"), "2 h 5 min");
    let bare = sheet(&Reading::default(), &History::default(), 14.0, 80.0);
    assert!(bare.find("cpu speed").is_none() && bare.find("cpu top tile").is_none());
}

#[test]
fn it_warns_from_what_is_set() {
    let face = |high| match face(80, high) {
        Face::Gauge { color, alert, .. } => (color.into_owned(), alert),
        other => panic!("{other:?}"),
    };
    assert_eq!(face(80.0), ("cpu-high-usage".into(), true));
    assert_eq!(face(85.0), ("cpu".into(), false));
}
