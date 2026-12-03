//! The Stage 0 statistics: mean, variance and correlation.
//!
//! The PoC computes a column mean and a two-column correlation, and it must be
//! able to do so **incrementally**, because the processing state has to survive
//! a Capability swap (`docs/13-poc.md`, `docs/07-execution-model.md`). Both
//! accumulators are online (Welford's algorithm), so they consume values in
//! order and hold a fixed amount of state.

use crate::verification::Tolerance;

/// An online accumulator for one variable: count, mean and variance.
///
/// The variance is the **population variance** (the sum of squared deviations
/// divided by the count), because the PoC analyses a complete dataset rather
/// than a sample. An empty accumulator reports mean and variance `0.0`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moments {
    count: u64,
    mean: f64,
    m2: f64,
}

impl Moments {
    /// Creates an empty accumulator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            count: 0,
            mean: 0.0,
            m2: 0.0,
        }
    }

    /// Adds one observation.
    pub fn push(&mut self, x: f64) {
        self.count += 1;
        let delta = x - self.mean;
        self.mean += delta / self.count as f64;
        self.m2 += delta * (x - self.mean);
    }

    /// The number of observations.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// The mean of the observations, or `0.0` when empty.
    #[must_use]
    pub const fn mean(&self) -> f64 {
        self.mean
    }

    /// The population variance, or `0.0` when empty.
    #[must_use]
    pub fn variance(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.m2 / self.count as f64
        }
    }
}

/// An online accumulator for two variables: their means, variances and
/// covariance.
///
/// It is the state behind the correlation result. The correlation is Pearson's,
/// computed from the co-moment so the running means never have to be stored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Covariance {
    count: u64,
    mean_x: f64,
    mean_y: f64,
    m2_x: f64,
    m2_y: f64,
    co_moment: f64,
}

impl Covariance {
    /// Creates an empty accumulator.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            count: 0,
            mean_x: 0.0,
            mean_y: 0.0,
            m2_x: 0.0,
            m2_y: 0.0,
            co_moment: 0.0,
        }
    }

    /// Adds one paired observation.
    pub fn push(&mut self, x: f64, y: f64) {
        self.count += 1;
        let n = self.count as f64;
        let delta_x = x - self.mean_x;
        self.mean_x += delta_x / n;
        let delta_y = y - self.mean_y;
        self.mean_y += delta_y / n;
        self.m2_x += delta_x * (x - self.mean_x);
        self.m2_y += delta_y * (y - self.mean_y);
        self.co_moment += delta_x * (y - self.mean_y);
    }

    /// The number of paired observations.
    #[must_use]
    pub const fn count(&self) -> u64 {
        self.count
    }

    /// The mean of the first variable, or `0.0` when empty.
    #[must_use]
    pub const fn mean_x(&self) -> f64 {
        self.mean_x
    }

    /// The mean of the second variable, or `0.0` when empty.
    #[must_use]
    pub const fn mean_y(&self) -> f64 {
        self.mean_y
    }

    /// The population variance of the first variable, or `0.0` when empty.
    #[must_use]
    pub fn variance_x(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.m2_x / self.count as f64
        }
    }

    /// The population variance of the second variable, or `0.0` when empty.
    #[must_use]
    pub fn variance_y(&self) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.m2_y / self.count as f64
        }
    }

    /// Pearson's correlation, or `0.0` when either variable has no spread.
    #[must_use]
    pub fn correlation(&self) -> f64 {
        let denominator = (self.m2_x * self.m2_y).sqrt();
        if denominator == 0.0 {
            0.0
        } else {
            self.co_moment / denominator
        }
    }

    /// Whether every accumulator is finite (no NaN and no infinity).
    ///
    /// This is the structural half of the state-integrity rule: an accumulator
    /// that reached a non-finite value has lost the state it was carrying
    /// (RFC 0002, `docs/13-poc.md`).
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.mean_x.is_finite()
            && self.mean_y.is_finite()
            && self.m2_x.is_finite()
            && self.m2_y.is_finite()
            && self.co_moment.is_finite()
    }

    /// Whether `self` and `other` carry the same accumulator state within
    /// `tolerance`.
    ///
    /// The count is compared exactly. The floating-point accumulators are
    /// compared within `tolerance` because the state is a floating-point
    /// accumulation state, whose exact bits may differ when it is re-derived
    /// rather than copied (RFC 0002, `docs/13-poc.md`).
    #[must_use]
    pub fn equivalent_to(&self, other: &Self, tolerance: Tolerance) -> bool {
        self.count == other.count
            && tolerance.equivalent(self.mean_x, other.mean_x)
            && tolerance.equivalent(self.mean_y, other.mean_y)
            && tolerance.equivalent(self.m2_x, other.m2_x)
            && tolerance.equivalent(self.m2_y, other.m2_y)
            && tolerance.equivalent(self.co_moment, other.co_moment)
    }
}

#[cfg(test)]
mod tests {
    use super::{Covariance, Moments};
    use crate::verification::Tolerance;

    /// Absolute tolerance for the statistics tests.
    const EPS: f64 = 1e-12;

    fn moments(values: &[f64]) -> Moments {
        let mut accumulator = Moments::new();
        for &value in values {
            accumulator.push(value);
        }
        accumulator
    }

    fn covariance(pairs: &[(f64, f64)]) -> Covariance {
        let mut accumulator = Covariance::new();
        for &(x, y) in pairs {
            accumulator.push(x, y);
        }
        accumulator
    }

    #[test]
    fn an_empty_accumulator_is_zero() {
        let accumulator = Moments::new();
        assert_eq!(accumulator.count(), 0);
        assert_eq!(accumulator.mean(), 0.0);
        assert_eq!(accumulator.variance(), 0.0);
    }

    #[test]
    fn moments_match_the_closed_form() {
        let accumulator = moments(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]);
        assert_eq!(accumulator.count(), 8);
        assert!((accumulator.mean() - 5.0).abs() < EPS);
        assert!((accumulator.variance() - 4.0).abs() < EPS);
    }

    #[test]
    fn moments_are_order_stable_for_these_values() {
        let forward = moments(&[1.0, 2.0, 3.0, 4.0]);
        let backward = moments(&[4.0, 3.0, 2.0, 1.0]);
        assert!((forward.mean() - backward.mean()).abs() < EPS);
        assert!((forward.variance() - backward.variance()).abs() < EPS);
    }

    #[test]
    fn covariance_reports_means_and_variances() {
        let accumulator = covariance(&[(1.0, 2.0), (2.0, 4.0), (3.0, 6.0)]);
        assert_eq!(accumulator.count(), 3);
        assert!((accumulator.mean_x() - 2.0).abs() < EPS);
        assert!((accumulator.mean_y() - 4.0).abs() < EPS);
        assert!((accumulator.variance_x() - 2.0 / 3.0).abs() < EPS);
    }

    #[test]
    fn correlation_is_one_for_a_perfect_positive_line() {
        let accumulator = covariance(&[(1.0, 3.0), (2.0, 5.0), (3.0, 7.0)]);
        assert!((accumulator.correlation() - 1.0).abs() < EPS);
    }

    #[test]
    fn correlation_is_minus_one_for_a_perfect_negative_line() {
        let accumulator = covariance(&[(1.0, 7.0), (2.0, 5.0), (3.0, 3.0)]);
        assert!((accumulator.correlation() + 1.0).abs() < EPS);
    }

    #[test]
    fn correlation_is_zero_when_a_variable_has_no_spread() {
        let accumulator = covariance(&[(1.0, 2.0), (1.0, 4.0), (1.0, 6.0)]);
        assert_eq!(accumulator.correlation(), 0.0);
    }

    /// A different implementation of the same accumulator: the batch
    /// (closed-form) estimator, which reads every observation twice instead of
    /// streaming them. It carries the same conceptual state — count, means,
    /// variances and covariance — but reaches it by a different floating-point
    /// path.
    fn batch_covariance(pairs: &[(f64, f64)]) -> Covariance {
        let n = pairs.len() as f64;
        let sum_x: f64 = pairs.iter().map(|&(x, _)| x).sum();
        let sum_y: f64 = pairs.iter().map(|&(_, y)| y).sum();
        let sum_xx: f64 = pairs.iter().map(|&(x, _)| x * x).sum();
        let sum_yy: f64 = pairs.iter().map(|&(_, y)| y * y).sum();
        let sum_xy: f64 = pairs.iter().map(|&(x, y)| x * y).sum();
        let mean_x = sum_x / n;
        let mean_y = sum_y / n;
        Covariance {
            count: pairs.len() as u64,
            mean_x,
            mean_y,
            m2_x: sum_xx - n * mean_x * mean_x,
            m2_y: sum_yy - n * mean_y * mean_y,
            co_moment: sum_xy - n * mean_x * mean_y,
        }
    }

    #[test]
    fn a_batch_implementation_is_bitwise_different_but_equivalent() {
        let pairs = [
            (0.1, 0.2),
            (0.3, 0.4),
            (0.5, 0.6),
            (0.7, 0.8),
            (0.9, 1.0),
            (1.1, 1.2),
        ];
        let online = covariance(&pairs);
        let batch = batch_covariance(&pairs);

        // The count is exact; the accumulators differ in their exact bits...
        assert_eq!(online.count(), batch.count());
        assert_ne!(
            online, batch,
            "a different implementation must change the exact bits"
        );

        // ...but the two states carry the same meaning within tolerance.
        assert!(online.equivalent_to(&batch, Tolerance::POC));
        assert!(batch.equivalent_to(&online, Tolerance::POC));
    }
}
