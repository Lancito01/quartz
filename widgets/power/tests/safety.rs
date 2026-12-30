use super::super::code::{make, state::Action};
use quartz_widget::{Host, Input, Item, News, Outside, Widget, net::Net};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Line {
    pretends: bool,
    log: Mutex<Vec<String>>,
}

impl Outside for Line {
    fn post(&self, _: News) {}
    fn log(&self, text: &str) {
        self.log.lock().unwrap().push(text.into());
    }
    fn kept(&self) -> Option<String> {
        None
    }
    fn keep(&self, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
    fn net(&self) -> Arc<dyn Net> {
        unreachable!("it has no use for one")
    }
    fn pretend(&self, what: &str) -> bool {
        if self.pretends {
            self.log(what);
        }
        self.pretends
    }
}

/// Confirmed or not, a copy that isn't the owner's own only says what it would have done.
#[test]
fn a_copy_that_is_not_real_never_reaches_windows() {
    for pretends in [false, true] {
        for action in Action::ALL.into_iter().filter(|action| *action != Action::Quit) {
            let line = Arc::new(Line { pretends, ..Line::default() });
            let host = Host::new(Item::default(), false, line.clone());
            let mut button = make(host);
            button.options(&quartz_widget::json::json!({ "delay": 0 }));
            let does = action.name();
            button.input(Input::Act { does, middle: false });
            std::thread::sleep(std::time::Duration::from_millis(550));
            button.input(Input::Act { does, middle: false });
            let said = line.log.lock().unwrap().join("\n");
            let want = if pretends {
                format!("power {does}")
            } else {
                format!("power: {does} was left out, as this may be a test")
            };
            assert_eq!(said, want);
        }
    }
    // Nor would the way to Windows itself, from a test.
    assert!(quartz_widget::private::power::may().is_none());
}
