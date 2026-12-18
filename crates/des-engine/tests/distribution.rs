//! Port of SharpSim's `DistributionTests`, extended to every distribution and the factories.

use des_engine::statistics::{get_distribution, get_distribution_with_parameters, update_mean};
use des_engine::{Distribution, DistributionType, Random};

fn sample_mean(distribution: &Distribution, n: usize) -> f64 {
    let mut random = Random::new(0);
    (0..n).map(|_| distribution.get_number(&mut random)).sum::<f64>() / n as f64
}

fn assert_close(actual: f64, expected: f64, relative_tolerance: f64) {
    assert!(
        (actual - expected).abs() <= expected.abs() * relative_tolerance,
        "{actual} is not within {relative_tolerance:.0e} of {expected}"
    );
}

#[test]
fn poisson_returns_non_negative_integers() {
    let distribution = Distribution::poisson(5.0).unwrap();
    let mut random = Random::new(0);
    for _ in 0..1_000 {
        let value = distribution.get_number(&mut random);
        assert!(value >= 0.0 && value == value.floor(), "{value}");
    }
}

#[test]
fn poisson_mean_approximates_lambda() {
    // Knuth's method below λ = 30, the normal approximation above.
    for lambda in [10.0, 50.0] {
        let distribution = Distribution::poisson(lambda).unwrap();
        assert_close(sample_mean(&distribution, 100_000), lambda, 0.02);
    }
}

#[test]
fn means_approximate_parameters() {
    let cases = [
        (Distribution::exponential(5.0).unwrap(), 5.0),
        (Distribution::uniform(2.0, 8.0).unwrap(), 5.0),
        (Distribution::triangle(0.0, 10.0, 2.0).unwrap(), 4.0),
        (Distribution::normal(5.0, 2.0).unwrap(), 5.0),
        (Distribution::log_normal(5.0, 2.0).unwrap(), 5.0),
    ];
    for (distribution, mean) in cases {
        assert_eq!(distribution.mean(), mean, "{distribution:?}");
        assert_close(sample_mean(&distribution, 100_000), mean, 0.02);
    }

    // Gamma inverts the incomplete gamma function per draw, so fewer draws.
    let gamma = Distribution::gamma(2.0, 3.0).unwrap();
    assert_eq!(gamma.mean(), 6.0);
    assert_close(sample_mean(&gamma, 20_000), 6.0, 0.03);
}

#[test]
fn draws_stay_in_range() {
    let mut random = Random::new(1);
    let uniform = Distribution::uniform(2.0, 8.0).unwrap();
    let triangle = Distribution::triangle(1.0, 4.0, 1.5).unwrap();
    for _ in 0..10_000 {
        assert!((2.0..8.0).contains(&uniform.get_number(&mut random)));
        assert!((1.0..=4.0).contains(&triangle.get_number(&mut random)));
    }
}

#[test]
fn degenerate_parameters_give_constants() {
    let mut random = Random::new(0);
    assert_eq!(Distribution::constant(3.0).get_number(&mut random), 3.0);
    assert_eq!(Distribution::triangle(2.0, 2.0, 2.0).unwrap().get_number(&mut random), 2.0);
    assert_eq!(Distribution::normal(4.0, 0.0).unwrap().get_number(&mut random), 4.0);
}

#[test]
fn invalid_parameters_are_rejected() {
    assert!(Distribution::uniform(5.0, 1.0).is_err());
    assert!(Distribution::triangle(0.0, 10.0, 11.0).is_err());
    assert!(Distribution::log_normal(0.0, 1.0).is_err());
    assert!(Distribution::normal(0.0, -1.0).is_err());
    assert!(Distribution::exponential(0.0).is_err());
    assert!(Distribution::gamma(0.0, 1.0).is_err());
    assert!(Distribution::poisson(-1.0).is_err());
    assert!(Distribution::uniform(f64::NAN, 1.0).is_err());
}

#[test]
fn same_seed_gives_same_numbers() {
    let distribution = Distribution::exponential(1.0).unwrap();
    let draw = |seed| {
        let mut random = Random::new(seed);
        (0..5).map(|_| distribution.get_number(&mut random)).collect::<Vec<_>>()
    };
    assert_eq!(draw(9), draw(9));
    assert_ne!(draw(9), draw(10));
}

#[test]
fn get_distribution_reads_mean_and_offset() {
    let triangle = get_distribution(DistributionType::Triangle, 10.0, 2.0).unwrap();
    assert_eq!(triangle, Distribution::triangle(8.0, 12.0, 10.0).unwrap());

    let gamma = get_distribution(DistributionType::Gamma, 4.0, 0.0).unwrap();
    assert_eq!(gamma, Distribution::gamma(4.0, 1.0).unwrap());

    assert!(get_distribution(DistributionType::Uniform, 10.0, -1.0).is_err());
    assert!(get_distribution(DistributionType::Exponential, 10.0, 1.0).is_err());
}

#[test]
fn get_distribution_with_parameters_reads_constructor_order() {
    let uniform = get_distribution_with_parameters(DistributionType::Uniform, &[1.0, 3.0]).unwrap();
    assert_eq!(uniform, Distribution::uniform(1.0, 3.0).unwrap());
    assert_eq!(uniform.dist_type(), DistributionType::Uniform);

    let error = get_distribution_with_parameters(DistributionType::Triangle, &[1.0, 2.0]);
    assert!(error.unwrap_err().to_string().contains("needs 3"));
}

#[test]
fn update_mean_adds_one_value() {
    assert_eq!(update_mean(0.0, 0, 4.0), 4.0);
    assert_eq!(update_mean(4.0, 1, 8.0), 6.0);
}
