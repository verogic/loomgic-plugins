//! The `capture` action: the params read, the video read and the files written.

mod capture_options_contract;
mod capture_use_case;
mod read_capture_options_mapper;
mod run_method_use_case;

pub use run_method_use_case::run_method;
