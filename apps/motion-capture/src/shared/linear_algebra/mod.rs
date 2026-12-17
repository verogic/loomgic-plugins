//! Small dense matrices: the eigenvectors of a symmetric matrix and the solution of a linear
//! system, for the few unknowns of a camera or a point.

mod solve_linear_algorithm;
mod symmetric_eigen_algorithm;

pub use solve_linear_algorithm::{solve_dense, solve_linear};
pub use symmetric_eigen_algorithm::symmetric_eigen;
