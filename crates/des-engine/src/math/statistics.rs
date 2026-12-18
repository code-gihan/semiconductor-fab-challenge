//! Distribution factories and running statistics (SharpSim `Statistics`).

use super::distribution::{Distribution, DistributionError, DistributionType, ensure};

/// Builds a distribution from a mean and an offset around it:
/// the half-width for `Uniform` and `Triangle`, the standard deviation for `Lognormal` and
/// `Normal`. `Exponential`, `Gamma` and `Poisson` take the mean alone and need a zero offset;
/// `Gamma` gets shape = mean and scale 1.
pub fn get_distribution(
    ty: DistributionType,
    mean: f64,
    offset: f64,
) -> Result<Distribution, DistributionError> {
    let non_negative_offset = || {
        ensure(offset >= 0.0, || {
            format!("{ty:?}: offset ({offset}) must not be negative")
        })
    };
    let no_offset = || {
        ensure(offset == 0.0, || {
            format!("{ty:?}: takes the mean alone, but got offset {offset}")
        })
    };

    match ty {
        DistributionType::Constant => Ok(Distribution::constant(mean)),
        DistributionType::Triangle => {
            non_negative_offset()?;
            Distribution::triangle(mean - offset, mean + offset, mean)
        }
        DistributionType::Uniform => {
            non_negative_offset()?;
            Distribution::uniform(mean - offset, mean + offset)
        }
        DistributionType::Lognormal => Distribution::log_normal(mean, offset),
        DistributionType::Normal => Distribution::normal(mean, offset),
        DistributionType::Exponential => {
            no_offset()?;
            Distribution::exponential(mean)
        }
        DistributionType::Gamma => {
            no_offset()?;
            Distribution::gamma(mean, 1.0)
        }
        DistributionType::Poisson => {
            no_offset()?;
            Distribution::poisson(mean)
        }
    }
}

/// Builds a distribution from its parameters, in the order of its constructor:
/// `Constant [value]`, `Uniform [min, max]`, `Triangle [min, max, mode]`,
/// `Lognormal [mean, std]`, `Normal [mean, std]`, `Exponential [mean]`, `Gamma [shape]` (scale 1),
/// `Poisson [lambda]`. Extra parameters are ignored.
pub fn get_distribution_with_parameters(
    ty: DistributionType,
    parameters: &[f64],
) -> Result<Distribution, DistributionError> {
    let needs = |count: usize| {
        ensure(parameters.len() >= count, || {
            format!(
                "{ty:?}: needs {count} parameter(s), got {}",
                parameters.len()
            )
        })
    };
    let p = parameters;

    match ty {
        DistributionType::Constant => needs(1).map(|()| Distribution::constant(p[0])),
        DistributionType::Uniform => needs(2).and_then(|()| Distribution::uniform(p[0], p[1])),
        DistributionType::Triangle => {
            needs(3).and_then(|()| Distribution::triangle(p[0], p[1], p[2]))
        }
        DistributionType::Lognormal => {
            needs(2).and_then(|()| Distribution::log_normal(p[0], p[1]))
        }
        DistributionType::Normal => needs(2).and_then(|()| Distribution::normal(p[0], p[1])),
        DistributionType::Exponential => needs(1).and_then(|()| Distribution::exponential(p[0])),
        DistributionType::Gamma => needs(1).and_then(|()| Distribution::gamma(p[0], 1.0)),
        DistributionType::Poisson => needs(1).and_then(|()| Distribution::poisson(p[0])),
    }
}

/// The mean of `prev_count` values with mean `prev_mean`, after adding `new_value`.
pub fn update_mean(prev_mean: f64, prev_count: u64, new_value: f64) -> f64 {
    (prev_mean * prev_count as f64 + new_value) / (prev_count + 1) as f64
}
