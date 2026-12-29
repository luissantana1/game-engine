//! Character and stage files (spec 007, T-651): the definitions as JSON.
//!
//! The file's fields are the structs' fields. Points are `[x, y]`, enums
//! are words (`"pass_through"`), and numbers with decimals are turned into
//! [`Fx`] once, here: cut off (not rounded) at 1/65536, as
//! `Fx::from_ratio` does, which gives the same value on every machine.
//! This is the only place in the crate that touches floating point.

use std::fmt;

use serde::de::{self, DeserializeOwned, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::defaults::{CharacterDef, StageDef};
use crate::fx::{FRAC_BITS, Fx, Vec2Fx};
use crate::sim::Rules;
use crate::validate::{self, Problem};

/// Why a file can't be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataError {
    /// Not JSON, or a field that is missing, unknown or of the wrong kind.
    /// The message names it, with its line and column.
    Parse(String),
    /// Values that wouldn't work, each with its field.
    Invalid(Vec<Problem>),
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataError::Parse(e) => f.write_str(e),
            DataError::Invalid(problems) => {
                for (i, p) in problems.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "{p}")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for DataError {}

fn parse<T: DeserializeOwned>(
    json: &str,
    check: impl Fn(&T) -> Vec<Problem>,
) -> Result<T, DataError> {
    let def = serde_json::from_str(json).map_err(|e| DataError::Parse(e.to_string()))?;
    let problems = check(&def);
    if problems.is_empty() {
        Ok(def)
    } else {
        Err(DataError::Invalid(problems))
    }
}

/// Read and check a character file.
pub fn character(json: &str) -> Result<CharacterDef, DataError> {
    parse(json, validate::character)
}

/// Read and check a stage file.
pub fn stage(json: &str) -> Result<StageDef, DataError> {
    parse(json, validate::stage)
}

/// Write a definition as a file, short lists and boxes on one line.
pub fn to_json<T: Serialize>(def: &T) -> String {
    let pretty = serde_json::to_string_pretty(def).expect("definitions are plain data");
    let mut out = String::with_capacity(pretty.len());
    let mut open: Vec<usize> = Vec::new();
    for ch in pretty.chars() {
        out.push(ch);
        match ch {
            '[' | '{' => open.push(out.len() - 1),
            ']' | '}' => {
                let start = open.pop().unwrap_or(0);
                let words: Vec<&str> = out[start..].split_whitespace().collect();
                let line = words.join(" ").replace("[ ", "[").replace(" ]", "]");
                if line.len() <= 80 {
                    out.truncate(start);
                    out.push_str(&line);
                }
            }
            _ => {}
        }
    }
    out.push('\n');
    out
}

/// A fingerprint of everything a match runs with. Players must have the
/// same one: `MatchState::rules_hash` carries it, so a session compares it.
pub fn fingerprint(rules: &Rules) -> u64 {
    // The derived `Debug` output has every field, and `Fx` prints exactly.
    let mut h = ecs_core::StableHasher::new();
    h.write_bytes(format!("{rules:?}").as_bytes());
    h.finish()
}

impl<'de> Deserialize<'de> for Fx {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fx, D::Error> {
        struct Number;
        impl Visitor<'_> for Number {
            type Value = Fx;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number between -32768 and 32767")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Fx, E> {
                if v > -32768.0 && v < 32767.0 {
                    // Scaling by a power of two is exact; the cast cuts off.
                    Ok(Fx::from_raw((v * (1u32 << FRAC_BITS) as f64) as i32))
                } else {
                    Err(E::invalid_value(de::Unexpected::Float(v), &self))
                }
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Fx, E> {
                self.visit_f64(v as f64)
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Fx, E> {
                self.visit_f64(v as f64)
            }
        }
        d.deserialize_any(Number)
    }
}

impl Serialize for Fx {
    /// The shortest decimal that reads back as the same value.
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let raw = self.raw() as i64;
        let (size, sign) = (raw.abs(), raw.signum());
        for digits in 0..=16 {
            let ten = 10i128.pow(digits);
            let up = (size as i128 * ten + (1 << FRAC_BITS) - 1) >> FRAC_BITS;
            if (up << FRAC_BITS) / ten == size as i128 {
                return if digits == 0 {
                    s.serialize_i64(sign * up as i64)
                } else {
                    s.serialize_f64(sign as f64 * up as f64 / ten as f64)
                };
            }
        }
        // Not reached: 16 digits write any 1/65536th exactly.
        s.serialize_f64(raw as f64 / (1u32 << FRAC_BITS) as f64)
    }
}

impl<'de> Deserialize<'de> for Vec2Fx {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Vec2Fx, D::Error> {
        let [x, y] = <[Fx; 2]>::deserialize(d)?;
        Ok(Vec2Fx::new(x, y))
    }
}

impl Serialize for Vec2Fx {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        [self.x, self.y].serialize(s)
    }
}
