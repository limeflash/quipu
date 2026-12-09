//! Statistics for the eval reports: how sure a number is, and whether two
//! runs differ by more than chance.
//!
//! Pure functions, no I/O. Every interval is 95 %, every random draw comes
//! from a seeded [`Lcg`], so a report computed twice from the same outcomes
//! prints the same numbers.
//!
//! Ideas, not code, from gbrain (garrytan/gbrain): the paired cluster
//! bootstrap and exact sign-flip test (src/core/eval/paired-bootstrap.ts:55),
//! Cohen's kappa between a model and people (src/core/eval/judge-agreement.ts),
//! and stating a minimum detectable difference before calling a change
//! better (docs/proof.md:255).

use std::collections::BTreeMap;

/// The two-sided 95 % point of the standard normal distribution.
const Z95: f64 = 1.959_963_984_540_054;
/// The one-sided 80 % point: the power a minimum detectable difference is
/// stated for.
const Z80: f64 = 0.841_621_233_572_914_3;

/// How many resamples a bootstrap draws unless told otherwise.
pub const RESAMPLES: usize = 10_000;
/// The seed every report's resampling starts from.
pub const SEED: u64 = 0x5155_4950_5531;
/// Up to this many clusters the sign-flip test enumerates every flip.
const EXACT_FLIPS: usize = 20;

/// A deterministic pseudo-random sequence, so every run measures the same
/// store and every resampling draws the same samples.
pub struct Lcg(pub u64);

impl Lcg {
    /// A number in `0..below`.
    pub fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % below
    }
}

/// The Wilson score interval for `k` successes of `n`, at 95 %, as
/// fractions. With nothing observed every proportion is possible: (0, 1).
pub fn wilson(k: usize, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let (k, n) = (k.min(n) as f64, n as f64);
    let p = k / n;
    let z2 = Z95 * Z95;
    let denominator = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denominator;
    let half = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denominator;
    // At k = 0 and k = n the bound is exactly 0 or 1; rounding would miss it.
    let low = if k == 0.0 {
        0.0
    } else {
        (centre - half).max(0.0)
    };
    let high = if k == n {
        1.0
    } else {
        (centre + half).min(1.0)
    };
    (low, high)
}

/// `k` of `n` as a percentage with its Wilson interval:
/// `71.4% (61.8–79.4, n=98)`.
pub fn percent(k: usize, n: usize) -> String {
    if n == 0 {
        return "– (n=0)".to_string();
    }
    let (low, high) = wilson(k, n);
    format!(
        "{:.1}% ({:.1}–{:.1}, n={n})",
        100.0 * k as f64 / n as f64,
        100.0 * low,
        100.0 * high
    )
}

/// `k` of `n` as a table cell, the sample size stated elsewhere:
/// `71.4% (61.8–79.4)`.
pub fn percent_brief(k: usize, n: usize) -> String {
    if n == 0 {
        return "–".to_string();
    }
    let (low, high) = wilson(k, n);
    format!(
        "{:.1}% ({:.1}–{:.1})",
        100.0 * k as f64 / n as f64,
        100.0 * low,
        100.0 * high
    )
}

/// The smallest difference between two proportions measured on `n` items
/// each that a test at alpha 0.05 finds four times in five (80 % power),
/// as a fraction. `p` is the proportion around which the change happens;
/// it is held inside 0.05..0.95, where the normal approximation still
/// holds. Computed as for two independent samples, so for two runs over
/// the same items it errs on the safe side.
pub fn min_detectable(p: f64, n: usize) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let p = if p.is_finite() {
        p.clamp(0.05, 0.95)
    } else {
        0.5
    };
    ((Z95 + Z80) * (2.0 * p * (1.0 - p) / n as f64).sqrt()).min(1.0)
}

/// The sentence every report states about its own size.
pub fn detectable_line(k: usize, n: usize, what: &str) -> String {
    let p = if n == 0 { 0.5 } else { k as f64 / n as f64 };
    format!(
        "With n={n} {what}, a change smaller than about {:.1} points cannot be told from chance (80% power, alpha 0.05; counted as if the {what} were independent, so with several from one session the true figure is larger).",
        100.0 * min_detectable(p, n)
    )
}

/// Two runs, A and B, compared over the same items.
#[derive(Debug, Clone, PartialEq)]
pub struct Paired {
    pub items: usize,
    pub clusters: usize,
    pub mean_a: f64,
    pub mean_b: f64,
    /// B minus A, over all items.
    pub delta: f64,
    /// The 95 % percentile interval of `delta` from the cluster bootstrap;
    /// unbounded when there is only one cluster to resample.
    pub low: f64,
    pub high: f64,
    /// The two-sided p of the sign-flip test on the clusters' differences.
    pub p: f64,
}

/// Compares run B with run A over the same items, each `(cluster, a, b)`.
/// Items of one cluster (one session) are not independent, so whole
/// clusters are resampled: `resamples` times with replacement for the
/// interval, and their signs flipped for the test.
pub fn paired(pairs: &[(&str, f64, f64)], resamples: usize, seed: u64) -> Paired {
    let n = pairs.len();
    let mut by_cluster: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for &(cluster, a, b) in pairs {
        let slot = by_cluster.entry(cluster).or_insert((0.0, 0));
        slot.0 += b - a;
        slot.1 += 1;
    }
    let clusters: Vec<(f64, usize)> = by_cluster.into_values().collect();
    let mean = |f: &dyn Fn(&(&str, f64, f64)) -> f64| {
        if n == 0 {
            0.0
        } else {
            pairs.iter().map(f).sum::<f64>() / n as f64
        }
    };
    let (mean_a, mean_b) = (mean(&|p| p.1), mean(&|p| p.2));
    let mut out = Paired {
        items: n,
        clusters: clusters.len(),
        mean_a,
        mean_b,
        delta: mean_b - mean_a,
        low: 0.0,
        high: 0.0,
        p: 1.0,
    };
    if clusters.iter().all(|c| c.0 == 0.0) {
        // No item differs: there is nothing to resample.
        return out;
    }
    if clusters.len() < 2 {
        out.low = f64::NEG_INFINITY;
        out.high = f64::INFINITY;
        return out;
    }
    let resamples = resamples.max(1);
    let mut rng = Lcg(seed);
    let mut draws: Vec<f64> = (0..resamples)
        .map(|_| {
            let (mut sum, mut count) = (0.0, 0usize);
            for _ in 0..clusters.len() {
                let c = clusters[rng.next(clusters.len())];
                sum += c.0;
                count += c.1;
            }
            sum / count as f64
        })
        .collect();
    draws.sort_by(f64::total_cmp);
    out.low = draws[(resamples as f64 * 0.025).floor() as usize];
    out.high = draws[((resamples as f64 * 0.975).ceil() as usize).clamp(1, resamples) - 1];
    let sums: Vec<f64> = clusters.iter().map(|c| c.0).collect();
    out.p = sign_flip(&sums, resamples, &mut rng);
    out
}

/// The two-sided p of the paired sign-flip (permutation) test: under "no
/// difference" each cluster's difference is as likely to have the other
/// sign. Exact over all 2^n flips up to [`EXACT_FLIPS`] clusters, otherwise
/// estimated from `draws` random flips.
pub fn sign_flip(sums: &[f64], draws: usize, rng: &mut Lcg) -> f64 {
    let observed = sums.iter().sum::<f64>().abs() - 1e-9;
    if sums.len() <= EXACT_FLIPS {
        // Gray code: each step flips one sign, so the sum is updated, not
        // recomputed.
        let mut signs = vec![1.0f64; sums.len()];
        let mut sum: f64 = sums.iter().sum();
        let mut extreme = usize::from(sum.abs() >= observed);
        let total = 1usize << sums.len();
        for i in 1..total {
            let j = i.trailing_zeros() as usize;
            sum -= 2.0 * signs[j] * sums[j];
            signs[j] = -signs[j];
            extreme += usize::from(sum.abs() >= observed);
        }
        return extreme as f64 / total as f64;
    }
    let draws = draws.max(1);
    let extreme = (0..draws)
        .filter(|_| {
            let sum: f64 = sums
                .iter()
                .map(|s| if rng.next(2) == 0 { *s } else { -*s })
                .sum();
            sum.abs() >= observed
        })
        .count();
    (extreme + 1) as f64 / (draws + 1) as f64
}

/// "better", "worse" or "no measurable difference": better or worse only
/// when the whole interval of B minus A lies on one side of zero.
pub fn verdict(paired: &Paired) -> &'static str {
    if paired.low > 0.0 {
        "better"
    } else if paired.high < 0.0 {
        "worse"
    } else {
        "no measurable difference"
    }
}

/// An interval of a difference, in points: `+3.1 (−1.2 to +7.4)`.
pub fn points(delta: f64, low: f64, high: f64) -> String {
    let show = |x: f64| {
        if x.is_infinite() {
            "unbounded".to_string()
        } else {
            format!("{:+.1}", 100.0 * x)
        }
    };
    format!("{} ({} to {})", show(delta), show(low), show(high))
}

/// Cohen's kappa for two raters and its bootstrap interval.
#[derive(Debug, Clone, PartialEq)]
pub struct Kappa {
    /// `None` when chance alone explains every agreement (both raters gave
    /// one and the same label to everything): kappa is undefined there.
    pub value: Option<f64>,
    pub low: f64,
    pub high: f64,
    pub agreement: f64,
    pub items: usize,
}

fn kappa_of(pairs: &[(&str, &str)], picks: impl Iterator<Item = usize> + Clone) -> Option<f64> {
    let n = picks.clone().count();
    if n == 0 {
        return None;
    }
    let mut first: BTreeMap<&str, usize> = BTreeMap::new();
    let mut second: BTreeMap<&str, usize> = BTreeMap::new();
    let mut agree = 0usize;
    for i in picks {
        let (a, b) = pairs[i];
        *first.entry(a).or_default() += 1;
        *second.entry(b).or_default() += 1;
        agree += usize::from(a == b);
    }
    let n = n as f64;
    let observed = agree as f64 / n;
    let chance: f64 = first
        .iter()
        .map(|(label, count)| {
            (*count as f64 / n) * (second.get(label).copied().unwrap_or(0) as f64 / n)
        })
        .sum();
    (chance < 1.0 - 1e-12).then(|| (observed - chance) / (1.0 - chance))
}

/// Cohen's kappa between two raters, one `(first, second)` label pair per
/// item: 1 is full agreement, 0 what chance gives. The interval resamples
/// items `resamples` times; resamples where kappa is undefined are left out.
pub fn kappa(pairs: &[(&str, &str)], resamples: usize, seed: u64) -> Kappa {
    let n = pairs.len();
    let value = kappa_of(pairs, 0..n);
    let agreement = if n == 0 {
        0.0
    } else {
        pairs.iter().filter(|(a, b)| a == b).count() as f64 / n as f64
    };
    let mut rng = Lcg(seed);
    let mut draws: Vec<f64> = Vec::new();
    if value.is_some() {
        for _ in 0..resamples {
            let picks: Vec<usize> = (0..n).map(|_| rng.next(n)).collect();
            if let Some(k) = kappa_of(pairs, picks.into_iter()) {
                draws.push(k);
            }
        }
    }
    draws.sort_by(f64::total_cmp);
    let (low, high) = match draws.len() {
        0 => (f64::NEG_INFINITY, f64::INFINITY),
        m => (
            draws[(m as f64 * 0.025).floor() as usize],
            draws[((m as f64 * 0.975).ceil() as usize).clamp(1, m) - 1],
        ),
    };
    Kappa {
        value,
        low,
        high,
        agreement,
        items: n,
    }
}

/// Kappa as a report prints it: `0.62 (0.41–0.80, n=40; agree 85.0%)`.
pub fn kappa_text(k: &Kappa) -> String {
    match k.value {
        Some(v) => format!(
            "{v:.2} ({:.2}–{:.2}, n={}; agree {:.1}%)",
            k.low,
            k.high,
            k.items,
            100.0 * k.agreement
        ),
        None => format!(
            "undefined: one label for everything (n={}; agree {:.1}%)",
            k.items,
            100.0 * k.agreement
        ),
    }
}

/// A fingerprint of several texts, for receipts: FNV-1a over the parts
/// with a separator, so `("ab", "c")` and `("a", "bc")` differ. Not a
/// security boundary.
pub fn hash_parts(parts: &[&str]) -> u64 {
    let mut bytes = Vec::with_capacity(parts.iter().map(|p| p.len() + 1).sum());
    for part in parts {
        bytes.extend_from_slice(part.as_bytes());
        bytes.push(0x1f);
    }
    crate::record::fnv64(0, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 5e-4
    }

    #[test]
    fn wilson_matches_published_values() {
        let (low, high) = wilson(5, 10);
        assert!(close(low, 0.2366) && close(high, 0.7634), "{low} {high}");
        let (low, high) = wilson(0, 10);
        assert!(low == 0.0 && close(high, 0.2775), "{high}");
        let (low, high) = wilson(10, 10);
        assert!(close(low, 0.7225) && high == 1.0, "{low}");
        assert_eq!(wilson(0, 0), (0.0, 1.0));
        assert_eq!(percent(70, 98), "71.4% (61.8–79.4, n=98)");
        assert_eq!(percent(0, 0), "– (n=0)");
        assert_eq!(percent_brief(70, 98), "71.4% (61.8–79.4)");
    }

    #[test]
    fn the_detectable_difference_shrinks_with_the_square_root_of_n() {
        let at_100 = min_detectable(0.5, 100);
        assert!(close(at_100, 0.1981), "{at_100}");
        assert!(close(min_detectable(0.5, 400), at_100 / 2.0));
        // Held off the edges, where the approximation would claim 0.
        assert_eq!(min_detectable(1.0, 100), min_detectable(0.95, 100));
        assert_eq!(min_detectable(0.5, 0), 1.0);
        assert!(detectable_line(50, 100, "questions").contains("19.8 points"));
    }

    #[test]
    fn identical_runs_show_no_difference() {
        let pairs: Vec<(&str, f64, f64)> = (0..30)
            .map(|i| (["s1", "s2", "s3"][i % 3], (i % 2) as f64, (i % 2) as f64))
            .collect();
        let p = paired(&pairs, RESAMPLES, SEED);
        assert_eq!((p.delta, p.low, p.high, p.p), (0.0, 0.0, 0.0, 1.0));
        assert_eq!(verdict(&p), "no measurable difference");
        assert_eq!(p.clusters, 3);
    }

    #[test]
    fn a_consistent_gain_is_called_better_and_a_loss_worse() {
        // Twelve sessions; in each, B gets one more of four questions right.
        let mut pairs = Vec::new();
        let names: Vec<String> = (0..12).map(|i| format!("s{i}")).collect();
        for name in &names {
            pairs.push((name.as_str(), 0.0, 1.0));
            pairs.push((name.as_str(), 1.0, 1.0));
            pairs.push((name.as_str(), 0.0, 0.0));
            pairs.push((name.as_str(), 1.0, 1.0));
        }
        let better = paired(&pairs, RESAMPLES, SEED);
        assert!(close(better.delta, 0.25));
        assert!(better.low > 0.0, "{better:?}");
        assert!(better.p < 0.001, "{better:?}");
        assert_eq!(verdict(&better), "better");
        let swapped: Vec<(&str, f64, f64)> = pairs.iter().map(|&(c, a, b)| (c, b, a)).collect();
        let worse = paired(&swapped, RESAMPLES, SEED);
        assert_eq!(verdict(&worse), "worse");
        assert!(close(worse.delta, -0.25));
        // The same seed draws the same samples.
        assert_eq!(paired(&pairs, RESAMPLES, SEED), better);
    }

    #[test]
    fn a_mixed_result_is_no_measurable_difference() {
        let pairs = [
            ("a", 0.0, 1.0),
            ("b", 1.0, 0.0),
            ("c", 0.0, 1.0),
            ("d", 1.0, 0.0),
            ("e", 0.0, 1.0),
        ];
        let p = paired(&pairs, RESAMPLES, SEED);
        assert!(p.low < 0.0 && p.high > 0.0, "{p:?}");
        assert_eq!(verdict(&p), "no measurable difference");
        // One cluster cannot be resampled into an interval.
        let one = paired(&[("a", 0.0, 1.0), ("a", 0.0, 1.0)], 100, SEED);
        assert!(one.low.is_infinite() && one.high.is_infinite());
        assert_eq!(verdict(&one), "no measurable difference");
    }

    #[test]
    fn the_sign_flip_test_is_exact_for_few_clusters() {
        let mut rng = Lcg(1);
        // Five clusters all +1: only all-plus and all-minus are as extreme.
        assert!(close(sign_flip(&[1.0; 5], 100, &mut rng), 2.0 / 32.0));
        assert_eq!(sign_flip(&[0.0; 4], 100, &mut rng), 1.0);
        // [3, 1]: |sum| >= 4 for ++ and -- only.
        assert!(close(sign_flip(&[3.0, 1.0], 100, &mut rng), 0.5));
        // Many clusters all +1: Monte Carlo, and very small.
        let p = sign_flip(&[1.0; 40], 2000, &mut rng);
        assert!(p < 0.01 && p > 0.0, "{p}");
    }

    #[test]
    fn kappa_matches_a_worked_example() {
        // 20 yes/yes, 5 yes/no, 10 no/yes, 15 no/no: po 0.7, pe 0.5.
        let mut pairs = Vec::new();
        for (a, b, n) in [
            ("yes", "yes", 20),
            ("yes", "no", 5),
            ("no", "yes", 10),
            ("no", "no", 15),
        ] {
            pairs.extend(std::iter::repeat_n((a, b), n));
        }
        let k = kappa(&pairs, 2000, SEED);
        assert!(close(k.value.unwrap(), 0.4), "{k:?}");
        assert!(k.low < 0.4 && k.high > 0.4 && k.low > 0.0, "{k:?}");
        assert!(close(k.agreement, 0.7));
        let full = kappa(&[("a", "a"), ("b", "b"), ("a", "a")], 200, SEED);
        assert_eq!(full.value, Some(1.0));
        let one_label = kappa(&[("a", "a"), ("a", "a")], 200, SEED);
        assert_eq!(one_label.value, None);
        assert!(kappa_text(&one_label).starts_with("undefined"));
        assert_eq!(kappa(&[], 10, SEED).value, None);
    }

    #[test]
    fn hashing_parts_keeps_their_boundaries() {
        assert_ne!(hash_parts(&["ab", "c"]), hash_parts(&["a", "bc"]));
        assert_eq!(hash_parts(&["x", "y"]), hash_parts(&["x", "y"]));
    }

    #[test]
    fn points_are_signed_and_infinity_is_named() {
        assert_eq!(points(0.031, -0.012, 0.074), "+3.1 (-1.2 to +7.4)");
        assert_eq!(
            points(0.1, f64::NEG_INFINITY, f64::INFINITY),
            "+10.0 (unbounded to unbounded)"
        );
    }
}
