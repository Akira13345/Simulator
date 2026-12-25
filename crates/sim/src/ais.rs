//! What ships say about themselves through the automatic identification
//! system.

/// Names given to ships that exist only in the simulator.
const NAMES: [&str; 12] = [
    "MISTRAL TRADER",
    "GREY HERON",
    "ARMORIC STAR",
    "SOLENT PRIDE",
    "BLUE CORMORANT",
    "CAPE LINDEN",
    "NORTHERN ALDER",
    "ESTELLE B",
    "TWIN HARBOURS",
    "OCEAN THISTLE",
    "MARIE GALANTE",
    "SILVER PLOVER",
];
const PORTS: [&str; 6] = [
    "LE HAVRE",
    "ROTTERDAM",
    "ANTWERPEN",
    "ALGECIRAS",
    "SOUTHAMPTON",
    "HAMBURG",
];

/// Navigational status set by the officer of the watch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStatus {
    UnderWay,
    AtAnchor,
    NotUnderCommand,
    RestrictedManoeuvrability,
    ConstrainedByDraught,
    Moored,
    Aground,
    Fishing,
    UnderSail,
}

/// Data typed in when the transponder was installed or for the voyage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Nine-digit radio identity.
    pub mmsi: u32,
    /// Hull number, seven digits with a check digit at the end.
    pub imo: u32,
    pub call_sign: String,
    pub name: String,
    pub destination: String,
    pub status: NavStatus,
}

impl Identity {
    /// Identity of an imaginary ship; each number gives another one. The
    /// country code and the call signs belong to no country.
    pub fn imaginary(number: u32) -> Self {
        let pick = |list: &[&str]| list[number as usize % list.len()].to_owned();
        let letter = |shift: u32| char::from(b'A' + ((number * 7 + shift) % 26) as u8);
        Self {
            mmsi: 200_000_000 + number * 1_013 % 1_000_000,
            imo: with_check_digit(200_000 + number * 37 % 100_000),
            call_sign: format!("Q{}{}{}", letter(3), letter(11), number % 10),
            name: pick(&NAMES),
            destination: pick(&PORTS),
            status: NavStatus::UnderWay,
        }
    }
}

/// The last digit is that of the sum of the others, weighted from 7 to 2.
fn with_check_digit(six_digits: u32) -> u32 {
    let sum: u32 = (0..6)
        .map(|place| six_digits / 10u32.pow(place) % 10 * (place + 2))
        .sum();
    six_digits * 10 + sum % 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imo_numbers_have_the_right_check_digit() {
        // Worked example of the numbering scheme.
        assert_eq!(with_check_digit(907_472), 9_074_729);
    }

    #[test]
    fn imaginary_ships_are_all_different() {
        let mut mmsi: Vec<u32> = (1..200).map(|n| Identity::imaginary(n).mmsi).collect();
        mmsi.sort_unstable();
        mmsi.dedup();
        assert_eq!(mmsi.len(), 199);
        assert!(mmsi.iter().all(|m| (200_000_000..201_000_000).contains(m)));
    }
}
