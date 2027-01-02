//! The two statistics the acceptance rules use, written out so they can be
//! tested: a sign test for paired comparisons and Cohen's kappa for rater
//! agreement.

/// Two-sided exact sign test.
///
/// `wins` and `losses` count the pairs where the candidate was better or
/// worse; ties are ignored. Returns the probability of seeing a split at
/// least this lopsided if the two sides were equally likely.
#[must_use]
pub fn sign_test(wins: u32, losses: u32) -> f64 {
    let n = wins + losses;
    if n == 0 {
        return 1.0;
    }
    let k = wins.min(losses);
    // P(X <= k) + P(X >= n - k) for X ~ Binomial(n, 1/2), which by symmetry
    // is 2 * P(X <= k), capped at 1.
    let tail: f64 = (0..=k).map(|i| binomial_pmf(n, i)).sum();
    (2.0 * tail).min(1.0)
}

/// Binomial probability mass at `k` for n fair trials, in log space.
fn binomial_pmf(n: u32, k: u32) -> f64 {
    let log_choose = ln_gamma(f64::from(n) + 1.0)
        - ln_gamma(f64::from(k) + 1.0)
        - ln_gamma(f64::from(n - k) + 1.0);
    let log_p = log_choose - f64::from(n) * std::f64::consts::LN_2;
    log_p.exp()
}

/// Lanczos approximation of ln(Gamma(z)).
fn ln_gamma(z: f64) -> f64 {
    const COEFFICIENTS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if z < 0.5 {
        return std::f64::consts::PI.ln()
            - (std::f64::consts::PI * z).sin().ln()
            - ln_gamma(1.0 - z);
    }
    let shifted = z - 1.0;
    let mut series = COEFFICIENTS[0];
    for (index, coefficient) in COEFFICIENTS.iter().enumerate().skip(1) {
        let index = f64::from(u16::try_from(index).unwrap_or(u16::MAX));
        series += coefficient / (shifted + index);
    }
    let t = shifted + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (shifted + 0.5) * t.ln() - t + series.ln()
}

/// Cohen's kappa for two raters over the same items.
///
/// `labels` are the category names, `a` and `b` the two raters' choices, one
/// per item. Returns 1.0 for perfect agreement and 0.0 for chance-level
/// agreement; when both raters chose the same single category for everything,
/// agreement is perfect by definition and kappa is 1.0.
#[must_use]
pub fn cohen_kappa<S: AsRef<str>>(labels: &[S], a: &[S], b: &[S]) -> f64 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let total = n as f64;
    let mut agree = 0_usize;
    let mut count_a = vec![0_usize; labels.len()];
    let mut count_b = vec![0_usize; labels.len()];
    for index in 0..n {
        let left = labels
            .iter()
            .position(|label| label.as_ref() == a[index].as_ref());
        let right = labels
            .iter()
            .position(|label| label.as_ref() == b[index].as_ref());
        if let (Some(left), Some(right)) = (left, right) {
            count_a[left] += 1;
            count_b[right] += 1;
            if left == right {
                agree += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let observed = agree as f64 / total;
    #[allow(clippy::cast_precision_loss)]
    let expected: f64 = count_a
        .iter()
        .zip(&count_b)
        .map(|(left, right)| (*left as f64 / total) * (*right as f64 / total))
        .sum();
    if (1.0 - expected).abs() < f64::EPSILON {
        return 1.0;
    }
    (observed - expected) / (1.0 - expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn sign_test_of_an_even_split_is_one() {
        assert!((sign_test(5, 5) - 1.0).abs() < 1e-9);
        assert!((sign_test(0, 0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn sign_test_of_a_lopsided_split_is_small() {
        assert!(sign_test(10, 0) < 0.002);
        assert!(sign_test(8, 2) < 0.11);
        assert!(sign_test(6, 4) > 0.5);
    }

    #[test]
    fn sign_test_matches_known_values() {
        // 8 wins, 2 losses: two-sided p = 2 * (1 + 10 + 45) / 1024.
        let expected = 2.0 * 56.0 / 1024.0;
        assert!((sign_test(8, 2) - expected).abs() < 1e-9);
    }

    #[test]
    fn kappa_is_one_for_perfect_agreement() {
        let names = labels(&["yes", "no"]);
        let a = strings(&["yes", "no", "yes"]);
        let b = strings(&["yes", "no", "yes"]);
        assert!((cohen_kappa(&names, &a, &b) - 1.0).abs() < 1e-9);
        let a = strings(&["yes", "yes"]);
        let b = strings(&["yes", "yes"]);
        assert!((cohen_kappa(&names, &a, &b) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn kappa_is_zero_for_chance_agreement() {
        let names = labels(&["a", "b"]);
        let a = strings(&["a", "a", "b", "b"]);
        let b = strings(&["a", "b", "a", "b"]);
        let value = cohen_kappa(&names, &a, &b);
        assert!(value.abs() < 1e-9);
    }

    #[test]
    fn kappa_of_a_known_table() {
        // 10 items, 8 agreements; marginals a: 5/5, b: 7/3.
        let names = labels(&["yes", "no"]);
        let a = strings(&[
            "yes", "yes", "yes", "yes", "yes", "no", "no", "no", "no", "no",
        ]);
        let b = strings(&[
            "yes", "yes", "yes", "yes", "yes", "yes", "yes", "no", "no", "no",
        ]);
        let value = cohen_kappa(&names, &a, &b);
        // Observed 0.8, expected by chance 0.35 + 0.15 = 0.5.
        let expected = (0.8 - 0.5) / 0.5;
        assert!((value - expected).abs() < 1e-9);
    }
}
