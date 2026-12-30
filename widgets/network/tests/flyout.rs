use crate::widgets::network::code::sheet::sheet;
use quartz_widget::{
    RateUnits,
    flyout::{Look, Sheet},
    graph::History,
    private::network::{Adapter, Kind, Reading},
};

fn said(sheet: &Sheet, id: &str) -> String {
    match &sheet.find(id).unwrap_or_else(|| panic!("no {id}")).look {
        Look::Text { text, .. } => text.clone(),
        other => panic!("{id} is {other:?}"),
    }
}

fn adapter(name: &str, main: bool) -> Adapter {
    Adapter {
        name: name.into(),
        kind: Kind::Wired,
        main,
        ipv4: vec!["192.0.2.10".into()],
        gateway: vec!["192.0.2.1".into()],
        dns: vec!["192.0.2.53".into(), "198.51.100.53".into()],
        link: Some((2_500_000_000, 100_000_000)),
        totals: main.then_some((5 << 30, 1536)),
        bars: None,
    }
}

#[test]
fn it_says_what_there_is_to_know() {
    let reading = Reading {
        adapters: vec![adapter("Spare", false), adapter("Cable", true)],
        ..Reading::default()
    };
    let mut history = History::default();
    history.push(1.0, [3.0 * 1024.0 * 1024.0 * 1024.0, 1000.0]);
    let sheet = sheet(&reading, &history, 14.0, RateUnits::Bytes);
    assert_eq!(said(&sheet, "net scale"), "Scale to 5 GiB/s");
    assert_eq!(said(&sheet, "down"), "3.00 GiB/s");
    assert_eq!(said(&sheet, "up"), "0.98 KiB/s");
    let rows = (0..8).map(|row| said(&sheet, &format!("main {row} value")));
    assert_eq!(
        rows.collect::<Vec<_>>(),
        [
            "Ethernet",
            "192.0.2.10",
            "192.0.2.1",
            "192.0.2.53",
            "198.51.100.53",
            "2.5 Gbps / 100 Mbps",
            "5.00 GiB",
            "1.50 KiB",
        ]
    );
    assert!(sheet.find("main 8 value").is_none());
    assert_eq!(said(&sheet, "other 0 label"), "Spare");
    assert_eq!(said(&sheet, "other 0 value"), "192.0.2.10");
    let gone = self::sheet(
        &Reading::default(),
        &History::default(),
        14.0,
        RateUnits::Bits,
    );
    assert_eq!(said(&gone, "nothing"), "Not connected");
    assert_eq!(said(&gone, "down"), "0 b/s");
    assert_eq!(said(&gone, "net scale"), "Scale to 10 Mb/s");
    assert!(gone.height < sheet.height);
}
