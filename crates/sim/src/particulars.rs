//! The ships that can be commanded, as on their pilot cards.
//!
//! Figures are typical of each type of ship, not of a ship that exists.

use crate::geo::KNOT;
use crate::target::VesselKind;

/// Share of the flow over a rudder that comes from the propeller.
const PROPELLER_WASH: f64 = 0.3;

/// Ships that can be commanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShipModel {
    Container,
    Bulk,
    Ferry,
    /// Small general cargo ship.
    Coaster,
    /// Very large crude carrier.
    Vlcc,
    /// Liquefied natural gas carrier.
    Gas,
    Cruise,
    CarCarrier,
    Tug,
    /// Offshore supply vessel.
    Supply,
}

/// Propellers that turn around a vertical axis, instead of rudders.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Azimuth {
    /// Share of the steering that comes from the propellers.
    pub wash: f64,
    /// Sideways speed at rest with full power across.
    pub side_speed: f64,
}

/// Particulars of a ship, as on her pilot card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particulars {
    pub length: f64,
    pub beam: f64,
    pub draught: f64,
    /// Height of the radar antenna above the water.
    pub antenna_height: f64,
    /// Speed at full ahead in calm water.
    pub full_speed: f64,
    pub full_rpm: f64,
    /// Steady turning diameter with hard-over rudder, in ship lengths.
    pub turning_diameter: f64,
    /// Speed kept in that steady turn, as a fraction of the approach speed.
    pub turning_speed_ratio: f64,
    /// Distance run while drag alone divides the speed by e, in ship lengths.
    pub coasting: f64,
    /// Yaw response to small rudder angles.
    pub yaw_gain: f64,
    /// Yaw inertia; larger values answer the helm later.
    pub yaw_inertia: f64,
    /// Seconds from stop to full ahead revolutions.
    pub engine_time: f64,
    /// Speed of the rudder or of the drives, in radians per second.
    pub rudder_rate: f64,
    /// Rate of turn at rest with full bow thruster, or zero without one.
    pub thruster_rate: f64,
    /// Leeway at rest per unit of beam wind.
    pub leeway: f64,
    /// Number of propellers.
    pub screws: u8,
    /// Azimuth drives, which replace the rudder.
    pub azimuth: Option<Azimuth>,
}

impl Particulars {
    /// Share of the flow that steers the ship which comes from the propellers.
    pub(crate) fn wash(&self) -> f64 {
        self.azimuth.map_or(PROPELLER_WASH, |drives| drives.wash)
    }

    /// Rate of turn in the steady circle at full speed.
    pub fn full_turn_rate(&self) -> f64 {
        2.0 * self.turning_speed_ratio * self.full_speed / (self.turning_diameter * self.length)
    }
}

impl ShipModel {
    pub const ALL: [Self; 10] = [
        Self::Container,
        Self::Bulk,
        Self::Ferry,
        Self::Coaster,
        Self::Vlcc,
        Self::Gas,
        Self::Cruise,
        Self::CarCarrier,
        Self::Tug,
        Self::Supply,
    ];

    /// Type of vessel seen by the others.
    pub fn kind(self) -> VesselKind {
        match self {
            Self::Container => VesselKind::Container,
            Self::Bulk => VesselKind::Bulk,
            Self::Ferry => VesselKind::Ferry,
            Self::Coaster => VesselKind::Coaster,
            Self::Vlcc => VesselKind::Vlcc,
            Self::Gas => VesselKind::Gas,
            Self::Cruise => VesselKind::Cruise,
            Self::CarCarrier => VesselKind::CarCarrier,
            Self::Tug => VesselKind::Tug,
            Self::Supply => VesselKind::Supply,
        }
    }

    pub fn particulars(self) -> Particulars {
        match self {
            Self::Container => Particulars {
                length: 300.0,
                beam: 40.0,
                draught: 13.0,
                antenna_height: 50.0,
                full_speed: 22.0 * KNOT,
                full_rpm: 100.0,
                turning_diameter: 3.6,
                turning_speed_ratio: 0.62,
                coasting: 15.0,
                yaw_gain: 1.4,
                yaw_inertia: 1.6,
                engine_time: 90.0,
                rudder_rate: 2.5f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.045,
                screws: 1,
                azimuth: None,
            },
            Self::Bulk => Particulars {
                length: 225.0,
                beam: 32.0,
                draught: 14.0,
                antenna_height: 38.0,
                full_speed: 14.5 * KNOT,
                full_rpm: 90.0,
                turning_diameter: 2.9,
                turning_speed_ratio: 0.5,
                coasting: 18.0,
                yaw_gain: 1.7,
                yaw_inertia: 2.4,
                engine_time: 75.0,
                rudder_rate: 2.4f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.025,
                screws: 1,
                azimuth: None,
            },
            Self::Ferry => Particulars {
                length: 185.0,
                beam: 28.0,
                draught: 6.5,
                antenna_height: 35.0,
                full_speed: 24.0 * KNOT,
                full_rpm: 140.0,
                turning_diameter: 3.0,
                turning_speed_ratio: 0.62,
                coasting: 11.0,
                yaw_gain: 1.7,
                yaw_inertia: 1.1,
                engine_time: 35.0,
                rudder_rate: 4.0f64.to_radians(),
                thruster_rate: 25f64.to_radians() / 60.0,
                leeway: 0.06,
                screws: 2,
                azimuth: None,
            },
            Self::Coaster => Particulars {
                length: 90.0,
                beam: 14.0,
                draught: 5.5,
                antenna_height: 20.0,
                full_speed: 12.0 * KNOT,
                full_rpm: 180.0,
                turning_diameter: 2.6,
                turning_speed_ratio: 0.5,
                coasting: 10.0,
                yaw_gain: 1.8,
                yaw_inertia: 1.3,
                engine_time: 25.0,
                rudder_rate: 3.5f64.to_radians(),
                thruster_rate: 20f64.to_radians() / 60.0,
                leeway: 0.035,
                screws: 1,
                azimuth: None,
            },
            Self::Vlcc => Particulars {
                length: 333.0,
                beam: 60.0,
                draught: 21.0,
                antenna_height: 48.0,
                full_speed: 15.5 * KNOT,
                full_rpm: 75.0,
                turning_diameter: 2.9,
                turning_speed_ratio: 0.42,
                coasting: 20.0,
                yaw_gain: 1.7,
                yaw_inertia: 3.2,
                engine_time: 110.0,
                rudder_rate: 2.3f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.015,
                screws: 1,
                azimuth: None,
            },
            Self::Gas => Particulars {
                length: 295.0,
                beam: 46.0,
                draught: 12.0,
                antenna_height: 48.0,
                full_speed: 19.5 * KNOT,
                full_rpm: 85.0,
                turning_diameter: 3.0,
                turning_speed_ratio: 0.5,
                coasting: 16.0,
                yaw_gain: 1.6,
                yaw_inertia: 1.9,
                engine_time: 70.0,
                rudder_rate: 2.4f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.055,
                screws: 2,
                azimuth: None,
            },
            Self::Cruise => Particulars {
                length: 330.0,
                beam: 40.0,
                draught: 8.7,
                antenna_height: 58.0,
                full_speed: 22.0 * KNOT,
                full_rpm: 130.0,
                turning_diameter: 2.6,
                turning_speed_ratio: 0.5,
                coasting: 13.0,
                yaw_gain: 1.8,
                yaw_inertia: 1.2,
                engine_time: 45.0,
                rudder_rate: 5.0f64.to_radians(),
                thruster_rate: 18f64.to_radians() / 60.0,
                leeway: 0.075,
                screws: 2,
                azimuth: Some(Azimuth {
                    wash: 0.5,
                    side_speed: 0.4,
                }),
            },
            Self::CarCarrier => Particulars {
                length: 200.0,
                beam: 32.0,
                draught: 9.5,
                antenna_height: 42.0,
                full_speed: 19.5 * KNOT,
                full_rpm: 100.0,
                turning_diameter: 3.0,
                turning_speed_ratio: 0.55,
                coasting: 14.0,
                yaw_gain: 1.6,
                yaw_inertia: 1.4,
                engine_time: 60.0,
                rudder_rate: 2.8f64.to_radians(),
                thruster_rate: 12f64.to_radians() / 60.0,
                leeway: 0.085,
                screws: 1,
                azimuth: None,
            },
            Self::Tug => Particulars {
                length: 32.0,
                beam: 12.0,
                draught: 5.0,
                antenna_height: 15.0,
                full_speed: 13.0 * KNOT,
                full_rpm: 220.0,
                turning_diameter: 1.5,
                turning_speed_ratio: 0.45,
                coasting: 8.0,
                yaw_gain: 2.0,
                yaw_inertia: 0.9,
                engine_time: 10.0,
                rudder_rate: 12.0f64.to_radians(),
                thruster_rate: 0.0,
                leeway: 0.05,
                screws: 2,
                azimuth: Some(Azimuth {
                    wash: 0.8,
                    side_speed: 1.5,
                }),
            },
            Self::Supply => Particulars {
                length: 85.0,
                beam: 18.0,
                draught: 6.0,
                antenna_height: 24.0,
                full_speed: 14.0 * KNOT,
                full_rpm: 180.0,
                turning_diameter: 1.9,
                turning_speed_ratio: 0.5,
                coasting: 9.0,
                yaw_gain: 2.0,
                yaw_inertia: 1.1,
                engine_time: 15.0,
                rudder_rate: 8.0f64.to_radians(),
                thruster_rate: 90f64.to_radians() / 60.0,
                leeway: 0.05,
                screws: 2,
                azimuth: Some(Azimuth {
                    wash: 0.6,
                    side_speed: 1.0,
                }),
            },
        }
    }
}
