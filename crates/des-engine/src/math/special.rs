//! Special functions behind the distributions, ported unchanged from SharpSim (the gamma routines
//! follow Math.NET Numerics).

use std::f64::consts::{E, PI, SQRT_2};

/// Below this, `exp(x)` underflows to zero.
const LN_MIN_DOUBLE: f64 = -709.782_712_893_384;

/// Approximate inverse error function (Winitzki).
pub(crate) fn inverse_error_func(x: f64) -> f64 {
    const A: f64 = 0.140_012;
    let err = (1.0 - x * x).ln();
    let value1 = 2.0 / (PI * A) + err / 2.0;
    let value2 = err / A;
    let result = (value1 * value1 - value2).sqrt() - value1;
    result.sqrt().copysign(x)
}

const GAMMA_DK: [f64; 11] = [
    2.485_740_891_387_535_5e-5,
    1.051_423_785_817_219_7,
    -3.456_870_972_220_162_5,
    4.512_277_094_668_948,
    -2.982_852_253_235_766_4,
    1.056_397_115_771_267,
    -1.954_287_731_916_458_7e-1,
    1.709_705_434_044_412e-2,
    -5.719_261_174_043_057e-4,
    4.633_994_733_599_057e-6,
    -2.719_949_084_886_077_2e-9,
];
const GAMMA_R: f64 = 10.900_511;
const LOG_TWO_SQRT_E_OVER_PI: f64 = 0.620_782_237_635_245_222_345_518_445_781_647_212_251_852_7;
const LN_PI: f64 = 1.144_729_885_849_400_174_143_427_351_353_058_711_647_294_812_915_3;

/// ln Γ(z) by the Lanczos approximation.
fn gamma_ln(z: f64) -> f64 {
    if z < 0.5 {
        let s = GAMMA_DK[1..]
            .iter()
            .enumerate()
            .fold(GAMMA_DK[0], |s, (i, dk)| s + dk / ((i + 1) as f64 - z));
        LN_PI
            - (PI * z).sin().ln()
            - s.ln()
            - LOG_TWO_SQRT_E_OVER_PI
            - (0.5 - z) * ((0.5 - z + GAMMA_R) / E).ln()
    } else {
        let s = GAMMA_DK[1..]
            .iter()
            .enumerate()
            .fold(GAMMA_DK[0], |s, (i, dk)| s + dk / (z + i as f64));
        s.ln() + LOG_TWO_SQRT_E_OVER_PI + (z - 0.5) * ((z - 0.5 + GAMMA_R) / E).ln()
    }
}

fn is_almost_equal(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-44
}

/// Stops an iteration once `error` is small enough. NaN also stops it, as the C# loop condition
/// `error > epsilon` does.
fn converged(error: f64, epsilon: f64) -> bool {
    error.is_nan() || error <= epsilon
}

/// Regularized lower incomplete gamma function P(a, x), for a ≥ 0 and x ≥ 0.
fn gamma_lower_regularized(a: f64, x: f64) -> f64 {
    const EPSILON: f64 = 1e-15;
    const BIG: f64 = 4_503_599_627_370_496.0;
    const BIG_INV: f64 = 2.220_446_049_250_313e-16;

    if is_almost_equal(a, 0.0) {
        return if is_almost_equal(x, 0.0) { f64::NAN } else { 1.0 };
    }
    if is_almost_equal(x, 0.0) {
        return 0.0;
    }

    let ax = a * x.ln() - x - gamma_ln(a);
    if ax < LN_MIN_DOUBLE {
        return if a < x { 1.0 } else { 0.0 };
    }

    if x <= 1.0 || x <= a {
        // Power series.
        let mut r = a;
        let mut term = 1.0;
        let mut sum = 1.0;
        loop {
            r += 1.0;
            term *= x / r;
            sum += term;
            if converged(term / sum, EPSILON) {
                break;
            }
        }
        return ax.exp() * sum / a;
    }

    // Continued fraction.
    let mut c = 0.0;
    let mut y = 1.0 - a;
    let mut z = x + y + 1.0;
    let mut p3 = 1.0;
    let mut q3 = x;
    let mut p2 = x + 1.0;
    let mut q2 = z * x;
    let mut ans = p2 / q2;
    loop {
        c += 1.0;
        y += 1.0;
        z += 2.0;
        let yc = y * c;
        let p = p2 * z - p3 * yc;
        let q = q2 * z - q3 * yc;

        let error = if q != 0.0 {
            let next = p / q;
            let error = ((ans - next) / next).abs();
            ans = next;
            error
        } else {
            1.0
        };

        p3 = p2;
        p2 = p;
        q3 = q2;
        q2 = q;
        if p.abs() > BIG {
            p3 *= BIG_INV;
            p2 *= BIG_INV;
            q3 *= BIG_INV;
            q2 *= BIG_INV;
        }
        if converged(error, EPSILON) {
            break;
        }
    }
    1.0 - ax.exp() * ans
}

/// Inverse of P(a, ·): the x with P(a, x) = y0, for a > 0 and 0 ≤ y0 ≤ 1.
pub(crate) fn gamma_lower_regularized_inv(a: f64, y0: f64) -> f64 {
    const EPSILON: f64 = 1e-15;
    const BIG: f64 = 4_503_599_627_370_496.0;
    const THRESHOLD: f64 = 5.0 * EPSILON;

    if a.is_nan() || y0.is_nan() {
        return f64::NAN;
    }
    if is_almost_equal(y0, 0.0) {
        return 0.0;
    }
    if is_almost_equal(y0, 1.0) {
        return f64::INFINITY;
    }

    let y0 = 1.0 - y0;
    let mut x_upper = BIG;
    let mut x_lower = 0.0;
    let mut y_upper = 1.0;
    let mut y_lower = 0.0;

    // Initial guess, then up to 10 Newton steps.
    let mut d = 1.0 / (9.0 * a);
    let mut y = 1.0 - d - 0.98 * SQRT_2 * inverse_error_func(2.0 * y0 - 1.0) * d.sqrt();
    let mut x = a * y * y * y;
    let lgm = gamma_ln(a);

    for _ in 0..10 {
        if x < x_lower || x > x_upper {
            d = 0.0625;
            break;
        }

        y = 1.0 - gamma_lower_regularized(a, x);
        if y < y_lower || y > y_upper {
            d = 0.0625;
            break;
        }

        if y < y0 {
            x_upper = x;
            y_lower = y;
        } else {
            x_lower = x;
            y_upper = y;
        }

        d = (a - 1.0) * x.ln() - x - lgm;
        if d < LN_MIN_DOUBLE {
            d = 0.0625;
            break;
        }

        d = -d.exp();
        d = (y - y0) / d;
        if (d / x).abs() < EPSILON {
            return x;
        }

        if d > x / 4.0 && y0 < 0.05 {
            // Naive heuristics for cases near the singularity.
            d = x / 10.0;
        }
        x -= d;
    }

    // No upper bound found yet: grow x until P(a, x) passes y0.
    if x_upper == BIG {
        if x <= 0.0 {
            x = 1.0;
        }
        while x_upper == BIG {
            x *= 1.0 + d;
            y = 1.0 - gamma_lower_regularized(a, x);
            if y < y0 {
                x_upper = x;
                y_lower = y;
                break;
            }
            d += d;
        }
    }

    // Interval search between the bounds.
    let mut dir = 0;
    d = 0.5;
    for _ in 0..400 {
        x = x_lower + d * (x_upper - x_lower);
        y = 1.0 - gamma_lower_regularized(a, x);

        let relative_width = (x_upper - x_lower) / (x_lower + x_upper);
        if relative_width.abs() < THRESHOLD {
            return x;
        }
        let relative_error = (y - y0) / y0;
        if relative_error.abs() < THRESHOLD {
            return x;
        }
        if x <= 0.0 {
            return 0.0;
        }

        if y >= y0 {
            x_lower = x;
            y_upper = y;
            if dir < 0 {
                dir = 0;
                d = 0.5;
            } else if dir > 1 {
                d = 0.5 * d + 0.5;
            } else {
                d = (y0 - y_lower) / (y_upper - y_lower);
            }
            dir += 1;
        } else {
            x_upper = x;
            y_lower = y;
            if dir > 0 {
                dir = 0;
                d = 0.5;
            } else if dir < -1 {
                d *= 0.5;
            } else {
                d = (y0 - y_lower) / (y_upper - y_lower);
            }
            dir -= 1;
        }
    }
    x
}
