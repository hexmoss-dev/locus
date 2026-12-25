use super::*;

#[test]
fn short_model_strips_trademarks_and_collapses_whitespace() {
    assert_eq!(
        short_model("Intel(R) Core(TM) i7-12700K Processor"),
        "Intel Core i7-12700K"
    );
    assert_eq!(
        short_model("  AMD   Ryzen(TM)  7  Processor  "),
        "AMD Ryzen 7"
    );
}

#[test]
fn sidebar_memo_invalidates_when_density_changes() {
    let system = Rc::new(System::default());
    let history = Rc::new(RefCell::new(History::default()));
    let make = |density| SidebarMemo {
        sample_gen: 1,
        active: PageId::Processes,
        range: GraphRange::OneMinute,
        interval_secs: 1,
        systemd_available: true,
        binary_units: false,
        scheme: Scheme::Dark,
        density,
        system: Rc::clone(&system),
        history: Rc::clone(&history),
    };
    assert!(make(Density::Default) == make(Density::Default));
    assert!(make(Density::Default) != make(Density::Compact));
    assert!(make(Density::Default) != make(Density::Comfortable));
}
