/// The solution `x` of `a Â· x = b`, by Gaussian elimination with partial pivoting.
///
/// # Parameters
///
/// - `a`: an `N`Ã—`N` matrix.
/// - `b`: the right-hand side.
///
/// # Returns
///
/// `x`, or `None` when `a` is singular (or nearly so).
pub fn solve_linear<const N: usize>(a: [[f64; N]; N], b: [f64; N]) -> Option<[f64; N]> {
    let x = solve_dense(a.iter().map(|row| row.to_vec()).collect(), b.to_vec())?;
    Some(std::array::from_fn(|i| x[i]))
}

/// The solution `x` of `a · x = b` for a square matrix of any size, by Gaussian elimination
/// with partial pivoting.
///
/// # Parameters
///
/// - `a`: the rows of an `n`×`n` matrix.
/// - `b`: the right-hand side, `n` long.
///
/// # Returns
///
/// `x`, or `None` when `a` is singular (or nearly so) or the sizes do not fit.
// Matrix work reads best with row and column numbers.
#[allow(clippy::needless_range_loop)]
pub fn solve_dense(a: Vec<Vec<f64>>, b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n || a.iter().any(|row| row.len() != n) {
        return None;
    }
    let mut a = a;
    let mut b = b;
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-14 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let factor = a[row][col] / a[col][col];
            for k in col..n {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let rest: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - rest) / a[row][row];
    }
    Some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_is_solved_and_a_singular_one_is_refused() {
        let x = solve_linear([[0.0, 2.0], [3.0, 1.0]], [4.0, 5.0]).unwrap();
        assert!((x[0] - 1.0).abs() < 1e-12 && (x[1] - 2.0).abs() < 1e-12);
        assert!(solve_linear([[1.0, 2.0], [2.0, 4.0]], [1.0, 2.0]).is_none());
    }
}
