//! Text shown on instruments.

use sim::geo::{KNOT, LatLon};

/// Three-digit angle in tenths of a degree, never showing `360.0`.
pub fn bearing(radians: f64) -> String {
    let tenths = (radians.to_degrees() * 10.0).round().rem_euclid(3600.0);
    format!("{:05.1}°", tenths / 10.0)
}

pub fn knots(metres_per_second: f64) -> String {
    // Adding zero turns "-0.0" into "0.0".
    let tenths = (metres_per_second / KNOT * 10.0).round() + 0.0;
    format!("{:.1} kn", tenths / 10.0)
}

/// Signed value followed by the side it points to.
pub fn sided(value: f64, unit: &str) -> String {
    let rounded = value.round();
    match rounded {
        r if r > 0.0 => format!("{r:.0}{unit} Td"),
        r if r < 0.0 => format!("{:.0}{unit} Bd", -r),
        _ => format!("0{unit}"),
    }
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn position(p: LatLon) -> String {
    format!("{}  {}", latitude(p.lat), longitude(p.lon))
}

pub fn latitude(degrees: f64) -> String {
    degrees_and_minutes(degrees, 2, if degrees < 0.0 { 'S' } else { 'N' })
}

pub fn longitude(degrees: f64) -> String {
    degrees_and_minutes(degrees, 3, if degrees < 0.0 { 'W' } else { 'E' })
}

fn degrees_and_minutes(value: f64, digits: usize, side: char) -> String {
    let thousandths = (value.abs() * 60_000.0).round() as u64;
    let (degrees, minutes) = (thousandths / 60_000, thousandths % 60_000);
    let minutes = minutes as f64 / 1000.0;
    format!("{degrees:0digits$}°{minutes:06.3}' {side}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearings_never_show_360() {
        assert_eq!(bearing(359.97f64.to_radians()), "000.0°");
        assert_eq!(bearing(7.25f64.to_radians()), "007.3°");
    }

    #[test]
    fn small_negative_speed_has_no_sign() {
        assert_eq!(knots(-0.001), "0.0 kn");
        assert_eq!(knots(-5.0 * KNOT), "-5.0 kn");
    }

    #[test]
    fn sides_and_clock() {
        assert_eq!(sided(-12.4, "°"), "12° Bd");
        assert_eq!(sided(0.3, "°"), "0°");
        assert_eq!(clock(3725.9), "01:02:05");
    }

    #[test]
    fn position_rounds_minutes_up_to_the_next_degree() {
        let p = LatLon {
            lat: 47.999_999_9,
            lon: -8.5,
        };
        assert_eq!(position(p), "48°00.000' N  008°30.000' W");
    }
}
