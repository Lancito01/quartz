use super::super::code::zones::*;
use quartz_widget::{
    Host, Item, Nudge, Outside,
    flyout::{Act, Sheet},
    private::tray::{Icon, Owner, Trouble},
};
use std::sync::Arc;

struct Nobody;

impl Outside for Nobody {
    fn post(&self, _: quartz_widget::News) {}
    fn log(&self, _: &str) {}
    fn kept(&self) -> Option<String> {
        None
    }
    fn keep(&self, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn net(&self) -> Arc<dyn quartz_widget::net::Net> {
        unimplemented!()
    }
}

fn host() -> Host {
    Host::new(Item::named("tray").unwrap(), false, Arc::new(Nobody))
}

fn some(tips: &[&str]) -> Vec<Icon<u32>> {
    let icon = |(id, tip): (usize, &&str)| Icon {
        of: Owner::Of(0, id as u32),
        window: 0,
        id: id as u32,
        tip: (*tip).to_owned(),
        program: "app".into(),
        picture: None,
        callback: None,
        version: 0,
        hidden: false,
    };
    tips.iter().enumerate().map(icon).collect()
}

#[test]
fn they_are_known_by_what_does_not_change() {
    let icons = some(&["Battery: 72%", "Mail\n3 new", "", "Mail - 12", "Mail", ""]);
    assert_eq!(keys(&icons), ["battery", "mail", "app", "mail -", "mail 2", "app 2"]);
    assert_eq!((said(&icons[1]), said(&icons[2])), ("Mail\n3 new".into(), "app".into()));
}

fn own(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

#[test]
fn pins_and_the_order_stay_also_of_those_that_are_not_there() {
    let keys = own(&["a", "b", "c", "d"]);
    let (pinned, order) = (own(&["d", "gone", "b"]), own(&["x", "c"]));
    let zones = Zones::of(&keys, &pinned, &order);
    assert_eq!((zones.pinned.clone(), zones.others.clone()), (own(&["d", "b"]), own(&["c", "a"])));
    let to = zones.moved("a", true, 1);
    assert_eq!(to.pinned, ["d", "a", "b"]);
    let [now, ordered] = to.saved(&pinned, &order);
    assert_eq!(now, ["d", "a", "b", "gone"]);
    assert_eq!(ordered, ["d", "a", "b", "c", "x"]);
    // Nothing moved, nothing lost.
    assert_eq!(zones.saved(&pinned, &order)[0], ["d", "b", "gone"]);
    assert_eq!(zones.moved("d", true, 99).pinned, ["b", "d"]);

    assert_eq!(zones.nudged("d", Nudge::On).pinned, ["b", "d"]);
    assert_eq!(zones.nudged("d", Nudge::Back), zones);
    assert_eq!(zones.nudged("c", Nudge::Pin).pinned, ["d", "b", "c"]);
    assert_eq!(zones.nudged("c", Nudge::Unpin), zones);
    assert_eq!(zones.nudged("b", Nudge::Unpin).others, ["b", "c", "a"]);
    assert_eq!(zones.nudged("nobody", Nudge::Pin), zones);
}

fn many(count: usize, pinned: usize) -> (Zones, Vec<(String, String, Option<String>)>) {
    let keys: Vec<_> = (0..count).map(|n| format!("icon{n}")).collect();
    let icons = keys.iter().map(|key| (key.clone(), key.to_uppercase(), Some(key.clone())));
    let zones = Zones { pinned: keys[..pinned].to_vec(), others: keys[pinned..].to_vec() };
    (zones, icons.collect())
}

#[test]
fn every_icon_is_dropped_where_it_shows() {
    const REM: f32 = 14.0;
    let (zones, icons) = many(40, 3);
    let made = |least| sheet(&host(), &Shown { icons: icons.clone(), zones: &zones, least, trouble: None }, REM);
    let first = made([0; 2]);
    let all: Vec<_> = first.parts.iter().filter(|part| part.act.is_some()).collect();
    assert_eq!(all.len(), 40);
    for (at, part) in all.iter().enumerate() {
        let rect = part.rect;
        assert!(rect.x >= 0.0 && rect.end() <= first.width && rect.bottom() <= first.height);
        let apart = all[..at].iter().all(|other| {
            rect.x >= other.rect.end() - 0.01
                || other.rect.x >= rect.end() - 0.01
                || rect.y >= other.rect.bottom() - 0.01
                || other.rect.y >= rect.bottom() - 0.01
        });
        assert!(apart, "{}", part.id);
        // Let go over its own place, nothing changes.
        let middle = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        let Some(Act::Widget(key)) = &part.act else {
            panic!("{part:?}")
        };
        let (pinned, index) = place_at(&first, &zones, key, middle, REM);
        assert_eq!(zones.moved(key, pinned, index), zones, "{key}");
    }
    let to = |x, y| place_at(&first, &zones, "icon20", (x, y), REM);
    assert_eq!(to(-50.0, -50.0), (true, 0));
    assert_eq!(to(900.0, 0.0), (true, 3));
    assert_eq!(to(900.0, 9000.0), (false, 36));

    assert_eq!(made(zones.rows()), first);
    assert!(made([2, 0]).height > first.height);
}

#[test]
fn an_empty_zone_and_trouble_say_so() {
    let (zones, icons) = many(0, 0);
    let made = |trouble| {
        let shown = Shown { icons: icons.clone(), zones: &zones, least: [0; 2], trouble };
        sheet(&host(), &shown, 14.0)
    };
    let says = |sheet: &Sheet, words: &str| sheet.parts.iter().any(|part| part.name.contains(words));
    assert!(says(&made(None), "Drag icons here") && says(&made(None), "Nothing else"));
    assert!(says(&made(Some(Trouble::Taken)), "Another program"));
}
