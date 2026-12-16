/// The One Euro filter (Casiez, Roussel and Vogel, 2012): it smooths hard when a point moves
/// slowly (jitter) and little when it moves fast (lag).
#[derive(Debug, Clone, Copy)]
pub struct OneEuro {
    /// The cut-off frequency at rest, in hertz.
    pub min_cutoff: f64,
    /// How fast the cut-off rises with speed.
    pub beta: f64,
    /// The cut-off for the speed itself, in hertz.
    pub d_cutoff: f64,
}

impl OneEuro {
    /// The values filtered, sampled at `times` (seconds).
    pub fn filter(&self, values: &[f64], times: &[f64]) -> Vec<f64> {
        let mut out = Vec::with_capacity(values.len());
        let (mut previous, mut speed) = (None::<(f64, f64)>, 0.0);
        for (&value, &time) in values.iter().zip(times) {
            let smoothed = match previous {
                None => value,
                Some((last_value, last_time)) => {
                    let dt = (time - last_time).max(1e-3);
                    let raw_speed = (value - last_value) / dt;
                    speed += alpha(self.d_cutoff, dt) * (raw_speed - speed);
                    let cutoff = self.min_cutoff + self.beta * speed.abs();
                    last_value + alpha(cutoff, dt) * (value - last_value)
                }
            };
            previous = Some((smoothed, time));
            out.push(smoothed);
        }
        out
    }
}

fn alpha(cutoff: f64, dt: f64) -> f64 {
    let tau = 1.0 / (2.0 * std::f64::consts::PI * cutoff);
    1.0 / (1.0 + tau / dt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_value_stays_and_a_step_is_followed() {
        let filter = OneEuro { min_cutoff: 1.0, beta: 0.5, d_cutoff: 1.0 };
        let times: Vec<f64> = (0..50).map(|t| t as f64 / 25.0).collect();
        let values: Vec<f64> = (0..50).map(|t| if t < 25 { 0.0 } else { 10.0 }).collect();
        let out = filter.filter(&values, &times);
        assert_eq!(out[10], 0.0);
        assert!(out[49] > 9.0, "{}", out[49]);
    }
}
