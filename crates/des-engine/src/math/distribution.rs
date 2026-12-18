//! Probability distributions (SharpSim `Distribution` and its subclasses).

use std::f64::consts::SQRT_2;
use std::fmt;

use super::random::Random;
use super::special::{gamma_lower_regularized_inv, inverse_error_func};

/// Distribution families (SharpSim `DistributionType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DistributionType {
    Constant,
    Uniform,
    Lognormal,
    Normal,
    Triangle,
    Exponential,
    Gamma,
    Poisson,
}

/// Why a distribution could not be built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DistributionError(String);

impl fmt::Display for DistributionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DistributionError {}

/// `Ok` when `condition` holds, otherwise an error with `message`.
pub(super) fn ensure(
    condition: bool,
    message: impl FnOnce() -> String,
) -> Result<(), DistributionError> {
    if condition {
        Ok(())
    } else {
        Err(DistributionError(message()))
    }
}

fn ensure_finite(name: &str, values: &[f64]) -> Result<(), DistributionError> {
    ensure(values.iter().all(|v| v.is_finite()), || {
        format!("{name}: parameters must be finite numbers, got {values:?}")
    })
}

/// A probability distribution with checked parameters. Draw numbers from it with
/// [`get_number`](Self::get_number).
#[derive(Clone, Debug, PartialEq)]
pub struct Distribution(Kind);

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Constant { value: f64 },
    Uniform { min: f64, max: f64 },
    Triangle { min: f64, max: f64, mode: f64 },
    /// `mu` and `sigma` are the mean and standard deviation of the underlying normal.
    LogNormal { mean: f64, mu: f64, sigma: f64 },
    Normal { mean: f64, std: f64 },
    Exponential { mean: f64 },
    Gamma { shape: f64, scale: f64 },
    Poisson { lambda: f64 },
}

impl Distribution {
    /// Always `value` (SharpSim `Const`).
    pub fn constant(value: f64) -> Self {
        Self(Kind::Constant { value })
    }

    pub fn uniform(min: f64, max: f64) -> Result<Self, DistributionError> {
        ensure_finite("uniform", &[min, max])?;
        ensure(min <= max, || format!("uniform: max ({max}) is less than min ({min})"))?;
        Ok(Self(Kind::Uniform { min, max }))
    }

    pub fn triangle(min: f64, max: f64, mode: f64) -> Result<Self, DistributionError> {
        ensure_finite("triangle", &[min, max, mode])?;
        ensure(min <= max, || format!("triangle: max ({max}) is less than min ({min})"))?;
        ensure(min <= mode && mode <= max, || {
            format!("triangle: mode ({mode}) is outside [{min}, {max}]")
        })?;
        Ok(Self(Kind::Triangle { min, max, mode }))
    }

    /// Log-normal with the given mean and standard deviation of the values themselves.
    pub fn log_normal(mean: f64, std: f64) -> Result<Self, DistributionError> {
        ensure_finite("log-normal", &[mean, std])?;
        ensure(mean > 0.0, || format!("log-normal: mean ({mean}) must be positive"))?;
        ensure(std >= 0.0, || format!("log-normal: std ({std}) must not be negative"))?;
        let variance = ((std * std) / (mean * mean) + 1.0).ln();
        Ok(Self(Kind::LogNormal {
            mean,
            mu: mean.ln() - variance / 2.0,
            sigma: variance.sqrt(),
        }))
    }

    /// SharpSim `NormalDist`.
    pub fn normal(mean: f64, std: f64) -> Result<Self, DistributionError> {
        ensure_finite("normal", &[mean, std])?;
        ensure(std >= 0.0, || format!("normal: std ({std}) must not be negative"))?;
        Ok(Self(Kind::Normal { mean, std }))
    }

    pub fn exponential(mean: f64) -> Result<Self, DistributionError> {
        ensure_finite("exponential", &[mean])?;
        ensure(mean > 0.0, || format!("exponential: mean ({mean}) must be positive"))?;
        Ok(Self(Kind::Exponential { mean }))
    }

    /// Gamma with shape α and scale β; its mean is α·β.
    pub fn gamma(shape: f64, scale: f64) -> Result<Self, DistributionError> {
        ensure_finite("gamma", &[shape, scale])?;
        ensure(shape > 0.0, || format!("gamma: shape ({shape}) must be positive"))?;
        ensure(scale > 0.0, || format!("gamma: scale ({scale}) must be positive"))?;
        Ok(Self(Kind::Gamma { shape, scale }))
    }

    pub fn poisson(lambda: f64) -> Result<Self, DistributionError> {
        ensure_finite("poisson", &[lambda])?;
        ensure(lambda > 0.0, || format!("poisson: lambda ({lambda}) must be positive"))?;
        Ok(Self(Kind::Poisson { lambda }))
    }

    pub fn dist_type(&self) -> DistributionType {
        match self.0 {
            Kind::Constant { .. } => DistributionType::Constant,
            Kind::Uniform { .. } => DistributionType::Uniform,
            Kind::Triangle { .. } => DistributionType::Triangle,
            Kind::LogNormal { .. } => DistributionType::Lognormal,
            Kind::Normal { .. } => DistributionType::Normal,
            Kind::Exponential { .. } => DistributionType::Exponential,
            Kind::Gamma { .. } => DistributionType::Gamma,
            Kind::Poisson { .. } => DistributionType::Poisson,
        }
    }

    /// The expected value.
    pub fn mean(&self) -> f64 {
        match self.0 {
            Kind::Constant { value } => value,
            Kind::Uniform { min, max } => (min + max) / 2.0,
            Kind::Triangle { min, max, mode } => (min + max + mode) / 3.0,
            Kind::LogNormal { mean, .. } | Kind::Normal { mean, .. } | Kind::Exponential { mean } => {
                mean
            }
            Kind::Gamma { shape, scale } => shape * scale,
            Kind::Poisson { lambda } => lambda,
        }
    }

    /// Draws one number, taking what it needs from `random`.
    pub fn get_number(&self, random: &mut Random) -> f64 {
        match self.0 {
            Kind::Constant { value } => value,
            Kind::Uniform { min, max } => min + (max - min) * random.next_double(),
            Kind::Triangle { min, max, mode } => {
                if min == max {
                    return min;
                }
                let u = random.next_double();
                let range = max - min;
                if u < (mode - min) / range {
                    min + (u * range * (mode - min)).sqrt()
                } else {
                    max - ((1.0 - u) * range * (max - mode)).sqrt()
                }
            }
            Kind::LogNormal { mu, sigma, .. } => {
                (standard_normal(random.next_double()) * sigma + mu).exp()
            }
            Kind::Normal { mean, std } => mean + standard_normal(random.next_double()) * std,
            Kind::Exponential { mean } => -mean * random.next_double().ln(),
            Kind::Gamma { shape, scale } => {
                scale * gamma_lower_regularized_inv(shape, random.next_double())
            }
            Kind::Poisson { lambda } => poisson(lambda, random),
        }
    }
}

/// Standard normal value at probability `u`, through the approximate inverse error function.
fn standard_normal(u: f64) -> f64 {
    inverse_error_func(2.0 * u - 1.0) * SQRT_2
}

/// Knuth's multiplication method below λ = 30, the normal approximation N(λ, √λ) above it.
fn poisson(lambda: f64, random: &mut Random) -> f64 {
    if lambda < 30.0 {
        let limit = (-lambda).exp();
        let mut p = random.next_double();
        let mut k = 0u32;
        while p > limit {
            p *= random.next_double();
            k += 1;
        }
        f64::from(k)
    } else {
        let z = standard_normal(random.next_double()) * lambda.sqrt();
        (lambda + z).round_ties_even().max(0.0)
    }
}
