//! Magnetic compass of the ships.

use crate::geo::wrap_tau;
use crate::particulars::ShipModel;

/// Error of the compass caused by the steel of the ship, positive to the east.
///
/// `heading` is counted from magnetic north.
pub fn deviation(model: ShipModel, heading: f64) -> f64 {
    // Constant, semicircular and quadrantal coefficients of a corrected
    // compass, in degrees.
    let [a, b, c, d] = match model {
        ShipModel::Container => [0.2, -1.8, 1.1, 0.6],
        ShipModel::Bulk => [-0.3, 1.4, -1.6, 0.5],
        ShipModel::Ferry => [0.1, -0.9, -0.7, 0.8],
        ShipModel::Coaster => [-0.2, 1.1, 0.9, 0.4],
        ShipModel::Vlcc => [0.4, -2.0, 1.3, 0.7],
        ShipModel::Gas => [-0.1, 1.6, 1.2, 0.6],
        ShipModel::Cruise => [0.2, -1.2, -0.8, 0.9],
        ShipModel::CarCarrier => [0.3, 1.5, -1.1, 0.8],
        ShipModel::Tug => [-0.4, -0.8, 0.9, 0.3],
        ShipModel::Supply => [0.1, 1.0, -0.6, 0.4],
    };
    let (sin, cos) = heading.sin_cos();
    (a + b * sin + c * cos + d * (2.0 * heading).sin()).to_radians()
}

/// Reading of the magnetic compass.
pub fn reading(model: ShipModel, true_heading: f64, variation: f64) -> f64 {
    let magnetic = true_heading - variation;
    wrap_tau(magnetic - deviation(model, magnetic))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::wrap_pi;

    #[test]
    fn an_east_variation_lowers_the_reading() {
        let error = |variation: f64| {
            wrap_pi(reading(ShipModel::Ferry, 0.0, variation.to_radians())).to_degrees()
        };
        assert!((error(0.0) - 0.6).abs() < 0.01);
        assert!((-5.0..-4.0).contains(&error(5.0)));
    }

    #[test]
    fn deviations_stay_small() {
        for model in ShipModel::ALL {
            for degrees in 0..360 {
                let error = deviation(model, f64::from(degrees).to_radians());
                assert!(error.to_degrees().abs() < 4.0);
            }
        }
    }
}
