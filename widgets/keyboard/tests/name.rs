use super::super::code::name;

#[test]
fn a_layout_is_written_short_or_in_full() {
    assert_eq!(name("pt-BR", false), "PT");
    assert_eq!(name("pt-BR", true), "pt-BR");
    assert_eq!(name("", false), "");
}
