/// A least-squares problem over many unknowns in which only unknowns close to each other in the
/// order meet in a term, as the places of a joint in a video do. The work grows with the count
/// of the unknowns, not with its cube.
#[derive(Debug, Clone)]
pub struct BandedSquares {
    /// How far apart two unknowns of one term can be.
    band: usize,
    /// The lower half of the normal matrix, row by row, only inside the band.
    lower: Vec<f64>,
    right: Vec<f64>,
}

impl BandedSquares {
    /// A problem with `count` unknowns and no terms yet, whose terms join unknowns at most
    /// `band` apart.
    pub fn new(count: usize, band: usize) -> BandedSquares {
        BandedSquares {
            band,
            lower: vec![0.0; count * (band + 1)],
            right: vec![0.0; count],
        }
    }

    /// Adds the term `weight * (sum of factor * unknown - value)²`.
    ///
    /// # Parameters
    ///
    /// - `row`: the unknowns of the term (each named once), as their place in the order and
    ///   their factor.
    /// - `value`: what the sum should be.
    /// - `weight`: how much the term counts.
    ///
    /// # Panics
    ///
    /// When two unknowns of `row` are more than the band apart.
    pub fn add(&mut self, row: &[(usize, f64)], value: f64, weight: f64) {
        for &(i, a) in row {
            self.right[i] += weight * a * value;
            for &(j, b) in row {
                if j <= i {
                    assert!(i - j <= self.band, "unknowns {j} and {i} are too far apart");
                    self.lower[i * (self.band + 1) + i - j] += weight * a * b;
                }
            }
        }
    }

    /// The unknowns for which the sum of the terms is least (a Cholesky factorisation inside the
    /// band). An unknown that no term decides is close to 0.
    pub fn solve(self) -> Vec<f64> {
        let BandedSquares {
            band,
            mut lower,
            right: mut found,
        } = self;
        let at = |i: usize, j: usize| i * (band + 1) + i - j;
        for i in 0..found.len() {
            let first = i.saturating_sub(band);
            for j in first..=i {
                let done: f64 = (first..j)
                    .filter(|&m| j - m <= band)
                    .map(|m| lower[at(i, m)] * lower[at(j, m)])
                    .sum();
                let rest = lower[at(i, j)] - done;
                lower[at(i, j)] = if i == j {
                    rest.max(1e-12).sqrt()
                } else {
                    rest / lower[at(j, j)]
                };
            }
            for j in first..i {
                found[i] -= lower[at(i, j)] * found[j];
            }
            found[i] /= lower[at(i, i)];
        }
        for i in (0..found.len()).rev() {
            found[i] /= lower[at(i, i)];
            for j in i.saturating_sub(band)..i {
                found[j] -= lower[at(i, j)] * found[i];
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_of_steps_is_solved_exactly() {
        let mut chain = BandedSquares::new(50, 2);
        chain.add(&[(0, 1.0)], 3.0, 1.0);
        for i in 1..50 {
            chain.add(&[(i, 1.0), (i - 1, -1.0)], 0.5, 2.0);
        }
        for (i, v) in chain.solve().into_iter().enumerate() {
            assert!((v - 3.0 - 0.5 * i as f64).abs() < 1e-8, "{i}: {v}");
        }
    }

    #[test]
    fn terms_that_disagree_meet_by_their_weights() {
        let mut both = BandedSquares::new(1, 0);
        both.add(&[(0, 1.0)], 0.0, 1.0);
        both.add(&[(0, 1.0)], 4.0, 3.0);
        assert!((both.solve()[0] - 3.0).abs() < 1e-12);
    }

    #[test]
    #[should_panic(expected = "too far apart")]
    fn a_term_wider_than_the_band_is_refused() {
        BandedSquares::new(5, 1).add(&[(0, 1.0), (3, 1.0)], 0.0, 1.0);
    }
}
