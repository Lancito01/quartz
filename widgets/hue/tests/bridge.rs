//! Which addresses may be asked, and what of a dragged slider is sent.

use crate::widgets::hue::code::{bridge::*, sheet::Change};

#[test]
fn only_asks_what_is_at_home() {
    for address in ["192.168.1.4", "10.0.0.2", "127.0.0.1:8080", "hue.local"] {
        assert!(base(address).is_ok(), "{address}");
    }
    for address in ["8.8.8.8", "example.com", "192.168.1.4/x", ""] {
        assert!(base(address).is_err(), "{address}");
    }
}

#[test]
fn a_dragged_slider_sends_only_where_it_is() {
    let mut changes = Vec::new();
    merge(&mut changes, None, Change::Bright(10.0));
    merge(&mut changes, None, Change::On(false));
    merge(&mut changes, None, Change::Bright(20.0));
    assert_eq!(changes, [(None, Change::On(false)), (None, Change::Bright(20.0))]);
}
