//! Sound signals of ships, from part D and annex III of the collision
//! regulations.

use crate::cpa::Approach;
use crate::geo::NM;
use crate::signals::Condition;
use crate::target::Target;

/// Ships give the signals of rule 35 when they see less far than this.
pub const RESTRICTED_VISIBILITY: f64 = 2.0 * NM;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundSignal {
    /// Long blasts of the whistle, then short ones.
    Blasts { long: usize, short: usize },
    /// Rapid ringing of the bell, then of the gong on the longer ships.
    Bell { gong: bool },
    /// Same, between separate strokes of the bell.
    Aground { gong: bool },
}

impl SoundSignal {
    /// Signal given again and again in restricted visibility (rule 35).
    pub fn in_fog(condition: Condition, length: f64, speed: f64) -> Self {
        let gong = length >= 100.0;
        let (long, short) = match condition {
            Condition::AtAnchor => return Self::Bell { gong },
            Condition::Aground => return Self::Aground { gong },
            Condition::UnderWay if speed.abs() < 0.2 => (2, 0),
            Condition::UnderWay => (1, 0),
            Condition::Towed { .. } => (1, 3),
            Condition::Sailing
            | Condition::Trawling
            | Condition::Fishing
            | Condition::Towing { .. }
            | Condition::NotUnderCommand
            | Condition::RestrictedManoeuvrability
            | Condition::ConstrainedByDraught => (1, 2),
        };
        Self::Blasts { long, short }
    }

    /// Longest time between two signals in restricted visibility.
    pub fn period(self) -> f64 {
        match self {
            Self::Blasts { .. } => 120.0,
            Self::Bell { .. } | Self::Aground { .. } => 60.0,
        }
    }
}

/// Distance at which the whistle of a ship is usually heard (annex III).
pub fn audible_range(length: f64) -> f64 {
    let miles = match length {
        l if l >= 200.0 => 2.0,
        l if l >= 75.0 => 1.5,
        l if l >= 20.0 => 1.0,
        _ => 0.5,
    };
    miles * NM
}

/// Frequency of the whistle, in hertz: longer ships have a deeper one.
pub fn pitch(length: f64) -> f64 {
    match length {
        l if l >= 200.0 => 120.0,
        l if l >= 75.0 => 210.0,
        _ => 400.0,
    }
}

impl Target {
    pub fn fog_signal(&self) -> SoundSignal {
        let length = self.kind.dimensions().0;
        SoundSignal::in_fog(self.condition(), length, self.speed())
    }

    /// Whether she wonders what own ship is doing: they are about to meet and
    /// nobody has moved (rule 34 d).
    pub fn is_in_doubt(&self, approach: Approach) -> bool {
        self.conduct == crate::Conduct::Rules
            && self.condition() == Condition::UnderWay
            && !self.is_avoiding()
            && approach.cpa < 0.5 * NM
            && (0.0..420.0).contains(&approach.tcpa)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_of_rule_35() {
        let blasts = |long, short| SoundSignal::Blasts { long, short };
        let of = |condition, speed| SoundSignal::in_fog(condition, 150.0, speed);
        assert_eq!(of(Condition::UnderWay, 5.0), blasts(1, 0));
        assert_eq!(of(Condition::UnderWay, 0.0), blasts(2, 0));
        assert_eq!(of(Condition::Sailing, 3.0), blasts(1, 2));
        assert_eq!(of(Condition::Towed { long: true }, 3.0), blasts(1, 3));
        let anchored = |length| SoundSignal::in_fog(Condition::AtAnchor, length, 0.0);
        assert_eq!(anchored(99.0), SoundSignal::Bell { gong: false });
        assert_eq!(anchored(100.0), SoundSignal::Bell { gong: true });
        assert_eq!(anchored(100.0).period(), 60.0);
    }

    #[test]
    fn whistles_follow_annex_iii() {
        for (length, tones) in [
            (250.0, 70.0..=200.0),
            (100.0, 130.0..=350.0),
            (30.0, 250.0..=700.0),
        ] {
            assert!(tones.contains(&pitch(length)));
        }
        assert!(audible_range(250.0) > audible_range(30.0));
    }
}
