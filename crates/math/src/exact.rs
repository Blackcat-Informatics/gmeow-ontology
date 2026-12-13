// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Exact quantities and unit-interval masses for validation and weighted model counting.
//! PurRDF owns rational reduction and arithmetic. The same input, exponent and retained
//! component limits apply at every query, RDF and result boundary.

use std::fmt;

use gmeow_errors::{Diag, Result};
use purrdf::xsd::{
    self, XsdValue,
    exact::{Decimal, Integer, Rational},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::{DecimalParse, ExactInput, ExactResourceLimit, RationalDomain};

/// Maximum bytes in one numeric token, including a signed numerator or denominator.
/// A retained 256-limb component requires at most 4,933 decimal digits on the wire.
pub const MAX_NUMERIC_BYTES: usize = 8192;
/// A scientific-notation token may shift its decimal point by this many places.
pub const MAX_DECIMAL_EXPONENT: u32 = 4096;
/// Maximum 64-bit limbs retained per normalized component. Bounding both operands
/// also bounds temporary products and cross-multiplication during comparisons.
pub const MAX_RATIONAL_LIMBS: u64 = 256;

fn limit(detail: String) -> Diag {
    Diag::of_kind(ExactResourceLimit::new(detail))
}

fn token(text: &str) -> Result<&str> {
    if text.len() > MAX_NUMERIC_BYTES {
        return Err(limit(format!(
            "numeric input exceeds the {MAX_NUMERIC_BYTES}-byte limit"
        )));
    }
    Ok(text.trim())
}

fn invalid(error: impl std::error::Error + Send + Sync + 'static) -> Diag {
    Diag::of_kind(ExactInput::caused_by(error.to_string(), error))
}

/// Reduced signed fraction with a positive denominator and arbitrary-precision
/// components admitted under [`MAX_RATIONAL_LIMBS`].
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ExactRational(Rational);

impl ExactRational {
    fn admit(value: Rational) -> Result<Self> {
        if value.limb_len() > MAX_RATIONAL_LIMBS {
            return Err(limit(format!(
                "reduced rational exceeds {MAX_RATIONAL_LIMBS} limbs per component"
            )));
        }
        Ok(Self(value))
    }

    /// Normalize signed integer components, including a negative denominator.
    ///
    /// # Errors
    /// Refuses malformed integers, zero denominators and resource excess.
    pub fn from_ratio(numerator: &str, denominator: &str) -> Result<Self> {
        let numerator = token(numerator)?.parse::<Integer>().map_err(invalid)?;
        let denominator = token(denominator)?.parse::<Integer>().map_err(invalid)?;
        Self::admit(Rational::new(numerator, denominator).map_err(invalid)?)
    }

    /// Read a decimal token, optionally followed by a signed base-ten exponent.
    ///
    /// # Errors
    /// Refuses malformed tokens and non-finite or over-budget values before
    /// constructing an unbounded power of ten.
    pub fn parse_decimal(lexical: &str) -> Result<Self> {
        let text = token(lexical)?;
        let (mantissa, exponent) = match text.split_once(['e', 'E']) {
            Some((mantissa, power)) => {
                let exponent = power.parse::<i32>().map_err(|error| {
                    use std::num::IntErrorKind::{NegOverflow, PosOverflow};
                    if matches!(error.kind(), PosOverflow | NegOverflow) {
                        Diag::of_kind(ExactResourceLimit::caused_by(
                            format!("decimal exponent exceeds ±{MAX_DECIMAL_EXPONENT}"),
                            error,
                        ))
                    } else {
                        invalid(error)
                    }
                })?;
                if exponent.unsigned_abs() > MAX_DECIMAL_EXPONENT {
                    return Err(limit(format!(
                        "decimal exponent exceeds ±{MAX_DECIMAL_EXPONENT}"
                    )));
                }
                (mantissa, exponent)
            }
            None => (text, 0),
        };
        if mantissa.trim() != mantissa {
            return Err(Diag::of_kind(DecimalParse {
                detail: "white space within decimal token".into(),
            }));
        }
        let decimal = mantissa.parse::<Decimal>().map_err(invalid)?;
        let value = Rational::from_decimal(&decimal);
        if exponent == 0 {
            return Self::admit(value);
        }
        let power = Rational::from_integer(Integer::from_i128(10).pow(exponent.unsigned_abs()));
        Self::admit(if exponent.is_negative() {
            value.checked_div(&power).map_err(invalid)?
        } else {
            &value * &power
        })
    }

    /// Read an RDF numeric literal under its declared datatype. Integer and decimal
    /// values remain exact. A finite float or double contributes its exact dyadic value.
    ///
    /// # Errors
    /// Refuses unsupported or malformed datatypes, non-finite numbers, underflow
    /// from a nonzero significand to zero, and over-budget inputs or components.
    pub fn from_literal(lexical: &str, datatype: &str) -> Result<Self> {
        let text = token(lexical)?;
        let parsed = xsd::parse_by_iri(text, datatype).map_err(invalid)?;
        let value = match parsed {
            Some(XsdValue::Integer { value, .. }) => Rational::from_integer(value),
            Some(XsdValue::Decimal(value)) => Rational::from_decimal(&value),
            Some(XsdValue::Float(value)) => Rational::from_f32(value).map_err(invalid)?,
            Some(XsdValue::Double(value)) => Rational::from_f64(value).map_err(invalid)?,
            _ => {
                return Err(Diag::of_kind(DecimalParse {
                    detail: format!("expected a numeric literal, found <{datatype}>"),
                }));
            }
        };
        if value.is_zero()
            && text
                .split_once(['e', 'E'])
                .map_or(text, |(m, _)| m)
                .bytes()
                .any(|b| matches!(b, b'1'..=b'9'))
        {
            return Err(Diag::of_kind(RationalDomain {
                detail: format!("nonzero numeric literal underflows to zero in <{datatype}>"),
            }));
        }
        Self::admit(value)
    }

    /// The additive identity.
    #[must_use]
    pub const fn zero() -> Self {
        Self(Rational::ZERO)
    }

    /// The multiplicative identity.
    #[must_use]
    pub const fn one() -> Self {
        Self(Rational::ONE)
    }

    /// Whether this value is exactly zero.
    #[must_use]
    pub const fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    /// The signed reduced numerator.
    #[must_use]
    pub const fn numerator(&self) -> &Integer {
        self.0.numerator()
    }

    /// The positive reduced denominator.
    #[must_use]
    pub const fn denominator(&self) -> &Integer {
        self.0.denominator()
    }

    /// Sum two values exactly.
    ///
    /// # Errors
    /// Refuses a reduced result exceeding [`MAX_RATIONAL_LIMBS`].
    pub fn checked_add(&self, other: &Self) -> Result<Self> {
        Self::admit(&self.0 + &other.0)
    }
}

impl fmt::Display for ExactRational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A probability in the closed unit interval. The result wire carries canonical
/// base-ten integer strings, including `"0"/"1"` and `"1"/"1"` at the endpoints.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Probability(ExactRational);

impl TryFrom<ExactRational> for Probability {
    type Error = Diag;

    fn try_from(value: ExactRational) -> Result<Self> {
        if value < ExactRational::zero() || value > ExactRational::one() {
            return Err(Diag::of_kind(RationalDomain {
                detail: "probability must be in [0, 1]".to_owned(),
            }));
        }
        Ok(Self(value))
    }
}

impl Probability {
    /// The certain outcome.
    #[must_use]
    pub const fn one() -> Self {
        Self(ExactRational::one())
    }

    /// The exact mass, including both endpoints.
    #[must_use]
    pub const fn value(&self) -> &ExactRational {
        &self.0
    }

    /// The complementary probability. Subtracting the numerator from its
    /// denominator cannot increase the component bound.
    #[must_use]
    pub fn complement(&self) -> Self {
        Self(ExactRational(&Rational::ONE - &self.value().0))
    }

    /// Multiply independent masses.
    ///
    /// # Errors
    /// Refuses a reduced product exceeding [`MAX_RATIONAL_LIMBS`].
    pub fn checked_mul(&self, other: &Self) -> Result<Self> {
        ExactRational::admit(&self.value().0 * &other.value().0).map(Self)
    }
}

impl fmt::Display for Probability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fraction {
    numerator: String,
    denominator: String,
}

impl Serialize for Probability {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        Fraction {
            numerator: self.0.numerator().to_string(),
            denominator: self.0.denominator().to_string(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Probability {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error;
        let Fraction {
            numerator,
            denominator,
        } = Fraction::deserialize(deserializer)?;
        let value =
            ExactRational::from_ratio(&numerator, &denominator).map_err(D::Error::custom)?;
        if value.numerator().to_string() != numerator
            || value.denominator().to_string() != denominator
        {
            return Err(D::Error::custom("expected a canonical reduced probability"));
        }
        Self::try_from(value).map_err(D::Error::custom)
    }
}
