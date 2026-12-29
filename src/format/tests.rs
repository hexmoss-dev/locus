use super::*;

#[test]
fn percentages() {
    assert_eq!(percent(12.345, 1), "12.3%");
    assert_eq!(percent(99.6, 0), "100%");
}

#[test]
fn rates_and_amounts() {
    let _guard = lock_binary_for_test();
    // Numbers and their units are joined by a no-break space so they wrap together.
    assert_eq!(rate(1_572_864.0), "1.5\u{a0}MiB/s");
    assert_eq!(
        used_of(5_583_457_485, 17_179_869_184),
        "5.2\u{a0}GiB of 16.0\u{a0}GiB"
    );
    assert_eq!(free_of(0, 1024), "0 bytes free of 1.0\u{a0}KiB");
    assert_eq!(size_in(1_500_000, false), "1.5\u{a0}MB");
    assert_eq!(temperature(44.6), "45 °C");
    assert_eq!(speed(3_840_000_000.0), "3.84 GHz");
    assert_eq!(speed(800_000_000.0), "800 MHz");
    assert_eq!(uptime(11_647), "3:14:07");
    assert_eq!(uptime(90_061), "1 day 1:01:01");
}
