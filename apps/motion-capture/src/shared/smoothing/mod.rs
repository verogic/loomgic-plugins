//! Smoothing of values sampled over time.

mod one_euro_algorithm;
mod series_algorithm;

pub use one_euro_algorithm::OneEuro;
pub use series_algorithm::{fill_gaps, window};
