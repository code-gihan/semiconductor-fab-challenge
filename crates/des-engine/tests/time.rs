use std::time::Duration;

use des_engine::SimTime;

#[test]
fn numbers_convert_as_seconds() {
    assert_eq!(SimTime::from(5).as_milliseconds(), 5_000);
    assert_eq!(SimTime::from(5_i64).as_milliseconds(), 5_000);
    assert_eq!(SimTime::from(2.5).as_milliseconds(), 2_500);
    assert_eq!(SimTime::from(2.5_f32).as_milliseconds(), 2_500);
    // Rounded to the nearest millisecond, not truncated: 1.005 * 1000 is 1004.999...
    assert_eq!(SimTime::from(1.005).as_milliseconds(), 1_005);
    assert_eq!(f64::from(SimTime::from_milliseconds(1_500)), 1.5);
}

#[test]
fn factories_and_conversions_agree() {
    let t = SimTime::from_days(1) + SimTime::from_hours(2) + SimTime::from_minutes(30);
    assert_eq!(t.to_day(), 1);
    assert_eq!(t.to_hours(), 26);
    assert_eq!(t.to_minutes(), 1_590);
    assert_eq!(t.to_second(), 95_400.0);
    assert_eq!(t.total_seconds(), 95_400.0);
    assert_eq!(t.total_minutes(), 1_590.0);
    assert_eq!(t.total_hours(), 26.5);
    assert_eq!(t.total_days(), 95_400.0 / 86_400.0);
    assert_eq!(SimTime::WEEK, SimTime::from_seconds(604_800));
}

#[test]
fn arithmetic() {
    let a = SimTime::from_seconds(10);
    let b = SimTime::from_seconds(4);
    assert_eq!(a + b, SimTime::from_seconds(14));
    assert_eq!(a - b, SimTime::from_seconds(6));
    assert_eq!(-a, SimTime::from_seconds(-10));
    assert_eq!((b - a).abs(), SimTime::from_seconds(6));
    assert_eq!(a % b, SimTime::from_seconds(2));
    assert_eq!(a * 1.5, SimTime::from_seconds(15));
    assert_eq!(1.5 * a, SimTime::from_seconds(15));
    assert_eq!(a / 4.0, SimTime::from_milliseconds(2_500));
    assert_eq!(a / b, 2.5);
    assert_eq!(a.max(b), a);
    assert_eq!(SimTime::min(a, b), b);

    let mut t = SimTime::ZERO;
    t += a;
    t -= b;
    t.add_seconds(0.25);
    t.add_minutes(1.0);
    assert_eq!(t, SimTime::from_milliseconds(66_250));
}

#[test]
fn displays_seconds() {
    assert_eq!(SimTime::from_seconds(5).to_string(), "5");
    assert_eq!(SimTime::from_milliseconds(2_500).to_string(), "2.5");
    assert_eq!(format!("{:.3}", SimTime::from_seconds(1)), "1.000");
    assert_eq!(format!("{:<4}|", SimTime::from_seconds(7)), "7   |");
}

#[test]
fn converts_to_and_from_duration() {
    assert_eq!(SimTime::from(Duration::from_millis(1_234)).as_milliseconds(), 1_234);
    assert_eq!(
        Duration::try_from(SimTime::from_seconds(3)),
        Ok(Duration::from_secs(3))
    );
    assert!(Duration::try_from(SimTime::from_seconds(-3)).is_err());
}
