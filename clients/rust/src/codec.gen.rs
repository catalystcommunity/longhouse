//! Generated self-contained canonical-CBOR codec from CSIL specification.
//!
//! CSIL is the CBOR Service Interface Language; this codec owns the payload
//! wire (a CBOR map keyed by the verbatim CSIL field name in canonical RFC
//! 8949 order) so the generated types need no serde derive. One
//! `encode_`/`decode_` pair is emitted per record type.
#![allow(dead_code, clippy::vec_init_then_push, clippy::let_unit_value)]

use super::types::*;

/// A decode failure: the CBOR was malformed or did not match the expected shape.
#[derive(Debug, Clone, PartialEq)]
pub struct CsilCborError(pub String);

impl std::fmt::Display for CsilCborError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CsilCborError {}

/// A minimal canonical-CBOR value tree: a closed set of variants the generated codec
/// builds and walks. A map is an ordered list of pairs, so the encoder controls the
/// wire order of a record's keys explicitly (laid down in canonical order).
#[derive(Debug, Clone, PartialEq)]
pub enum CsilCborValue {
    Uint(u64),
    Int(i64),
    Bool(bool),
    Float(f64),
    Null,
    Text(String),
    Bytes(Vec<u8>),
    Array(Vec<CsilCborValue>),
    Map(Vec<(CsilCborValue, CsilCborValue)>),
    Tag(u64, Box<CsilCborValue>),
}

fn cbor_int(x: i64) -> CsilCborValue {
    CsilCborValue::Int(x)
}
fn cbor_uint(x: u64) -> CsilCborValue {
    CsilCborValue::Uint(x)
}
fn cbor_float(x: f64) -> CsilCborValue {
    CsilCborValue::Float(x)
}
fn cbor_bool(x: bool) -> CsilCborValue {
    CsilCborValue::Bool(x)
}
fn cbor_text(x: &str) -> CsilCborValue {
    CsilCborValue::Text(x.to_string())
}
fn cbor_bytes(x: &[u8]) -> CsilCborValue {
    CsilCborValue::Bytes(x.to_vec())
}

/// Serialize a value tree to canonical CBOR bytes.
fn cbor_encode(v: &CsilCborValue) -> Vec<u8> {
    let mut out = Vec::new();
    cbor_enc(v, &mut out);
    out
}

fn cbor_head(major: u8, n: u64, out: &mut Vec<u8>) {
    let mt = major << 5;
    if n < 24 {
        out.push(mt | n as u8);
    } else if n < 0x100 {
        out.push(mt | 24);
        out.push(n as u8);
    } else if n < 0x10000 {
        out.push(mt | 25);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else if n < 0x1_0000_0000 {
        out.push(mt | 26);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    } else {
        out.push(mt | 27);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

fn cbor_enc(v: &CsilCborValue, out: &mut Vec<u8>) {
    match v {
        CsilCborValue::Uint(x) => cbor_head(0, *x, out),
        // A non-negative `Int` rides major type 0 so it is byte-identical to a `Uint`
        // of the same magnitude; only a genuinely negative value uses major type 1.
        CsilCborValue::Int(x) => {
            if *x >= 0 {
                cbor_head(0, *x as u64, out);
            } else {
                cbor_head(1, (-(*x + 1)) as u64, out);
            }
        }
        CsilCborValue::Bool(x) => out.push(if *x { 0xf5 } else { 0xf4 }),
        CsilCborValue::Null => out.push(0xf6),
        CsilCborValue::Float(x) => {
            out.push(0xfb);
            out.extend_from_slice(&x.to_bits().to_be_bytes());
        }
        CsilCborValue::Text(s) => {
            let bytes = s.as_bytes();
            cbor_head(3, bytes.len() as u64, out);
            out.extend_from_slice(bytes);
        }
        CsilCborValue::Bytes(b) => {
            cbor_head(2, b.len() as u64, out);
            out.extend_from_slice(b);
        }
        CsilCborValue::Array(items) => {
            cbor_head(4, items.len() as u64, out);
            for item in items {
                cbor_enc(item, out);
            }
        }
        CsilCborValue::Map(entries) => {
            cbor_head(5, entries.len() as u64, out);
            for (k, val) in entries {
                cbor_enc(k, out);
                cbor_enc(val, out);
            }
        }
        CsilCborValue::Tag(num, inner) => {
            cbor_head(6, *num, out);
            cbor_enc(inner, out);
        }
    }
}

/// Parse a full CBOR item and reject trailing bytes, so a payload that is not
/// exactly one value is an error rather than a silently-truncated read.
fn cbor_decode(b: &[u8]) -> Result<CsilCborValue, CsilCborError> {
    let mut pos = 0usize;
    let v = cbor_dec(b, &mut pos, 0)?;
    if pos != b.len() {
        return Err(CsilCborError(format!(
            "csil cbor: {} trailing bytes",
            b.len() - pos
        )));
    }
    Ok(v)
}

fn cbor_read_arg(b: &[u8], pos: &mut usize, low: u8) -> Result<u64, CsilCborError> {
    if low < 24 {
        *pos += 1;
        return Ok(low as u64);
    }
    let width = match low {
        24 => 1usize,
        25 => 2,
        26 => 4,
        27 => 8,
        _ => {
            return Err(CsilCborError(format!(
                "csil cbor: reserved additional info {low}"
            )));
        }
    };
    let bytes = pos
        .checked_add(1)
        .and_then(|start| b.get(start..start.checked_add(width)?))
        .ok_or_else(|| CsilCborError("csil cbor: truncated argument".to_string()))?;
    let mut v = 0u64;
    for &byte in bytes {
        v = (v << 8) | byte as u64;
    }
    *pos += 1 + width;
    Ok(v)
}

/// Whether the item head at `at` uses the shortest argument for its value or
/// length (RFC 8949 section 4.2.1). A map key with a longer head has a second byte
/// form, and the canonical order check could then accept a map that no canonical
/// encoder writes. Floats and simple values (major type 7) are not checked here,
/// and a truncated head is left to the decoder to report.
fn cbor_head_is_shortest(b: &[u8], at: usize) -> bool {
    let Some(&ib) = b.get(at) else {
        return true;
    };
    let (major, low) = (ib >> 5, ib & 0x1f);
    let width = match low {
        24 => 1usize,
        25 => 2,
        26 => 4,
        27 => 8,
        _ => return true,
    };
    if major == 7 {
        return true;
    }
    let Some(bytes) = b.get(at + 1..at + 1 + width) else {
        return true;
    };
    let value = bytes.iter().fold(0u64, |v, &byte| (v << 8) | byte as u64);
    match width {
        1 => value >= 24,
        2 => value > 0xff,
        4 => value > 0xffff,
        _ => value > 0xffff_ffff,
    }
}

/// The most elements a decoded array or map reserves before it reads them. The
/// declared length is checked against the remaining input, but one input byte can
/// become a much larger value, so reserving the full declared length lets a small
/// frame reserve a large multiple of its size at every nesting level. Past this
/// bound, the vector grows only as elements are actually read.
const CSIL_CBOR_PREALLOC_LIMIT: usize = 1024;

/// The `len` bytes at `start`, or `None` when the input is shorter. `get` is
/// used instead of indexing so a bad length can never panic.
fn cbor_take(b: &[u8], start: usize, len: u64) -> Option<&[u8]> {
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    b.get(start..end)
}

/// Widen an IEEE 754 half-precision value (RFC 8949 Appendix D) exactly to binary64.
fn cbor_half_to_f64(half: u16) -> f64 {
    let exp = (half >> 10) & 0x1f;
    let mant = f64::from(half & 0x3ff);
    let magnitude = match exp {
        0 => mant * 2f64.powi(-24),
        31 if mant == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (mant + 1024.0) * 2f64.powi(i32::from(exp) - 25),
    };
    if half & 0x8000 != 0 {
        -magnitude
    } else {
        magnitude
    }
}

fn cbor_dec(b: &[u8], pos: &mut usize, depth: usize) -> Result<CsilCborValue, CsilCborError> {
    if depth > 64 {
        return Err(CsilCborError(
            "csil cbor: nesting limit exceeded".to_string(),
        ));
    }
    let Some(&ib) = b.get(*pos) else {
        return Err(CsilCborError(
            "csil cbor: unexpected end of input".to_string(),
        ));
    };
    let major = ib >> 5;
    let low = ib & 0x1f;
    if major == 7 {
        return match low {
            20 => {
                *pos += 1;
                Ok(CsilCborValue::Bool(false))
            }
            21 => {
                *pos += 1;
                Ok(CsilCborValue::Bool(true))
            }
            22 | 23 => {
                *pos += 1;
                Ok(CsilCborValue::Null)
            }
            25 => {
                let bits = cbor_read_arg(b, pos, low)?;
                Ok(CsilCborValue::Float(cbor_half_to_f64(bits as u16)))
            }
            26 => {
                let bits = cbor_read_arg(b, pos, low)?;
                Ok(CsilCborValue::Float(f32::from_bits(bits as u32) as f64))
            }
            27 => {
                let bits = cbor_read_arg(b, pos, low)?;
                Ok(CsilCborValue::Float(f64::from_bits(bits)))
            }
            _ => Err(CsilCborError(format!(
                "csil cbor: unsupported simple value {low}"
            ))),
        };
    }
    let arg = cbor_read_arg(b, pos, low)?;
    match major {
        0 => Ok(CsilCborValue::Uint(arg)),
        1 => {
            if arg > i64::MAX as u64 {
                return Err(CsilCborError(
                    "csil cbor: negative integer out of range".to_string(),
                ));
            }
            Ok(CsilCborValue::Int(-1 - arg as i64))
        }
        2 => {
            let slice = cbor_take(b, *pos, arg)
                .ok_or_else(|| CsilCborError("csil cbor: truncated byte string".to_string()))?;
            *pos += slice.len();
            Ok(CsilCborValue::Bytes(slice.to_vec()))
        }
        3 => {
            let slice = cbor_take(b, *pos, arg)
                .ok_or_else(|| CsilCborError("csil cbor: truncated text string".to_string()))?;
            let s = std::str::from_utf8(slice)
                .map_err(|e| CsilCborError(format!("csil cbor: invalid utf-8: {e}")))?
                .to_string();
            *pos += slice.len();
            Ok(CsilCborValue::Text(s))
        }
        4 => {
            if arg > b.len().saturating_sub(*pos) as u64 {
                return Err(CsilCborError(
                    "csil cbor: array length exceeds remaining input".to_string(),
                ));
            }
            let n = arg as usize;
            let mut items = Vec::with_capacity(n.min(CSIL_CBOR_PREALLOC_LIMIT));
            for _ in 0..n {
                items.push(cbor_dec(b, pos, depth + 1)?);
            }
            Ok(CsilCborValue::Array(items))
        }
        5 => {
            if arg > b.len().saturating_sub(*pos) as u64 {
                return Err(CsilCborError(
                    "csil cbor: map length exceeds remaining input".to_string(),
                ));
            }
            let n = arg as usize;
            let mut entries = Vec::with_capacity(n.min(CSIL_CBOR_PREALLOC_LIMIT));
            for _ in 0..n {
                if !cbor_head_is_shortest(b, *pos) {
                    return Err(CsilCborError(
                        "csil cbor: map key is not in shortest form".to_string(),
                    ));
                }
                let k = cbor_dec(b, pos, depth + 1)?;
                let val = cbor_dec(b, pos, depth + 1)?;
                entries.push((k, val));
            }
            Ok(CsilCborValue::Map(entries))
        }
        6 => {
            let inner = cbor_dec(b, pos, depth + 1)?;
            Ok(CsilCborValue::Tag(arg, Box::new(inner)))
        }
        _ => Err(CsilCborError(format!(
            "csil cbor: unexpected major type {major}"
        ))),
    }
}

/// Map a typed slice to a CBOR array via the per-element encoder.
fn cbor_enc_array<E>(
    xs: &[E],
    f: impl Fn(&E) -> Result<CsilCborValue, CsilCborError>,
) -> Result<CsilCborValue, CsilCborError> {
    xs.iter()
        .map(f)
        .collect::<Result<Vec<_>, _>>()
        .map(CsilCborValue::Array)
}

/// Map a typed map to a CBOR map with its entries in canonical order: the bytewise
/// order of each encoded key (RFC 8949 section 4.2.1). `HashMap` iteration order is
/// arbitrary, and a peer rejects a map whose keys are not in that order.
fn cbor_enc_map<K, V>(
    m: &std::collections::HashMap<K, V>,
    kf: impl Fn(&K) -> Result<CsilCborValue, CsilCborError>,
    vf: impl Fn(&V) -> Result<CsilCborValue, CsilCborError>,
) -> Result<CsilCborValue, CsilCborError> {
    let mut entries = m
        .iter()
        .map(|(k, v)| Ok((kf(k)?, vf(v)?)))
        .collect::<Result<Vec<_>, CsilCborError>>()?;
    entries.sort_by_cached_key(|(k, _)| cbor_encode(k));
    Ok(CsilCborValue::Map(entries))
}

fn cbor_dec_array<E>(
    v: &CsilCborValue,
    f: impl Fn(&CsilCborValue) -> Result<E, CsilCborError>,
) -> Result<Vec<E>, CsilCborError> {
    cbor_as_array(v)?.iter().map(f).collect()
}

/// Decode a dynamic map. Its keys must be in strictly ascending canonical order, so
/// each key is compared with the one before it only: one pass, no sort, and a key
/// that comes twice is refused too.
fn cbor_dec_map<K: std::cmp::Eq + std::hash::Hash, V>(
    v: &CsilCborValue,
    kf: impl Fn(&CsilCborValue) -> Result<K, CsilCborError>,
    vf: impl Fn(&CsilCborValue) -> Result<V, CsilCborError>,
) -> Result<std::collections::HashMap<K, V>, CsilCborError> {
    let entries = cbor_as_map(v)?;
    let mut out = std::collections::HashMap::with_capacity(entries.len());
    let mut previous: Option<Vec<u8>> = None;
    for (k, val) in entries {
        let key = cbor_encode(k);
        match previous.as_deref().map(|p| p.cmp(key.as_slice())) {
            Some(std::cmp::Ordering::Equal) => return Err(cbor_duplicate_key(k)),
            Some(std::cmp::Ordering::Greater) => {
                return Err(CsilCborError(
                    "csil cbor: map keys are not in canonical order".to_string(),
                ));
            }
            _ => {}
        }
        out.insert(kf(k)?, vf(val)?);
        previous = Some(key);
    }
    Ok(out)
}

fn cbor_duplicate_key(k: &CsilCborValue) -> CsilCborError {
    match k {
        CsilCborValue::Text(name) => CsilCborError(format!("csil cbor: duplicate key {name:?}")),
        other => CsilCborError(format!("csil cbor: duplicate key {other:?}")),
    }
}

/// Refuse a record map that names one key twice. Record fields may come in any
/// order, so a set of the encoded keys finds a repeat in one pass.
fn cbor_check_record(v: &CsilCborValue) -> Result<(), CsilCborError> {
    let entries = cbor_as_map(v)?;
    let mut seen = std::collections::HashSet::with_capacity(entries.len());
    for (k, _) in entries {
        if !seen.insert(cbor_encode(k)) {
            return Err(cbor_duplicate_key(k));
        }
    }
    Ok(())
}

fn cbor_map_get<'a>(v: &'a CsilCborValue, key: &str) -> Option<&'a CsilCborValue> {
    if let CsilCborValue::Map(entries) = v {
        for (k, val) in entries {
            if matches!(k, CsilCborValue::Text(name) if name == key) {
                return Some(val);
            }
        }
    }
    None
}

fn cbor_expect_value(v: &CsilCborValue, expected: &CsilCborValue) -> Result<(), CsilCborError> {
    if v == expected {
        Ok(())
    } else {
        Err(CsilCborError(format!(
            "csil cbor: expected literal {expected:?}, got {v:?}"
        )))
    }
}

fn cbor_require<'a>(v: &'a CsilCborValue, key: &str) -> Result<&'a CsilCborValue, CsilCborError> {
    cbor_map_get(v, key).ok_or_else(|| CsilCborError(format!("csil cbor: missing field {key:?}")))
}

fn cbor_as_i64(v: &CsilCborValue) -> Result<i64, CsilCborError> {
    match v {
        CsilCborValue::Uint(x) => i64::try_from(*x)
            .map_err(|_| CsilCborError("csil cbor: integer overflows i64".to_string())),
        CsilCborValue::Int(x) => Ok(*x),
        _ => Err(CsilCborError("csil cbor: expected integer".to_string())),
    }
}

fn cbor_as_u64(v: &CsilCborValue) -> Result<u64, CsilCborError> {
    match v {
        CsilCborValue::Uint(x) => Ok(*x),
        CsilCborValue::Int(x) if *x >= 0 => Ok(*x as u64),
        CsilCborValue::Int(_) => Err(CsilCborError(
            "csil cbor: negative integer where unsigned expected".to_string(),
        )),
        _ => Err(CsilCborError(
            "csil cbor: expected unsigned integer".to_string(),
        )),
    }
}

fn cbor_as_f64(v: &CsilCborValue) -> Result<f64, CsilCborError> {
    match v {
        CsilCborValue::Float(x) => Ok(*x),
        CsilCborValue::Uint(x) => Ok(*x as f64),
        CsilCborValue::Int(x) => Ok(*x as f64),
        _ => Err(CsilCborError("csil cbor: expected float".to_string())),
    }
}

fn cbor_as_bool(v: &CsilCborValue) -> Result<bool, CsilCborError> {
    match v {
        CsilCborValue::Bool(b) => Ok(*b),
        _ => Err(CsilCborError("csil cbor: expected bool".to_string())),
    }
}

fn cbor_as_text(v: &CsilCborValue) -> Result<String, CsilCborError> {
    match v {
        CsilCborValue::Text(s) => Ok(s.clone()),
        _ => Err(CsilCborError("csil cbor: expected text".to_string())),
    }
}

fn cbor_as_bytes(v: &CsilCborValue) -> Result<Vec<u8>, CsilCborError> {
    match v {
        CsilCborValue::Bytes(b) => Ok(b.clone()),
        _ => Err(CsilCborError("csil cbor: expected byte string".to_string())),
    }
}

fn cbor_as_array(v: &CsilCborValue) -> Result<&[CsilCborValue], CsilCborError> {
    match v {
        CsilCborValue::Array(a) => Ok(a),
        _ => Err(CsilCborError("csil cbor: expected array".to_string())),
    }
}

fn cbor_as_map(v: &CsilCborValue) -> Result<&[(CsilCborValue, CsilCborValue)], CsilCborError> {
    match v {
        CsilCborValue::Map(m) => Ok(m),
        _ => Err(CsilCborError("csil cbor: expected map".to_string())),
    }
}

fn csil_rt_enc_timestamp(t: &time::OffsetDateTime) -> Result<CsilCborValue, CsilCborError> {
    let out_of_range = || CsilCborError("csil cbor: timestamp outside UTC years 0001-9999".into());
    // `to_offset` panics when the shifted instant leaves the `time` range.
    let utc = t
        .checked_to_offset(time::UtcOffset::UTC)
        .filter(|utc| (1..=9999).contains(&utc.year()))
        .ok_or_else(out_of_range)?;
    let mut text = utc
        .format(&time::format_description::well_known::Rfc3339)
        .map_err(|_| out_of_range())?;
    // Keep the wire spelling used by earlier Rust releases (3, 6, or 9 fractional digits).
    if let Some(point) = text.find('.') {
        let end = text.len().saturating_sub(1); // final Z
        let digits = end.saturating_sub(point + 1);
        let padding = match digits % 3 {
            1 => "00",
            2 => "0",
            _ => "",
        };
        text.insert_str(end, padding);
    }
    Ok(CsilCborValue::Tag(0, Box::new(CsilCborValue::Text(text))))
}

pub(super) fn csil_parse_timestamp(s: &str) -> Result<time::OffsetDateTime, CsilCborError> {
    let invalid = || CsilCborError(format!("csil cbor: invalid timestamp {s:?}"));
    let b = s.as_bytes();
    // Every field is read by position so that no parser leniency (space separator,
    // offsets without a colon, rounding of a leap second) can widen the wire form.
    let field = |from: usize, len: usize| -> Result<u32, CsilCborError> {
        b.get(from..from + len)
            .and_then(|part| {
                part.iter().try_fold(0u32, |n, c| {
                    c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0'))
                })
            })
            .ok_or_else(invalid)
    };
    let at = |i: usize| b.get(i).copied();
    if b.len() < 20
        || at(4) != Some(b'-')
        || at(7) != Some(b'-')
        || !matches!(at(10), Some(b'T' | b't'))
        || at(13) != Some(b':')
        || at(16) != Some(b':')
    {
        return Err(invalid());
    }
    let (year, month, day) = (field(0, 4)?, field(5, 2)?, field(8, 2)?);
    // A written year 0000 is refused even when the offset carries it into 0001.
    if year == 0 {
        return Err(invalid());
    }
    let (hour, minute, second) = (field(11, 2)?, field(14, 2)?, field(17, 2)?);
    let mut pos = 19;
    let mut nanos = 0;
    if at(pos) == Some(b'.') {
        let digits = b
            .get(pos + 1..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if !(1..=9).contains(&digits) {
            return Err(invalid());
        }
        nanos = field(pos + 1, digits)? * 10u32.pow(9 - digits as u32);
        pos += 1 + digits;
    }
    let offset = match b.get(pos..).unwrap_or_default() {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let (h, m) = (field(pos + 1, 2)?, field(pos + 4, 2)?);
            if h > 23 || m > 59 {
                return Err(invalid());
            }
            let total = (h * 3600 + m * 60) as i32;
            // A `match`, because rustfmt's 2021 and 2024 styles lay out a short
            // `if`/`else` tail differently.
            match *sign {
                b'-' => -total,
                _ => total,
            }
        }
        _ => return Err(invalid()),
    };
    let month = u8::try_from(month)
        .ok()
        .and_then(|m| time::Month::try_from(m).ok())
        .ok_or_else(invalid)?;
    let date =
        time::Date::from_calendar_date(year as i32, month, day as u8).map_err(|_| invalid())?;
    // `Time` refuses hour 24, minute 60, and second 60, so a leap second is an error.
    let clock = time::Time::from_hms_nano(hour as u8, minute as u8, second as u8, nanos)
        .map_err(|_| invalid())?;
    let offset = time::UtcOffset::from_whole_seconds(offset).map_err(|_| invalid())?;
    time::PrimitiveDateTime::new(date, clock)
        .assume_offset(offset)
        .checked_to_offset(time::UtcOffset::UTC)
        .filter(|utc| (1..=9999).contains(&utc.year()))
        .ok_or_else(|| CsilCborError("timestamp outside UTC years 0001-9999".into()))
}

fn csil_as_timestamp(v: &CsilCborValue) -> Result<time::OffsetDateTime, CsilCborError> {
    let CsilCborValue::Tag(0, inner) = v else {
        return Err(CsilCborError(
            "csil cbor: expected CBOR tag 0 timestamp".to_string(),
        ));
    };
    let CsilCborValue::Text(s) = inner.as_ref() else {
        return Err(CsilCborError(
            "csil cbor: timestamp content must be text".to_string(),
        ));
    };
    csil_parse_timestamp(s)
}

/// Build the canonical CBOR value tree for a House.
fn csil_enc_house(csil_v: &House) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a House from a decoded CBOR value tree.
fn csil_dec_house(csil_root: &CsilCborValue) -> Result<House, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(House {
        house_id,
        name,
        description,
        created_at,
        updated_at,
    })
}

/// Encode a House to canonical CSIL CBOR bytes.
pub fn encode_house(csil_v: &House) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_house(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a House.
pub fn decode_house(csil_data: &[u8]) -> Result<House, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_house(&csil_root)
}

/// Build the canonical CBOR value tree for a Member.
fn csil_enc_member(csil_v: &Member) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(13);
    if let Some(csil_inner) = &csil_v.email {
        csil_entries.push((cbor_text("email"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.handle {
        csil_entries.push((cbor_text("handle"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    if let Some(csil_inner) = &csil_v.avatar_url {
        csil_entries.push((cbor_text("avatar_url"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.last_seen_at {
        csil_entries.push((
            cbor_text("last_seen_at"),
            csil_rt_enc_timestamp(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.deactivated_at {
        csil_entries.push((
            cbor_text("deactivated_at"),
            csil_rt_enc_timestamp(csil_inner)?,
        ));
    }
    csil_entries.push((
        cbor_text("linkkeys_domain"),
        cbor_text(&csil_v.linkkeys_domain),
    ));
    csil_entries.push((
        cbor_text("linkkeys_user_id"),
        cbor_text(&csil_v.linkkeys_user_id),
    ));
    if let Some(csil_inner) = &csil_v.cached_public_key {
        csil_entries.push((cbor_text("cached_public_key"), cbor_bytes(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Member from a decoded CBOR value tree.
fn csil_dec_member(csil_root: &CsilCborValue) -> Result<Member, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let linkkeys_domain = {
        let csil_field = cbor_require(csil_root, "linkkeys_domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let linkkeys_user_id = {
        let csil_field = cbor_require(csil_root, "linkkeys_user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let email = match cbor_map_get(csil_root, "email") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let avatar_url = match cbor_map_get(csil_root, "avatar_url") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let handle = match cbor_map_get(csil_root, "handle") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let cached_public_key = match cbor_map_get(csil_root, "cached_public_key") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bytes;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let last_seen_at = match cbor_map_get(csil_root, "last_seen_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let deactivated_at = match cbor_map_get(csil_root, "deactivated_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(Member {
        member_id,
        house_id,
        linkkeys_domain,
        linkkeys_user_id,
        display_name,
        email,
        avatar_url,
        handle,
        cached_public_key,
        created_at,
        updated_at,
        last_seen_at,
        deactivated_at,
    })
}

/// Encode a Member to canonical CSIL CBOR bytes.
pub fn encode_member(csil_v: &Member) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Member.
pub fn decode_member(csil_data: &[u8]) -> Result<Member, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member(&csil_root)
}

/// Build the canonical CBOR value tree for a TrustedDomain.
fn csil_enc_trusted_domain(csil_v: &TrustedDomain) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("trusted_domain_id"),
        cbor_text(&csil_v.trusted_domain_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TrustedDomain from a decoded CBOR value tree.
fn csil_dec_trusted_domain(csil_root: &CsilCborValue) -> Result<TrustedDomain, CsilCborError> {
    cbor_check_record(csil_root)?;
    let trusted_domain_id = {
        let csil_field = cbor_require(csil_root, "trusted_domain_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(TrustedDomain {
        trusted_domain_id,
        house_id,
        domain,
        created_at,
    })
}

/// Encode a TrustedDomain to canonical CSIL CBOR bytes.
pub fn encode_trusted_domain(csil_v: &TrustedDomain) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_trusted_domain(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TrustedDomain.
pub fn decode_trusted_domain(csil_data: &[u8]) -> Result<TrustedDomain, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_trusted_domain(&csil_root)
}

/// Build the canonical CBOR value tree for a Role.
fn csil_enc_role(csil_v: &Role) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(6);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    csil_entries.push((cbor_text("role_id"), cbor_text(&csil_v.role_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Role from a decoded CBOR value tree.
fn csil_dec_role(csil_root: &CsilCborValue) -> Result<Role, CsilCborError> {
    cbor_check_record(csil_root)?;
    let role_id = {
        let csil_field = cbor_require(csil_root, "role_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Role {
        role_id,
        house_id,
        name,
        description,
        created_at,
        updated_at,
    })
}

/// Encode a Role to canonical CSIL CBOR bytes.
pub fn encode_role(csil_v: &Role) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_role(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Role.
pub fn decode_role(csil_data: &[u8]) -> Result<Role, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_role(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberRole.
fn csil_enc_member_role(csil_v: &MemberRole) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("role_id"), cbor_text(&csil_v.role_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberRole from a decoded CBOR value tree.
fn csil_dec_member_role(csil_root: &CsilCborValue) -> Result<MemberRole, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let role_id = {
        let csil_field = cbor_require(csil_root, "role_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(MemberRole {
        member_id,
        role_id,
        created_at,
    })
}

/// Encode a MemberRole to canonical CSIL CBOR bytes.
pub fn encode_member_role(csil_v: &MemberRole) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_role(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberRole.
pub fn decode_member_role(csil_data: &[u8]) -> Result<MemberRole, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_role(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberAudit.
fn csil_enc_member_audit(csil_v: &MemberAudit) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(9);
    csil_entries.push((cbor_text("action"), cbor_text(&csil_v.action)));
    if let Some(csil_inner) = &csil_v.detail {
        csil_entries.push((cbor_text("detail"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("audit_id"), cbor_text(&csil_v.audit_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.target_id {
        csil_entries.push((cbor_text("target_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.target_type {
        csil_entries.push((cbor_text("target_type"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.actor_member_id {
        csil_entries.push((cbor_text("actor_member_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("subject_member_id"),
        cbor_text(&csil_v.subject_member_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberAudit from a decoded CBOR value tree.
fn csil_dec_member_audit(csil_root: &CsilCborValue) -> Result<MemberAudit, CsilCborError> {
    cbor_check_record(csil_root)?;
    let audit_id = {
        let csil_field = cbor_require(csil_root, "audit_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let subject_member_id = {
        let csil_field = cbor_require(csil_root, "subject_member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let actor_member_id = match cbor_map_get(csil_root, "actor_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let action = {
        let csil_field = cbor_require(csil_root, "action")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let target_type = match cbor_map_get(csil_root, "target_type") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let target_id = match cbor_map_get(csil_root, "target_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let detail = match cbor_map_get(csil_root, "detail") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(MemberAudit {
        audit_id,
        house_id,
        subject_member_id,
        actor_member_id,
        action,
        target_type,
        target_id,
        detail,
        created_at,
    })
}

/// Encode a MemberAudit to canonical CSIL CBOR bytes.
pub fn encode_member_audit(csil_v: &MemberAudit) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_audit(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberAudit.
pub fn decode_member_audit(csil_data: &[u8]) -> Result<MemberAudit, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_audit(&csil_root)
}

/// Build the canonical CBOR value tree for a Skill.
fn csil_enc_skill(csil_v: &Skill) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(6);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("skill_id"), cbor_text(&csil_v.skill_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Skill from a decoded CBOR value tree.
fn csil_dec_skill(csil_root: &CsilCborValue) -> Result<Skill, CsilCborError> {
    cbor_check_record(csil_root)?;
    let skill_id = {
        let csil_field = cbor_require(csil_root, "skill_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Skill {
        skill_id,
        house_id,
        name,
        description,
        created_at,
        updated_at,
    })
}

/// Encode a Skill to canonical CSIL CBOR bytes.
pub fn encode_skill(csil_v: &Skill) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_skill(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Skill.
pub fn decode_skill(csil_data: &[u8]) -> Result<Skill, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_skill(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberSkill.
fn csil_enc_member_skill(csil_v: &MemberSkill) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("skill_id"), cbor_text(&csil_v.skill_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberSkill from a decoded CBOR value tree.
fn csil_dec_member_skill(csil_root: &CsilCborValue) -> Result<MemberSkill, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let skill_id = {
        let csil_field = cbor_require(csil_root, "skill_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(MemberSkill {
        member_id,
        skill_id,
        created_at,
    })
}

/// Encode a MemberSkill to canonical CSIL CBOR bytes.
pub fn encode_member_skill(csil_v: &MemberSkill) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_skill(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberSkill.
pub fn decode_member_skill(csil_data: &[u8]) -> Result<MemberSkill, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_skill(&csil_root)
}

/// Build the canonical CBOR value tree for a GroupSkill.
fn csil_enc_group_skill(csil_v: &GroupSkill) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("group_id"), cbor_text(&csil_v.group_id)));
    csil_entries.push((cbor_text("skill_id"), cbor_text(&csil_v.skill_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a GroupSkill from a decoded CBOR value tree.
fn csil_dec_group_skill(csil_root: &CsilCborValue) -> Result<GroupSkill, CsilCborError> {
    cbor_check_record(csil_root)?;
    let group_id = {
        let csil_field = cbor_require(csil_root, "group_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let skill_id = {
        let csil_field = cbor_require(csil_root, "skill_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(GroupSkill {
        group_id,
        skill_id,
        created_at,
    })
}

/// Encode a GroupSkill to canonical CSIL CBOR bytes.
pub fn encode_group_skill(csil_v: &GroupSkill) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_group_skill(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a GroupSkill.
pub fn decode_group_skill(csil_data: &[u8]) -> Result<GroupSkill, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_group_skill(&csil_root)
}

/// Build the canonical CBOR value tree for a Group.
fn csil_enc_group(csil_v: &Group) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(6);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    csil_entries.push((cbor_text("group_id"), cbor_text(&csil_v.group_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Group from a decoded CBOR value tree.
fn csil_dec_group(csil_root: &CsilCborValue) -> Result<Group, CsilCborError> {
    cbor_check_record(csil_root)?;
    let group_id = {
        let csil_field = cbor_require(csil_root, "group_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Group {
        group_id,
        house_id,
        name,
        description,
        created_at,
        updated_at,
    })
}

/// Encode a Group to canonical CSIL CBOR bytes.
pub fn encode_group(csil_v: &Group) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_group(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Group.
pub fn decode_group(csil_data: &[u8]) -> Result<Group, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_group(&csil_root)
}

/// Build the canonical CBOR value tree for a GroupMember.
fn csil_enc_group_member(csil_v: &GroupMember) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("group_id"), cbor_text(&csil_v.group_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a GroupMember from a decoded CBOR value tree.
fn csil_dec_group_member(csil_root: &CsilCborValue) -> Result<GroupMember, CsilCborError> {
    cbor_check_record(csil_root)?;
    let group_id = {
        let csil_field = cbor_require(csil_root, "group_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(GroupMember {
        group_id,
        member_id,
        created_at,
    })
}

/// Encode a GroupMember to canonical CSIL CBOR bytes.
pub fn encode_group_member(csil_v: &GroupMember) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_group_member(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a GroupMember.
pub fn decode_group_member(csil_data: &[u8]) -> Result<GroupMember, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_group_member(&csil_root)
}

/// Build the canonical CBOR value tree for a Project.
fn csil_enc_project(csil_v: &Project) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(11);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    if let Some(csil_inner) = &csil_v.status {
        csil_entries.push((cbor_text("status"), csil_enc_project_status(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.category {
        csil_entries.push((cbor_text("category"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.personal {
        csil_entries.push((cbor_text("personal"), cbor_bool(*csil_inner)));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.visibility {
        csil_entries.push((cbor_text("visibility"), csil_enc_access_level(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.created_by_member_id {
        csil_entries.push((cbor_text("created_by_member_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Project from a decoded CBOR value tree.
fn csil_dec_project(csil_root: &CsilCborValue) -> Result<Project, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let category = match cbor_map_get(csil_root, "category") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let status = match cbor_map_get(csil_root, "status") {
        Some(csil_field) => {
            let csil_decode = csil_dec_project_status;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let visibility = match cbor_map_get(csil_root, "visibility") {
        Some(csil_field) => {
            let csil_decode = csil_dec_access_level;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_by_member_id = match cbor_map_get(csil_root, "created_by_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let personal = match cbor_map_get(csil_root, "personal") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Project {
        project_id,
        house_id,
        name,
        description,
        category,
        status,
        visibility,
        created_by_member_id,
        personal,
        created_at,
        updated_at,
    })
}

/// Encode a Project to canonical CSIL CBOR bytes.
pub fn encode_project(csil_v: &Project) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Project.
pub fn decode_project(csil_data: &[u8]) -> Result<Project, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectTask.
fn csil_enc_project_task(csil_v: &ProjectTask) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("position"), cbor_int(csil_v.position)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectTask from a decoded CBOR value tree.
fn csil_dec_project_task(csil_root: &CsilCborValue) -> Result<ProjectTask, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let position = {
        let csil_field = cbor_require(csil_root, "position")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(ProjectTask {
        project_id,
        task_id,
        position,
        created_at,
    })
}

/// Encode a ProjectTask to canonical CSIL CBOR bytes.
pub fn encode_project_task(csil_v: &ProjectTask) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_task(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectTask.
pub fn decode_project_task(csil_data: &[u8]) -> Result<ProjectTask, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_task(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectMember.
fn csil_enc_project_member(csil_v: &ProjectMember) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectMember from a decoded CBOR value tree.
fn csil_dec_project_member(csil_root: &CsilCborValue) -> Result<ProjectMember, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(ProjectMember {
        project_id,
        member_id,
        created_at,
    })
}

/// Encode a ProjectMember to canonical CSIL CBOR bytes.
pub fn encode_project_member(csil_v: &ProjectMember) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_member(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectMember.
pub fn decode_project_member(csil_data: &[u8]) -> Result<ProjectMember, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_member(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectOwner.
fn csil_enc_project_owner(csil_v: &ProjectOwner) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectOwner from a decoded CBOR value tree.
fn csil_dec_project_owner(csil_root: &CsilCborValue) -> Result<ProjectOwner, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(ProjectOwner {
        project_id,
        member_id,
        created_at,
    })
}

/// Encode a ProjectOwner to canonical CSIL CBOR bytes.
pub fn encode_project_owner(csil_v: &ProjectOwner) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_owner(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectOwner.
pub fn decode_project_owner(csil_data: &[u8]) -> Result<ProjectOwner, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_owner(&csil_root)
}

/// Build the canonical CBOR value tree for a Milestone.
fn csil_enc_milestone(csil_v: &Milestone) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(8);
    csil_entries.push((cbor_text("label"), cbor_text(&csil_v.label)));
    csil_entries.push((cbor_text("state"), csil_enc_milestone_state(&csil_v.state)?));
    csil_entries.push((cbor_text("position"), cbor_int(csil_v.position)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    csil_entries.push((cbor_text("when_label"), cbor_text(&csil_v.when_label)));
    csil_entries.push((cbor_text("milestone_id"), cbor_text(&csil_v.milestone_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Milestone from a decoded CBOR value tree.
fn csil_dec_milestone(csil_root: &CsilCborValue) -> Result<Milestone, CsilCborError> {
    cbor_check_record(csil_root)?;
    let milestone_id = {
        let csil_field = cbor_require(csil_root, "milestone_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let label = {
        let csil_field = cbor_require(csil_root, "label")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let when_label = {
        let csil_field = cbor_require(csil_root, "when_label")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let state = {
        let csil_field = cbor_require(csil_root, "state")?;
        let csil_decode = csil_dec_milestone_state;
        csil_decode(csil_field)?
    };
    let position = {
        let csil_field = cbor_require(csil_root, "position")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Milestone {
        milestone_id,
        project_id,
        label,
        when_label,
        state,
        position,
        created_at,
        updated_at,
    })
}

/// Encode a Milestone to canonical CSIL CBOR bytes.
pub fn encode_milestone(csil_v: &Milestone) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_milestone(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Milestone.
pub fn decode_milestone(csil_data: &[u8]) -> Result<Milestone, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_milestone(&csil_root)
}

/// Build the canonical CBOR value tree for a Event.
fn csil_enc_event(csil_v: &Event) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(27);
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    if let Some(csil_inner) = &csil_v.all_day {
        csil_entries.push((cbor_text("all_day"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.ends_at {
        csil_entries.push((cbor_text("ends_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((cbor_text("event_id"), cbor_text(&csil_v.event_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.location {
        csil_entries.push((cbor_text("location"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.revision {
        csil_entries.push((cbor_text("revision"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.timezone {
        csil_entries.push((cbor_text("timezone"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.starts_at {
        csil_entries.push((cbor_text("starts_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.edit_scope {
        csil_entries.push((cbor_text("edit_scope"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.calendar_state {
        csil_entries.push((cbor_text("calendar_state"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("owner_member_id"),
        cbor_text(&csil_v.owner_member_id),
    ));
    if let Some(csil_inner) = &csil_v.recurrence_freq {
        csil_entries.push((
            cbor_text("recurrence_freq"),
            csil_enc_recurrence_freq(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.recurrence_rule {
        csil_entries.push((cbor_text("recurrence_rule"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.calendar_unbound {
        csil_entries.push((cbor_text("calendar_unbound"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.clear_recurrence {
        csil_entries.push((cbor_text("clear_recurrence"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.publication_error {
        csil_entries.push((cbor_text("publication_error"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.next_recurrence_at {
        csil_entries.push((
            cbor_text("next_recurrence_at"),
            csil_rt_enc_timestamp(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.recurrence_interval {
        csil_entries.push((cbor_text("recurrence_interval"), cbor_int(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.recurrence_by_setpos {
        csil_entries.push((cbor_text("recurrence_by_setpos"), cbor_int(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.proposed_by_member_id {
        csil_entries.push((cbor_text("proposed_by_member_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.recurrence_by_weekday {
        csil_entries.push((
            cbor_text("recurrence_by_weekday"),
            cbor_enc_array(csil_inner, |csil_elem| Ok(cbor_int(*csil_elem)))?,
        ));
    }
    if let Some(csil_inner) = &csil_v.edit_pending_member_id {
        csil_entries.push((cbor_text("edit_pending_member_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.recurrence_root_event_id {
        csil_entries.push((cbor_text("recurrence_root_event_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Event from a decoded CBOR value tree.
fn csil_dec_event(csil_root: &CsilCborValue) -> Result<Event, CsilCborError> {
    cbor_check_record(csil_root)?;
    let event_id = {
        let csil_field = cbor_require(csil_root, "event_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let owner_member_id = {
        let csil_field = cbor_require(csil_root, "owner_member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let location = match cbor_map_get(csil_root, "location") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let starts_at = match cbor_map_get(csil_root, "starts_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let ends_at = match cbor_map_get(csil_root, "ends_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let all_day = match cbor_map_get(csil_root, "all_day") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let timezone = match cbor_map_get(csil_root, "timezone") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_rule = match cbor_map_get(csil_root, "recurrence_rule") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_freq = match cbor_map_get(csil_root, "recurrence_freq") {
        Some(csil_field) => {
            let csil_decode = csil_dec_recurrence_freq;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let clear_recurrence = match cbor_map_get(csil_root, "clear_recurrence") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_interval = match cbor_map_get(csil_root, "recurrence_interval") {
        Some(csil_field) => {
            let csil_decode = cbor_as_i64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_by_weekday = match cbor_map_get(csil_root, "recurrence_by_weekday") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_i64);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_by_setpos = match cbor_map_get(csil_root, "recurrence_by_setpos") {
        Some(csil_field) => {
            let csil_decode = cbor_as_i64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let next_recurrence_at = match cbor_map_get(csil_root, "next_recurrence_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_root_event_id = match cbor_map_get(csil_root, "recurrence_root_event_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let calendar_state = match cbor_map_get(csil_root, "calendar_state") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let revision = match cbor_map_get(csil_root, "revision") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let proposed_by_member_id = match cbor_map_get(csil_root, "proposed_by_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let publication_error = match cbor_map_get(csil_root, "publication_error") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let edit_pending_member_id = match cbor_map_get(csil_root, "edit_pending_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let calendar_unbound = match cbor_map_get(csil_root, "calendar_unbound") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let edit_scope = match cbor_map_get(csil_root, "edit_scope") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Event {
        event_id,
        house_id,
        owner_member_id,
        title,
        description,
        location,
        starts_at,
        ends_at,
        all_day,
        timezone,
        recurrence_rule,
        recurrence_freq,
        clear_recurrence,
        recurrence_interval,
        recurrence_by_weekday,
        recurrence_by_setpos,
        next_recurrence_at,
        recurrence_root_event_id,
        calendar_state,
        revision,
        proposed_by_member_id,
        publication_error,
        edit_pending_member_id,
        calendar_unbound,
        edit_scope,
        created_at,
        updated_at,
    })
}

/// Encode a Event to canonical CSIL CBOR bytes.
pub fn encode_event(csil_v: &Event) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_event(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Event.
pub fn decode_event(csil_data: &[u8]) -> Result<Event, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_event(&csil_root)
}

/// Build the canonical CBOR value tree for a Task.
fn csil_enc_task(csil_v: &Task) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(23);
    if let Some(csil_inner) = &csil_v.tag {
        csil_entries.push((cbor_text("tag"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    if let Some(csil_inner) = &csil_v.due_at {
        csil_entries.push((cbor_text("due_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.status {
        csil_entries.push((cbor_text("status"), csil_enc_task_status(csil_inner)?));
    }
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.assignees {
        csil_entries.push((
            cbor_text("assignees"),
            cbor_enc_array(csil_inner, |csil_elem| Ok(cbor_text(csil_elem)))?,
        ));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.deleted_at {
        csil_entries.push((cbor_text("deleted_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    if let Some(csil_inner) = &csil_v.visibility {
        csil_entries.push((cbor_text("visibility"), csil_enc_access_level(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.parent_task_id {
        csil_entries.push((cbor_text("parent_task_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("owner_member_id"),
        cbor_text(&csil_v.owner_member_id),
    ));
    if let Some(csil_inner) = &csil_v.recurrence_freq {
        csil_entries.push((
            cbor_text("recurrence_freq"),
            csil_enc_recurrence_freq(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.clear_recurrence {
        csil_entries.push((cbor_text("clear_recurrence"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.estimate_minutes {
        csil_entries.push((cbor_text("estimate_minutes"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.next_recurrence_at {
        csil_entries.push((
            cbor_text("next_recurrence_at"),
            csil_rt_enc_timestamp(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.recurrence_interval {
        csil_entries.push((cbor_text("recurrence_interval"), cbor_int(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.assigned_to_skill_id {
        csil_entries.push((cbor_text("assigned_to_skill_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.recurrence_by_setpos {
        csil_entries.push((cbor_text("recurrence_by_setpos"), cbor_int(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.recurrence_by_weekday {
        csil_entries.push((
            cbor_text("recurrence_by_weekday"),
            cbor_enc_array(csil_inner, |csil_elem| Ok(cbor_int(*csil_elem)))?,
        ));
    }
    if let Some(csil_inner) = &csil_v.recurrence_root_task_id {
        csil_entries.push((cbor_text("recurrence_root_task_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Task from a decoded CBOR value tree.
fn csil_dec_task(csil_root: &CsilCborValue) -> Result<Task, CsilCborError> {
    cbor_check_record(csil_root)?;
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let owner_member_id = {
        let csil_field = cbor_require(csil_root, "owner_member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let assignees = match cbor_map_get(csil_root, "assignees") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let assigned_to_skill_id = match cbor_map_get(csil_root, "assigned_to_skill_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let parent_task_id = match cbor_map_get(csil_root, "parent_task_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let visibility = match cbor_map_get(csil_root, "visibility") {
        Some(csil_field) => {
            let csil_decode = csil_dec_access_level;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let status = match cbor_map_get(csil_root, "status") {
        Some(csil_field) => {
            let csil_decode = csil_dec_task_status;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let due_at = match cbor_map_get(csil_root, "due_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let tag = match cbor_map_get(csil_root, "tag") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let estimate_minutes = match cbor_map_get(csil_root, "estimate_minutes") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_freq = match cbor_map_get(csil_root, "recurrence_freq") {
        Some(csil_field) => {
            let csil_decode = csil_dec_recurrence_freq;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let clear_recurrence = match cbor_map_get(csil_root, "clear_recurrence") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_interval = match cbor_map_get(csil_root, "recurrence_interval") {
        Some(csil_field) => {
            let csil_decode = cbor_as_i64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_by_weekday = match cbor_map_get(csil_root, "recurrence_by_weekday") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_i64);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_by_setpos = match cbor_map_get(csil_root, "recurrence_by_setpos") {
        Some(csil_field) => {
            let csil_decode = cbor_as_i64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let next_recurrence_at = match cbor_map_get(csil_root, "next_recurrence_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let recurrence_root_task_id = match cbor_map_get(csil_root, "recurrence_root_task_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let deleted_at = match cbor_map_get(csil_root, "deleted_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Task {
        task_id,
        house_id,
        owner_member_id,
        assignees,
        assigned_to_skill_id,
        parent_task_id,
        visibility,
        title,
        description,
        status,
        due_at,
        tag,
        estimate_minutes,
        recurrence_freq,
        clear_recurrence,
        recurrence_interval,
        recurrence_by_weekday,
        recurrence_by_setpos,
        next_recurrence_at,
        recurrence_root_task_id,
        deleted_at,
        created_at,
        updated_at,
    })
}

/// Encode a Task to canonical CSIL CBOR bytes.
pub fn encode_task(csil_v: &Task) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Task.
pub fn decode_task(csil_data: &[u8]) -> Result<Task, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task(&csil_root)
}

/// Build the canonical CBOR value tree for a Comment.
fn csil_enc_comment(csil_v: &Comment) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(8);
    csil_entries.push((cbor_text("body"), cbor_text(&csil_v.body)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((cbor_text("target_id"), cbor_text(&csil_v.target_id)));
    csil_entries.push((cbor_text("comment_id"), cbor_text(&csil_v.comment_id)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("updated_at"),
        csil_rt_enc_timestamp(&csil_v.updated_at)?,
    ));
    csil_entries.push((
        cbor_text("target_type"),
        csil_enc_target_type(&csil_v.target_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Comment from a decoded CBOR value tree.
fn csil_dec_comment(csil_root: &CsilCborValue) -> Result<Comment, CsilCborError> {
    cbor_check_record(csil_root)?;
    let comment_id = {
        let csil_field = cbor_require(csil_root, "comment_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let target_type = {
        let csil_field = cbor_require(csil_root, "target_type")?;
        let csil_decode = csil_dec_target_type;
        csil_decode(csil_field)?
    };
    let target_id = {
        let csil_field = cbor_require(csil_root, "target_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let body = {
        let csil_field = cbor_require(csil_root, "body")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let updated_at = {
        let csil_field = cbor_require(csil_root, "updated_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Comment {
        comment_id,
        house_id,
        member_id,
        target_type,
        target_id,
        body,
        created_at,
        updated_at,
    })
}

/// Encode a Comment to canonical CSIL CBOR bytes.
pub fn encode_comment(csil_v: &Comment) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_comment(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Comment.
pub fn decode_comment(csil_data: &[u8]) -> Result<Comment, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_comment(&csil_root)
}

/// Build the canonical CBOR value tree for a Share.
fn csil_enc_share(csil_v: &Share) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(10);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("share_id"), cbor_text(&csil_v.share_id)));
    csil_entries.push((cbor_text("shared_by"), cbor_text(&csil_v.shared_by)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.expires_at {
        csil_entries.push((cbor_text("expires_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((cbor_text("resource_id"), cbor_text(&csil_v.resource_id)));
    if let Some(csil_inner) = &csil_v.access_level {
        csil_entries.push((
            cbor_text("access_level"),
            csil_enc_access_level(csil_inner)?,
        ));
    }
    csil_entries.push((
        cbor_text("resource_type"),
        csil_enc_resource_type(&csil_v.resource_type)?,
    ));
    csil_entries.push((
        cbor_text("linkkeys_domain"),
        cbor_text(&csil_v.linkkeys_domain),
    ));
    csil_entries.push((
        cbor_text("linkkeys_user_id"),
        cbor_text(&csil_v.linkkeys_user_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Share from a decoded CBOR value tree.
fn csil_dec_share(csil_root: &CsilCborValue) -> Result<Share, CsilCborError> {
    cbor_check_record(csil_root)?;
    let share_id = {
        let csil_field = cbor_require(csil_root, "share_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let shared_by = {
        let csil_field = cbor_require(csil_root, "shared_by")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let linkkeys_domain = {
        let csil_field = cbor_require(csil_root, "linkkeys_domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let linkkeys_user_id = {
        let csil_field = cbor_require(csil_root, "linkkeys_user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_type = {
        let csil_field = cbor_require(csil_root, "resource_type")?;
        let csil_decode = csil_dec_resource_type;
        csil_decode(csil_field)?
    };
    let resource_id = {
        let csil_field = cbor_require(csil_root, "resource_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let access_level = match cbor_map_get(csil_root, "access_level") {
        Some(csil_field) => {
            let csil_decode = csil_dec_access_level;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let expires_at = match cbor_map_get(csil_root, "expires_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(Share {
        share_id,
        house_id,
        shared_by,
        linkkeys_domain,
        linkkeys_user_id,
        resource_type,
        resource_id,
        access_level,
        created_at,
        expires_at,
    })
}

/// Encode a Share to canonical CSIL CBOR bytes.
pub fn encode_share(csil_v: &Share) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_share(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Share.
pub fn decode_share(csil_data: &[u8]) -> Result<Share, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_share(&csil_root)
}

/// Build the canonical CBOR value tree for a HouseSummary.
fn csil_enc_house_summary(csil_v: &HouseSummary) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("name"), cbor_text(&csil_v.name)));
    csil_entries.push((
        cbor_text("roles"),
        cbor_enc_array(&csil_v.roles, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a HouseSummary from a decoded CBOR value tree.
fn csil_dec_house_summary(csil_root: &CsilCborValue) -> Result<HouseSummary, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let name = {
        let csil_field = cbor_require(csil_root, "name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let roles = {
        let csil_field = cbor_require(csil_root, "roles")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(HouseSummary {
        house_id,
        name,
        member_id,
        roles,
    })
}

/// Encode a HouseSummary to canonical CSIL CBOR bytes.
pub fn encode_house_summary(csil_v: &HouseSummary) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_house_summary(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a HouseSummary.
pub fn decode_house_summary(csil_data: &[u8]) -> Result<HouseSummary, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_house_summary(&csil_root)
}

/// Build the canonical CBOR value tree for a HouseRoles.
fn csil_enc_house_roles(csil_v: &HouseRoles) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("house"), cbor_text(&csil_v.house)));
    csil_entries.push((
        cbor_text("roles"),
        cbor_enc_array(&csil_v.roles, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    csil_entries.push((cbor_text("member"), cbor_text(&csil_v.member)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a HouseRoles from a decoded CBOR value tree.
fn csil_dec_house_roles(csil_root: &CsilCborValue) -> Result<HouseRoles, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house = {
        let csil_field = cbor_require(csil_root, "house")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member = {
        let csil_field = cbor_require(csil_root, "member")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let roles = {
        let csil_field = cbor_require(csil_root, "roles")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(HouseRoles {
        house,
        member,
        roles,
    })
}

/// Encode a HouseRoles to canonical CSIL CBOR bytes.
pub fn encode_house_roles(csil_v: &HouseRoles) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_house_roles(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a HouseRoles.
pub fn decode_house_roles(csil_data: &[u8]) -> Result<HouseRoles, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_house_roles(&csil_root)
}

/// Build the canonical CBOR value tree for a ActAsDelegation.
fn csil_enc_act_as_delegation(csil_v: &ActAsDelegation) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((
        cbor_text("scopes"),
        cbor_enc_array(&csil_v.scopes, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    csil_entries.push((cbor_text("grantee"), cbor_text(&csil_v.grantee)));
    csil_entries.push((cbor_text("grant_id"), cbor_text(&csil_v.grant_id)));
    csil_entries.push((
        cbor_text("grant_expires_at"),
        cbor_int(csil_v.grant_expires_at),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ActAsDelegation from a decoded CBOR value tree.
fn csil_dec_act_as_delegation(csil_root: &CsilCborValue) -> Result<ActAsDelegation, CsilCborError> {
    cbor_check_record(csil_root)?;
    let grant_expires_at = {
        let csil_field = cbor_require(csil_root, "grant_expires_at")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    let grant_id = {
        let csil_field = cbor_require(csil_root, "grant_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee = {
        let csil_field = cbor_require(csil_root, "grantee")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let scopes = {
        let csil_field = cbor_require(csil_root, "scopes")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(ActAsDelegation {
        grant_expires_at,
        grant_id,
        grantee,
        scopes,
    })
}

/// Encode a ActAsDelegation to canonical CSIL CBOR bytes.
pub fn encode_act_as_delegation(csil_v: &ActAsDelegation) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_act_as_delegation(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ActAsDelegation.
pub fn decode_act_as_delegation(csil_data: &[u8]) -> Result<ActAsDelegation, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_act_as_delegation(&csil_root)
}

/// Build the canonical CBOR value tree for a Identity.
fn csil_enc_identity(csil_v: &Identity) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(7);
    csil_entries.push((cbor_text("exp"), cbor_int(csil_v.exp)));
    csil_entries.push((cbor_text("iat"), cbor_int(csil_v.iat)));
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((
        cbor_text("houses"),
        cbor_enc_array(&csil_v.houses, csil_enc_house_roles)?,
    ));
    csil_entries.push((cbor_text("user_id"), cbor_text(&csil_v.user_id)));
    if let Some(csil_inner) = &csil_v.delegation {
        csil_entries.push((
            cbor_text("delegation"),
            csil_enc_act_as_delegation(csil_inner)?,
        ));
    }
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Identity from a decoded CBOR value tree.
fn csil_dec_identity(csil_root: &CsilCborValue) -> Result<Identity, CsilCborError> {
    cbor_check_record(csil_root)?;
    let delegation = match cbor_map_get(csil_root, "delegation") {
        Some(csil_field) => {
            let csil_decode = csil_dec_act_as_delegation;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_id = {
        let csil_field = cbor_require(csil_root, "user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let houses = {
        let csil_field = cbor_require(csil_root, "houses")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_house_roles);
        csil_decode(csil_field)?
    };
    let iat = {
        let csil_field = cbor_require(csil_root, "iat")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    let exp = {
        let csil_field = cbor_require(csil_root, "exp")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    Ok(Identity {
        delegation,
        domain,
        user_id,
        display_name,
        houses,
        iat,
        exp,
    })
}

/// Encode a Identity to canonical CSIL CBOR bytes.
pub fn encode_identity(csil_v: &Identity) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_identity(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Identity.
pub fn decode_identity(csil_data: &[u8]) -> Result<Identity, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_identity(&csil_root)
}

/// Build the canonical CBOR value tree for a LoginRequest.
fn csil_enc_login_request(csil_v: &LoginRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((
        cbor_text("signed_assertion"),
        cbor_text(&csil_v.signed_assertion),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a LoginRequest from a decoded CBOR value tree.
fn csil_dec_login_request(csil_root: &CsilCborValue) -> Result<LoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let signed_assertion = {
        let csil_field = cbor_require(csil_root, "signed_assertion")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(LoginRequest { signed_assertion })
}

/// Encode a LoginRequest to canonical CSIL CBOR bytes.
pub fn encode_login_request(csil_v: &LoginRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a LoginRequest.
pub fn decode_login_request(csil_data: &[u8]) -> Result<LoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a BeginBrowserLoginRequest.
fn csil_enc_begin_browser_login_request(
    csil_v: &BeginBrowserLoginRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    if let Some(csil_inner) = &csil_v.login {
        csil_entries.push((cbor_text("login"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BeginBrowserLoginRequest from a decoded CBOR value tree.
fn csil_dec_begin_browser_login_request(
    csil_root: &CsilCborValue,
) -> Result<BeginBrowserLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let login = match cbor_map_get(csil_root, "login") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(BeginBrowserLoginRequest { login })
}

/// Encode a BeginBrowserLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_begin_browser_login_request(
    csil_v: &BeginBrowserLoginRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_begin_browser_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BeginBrowserLoginRequest.
pub fn decode_begin_browser_login_request(
    csil_data: &[u8],
) -> Result<BeginBrowserLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_begin_browser_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a BeginBrowserLoginResponse.
fn csil_enc_begin_browser_login_response(
    csil_v: &BeginBrowserLoginResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    if let Some(csil_inner) = &csil_v.username {
        csil_entries.push((cbor_text("username"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("action_url"), cbor_text(&csil_v.action_url)));
    csil_entries.push((
        cbor_text("signed_request"),
        cbor_text(&csil_v.signed_request),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BeginBrowserLoginResponse from a decoded CBOR value tree.
fn csil_dec_begin_browser_login_response(
    csil_root: &CsilCborValue,
) -> Result<BeginBrowserLoginResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let action_url = {
        let csil_field = cbor_require(csil_root, "action_url")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let signed_request = {
        let csil_field = cbor_require(csil_root, "signed_request")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let username = match cbor_map_get(csil_root, "username") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(BeginBrowserLoginResponse {
        action_url,
        signed_request,
        username,
    })
}

/// Encode a BeginBrowserLoginResponse to canonical CSIL CBOR bytes.
pub fn encode_begin_browser_login_response(
    csil_v: &BeginBrowserLoginResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_begin_browser_login_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BeginBrowserLoginResponse.
pub fn decode_begin_browser_login_response(
    csil_data: &[u8],
) -> Result<BeginBrowserLoginResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_begin_browser_login_response(&csil_root)
}

/// Build the canonical CBOR value tree for a CompleteRequest.
fn csil_enc_complete_request(csil_v: &CompleteRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((
        cbor_text("encrypted_token"),
        cbor_text(&csil_v.encrypted_token),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CompleteRequest from a decoded CBOR value tree.
fn csil_dec_complete_request(csil_root: &CsilCborValue) -> Result<CompleteRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let encrypted_token = {
        let csil_field = cbor_require(csil_root, "encrypted_token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(CompleteRequest { encrypted_token })
}

/// Encode a CompleteRequest to canonical CSIL CBOR bytes.
pub fn encode_complete_request(csil_v: &CompleteRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_complete_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CompleteRequest.
pub fn decode_complete_request(csil_data: &[u8]) -> Result<CompleteRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_complete_request(&csil_root)
}

/// Build the canonical CBOR value tree for a LoginResponse.
fn csil_enc_login_response(csil_v: &LoginResponse) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((cbor_text("token"), cbor_text(&csil_v.token)));
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((cbor_text("user_id"), cbor_text(&csil_v.user_id)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a LoginResponse from a decoded CBOR value tree.
fn csil_dec_login_response(csil_root: &CsilCborValue) -> Result<LoginResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let token = {
        let csil_field = cbor_require(csil_root, "token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_id = {
        let csil_field = cbor_require(csil_root, "user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(LoginResponse {
        token,
        domain,
        user_id,
        display_name,
        expires_at,
    })
}

/// Encode a LoginResponse to canonical CSIL CBOR bytes.
pub fn encode_login_response(csil_v: &LoginResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_login_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a LoginResponse.
pub fn decode_login_response(csil_data: &[u8]) -> Result<LoginResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_login_response(&csil_root)
}

/// Build the canonical CBOR value tree for a CliTokenResponse.
fn csil_enc_cli_token_response(csil_v: &CliTokenResponse) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(8);
    csil_entries.push((cbor_text("token"), cbor_text(&csil_v.token)));
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((cbor_text("user_id"), cbor_text(&csil_v.user_id)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    csil_entries.push((cbor_text("session_id"), cbor_text(&csil_v.session_id)));
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("refresh_token"), cbor_text(&csil_v.refresh_token)));
    csil_entries.push((
        cbor_text("refresh_expires_at"),
        csil_rt_enc_timestamp(&csil_v.refresh_expires_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CliTokenResponse from a decoded CBOR value tree.
fn csil_dec_cli_token_response(
    csil_root: &CsilCborValue,
) -> Result<CliTokenResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let token = {
        let csil_field = cbor_require(csil_root, "token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_id = {
        let csil_field = cbor_require(csil_root, "user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let refresh_token = {
        let csil_field = cbor_require(csil_root, "refresh_token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let refresh_expires_at = {
        let csil_field = cbor_require(csil_root, "refresh_expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let session_id = {
        let csil_field = cbor_require(csil_root, "session_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(CliTokenResponse {
        token,
        domain,
        user_id,
        display_name,
        expires_at,
        refresh_token,
        refresh_expires_at,
        session_id,
    })
}

/// Encode a CliTokenResponse to canonical CSIL CBOR bytes.
pub fn encode_cli_token_response(csil_v: &CliTokenResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_cli_token_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CliTokenResponse.
pub fn decode_cli_token_response(csil_data: &[u8]) -> Result<CliTokenResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_cli_token_response(&csil_root)
}

/// Build the canonical CBOR value tree for a BeginCliLoginRequest.
fn csil_enc_begin_cli_login_request(
    csil_v: &BeginCliLoginRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("client_name"), cbor_text(&csil_v.client_name)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BeginCliLoginRequest from a decoded CBOR value tree.
fn csil_dec_begin_cli_login_request(
    csil_root: &CsilCborValue,
) -> Result<BeginCliLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let client_name = {
        let csil_field = cbor_require(csil_root, "client_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(BeginCliLoginRequest { client_name })
}

/// Encode a BeginCliLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_begin_cli_login_request(
    csil_v: &BeginCliLoginRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_begin_cli_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BeginCliLoginRequest.
pub fn decode_begin_cli_login_request(
    csil_data: &[u8],
) -> Result<BeginCliLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_begin_cli_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a BeginCliLoginResponse.
fn csil_enc_begin_cli_login_response(
    csil_v: &BeginCliLoginResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((cbor_text("user_code"), cbor_text(&csil_v.user_code)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    csil_entries.push((cbor_text("device_code"), cbor_text(&csil_v.device_code)));
    csil_entries.push((
        cbor_text("interval_seconds"),
        cbor_uint(csil_v.interval_seconds),
    ));
    csil_entries.push((
        cbor_text("verification_url"),
        cbor_text(&csil_v.verification_url),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BeginCliLoginResponse from a decoded CBOR value tree.
fn csil_dec_begin_cli_login_response(
    csil_root: &CsilCborValue,
) -> Result<BeginCliLoginResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let device_code = {
        let csil_field = cbor_require(csil_root, "device_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_code = {
        let csil_field = cbor_require(csil_root, "user_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let verification_url = {
        let csil_field = cbor_require(csil_root, "verification_url")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let interval_seconds = {
        let csil_field = cbor_require(csil_root, "interval_seconds")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    Ok(BeginCliLoginResponse {
        device_code,
        user_code,
        verification_url,
        expires_at,
        interval_seconds,
    })
}

/// Encode a BeginCliLoginResponse to canonical CSIL CBOR bytes.
pub fn encode_begin_cli_login_response(
    csil_v: &BeginCliLoginResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_begin_cli_login_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BeginCliLoginResponse.
pub fn decode_begin_cli_login_response(
    csil_data: &[u8],
) -> Result<BeginCliLoginResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_begin_cli_login_response(&csil_root)
}

/// Build the canonical CBOR value tree for a ApproveCliLoginRequest.
fn csil_enc_approve_cli_login_request(
    csil_v: &ApproveCliLoginRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("user_code"), cbor_text(&csil_v.user_code)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ApproveCliLoginRequest from a decoded CBOR value tree.
fn csil_dec_approve_cli_login_request(
    csil_root: &CsilCborValue,
) -> Result<ApproveCliLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let user_code = {
        let csil_field = cbor_require(csil_root, "user_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ApproveCliLoginRequest { user_code })
}

/// Encode a ApproveCliLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_approve_cli_login_request(
    csil_v: &ApproveCliLoginRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_approve_cli_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ApproveCliLoginRequest.
pub fn decode_approve_cli_login_request(
    csil_data: &[u8],
) -> Result<ApproveCliLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_approve_cli_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CliLoginRequestInfo.
fn csil_enc_cli_login_request_info(
    csil_v: &CliLoginRequestInfo,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("user_code"), cbor_text(&csil_v.user_code)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    csil_entries.push((cbor_text("client_name"), cbor_text(&csil_v.client_name)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CliLoginRequestInfo from a decoded CBOR value tree.
fn csil_dec_cli_login_request_info(
    csil_root: &CsilCborValue,
) -> Result<CliLoginRequestInfo, CsilCborError> {
    cbor_check_record(csil_root)?;
    let user_code = {
        let csil_field = cbor_require(csil_root, "user_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let client_name = {
        let csil_field = cbor_require(csil_root, "client_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(CliLoginRequestInfo {
        user_code,
        client_name,
        expires_at,
    })
}

/// Encode a CliLoginRequestInfo to canonical CSIL CBOR bytes.
pub fn encode_cli_login_request_info(
    csil_v: &CliLoginRequestInfo,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_cli_login_request_info(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CliLoginRequestInfo.
pub fn decode_cli_login_request_info(
    csil_data: &[u8],
) -> Result<CliLoginRequestInfo, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_cli_login_request_info(&csil_root)
}

/// Build the canonical CBOR value tree for a DenyCliLoginRequest.
fn csil_enc_deny_cli_login_request(
    csil_v: &DenyCliLoginRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("user_code"), cbor_text(&csil_v.user_code)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DenyCliLoginRequest from a decoded CBOR value tree.
fn csil_dec_deny_cli_login_request(
    csil_root: &CsilCborValue,
) -> Result<DenyCliLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let user_code = {
        let csil_field = cbor_require(csil_root, "user_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(DenyCliLoginRequest { user_code })
}

/// Encode a DenyCliLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_deny_cli_login_request(
    csil_v: &DenyCliLoginRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_deny_cli_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DenyCliLoginRequest.
pub fn decode_deny_cli_login_request(
    csil_data: &[u8],
) -> Result<DenyCliLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_deny_cli_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ExchangeCliLoginRequest.
fn csil_enc_exchange_cli_login_request(
    csil_v: &ExchangeCliLoginRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("device_code"), cbor_text(&csil_v.device_code)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ExchangeCliLoginRequest from a decoded CBOR value tree.
fn csil_dec_exchange_cli_login_request(
    csil_root: &CsilCborValue,
) -> Result<ExchangeCliLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let device_code = {
        let csil_field = cbor_require(csil_root, "device_code")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ExchangeCliLoginRequest { device_code })
}

/// Encode a ExchangeCliLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_exchange_cli_login_request(
    csil_v: &ExchangeCliLoginRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_exchange_cli_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ExchangeCliLoginRequest.
pub fn decode_exchange_cli_login_request(
    csil_data: &[u8],
) -> Result<ExchangeCliLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_exchange_cli_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ExchangeCliLoginResponse.
fn csil_enc_exchange_cli_login_response(
    csil_v: &ExchangeCliLoginResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((
        cbor_text("status"),
        csil_enc_cli_login_status(&csil_v.status)?,
    ));
    if let Some(csil_inner) = &csil_v.session {
        csil_entries.push((
            cbor_text("session"),
            csil_enc_cli_token_response(csil_inner)?,
        ));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ExchangeCliLoginResponse from a decoded CBOR value tree.
fn csil_dec_exchange_cli_login_response(
    csil_root: &CsilCborValue,
) -> Result<ExchangeCliLoginResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let status = {
        let csil_field = cbor_require(csil_root, "status")?;
        let csil_decode = csil_dec_cli_login_status;
        csil_decode(csil_field)?
    };
    let session = match cbor_map_get(csil_root, "session") {
        Some(csil_field) => {
            let csil_decode = csil_dec_cli_token_response;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(ExchangeCliLoginResponse { status, session })
}

/// Encode a ExchangeCliLoginResponse to canonical CSIL CBOR bytes.
pub fn encode_exchange_cli_login_response(
    csil_v: &ExchangeCliLoginResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_exchange_cli_login_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ExchangeCliLoginResponse.
pub fn decode_exchange_cli_login_response(
    csil_data: &[u8],
) -> Result<ExchangeCliLoginResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_exchange_cli_login_response(&csil_root)
}

/// Build the canonical CBOR value tree for a RefreshSessionRequest.
fn csil_enc_refresh_session_request(
    csil_v: &RefreshSessionRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("refresh_token"), cbor_text(&csil_v.refresh_token)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a RefreshSessionRequest from a decoded CBOR value tree.
fn csil_dec_refresh_session_request(
    csil_root: &CsilCborValue,
) -> Result<RefreshSessionRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let refresh_token = {
        let csil_field = cbor_require(csil_root, "refresh_token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(RefreshSessionRequest { refresh_token })
}

/// Encode a RefreshSessionRequest to canonical CSIL CBOR bytes.
pub fn encode_refresh_session_request(
    csil_v: &RefreshSessionRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_refresh_session_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a RefreshSessionRequest.
pub fn decode_refresh_session_request(
    csil_data: &[u8],
) -> Result<RefreshSessionRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_refresh_session_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CliSessionSummary.
fn csil_enc_cli_session_summary(
    csil_v: &CliSessionSummary,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(8);
    if let Some(csil_inner) = &csil_v.kind {
        csil_entries.push((cbor_text("kind"), csil_enc_session_kind(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.current {
        csil_entries.push((cbor_text("current"), cbor_bool(*csil_inner)));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    if let Some(csil_inner) = &csil_v.revoked_at {
        csil_entries.push((cbor_text("revoked_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((cbor_text("session_id"), cbor_text(&csil_v.session_id)));
    csil_entries.push((cbor_text("client_name"), cbor_text(&csil_v.client_name)));
    csil_entries.push((
        cbor_text("last_used_at"),
        csil_rt_enc_timestamp(&csil_v.last_used_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CliSessionSummary from a decoded CBOR value tree.
fn csil_dec_cli_session_summary(
    csil_root: &CsilCborValue,
) -> Result<CliSessionSummary, CsilCborError> {
    cbor_check_record(csil_root)?;
    let session_id = {
        let csil_field = cbor_require(csil_root, "session_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let client_name = {
        let csil_field = cbor_require(csil_root, "client_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let last_used_at = {
        let csil_field = cbor_require(csil_root, "last_used_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let revoked_at = match cbor_map_get(csil_root, "revoked_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let kind = match cbor_map_get(csil_root, "kind") {
        Some(csil_field) => {
            let csil_decode = csil_dec_session_kind;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let current = match cbor_map_get(csil_root, "current") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(CliSessionSummary {
        session_id,
        client_name,
        created_at,
        last_used_at,
        expires_at,
        revoked_at,
        kind,
        current,
    })
}

/// Encode a CliSessionSummary to canonical CSIL CBOR bytes.
pub fn encode_cli_session_summary(csil_v: &CliSessionSummary) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_cli_session_summary(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CliSessionSummary.
pub fn decode_cli_session_summary(csil_data: &[u8]) -> Result<CliSessionSummary, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_cli_session_summary(&csil_root)
}

/// Build the canonical CBOR value tree for a CliSessionsResponse.
fn csil_enc_cli_sessions_response(
    csil_v: &CliSessionsResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((
        cbor_text("sessions"),
        cbor_enc_array(&csil_v.sessions, csil_enc_cli_session_summary)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CliSessionsResponse from a decoded CBOR value tree.
fn csil_dec_cli_sessions_response(
    csil_root: &CsilCborValue,
) -> Result<CliSessionsResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let sessions = {
        let csil_field = cbor_require(csil_root, "sessions")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_cli_session_summary);
        csil_decode(csil_field)?
    };
    Ok(CliSessionsResponse { sessions })
}

/// Encode a CliSessionsResponse to canonical CSIL CBOR bytes.
pub fn encode_cli_sessions_response(
    csil_v: &CliSessionsResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_cli_sessions_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CliSessionsResponse.
pub fn decode_cli_sessions_response(
    csil_data: &[u8],
) -> Result<CliSessionsResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_cli_sessions_response(&csil_root)
}

/// Build the canonical CBOR value tree for a RevokeSessionRequest.
fn csil_enc_revoke_session_request(
    csil_v: &RevokeSessionRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("session_id"), cbor_text(&csil_v.session_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a RevokeSessionRequest from a decoded CBOR value tree.
fn csil_dec_revoke_session_request(
    csil_root: &CsilCborValue,
) -> Result<RevokeSessionRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let session_id = {
        let csil_field = cbor_require(csil_root, "session_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(RevokeSessionRequest { session_id })
}

/// Encode a RevokeSessionRequest to canonical CSIL CBOR bytes.
pub fn encode_revoke_session_request(
    csil_v: &RevokeSessionRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_revoke_session_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a RevokeSessionRequest.
pub fn decode_revoke_session_request(
    csil_data: &[u8],
) -> Result<RevokeSessionRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_revoke_session_request(&csil_root)
}

/// Build the canonical CBOR value tree for a DevUserEntry.
fn csil_enc_dev_user_entry(csil_v: &DevUserEntry) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(7);
    csil_entries.push((
        cbor_text("roles"),
        cbor_enc_array(&csil_v.roles, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((cbor_text("house_name"), cbor_text(&csil_v.house_name)));
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.linkkeys_domain {
        csil_entries.push((cbor_text("linkkeys_domain"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.linkkeys_user_id {
        csil_entries.push((cbor_text("linkkeys_user_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DevUserEntry from a decoded CBOR value tree.
fn csil_dec_dev_user_entry(csil_root: &CsilCborValue) -> Result<DevUserEntry, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_name = {
        let csil_field = cbor_require(csil_root, "house_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let linkkeys_domain = match cbor_map_get(csil_root, "linkkeys_domain") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let linkkeys_user_id = match cbor_map_get(csil_root, "linkkeys_user_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let roles = {
        let csil_field = cbor_require(csil_root, "roles")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(DevUserEntry {
        member_id,
        house_id,
        house_name,
        display_name,
        linkkeys_domain,
        linkkeys_user_id,
        roles,
    })
}

/// Encode a DevUserEntry to canonical CSIL CBOR bytes.
pub fn encode_dev_user_entry(csil_v: &DevUserEntry) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dev_user_entry(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DevUserEntry.
pub fn decode_dev_user_entry(csil_data: &[u8]) -> Result<DevUserEntry, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dev_user_entry(&csil_root)
}

/// Build the canonical CBOR value tree for a DevUsersResponse.
fn csil_enc_dev_users_response(csil_v: &DevUsersResponse) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((
        cbor_text("users"),
        cbor_enc_array(&csil_v.users, csil_enc_dev_user_entry)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DevUsersResponse from a decoded CBOR value tree.
fn csil_dec_dev_users_response(
    csil_root: &CsilCborValue,
) -> Result<DevUsersResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let users = {
        let csil_field = cbor_require(csil_root, "users")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_dev_user_entry);
        csil_decode(csil_field)?
    };
    Ok(DevUsersResponse { users })
}

/// Encode a DevUsersResponse to canonical CSIL CBOR bytes.
pub fn encode_dev_users_response(csil_v: &DevUsersResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dev_users_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DevUsersResponse.
pub fn decode_dev_users_response(csil_data: &[u8]) -> Result<DevUsersResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dev_users_response(&csil_root)
}

/// Build the canonical CBOR value tree for a DevLoginRequest.
fn csil_enc_dev_login_request(csil_v: &DevLoginRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DevLoginRequest from a decoded CBOR value tree.
fn csil_dec_dev_login_request(csil_root: &CsilCborValue) -> Result<DevLoginRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(DevLoginRequest { member_id })
}

/// Encode a DevLoginRequest to canonical CSIL CBOR bytes.
pub fn encode_dev_login_request(csil_v: &DevLoginRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dev_login_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DevLoginRequest.
pub fn decode_dev_login_request(csil_data: &[u8]) -> Result<DevLoginRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dev_login_request(&csil_root)
}

/// Build the canonical CBOR value tree for a MeResponse.
fn csil_enc_me_response(csil_v: &MeResponse) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((
        cbor_text("houses"),
        cbor_enc_array(&csil_v.houses, csil_enc_house_summary)?,
    ));
    csil_entries.push((cbor_text("user_id"), cbor_text(&csil_v.user_id)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    if let Some(csil_inner) = &csil_v.display_name {
        csil_entries.push((cbor_text("display_name"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MeResponse from a decoded CBOR value tree.
fn csil_dec_me_response(csil_root: &CsilCborValue) -> Result<MeResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_id = {
        let csil_field = cbor_require(csil_root, "user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let display_name = match cbor_map_get(csil_root, "display_name") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let houses = {
        let csil_field = cbor_require(csil_root, "houses")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_house_summary);
        csil_decode(csil_field)?
    };
    Ok(MeResponse {
        domain,
        user_id,
        display_name,
        expires_at,
        houses,
    })
}

/// Encode a MeResponse to canonical CSIL CBOR bytes.
pub fn encode_me_response(csil_v: &MeResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_me_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MeResponse.
pub fn decode_me_response(csil_data: &[u8]) -> Result<MeResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_me_response(&csil_root)
}

/// Build the canonical CBOR value tree for a EmptyRequest.
fn csil_enc_empty_request(_csil_v: &EmptyRequest) -> Result<CsilCborValue, CsilCborError> {
    Ok(CsilCborValue::Map(Vec::new()))
}

/// Reconstruct a EmptyRequest from a decoded CBOR value tree.
fn csil_dec_empty_request(csil_root: &CsilCborValue) -> Result<EmptyRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    Ok(EmptyRequest {})
}

/// Encode a EmptyRequest to canonical CSIL CBOR bytes.
pub fn encode_empty_request(csil_v: &EmptyRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_empty_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a EmptyRequest.
pub fn decode_empty_request(csil_data: &[u8]) -> Result<EmptyRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_empty_request(&csil_root)
}

/// Build the canonical CBOR value tree for a EmptyResponse.
fn csil_enc_empty_response(_csil_v: &EmptyResponse) -> Result<CsilCborValue, CsilCborError> {
    Ok(CsilCborValue::Map(Vec::new()))
}

/// Reconstruct a EmptyResponse from a decoded CBOR value tree.
fn csil_dec_empty_response(csil_root: &CsilCborValue) -> Result<EmptyResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    Ok(EmptyResponse {})
}

/// Encode a EmptyResponse to canonical CSIL CBOR bytes.
pub fn encode_empty_response(csil_v: &EmptyResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_empty_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a EmptyResponse.
pub fn decode_empty_response(csil_data: &[u8]) -> Result<EmptyResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_empty_response(&csil_root)
}

/// Build the canonical CBOR value tree for a BoolResponse.
fn csil_enc_bool_response(csil_v: &BoolResponse) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("value"), cbor_bool(csil_v.value)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BoolResponse from a decoded CBOR value tree.
fn csil_dec_bool_response(csil_root: &CsilCborValue) -> Result<BoolResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let value = {
        let csil_field = cbor_require(csil_root, "value")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    Ok(BoolResponse { value })
}

/// Encode a BoolResponse to canonical CSIL CBOR bytes.
pub fn encode_bool_response(csil_v: &BoolResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_bool_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BoolResponse.
pub fn decode_bool_response(csil_data: &[u8]) -> Result<BoolResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_bool_response(&csil_root)
}

/// Build the canonical CBOR value tree for a HouseListRequest.
fn csil_enc_house_list_request(csil_v: &HouseListRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a HouseListRequest from a decoded CBOR value tree.
fn csil_dec_house_list_request(
    csil_root: &CsilCborValue,
) -> Result<HouseListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(HouseListRequest { limit, offset })
}

/// Encode a HouseListRequest to canonical CSIL CBOR bytes.
pub fn encode_house_list_request(csil_v: &HouseListRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_house_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a HouseListRequest.
pub fn decode_house_list_request(csil_data: &[u8]) -> Result<HouseListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_house_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a HouseScopedListRequest.
fn csil_enc_house_scoped_list_request(
    csil_v: &HouseScopedListRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a HouseScopedListRequest from a decoded CBOR value tree.
fn csil_dec_house_scoped_list_request(
    csil_root: &CsilCborValue,
) -> Result<HouseScopedListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(HouseScopedListRequest {
        house_id,
        limit,
        offset,
    })
}

/// Encode a HouseScopedListRequest to canonical CSIL CBOR bytes.
pub fn encode_house_scoped_list_request(
    csil_v: &HouseScopedListRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_house_scoped_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a HouseScopedListRequest.
pub fn decode_house_scoped_list_request(
    csil_data: &[u8],
) -> Result<HouseScopedListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_house_scoped_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a EventListRequest.
fn csil_enc_event_list_request(csil_v: &EventListRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.range_end {
        csil_entries.push((cbor_text("range_end"), csil_rt_enc_timestamp(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.range_start {
        csil_entries.push((cbor_text("range_start"), csil_rt_enc_timestamp(csil_inner)?));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a EventListRequest from a decoded CBOR value tree.
fn csil_dec_event_list_request(
    csil_root: &CsilCborValue,
) -> Result<EventListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let range_start = match cbor_map_get(csil_root, "range_start") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let range_end = match cbor_map_get(csil_root, "range_end") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(EventListRequest {
        house_id,
        range_start,
        range_end,
        limit,
        offset,
    })
}

/// Encode a EventListRequest to canonical CSIL CBOR bytes.
pub fn encode_event_list_request(csil_v: &EventListRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_event_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a EventListRequest.
pub fn decode_event_list_request(csil_data: &[u8]) -> Result<EventListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_event_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a TaskListRequest.
fn csil_enc_task_list_request(csil_v: &TaskListRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(9);
    if let Some(csil_inner) = &csil_v.mine {
        csil_entries.push((cbor_text("mine"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.loose {
        csil_entries.push((cbor_text("loose"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.state {
        csil_entries.push((cbor_text("state"), csil_enc_task_state(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.due_to {
        csil_entries.push((cbor_text("due_to"), csil_rt_enc_timestamp(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.due_from {
        csil_entries.push((cbor_text("due_from"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.due_before {
        csil_entries.push((
            cbor_text("due_before"),
            cbor_enc_array(csil_inner, csil_rt_enc_timestamp)?,
        ));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TaskListRequest from a decoded CBOR value tree.
fn csil_dec_task_list_request(csil_root: &CsilCborValue) -> Result<TaskListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let state = match cbor_map_get(csil_root, "state") {
        Some(csil_field) => {
            let csil_decode = csil_dec_task_state;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let mine = match cbor_map_get(csil_root, "mine") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let loose = match cbor_map_get(csil_root, "loose") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let due_from = match cbor_map_get(csil_root, "due_from") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let due_to = match cbor_map_get(csil_root, "due_to") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let due_before = match cbor_map_get(csil_root, "due_before") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_as_timestamp);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(TaskListRequest {
        house_id,
        limit,
        offset,
        state,
        mine,
        loose,
        due_from,
        due_to,
        due_before,
    })
}

/// Encode a TaskListRequest to canonical CSIL CBOR bytes.
pub fn encode_task_list_request(csil_v: &TaskListRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TaskListRequest.
pub fn decode_task_list_request(csil_data: &[u8]) -> Result<TaskListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a TaskList.
fn csil_enc_task_list(csil_v: &TaskList) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((
        cbor_text("tasks"),
        cbor_enc_array(&csil_v.tasks, csil_enc_task)?,
    ));
    if let Some(csil_inner) = &csil_v.total {
        csil_entries.push((cbor_text("total"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.due_counts {
        csil_entries.push((
            cbor_text("due_counts"),
            cbor_enc_array(csil_inner, |csil_elem| Ok(cbor_uint(*csil_elem)))?,
        ));
    }
    csil_entries.push((cbor_text("hidden_count"), cbor_uint(csil_v.hidden_count)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TaskList from a decoded CBOR value tree.
fn csil_dec_task_list(csil_root: &CsilCborValue) -> Result<TaskList, CsilCborError> {
    cbor_check_record(csil_root)?;
    let tasks = {
        let csil_field = cbor_require(csil_root, "tasks")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_task);
        csil_decode(csil_field)?
    };
    let hidden_count = {
        let csil_field = cbor_require(csil_root, "hidden_count")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    let total = match cbor_map_get(csil_root, "total") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let due_counts = match cbor_map_get(csil_root, "due_counts") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_u64);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(TaskList {
        tasks,
        hidden_count,
        total,
        due_counts,
    })
}

/// Encode a TaskList to canonical CSIL CBOR bytes.
pub fn encode_task_list(csil_v: &TaskList) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task_list(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TaskList.
pub fn decode_task_list(csil_data: &[u8]) -> Result<TaskList, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task_list(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectList.
fn csil_enc_project_list(csil_v: &ProjectList) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((
        cbor_text("projects"),
        cbor_enc_array(&csil_v.projects, csil_enc_project)?,
    ));
    csil_entries.push((cbor_text("hidden_count"), cbor_uint(csil_v.hidden_count)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectList from a decoded CBOR value tree.
fn csil_dec_project_list(csil_root: &CsilCborValue) -> Result<ProjectList, CsilCborError> {
    cbor_check_record(csil_root)?;
    let projects = {
        let csil_field = cbor_require(csil_root, "projects")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_project);
        csil_decode(csil_field)?
    };
    let hidden_count = {
        let csil_field = cbor_require(csil_root, "hidden_count")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    Ok(ProjectList {
        projects,
        hidden_count,
    })
}

/// Encode a ProjectList to canonical CSIL CBOR bytes.
pub fn encode_project_list(csil_v: &ProjectList) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_list(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectList.
pub fn decode_project_list(csil_data: &[u8]) -> Result<ProjectList, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_list(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberScopedListRequest.
fn csil_enc_member_scoped_list_request(
    csil_v: &MemberScopedListRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberScopedListRequest from a decoded CBOR value tree.
fn csil_dec_member_scoped_list_request(
    csil_root: &CsilCborValue,
) -> Result<MemberScopedListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(MemberScopedListRequest {
        house_id,
        member_id,
        limit,
        offset,
    })
}

/// Encode a MemberScopedListRequest to canonical CSIL CBOR bytes.
pub fn encode_member_scoped_list_request(
    csil_v: &MemberScopedListRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_scoped_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberScopedListRequest.
pub fn decode_member_scoped_list_request(
    csil_data: &[u8],
) -> Result<MemberScopedListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_scoped_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectScopedListRequest.
fn csil_enc_project_scoped_list_request(
    csil_v: &ProjectScopedListRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.state {
        csil_entries.push((cbor_text("state"), csil_enc_task_state(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectScopedListRequest from a decoded CBOR value tree.
fn csil_dec_project_scoped_list_request(
    csil_root: &CsilCborValue,
) -> Result<ProjectScopedListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let state = match cbor_map_get(csil_root, "state") {
        Some(csil_field) => {
            let csil_decode = csil_dec_task_state;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(ProjectScopedListRequest {
        house_id,
        project_id,
        limit,
        offset,
        state,
    })
}

/// Encode a ProjectScopedListRequest to canonical CSIL CBOR bytes.
pub fn encode_project_scoped_list_request(
    csil_v: &ProjectScopedListRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_scoped_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectScopedListRequest.
pub fn decode_project_scoped_list_request(
    csil_data: &[u8],
) -> Result<ProjectScopedListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_scoped_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CommentListRequest.
fn csil_enc_comment_list_request(
    csil_v: &CommentListRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("target_id"), cbor_text(&csil_v.target_id)));
    csil_entries.push((
        cbor_text("target_type"),
        csil_enc_target_type(&csil_v.target_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CommentListRequest from a decoded CBOR value tree.
fn csil_dec_comment_list_request(
    csil_root: &CsilCborValue,
) -> Result<CommentListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let target_type = {
        let csil_field = cbor_require(csil_root, "target_type")?;
        let csil_decode = csil_dec_target_type;
        csil_decode(csil_field)?
    };
    let target_id = {
        let csil_field = cbor_require(csil_root, "target_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(CommentListRequest {
        target_type,
        target_id,
        limit,
        offset,
    })
}

/// Encode a CommentListRequest to canonical CSIL CBOR bytes.
pub fn encode_comment_list_request(csil_v: &CommentListRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_comment_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CommentListRequest.
pub fn decode_comment_list_request(csil_data: &[u8]) -> Result<CommentListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_comment_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a Notification.
fn csil_enc_notification(csil_v: &Notification) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(13);
    csil_entries.push((cbor_text("body"), cbor_text(&csil_v.body)));
    csil_entries.push((cbor_text("kind"), cbor_text(&csil_v.kind)));
    csil_entries.push((cbor_text("read"), cbor_bool(csil_v.read)));
    if let Some(csil_inner) = &csil_v.read_at {
        csil_entries.push((cbor_text("read_at"), csil_rt_enc_timestamp(csil_inner)?));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    if let Some(csil_inner) = &csil_v.target_id {
        csil_entries.push((cbor_text("target_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("actor_name"), cbor_text(&csil_v.actor_name)));
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.target_type {
        csil_entries.push((cbor_text("target_type"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("target_title"), cbor_text(&csil_v.target_title)));
    if let Some(csil_inner) = &csil_v.actor_member_id {
        csil_entries.push((cbor_text("actor_member_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("notification_id"),
        cbor_text(&csil_v.notification_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Notification from a decoded CBOR value tree.
fn csil_dec_notification(csil_root: &CsilCborValue) -> Result<Notification, CsilCborError> {
    cbor_check_record(csil_root)?;
    let notification_id = {
        let csil_field = cbor_require(csil_root, "notification_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let kind = {
        let csil_field = cbor_require(csil_root, "kind")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let actor_member_id = match cbor_map_get(csil_root, "actor_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let actor_name = {
        let csil_field = cbor_require(csil_root, "actor_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let target_type = match cbor_map_get(csil_root, "target_type") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let target_id = match cbor_map_get(csil_root, "target_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let target_title = {
        let csil_field = cbor_require(csil_root, "target_title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let body = {
        let csil_field = cbor_require(csil_root, "body")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let read = {
        let csil_field = cbor_require(csil_root, "read")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let read_at = match cbor_map_get(csil_root, "read_at") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(Notification {
        notification_id,
        house_id,
        member_id,
        kind,
        actor_member_id,
        actor_name,
        target_type,
        target_id,
        target_title,
        body,
        read,
        read_at,
        created_at,
    })
}

/// Encode a Notification to canonical CSIL CBOR bytes.
pub fn encode_notification(csil_v: &Notification) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_notification(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Notification.
pub fn decode_notification(csil_data: &[u8]) -> Result<Notification, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_notification(&csil_root)
}

/// Build the canonical CBOR value tree for a NotificationListRequest.
fn csil_enc_notification_list_request(
    csil_v: &NotificationListRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.offset {
        csil_entries.push((cbor_text("offset"), cbor_uint(*csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.unread_only {
        csil_entries.push((cbor_text("unread_only"), cbor_bool(*csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a NotificationListRequest from a decoded CBOR value tree.
fn csil_dec_notification_list_request(
    csil_root: &CsilCborValue,
) -> Result<NotificationListRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let unread_only = match cbor_map_get(csil_root, "unread_only") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let offset = match cbor_map_get(csil_root, "offset") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(NotificationListRequest {
        house_id,
        unread_only,
        limit,
        offset,
    })
}

/// Encode a NotificationListRequest to canonical CSIL CBOR bytes.
pub fn encode_notification_list_request(
    csil_v: &NotificationListRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_notification_list_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a NotificationListRequest.
pub fn decode_notification_list_request(
    csil_data: &[u8],
) -> Result<NotificationListRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_notification_list_request(&csil_root)
}

/// Build the canonical CBOR value tree for a NotificationUnreadCount.
fn csil_enc_notification_unread_count(
    csil_v: &NotificationUnreadCount,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("count"), cbor_uint(csil_v.count)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a NotificationUnreadCount from a decoded CBOR value tree.
fn csil_dec_notification_unread_count(
    csil_root: &CsilCborValue,
) -> Result<NotificationUnreadCount, CsilCborError> {
    cbor_check_record(csil_root)?;
    let count = {
        let csil_field = cbor_require(csil_root, "count")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    Ok(NotificationUnreadCount { count })
}

/// Encode a NotificationUnreadCount to canonical CSIL CBOR bytes.
pub fn encode_notification_unread_count(
    csil_v: &NotificationUnreadCount,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_notification_unread_count(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a NotificationUnreadCount.
pub fn decode_notification_unread_count(
    csil_data: &[u8],
) -> Result<NotificationUnreadCount, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_notification_unread_count(&csil_root)
}

/// Build the canonical CBOR value tree for a ShareAccessRequest.
fn csil_enc_share_access_request(
    csil_v: &ShareAccessRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("resource_id"), cbor_text(&csil_v.resource_id)));
    csil_entries.push((
        cbor_text("resource_type"),
        csil_enc_resource_type(&csil_v.resource_type)?,
    ));
    csil_entries.push((
        cbor_text("linkkeys_domain"),
        cbor_text(&csil_v.linkkeys_domain),
    ));
    csil_entries.push((
        cbor_text("linkkeys_user_id"),
        cbor_text(&csil_v.linkkeys_user_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ShareAccessRequest from a decoded CBOR value tree.
fn csil_dec_share_access_request(
    csil_root: &CsilCborValue,
) -> Result<ShareAccessRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let linkkeys_domain = {
        let csil_field = cbor_require(csil_root, "linkkeys_domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let linkkeys_user_id = {
        let csil_field = cbor_require(csil_root, "linkkeys_user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_type = {
        let csil_field = cbor_require(csil_root, "resource_type")?;
        let csil_decode = csil_dec_resource_type;
        csil_decode(csil_field)?
    };
    let resource_id = {
        let csil_field = cbor_require(csil_root, "resource_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ShareAccessRequest {
        linkkeys_domain,
        linkkeys_user_id,
        resource_type,
        resource_id,
    })
}

/// Encode a ShareAccessRequest to canonical CSIL CBOR bytes.
pub fn encode_share_access_request(csil_v: &ShareAccessRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_share_access_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ShareAccessRequest.
pub fn decode_share_access_request(csil_data: &[u8]) -> Result<ShareAccessRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_share_access_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ResourceRef.
fn csil_enc_resource_ref(csil_v: &ResourceRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("resource_id"), cbor_text(&csil_v.resource_id)));
    csil_entries.push((
        cbor_text("resource_type"),
        csil_enc_resource_type(&csil_v.resource_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ResourceRef from a decoded CBOR value tree.
fn csil_dec_resource_ref(csil_root: &CsilCborValue) -> Result<ResourceRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let resource_type = {
        let csil_field = cbor_require(csil_root, "resource_type")?;
        let csil_decode = csil_dec_resource_type;
        csil_decode(csil_field)?
    };
    let resource_id = {
        let csil_field = cbor_require(csil_root, "resource_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ResourceRef {
        resource_type,
        resource_id,
    })
}

/// Encode a ResourceRef to canonical CSIL CBOR bytes.
pub fn encode_resource_ref(csil_v: &ResourceRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_resource_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ResourceRef.
pub fn decode_resource_ref(csil_data: &[u8]) -> Result<ResourceRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_resource_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberRoleRef.
fn csil_enc_member_role_ref(csil_v: &MemberRoleRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("role_id"), cbor_text(&csil_v.role_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberRoleRef from a decoded CBOR value tree.
fn csil_dec_member_role_ref(csil_root: &CsilCborValue) -> Result<MemberRoleRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let role_id = {
        let csil_field = cbor_require(csil_root, "role_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(MemberRoleRef { member_id, role_id })
}

/// Encode a MemberRoleRef to canonical CSIL CBOR bytes.
pub fn encode_member_role_ref(csil_v: &MemberRoleRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_role_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberRoleRef.
pub fn decode_member_role_ref(csil_data: &[u8]) -> Result<MemberRoleRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_role_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a MemberSkillRef.
fn csil_enc_member_skill_ref(csil_v: &MemberSkillRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("skill_id"), cbor_text(&csil_v.skill_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a MemberSkillRef from a decoded CBOR value tree.
fn csil_dec_member_skill_ref(csil_root: &CsilCborValue) -> Result<MemberSkillRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let skill_id = {
        let csil_field = cbor_require(csil_root, "skill_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(MemberSkillRef {
        member_id,
        skill_id,
    })
}

/// Encode a MemberSkillRef to canonical CSIL CBOR bytes.
pub fn encode_member_skill_ref(csil_v: &MemberSkillRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_member_skill_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MemberSkillRef.
pub fn decode_member_skill_ref(csil_data: &[u8]) -> Result<MemberSkillRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_member_skill_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a GroupSkillRef.
fn csil_enc_group_skill_ref(csil_v: &GroupSkillRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("group_id"), cbor_text(&csil_v.group_id)));
    csil_entries.push((cbor_text("skill_id"), cbor_text(&csil_v.skill_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a GroupSkillRef from a decoded CBOR value tree.
fn csil_dec_group_skill_ref(csil_root: &CsilCborValue) -> Result<GroupSkillRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let group_id = {
        let csil_field = cbor_require(csil_root, "group_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let skill_id = {
        let csil_field = cbor_require(csil_root, "skill_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(GroupSkillRef { group_id, skill_id })
}

/// Encode a GroupSkillRef to canonical CSIL CBOR bytes.
pub fn encode_group_skill_ref(csil_v: &GroupSkillRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_group_skill_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a GroupSkillRef.
pub fn decode_group_skill_ref(csil_data: &[u8]) -> Result<GroupSkillRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_group_skill_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a GroupMemberRef.
fn csil_enc_group_member_ref(csil_v: &GroupMemberRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("group_id"), cbor_text(&csil_v.group_id)));
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a GroupMemberRef from a decoded CBOR value tree.
fn csil_dec_group_member_ref(csil_root: &CsilCborValue) -> Result<GroupMemberRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let group_id = {
        let csil_field = cbor_require(csil_root, "group_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(GroupMemberRef {
        group_id,
        member_id,
    })
}

/// Encode a GroupMemberRef to canonical CSIL CBOR bytes.
pub fn encode_group_member_ref(csil_v: &GroupMemberRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_group_member_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a GroupMemberRef.
pub fn decode_group_member_ref(csil_data: &[u8]) -> Result<GroupMemberRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_group_member_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectTaskRef.
fn csil_enc_project_task_ref(csil_v: &ProjectTaskRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectTaskRef from a decoded CBOR value tree.
fn csil_dec_project_task_ref(csil_root: &CsilCborValue) -> Result<ProjectTaskRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ProjectTaskRef {
        project_id,
        task_id,
    })
}

/// Encode a ProjectTaskRef to canonical CSIL CBOR bytes.
pub fn encode_project_task_ref(csil_v: &ProjectTaskRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_task_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectTaskRef.
pub fn decode_project_task_ref(csil_data: &[u8]) -> Result<ProjectTaskRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_task_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectTaskOrderRequest.
fn csil_enc_project_task_order_request(
    csil_v: &ProjectTaskOrderRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("position"), cbor_int(csil_v.position)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectTaskOrderRequest from a decoded CBOR value tree.
fn csil_dec_project_task_order_request(
    csil_root: &CsilCborValue,
) -> Result<ProjectTaskOrderRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let position = {
        let csil_field = cbor_require(csil_root, "position")?;
        let csil_decode = cbor_as_i64;
        csil_decode(csil_field)?
    };
    Ok(ProjectTaskOrderRequest {
        project_id,
        task_id,
        position,
    })
}

/// Encode a ProjectTaskOrderRequest to canonical CSIL CBOR bytes.
pub fn encode_project_task_order_request(
    csil_v: &ProjectTaskOrderRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_task_order_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectTaskOrderRequest.
pub fn decode_project_task_order_request(
    csil_data: &[u8],
) -> Result<ProjectTaskOrderRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_task_order_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectMemberRef.
fn csil_enc_project_member_ref(csil_v: &ProjectMemberRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectMemberRef from a decoded CBOR value tree.
fn csil_dec_project_member_ref(
    csil_root: &CsilCborValue,
) -> Result<ProjectMemberRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ProjectMemberRef {
        project_id,
        member_id,
    })
}

/// Encode a ProjectMemberRef to canonical CSIL CBOR bytes.
pub fn encode_project_member_ref(csil_v: &ProjectMemberRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_member_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectMemberRef.
pub fn decode_project_member_ref(csil_data: &[u8]) -> Result<ProjectMemberRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_member_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectOwnerRef.
fn csil_enc_project_owner_ref(csil_v: &ProjectOwnerRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("member_id"), cbor_text(&csil_v.member_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectOwnerRef from a decoded CBOR value tree.
fn csil_dec_project_owner_ref(csil_root: &CsilCborValue) -> Result<ProjectOwnerRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let member_id = {
        let csil_field = cbor_require(csil_root, "member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ProjectOwnerRef {
        project_id,
        member_id,
    })
}

/// Encode a ProjectOwnerRef to canonical CSIL CBOR bytes.
pub fn encode_project_owner_ref(csil_v: &ProjectOwnerRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_owner_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectOwnerRef.
pub fn decode_project_owner_ref(csil_data: &[u8]) -> Result<ProjectOwnerRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_owner_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a DependencyRef.
fn csil_enc_dependency_ref(csil_v: &DependencyRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("dependent_id"), cbor_text(&csil_v.dependent_id)));
    csil_entries.push((cbor_text("dependency_id"), cbor_text(&csil_v.dependency_id)));
    csil_entries.push((
        cbor_text("dependent_type"),
        csil_enc_dependency_node_type(&csil_v.dependent_type)?,
    ));
    csil_entries.push((
        cbor_text("dependency_type"),
        csil_enc_dependency_node_type(&csil_v.dependency_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DependencyRef from a decoded CBOR value tree.
fn csil_dec_dependency_ref(csil_root: &CsilCborValue) -> Result<DependencyRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let dependent_type = {
        let csil_field = cbor_require(csil_root, "dependent_type")?;
        let csil_decode = csil_dec_dependency_node_type;
        csil_decode(csil_field)?
    };
    let dependent_id = {
        let csil_field = cbor_require(csil_root, "dependent_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let dependency_type = {
        let csil_field = cbor_require(csil_root, "dependency_type")?;
        let csil_decode = csil_dec_dependency_node_type;
        csil_decode(csil_field)?
    };
    let dependency_id = {
        let csil_field = cbor_require(csil_root, "dependency_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(DependencyRef {
        dependent_type,
        dependent_id,
        dependency_type,
        dependency_id,
    })
}

/// Encode a DependencyRef to canonical CSIL CBOR bytes.
pub fn encode_dependency_ref(csil_v: &DependencyRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dependency_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DependencyRef.
pub fn decode_dependency_ref(csil_data: &[u8]) -> Result<DependencyRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dependency_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a DependencyTarget.
fn csil_enc_dependency_target(csil_v: &DependencyTarget) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("id"), cbor_text(&csil_v.id)));
    csil_entries.push((
        cbor_text("type"),
        csil_enc_dependency_node_type(&csil_v.r#type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DependencyTarget from a decoded CBOR value tree.
fn csil_dec_dependency_target(
    csil_root: &CsilCborValue,
) -> Result<DependencyTarget, CsilCborError> {
    cbor_check_record(csil_root)?;
    let r#type = {
        let csil_field = cbor_require(csil_root, "type")?;
        let csil_decode = csil_dec_dependency_node_type;
        csil_decode(csil_field)?
    };
    let id = {
        let csil_field = cbor_require(csil_root, "id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(DependencyTarget { r#type, id })
}

/// Encode a DependencyTarget to canonical CSIL CBOR bytes.
pub fn encode_dependency_target(csil_v: &DependencyTarget) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dependency_target(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DependencyTarget.
pub fn decode_dependency_target(csil_data: &[u8]) -> Result<DependencyTarget, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dependency_target(&csil_root)
}

/// Build the canonical CBOR value tree for a DependencyNode.
fn csil_enc_dependency_node(csil_v: &DependencyNode) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("id"), cbor_text(&csil_v.id)));
    csil_entries.push((
        cbor_text("type"),
        csil_enc_dependency_node_type(&csil_v.r#type)?,
    ));
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    if let Some(csil_inner) = &csil_v.status {
        csil_entries.push((cbor_text("status"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DependencyNode from a decoded CBOR value tree.
fn csil_dec_dependency_node(csil_root: &CsilCborValue) -> Result<DependencyNode, CsilCborError> {
    cbor_check_record(csil_root)?;
    let r#type = {
        let csil_field = cbor_require(csil_root, "type")?;
        let csil_decode = csil_dec_dependency_node_type;
        csil_decode(csil_field)?
    };
    let id = {
        let csil_field = cbor_require(csil_root, "id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let status = match cbor_map_get(csil_root, "status") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(DependencyNode {
        r#type,
        id,
        title,
        status,
    })
}

/// Encode a DependencyNode to canonical CSIL CBOR bytes.
pub fn encode_dependency_node(csil_v: &DependencyNode) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dependency_node(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DependencyNode.
pub fn decode_dependency_node(csil_data: &[u8]) -> Result<DependencyNode, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dependency_node(&csil_root)
}

/// Build the canonical CBOR value tree for a DependencyGraph.
fn csil_enc_dependency_graph(csil_v: &DependencyGraph) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((
        cbor_text("dependents"),
        cbor_enc_array(&csil_v.dependents, csil_enc_dependency_node)?,
    ));
    csil_entries.push((
        cbor_text("dependencies"),
        cbor_enc_array(&csil_v.dependencies, csil_enc_dependency_node)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a DependencyGraph from a decoded CBOR value tree.
fn csil_dec_dependency_graph(csil_root: &CsilCborValue) -> Result<DependencyGraph, CsilCborError> {
    cbor_check_record(csil_root)?;
    let dependencies = {
        let csil_field = cbor_require(csil_root, "dependencies")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_dependency_node);
        csil_decode(csil_field)?
    };
    let dependents = {
        let csil_field = cbor_require(csil_root, "dependents")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_dependency_node);
        csil_decode(csil_field)?
    };
    Ok(DependencyGraph {
        dependencies,
        dependents,
    })
}

/// Encode a DependencyGraph to canonical CSIL CBOR bytes.
pub fn encode_dependency_graph(csil_v: &DependencyGraph) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dependency_graph(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DependencyGraph.
pub fn decode_dependency_graph(csil_data: &[u8]) -> Result<DependencyGraph, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dependency_graph(&csil_root)
}

/// Build the canonical CBOR value tree for a Grant.
fn csil_enc_grant(csil_v: &Grant) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("grantee_id"), cbor_text(&csil_v.grantee_id)));
    csil_entries.push((
        cbor_text("access_level"),
        csil_enc_access_level(&csil_v.access_level)?,
    ));
    csil_entries.push((
        cbor_text("grantee_type"),
        csil_enc_grantee_type(&csil_v.grantee_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a Grant from a decoded CBOR value tree.
fn csil_dec_grant(csil_root: &CsilCborValue) -> Result<Grant, CsilCborError> {
    cbor_check_record(csil_root)?;
    let grantee_type = {
        let csil_field = cbor_require(csil_root, "grantee_type")?;
        let csil_decode = csil_dec_grantee_type;
        csil_decode(csil_field)?
    };
    let grantee_id = {
        let csil_field = cbor_require(csil_root, "grantee_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let access_level = {
        let csil_field = cbor_require(csil_root, "access_level")?;
        let csil_decode = csil_dec_access_level;
        csil_decode(csil_field)?
    };
    Ok(Grant {
        grantee_type,
        grantee_id,
        access_level,
    })
}

/// Encode a Grant to canonical CSIL CBOR bytes.
pub fn encode_grant(csil_v: &Grant) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_grant(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a Grant.
pub fn decode_grant(csil_data: &[u8]) -> Result<Grant, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_grant(&csil_root)
}

/// Build the canonical CBOR value tree for a TaskGrantRef.
fn csil_enc_task_grant_ref(csil_v: &TaskGrantRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("grantee_id"), cbor_text(&csil_v.grantee_id)));
    csil_entries.push((
        cbor_text("grantee_type"),
        csil_enc_grantee_type(&csil_v.grantee_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TaskGrantRef from a decoded CBOR value tree.
fn csil_dec_task_grant_ref(csil_root: &CsilCborValue) -> Result<TaskGrantRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee_type = {
        let csil_field = cbor_require(csil_root, "grantee_type")?;
        let csil_decode = csil_dec_grantee_type;
        csil_decode(csil_field)?
    };
    let grantee_id = {
        let csil_field = cbor_require(csil_root, "grantee_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(TaskGrantRef {
        task_id,
        grantee_type,
        grantee_id,
    })
}

/// Encode a TaskGrantRef to canonical CSIL CBOR bytes.
pub fn encode_task_grant_ref(csil_v: &TaskGrantRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task_grant_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TaskGrantRef.
pub fn decode_task_grant_ref(csil_data: &[u8]) -> Result<TaskGrantRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task_grant_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a PutTaskGrantRequest.
fn csil_enc_put_task_grant_request(
    csil_v: &PutTaskGrantRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((cbor_text("grantee_id"), cbor_text(&csil_v.grantee_id)));
    csil_entries.push((
        cbor_text("access_level"),
        csil_enc_access_level(&csil_v.access_level)?,
    ));
    csil_entries.push((
        cbor_text("grantee_type"),
        csil_enc_grantee_type(&csil_v.grantee_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a PutTaskGrantRequest from a decoded CBOR value tree.
fn csil_dec_put_task_grant_request(
    csil_root: &CsilCborValue,
) -> Result<PutTaskGrantRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee_type = {
        let csil_field = cbor_require(csil_root, "grantee_type")?;
        let csil_decode = csil_dec_grantee_type;
        csil_decode(csil_field)?
    };
    let grantee_id = {
        let csil_field = cbor_require(csil_root, "grantee_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let access_level = {
        let csil_field = cbor_require(csil_root, "access_level")?;
        let csil_decode = csil_dec_access_level;
        csil_decode(csil_field)?
    };
    Ok(PutTaskGrantRequest {
        task_id,
        grantee_type,
        grantee_id,
        access_level,
    })
}

/// Encode a PutTaskGrantRequest to canonical CSIL CBOR bytes.
pub fn encode_put_task_grant_request(
    csil_v: &PutTaskGrantRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_put_task_grant_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a PutTaskGrantRequest.
pub fn decode_put_task_grant_request(
    csil_data: &[u8],
) -> Result<PutTaskGrantRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_put_task_grant_request(&csil_root)
}

/// Build the canonical CBOR value tree for a SetTaskVisibilityRequest.
fn csil_enc_set_task_visibility_request(
    csil_v: &SetTaskVisibilityRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    csil_entries.push((
        cbor_text("visibility"),
        csil_enc_access_level(&csil_v.visibility)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a SetTaskVisibilityRequest from a decoded CBOR value tree.
fn csil_dec_set_task_visibility_request(
    csil_root: &CsilCborValue,
) -> Result<SetTaskVisibilityRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let visibility = {
        let csil_field = cbor_require(csil_root, "visibility")?;
        let csil_decode = csil_dec_access_level;
        csil_decode(csil_field)?
    };
    Ok(SetTaskVisibilityRequest {
        task_id,
        visibility,
    })
}

/// Encode a SetTaskVisibilityRequest to canonical CSIL CBOR bytes.
pub fn encode_set_task_visibility_request(
    csil_v: &SetTaskVisibilityRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_set_task_visibility_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a SetTaskVisibilityRequest.
pub fn decode_set_task_visibility_request(
    csil_data: &[u8],
) -> Result<SetTaskVisibilityRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_set_task_visibility_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectGrantRef.
fn csil_enc_project_grant_ref(csil_v: &ProjectGrantRef) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("grantee_id"), cbor_text(&csil_v.grantee_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("grantee_type"),
        csil_enc_grantee_type(&csil_v.grantee_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectGrantRef from a decoded CBOR value tree.
fn csil_dec_project_grant_ref(csil_root: &CsilCborValue) -> Result<ProjectGrantRef, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee_type = {
        let csil_field = cbor_require(csil_root, "grantee_type")?;
        let csil_decode = csil_dec_grantee_type;
        csil_decode(csil_field)?
    };
    let grantee_id = {
        let csil_field = cbor_require(csil_root, "grantee_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ProjectGrantRef {
        project_id,
        grantee_type,
        grantee_id,
    })
}

/// Encode a ProjectGrantRef to canonical CSIL CBOR bytes.
pub fn encode_project_grant_ref(csil_v: &ProjectGrantRef) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_grant_ref(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectGrantRef.
pub fn decode_project_grant_ref(csil_data: &[u8]) -> Result<ProjectGrantRef, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_grant_ref(&csil_root)
}

/// Build the canonical CBOR value tree for a PutProjectGrantRequest.
fn csil_enc_put_project_grant_request(
    csil_v: &PutProjectGrantRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("grantee_id"), cbor_text(&csil_v.grantee_id)));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("access_level"),
        csil_enc_access_level(&csil_v.access_level)?,
    ));
    csil_entries.push((
        cbor_text("grantee_type"),
        csil_enc_grantee_type(&csil_v.grantee_type)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a PutProjectGrantRequest from a decoded CBOR value tree.
fn csil_dec_put_project_grant_request(
    csil_root: &CsilCborValue,
) -> Result<PutProjectGrantRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee_type = {
        let csil_field = cbor_require(csil_root, "grantee_type")?;
        let csil_decode = csil_dec_grantee_type;
        csil_decode(csil_field)?
    };
    let grantee_id = {
        let csil_field = cbor_require(csil_root, "grantee_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let access_level = {
        let csil_field = cbor_require(csil_root, "access_level")?;
        let csil_decode = csil_dec_access_level;
        csil_decode(csil_field)?
    };
    Ok(PutProjectGrantRequest {
        project_id,
        grantee_type,
        grantee_id,
        access_level,
    })
}

/// Encode a PutProjectGrantRequest to canonical CSIL CBOR bytes.
pub fn encode_put_project_grant_request(
    csil_v: &PutProjectGrantRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_put_project_grant_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a PutProjectGrantRequest.
pub fn decode_put_project_grant_request(
    csil_data: &[u8],
) -> Result<PutProjectGrantRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_put_project_grant_request(&csil_root)
}

/// Build the canonical CBOR value tree for a SetProjectVisibilityRequest.
fn csil_enc_set_project_visibility_request(
    csil_v: &SetProjectVisibilityRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("visibility"),
        csil_enc_access_level(&csil_v.visibility)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a SetProjectVisibilityRequest from a decoded CBOR value tree.
fn csil_dec_set_project_visibility_request(
    csil_root: &CsilCborValue,
) -> Result<SetProjectVisibilityRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let visibility = {
        let csil_field = cbor_require(csil_root, "visibility")?;
        let csil_decode = csil_dec_access_level;
        csil_decode(csil_field)?
    };
    Ok(SetProjectVisibilityRequest {
        project_id,
        visibility,
    })
}

/// Encode a SetProjectVisibilityRequest to canonical CSIL CBOR bytes.
pub fn encode_set_project_visibility_request(
    csil_v: &SetProjectVisibilityRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_set_project_visibility_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a SetProjectVisibilityRequest.
pub fn decode_set_project_visibility_request(
    csil_data: &[u8],
) -> Result<SetProjectVisibilityRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_set_project_visibility_request(&csil_root)
}

/// Build the canonical CBOR value tree for a EffectiveSettings.
fn csil_enc_effective_settings(csil_v: &EffectiveSettings) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    if let Some(csil_inner) = &csil_v.bug_reports_enabled {
        csil_entries.push((cbor_text("bug_reports_enabled"), cbor_bool(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.bug_reports_project_id {
        csil_entries.push((cbor_text("bug_reports_project_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.session_lifetime_hours {
        csil_entries.push((cbor_text("session_lifetime_hours"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.default_project_visibility {
        csil_entries.push((
            cbor_text("default_project_visibility"),
            csil_enc_access_level(csil_inner)?,
        ));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a EffectiveSettings from a decoded CBOR value tree.
fn csil_dec_effective_settings(
    csil_root: &CsilCborValue,
) -> Result<EffectiveSettings, CsilCborError> {
    cbor_check_record(csil_root)?;
    let bug_reports_enabled = match cbor_map_get(csil_root, "bug_reports_enabled") {
        Some(csil_field) => {
            let csil_decode = cbor_as_bool;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let bug_reports_project_id = match cbor_map_get(csil_root, "bug_reports_project_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let default_project_visibility = match cbor_map_get(csil_root, "default_project_visibility") {
        Some(csil_field) => {
            let csil_decode = csil_dec_access_level;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let session_lifetime_hours = match cbor_map_get(csil_root, "session_lifetime_hours") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(EffectiveSettings {
        bug_reports_enabled,
        bug_reports_project_id,
        default_project_visibility,
        session_lifetime_hours,
    })
}

/// Encode a EffectiveSettings to canonical CSIL CBOR bytes.
pub fn encode_effective_settings(csil_v: &EffectiveSettings) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_effective_settings(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a EffectiveSettings.
pub fn decode_effective_settings(csil_data: &[u8]) -> Result<EffectiveSettings, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_effective_settings(&csil_root)
}

/// Build the canonical CBOR value tree for a UpdateSettingsRequest.
fn csil_enc_update_settings_request(
    csil_v: &UpdateSettingsRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("settings"),
        csil_enc_effective_settings(&csil_v.settings)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a UpdateSettingsRequest from a decoded CBOR value tree.
fn csil_dec_update_settings_request(
    csil_root: &CsilCborValue,
) -> Result<UpdateSettingsRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let settings = {
        let csil_field = cbor_require(csil_root, "settings")?;
        let csil_decode = csil_dec_effective_settings;
        csil_decode(csil_field)?
    };
    Ok(UpdateSettingsRequest { house_id, settings })
}

/// Encode a UpdateSettingsRequest to canonical CSIL CBOR bytes.
pub fn encode_update_settings_request(
    csil_v: &UpdateSettingsRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_update_settings_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a UpdateSettingsRequest.
pub fn decode_update_settings_request(
    csil_data: &[u8],
) -> Result<UpdateSettingsRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_update_settings_request(&csil_root)
}

/// Build the canonical CBOR value tree for a BugReportRequest.
fn csil_enc_bug_report_request(csil_v: &BugReportRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.description {
        csil_entries.push((cbor_text("description"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a BugReportRequest from a decoded CBOR value tree.
fn csil_dec_bug_report_request(
    csil_root: &CsilCborValue,
) -> Result<BugReportRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let description = match cbor_map_get(csil_root, "description") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(BugReportRequest {
        house_id,
        title,
        description,
    })
}

/// Encode a BugReportRequest to canonical CSIL CBOR bytes.
pub fn encode_bug_report_request(csil_v: &BugReportRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_bug_report_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a BugReportRequest.
pub fn decode_bug_report_request(csil_data: &[u8]) -> Result<BugReportRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_bug_report_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ServiceError.
fn csil_enc_service_error(csil_v: &ServiceError) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("code"), cbor_uint(csil_v.code)));
    csil_entries.push((cbor_text("message"), cbor_text(&csil_v.message)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ServiceError from a decoded CBOR value tree.
fn csil_dec_service_error(csil_root: &CsilCborValue) -> Result<ServiceError, CsilCborError> {
    cbor_check_record(csil_root)?;
    let code = {
        let csil_field = cbor_require(csil_root, "code")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    let message = {
        let csil_field = cbor_require(csil_root, "message")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(ServiceError { code, message })
}

/// Encode a ServiceError to canonical CSIL CBOR bytes.
pub fn encode_service_error(csil_v: &ServiceError) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_service_error(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ServiceError.
pub fn decode_service_error(csil_data: &[u8]) -> Result<ServiceError, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_service_error(&csil_root)
}

/// Build the canonical CBOR value tree for a ActAsScopeSetRequest.
fn csil_enc_act_as_scope_set_request(
    csil_v: &ActAsScopeSetRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((
        cbor_text("scopes"),
        cbor_enc_array(&csil_v.scopes, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    if let Some(csil_inner) = &csil_v.grantee_domain {
        csil_entries.push((cbor_text("grantee_domain"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.grantee_user_id {
        csil_entries.push((cbor_text("grantee_user_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.local_rp_fingerprint {
        csil_entries.push((cbor_text("local_rp_fingerprint"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.grantee_application_id {
        csil_entries.push((cbor_text("grantee_application_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ActAsScopeSetRequest from a decoded CBOR value tree.
fn csil_dec_act_as_scope_set_request(
    csil_root: &CsilCborValue,
) -> Result<ActAsScopeSetRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let grantee_domain = match cbor_map_get(csil_root, "grantee_domain") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let grantee_user_id = match cbor_map_get(csil_root, "grantee_user_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let grantee_application_id = match cbor_map_get(csil_root, "grantee_application_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let local_rp_fingerprint = match cbor_map_get(csil_root, "local_rp_fingerprint") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let scopes = {
        let csil_field = cbor_require(csil_root, "scopes")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(ActAsScopeSetRequest {
        grantee_domain,
        grantee_user_id,
        grantee_application_id,
        local_rp_fingerprint,
        scopes,
    })
}

/// Encode a ActAsScopeSetRequest to canonical CSIL CBOR bytes.
pub fn encode_act_as_scope_set_request(
    csil_v: &ActAsScopeSetRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_act_as_scope_set_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ActAsScopeSetRequest.
pub fn decode_act_as_scope_set_request(
    csil_data: &[u8],
) -> Result<ActAsScopeSetRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_act_as_scope_set_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ActAsScopeSetResponse.
fn csil_enc_act_as_scope_set_response(
    csil_v: &ActAsScopeSetResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((
        cbor_text("signed_scope_set"),
        cbor_bytes(&csil_v.signed_scope_set),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ActAsScopeSetResponse from a decoded CBOR value tree.
fn csil_dec_act_as_scope_set_response(
    csil_root: &CsilCborValue,
) -> Result<ActAsScopeSetResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let signed_scope_set = {
        let csil_field = cbor_require(csil_root, "signed_scope_set")?;
        let csil_decode = cbor_as_bytes;
        csil_decode(csil_field)?
    };
    Ok(ActAsScopeSetResponse { signed_scope_set })
}

/// Encode a ActAsScopeSetResponse to canonical CSIL CBOR bytes.
pub fn encode_act_as_scope_set_response(
    csil_v: &ActAsScopeSetResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_act_as_scope_set_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ActAsScopeSetResponse.
pub fn decode_act_as_scope_set_response(
    csil_data: &[u8],
) -> Result<ActAsScopeSetResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_act_as_scope_set_response(&csil_root)
}

/// Build the canonical CBOR value tree for a ExchangeActAsCredentialRequest.
fn csil_enc_exchange_act_as_credential_request(
    csil_v: &ExchangeActAsCredentialRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("credential"), cbor_bytes(&csil_v.credential)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ExchangeActAsCredentialRequest from a decoded CBOR value tree.
fn csil_dec_exchange_act_as_credential_request(
    csil_root: &CsilCborValue,
) -> Result<ExchangeActAsCredentialRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let credential = {
        let csil_field = cbor_require(csil_root, "credential")?;
        let csil_decode = cbor_as_bytes;
        csil_decode(csil_field)?
    };
    Ok(ExchangeActAsCredentialRequest { credential })
}

/// Encode a ExchangeActAsCredentialRequest to canonical CSIL CBOR bytes.
pub fn encode_exchange_act_as_credential_request(
    csil_v: &ExchangeActAsCredentialRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_exchange_act_as_credential_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ExchangeActAsCredentialRequest.
pub fn decode_exchange_act_as_credential_request(
    csil_data: &[u8],
) -> Result<ExchangeActAsCredentialRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_exchange_act_as_credential_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ActAsTokenResponse.
fn csil_enc_act_as_token_response(
    csil_v: &ActAsTokenResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(7);
    csil_entries.push((cbor_text("token"), cbor_text(&csil_v.token)));
    csil_entries.push((cbor_text("domain"), cbor_text(&csil_v.domain)));
    csil_entries.push((
        cbor_text("scopes"),
        cbor_enc_array(&csil_v.scopes, |csil_elem| Ok(cbor_text(csil_elem)))?,
    ));
    csil_entries.push((cbor_text("grantee"), cbor_text(&csil_v.grantee)));
    csil_entries.push((cbor_text("user_id"), cbor_text(&csil_v.user_id)));
    csil_entries.push((cbor_text("grant_id"), cbor_text(&csil_v.grant_id)));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ActAsTokenResponse from a decoded CBOR value tree.
fn csil_dec_act_as_token_response(
    csil_root: &CsilCborValue,
) -> Result<ActAsTokenResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let token = {
        let csil_field = cbor_require(csil_root, "token")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let domain = {
        let csil_field = cbor_require(csil_root, "domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let user_id = {
        let csil_field = cbor_require(csil_root, "user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let grant_id = {
        let csil_field = cbor_require(csil_root, "grant_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grantee = {
        let csil_field = cbor_require(csil_root, "grantee")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let scopes = {
        let csil_field = cbor_require(csil_root, "scopes")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, cbor_as_text);
        csil_decode(csil_field)?
    };
    Ok(ActAsTokenResponse {
        token,
        domain,
        user_id,
        expires_at,
        grant_id,
        grantee,
        scopes,
    })
}

/// Encode a ActAsTokenResponse to canonical CSIL CBOR bytes.
pub fn encode_act_as_token_response(csil_v: &ActAsTokenResponse) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_act_as_token_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ActAsTokenResponse.
pub fn decode_act_as_token_response(csil_data: &[u8]) -> Result<ActAsTokenResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_act_as_token_response(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarSubscription.
fn csil_enc_calendar_subscription(
    csil_v: &CalendarSubscription,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("enabled"), cbor_bool(csil_v.enabled)));
    csil_entries.push((
        cbor_text("subject_member_id"),
        cbor_text(&csil_v.subject_member_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarSubscription from a decoded CBOR value tree.
fn csil_dec_calendar_subscription(
    csil_root: &CsilCborValue,
) -> Result<CalendarSubscription, CsilCborError> {
    cbor_check_record(csil_root)?;
    let subject_member_id = {
        let csil_field = cbor_require(csil_root, "subject_member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let enabled = {
        let csil_field = cbor_require(csil_root, "enabled")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    Ok(CalendarSubscription {
        subject_member_id,
        enabled,
    })
}

/// Encode a CalendarSubscription to canonical CSIL CBOR bytes.
pub fn encode_calendar_subscription(
    csil_v: &CalendarSubscription,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_subscription(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarSubscription.
pub fn decode_calendar_subscription(
    csil_data: &[u8],
) -> Result<CalendarSubscription, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_subscription(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarView.
fn csil_enc_calendar_view(csil_v: &CalendarView) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.subscriptions {
        csil_entries.push((
            cbor_text("subscriptions"),
            cbor_enc_array(csil_inner, csil_enc_calendar_subscription)?,
        ));
    }
    csil_entries.push((
        cbor_text("viewer_member_id"),
        cbor_text(&csil_v.viewer_member_id),
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarView from a decoded CBOR value tree.
fn csil_dec_calendar_view(csil_root: &CsilCborValue) -> Result<CalendarView, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let viewer_member_id = {
        let csil_field = cbor_require(csil_root, "viewer_member_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let subscriptions = match cbor_map_get(csil_root, "subscriptions") {
        Some(csil_field) => {
            let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_calendar_subscription);
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(CalendarView {
        house_id,
        viewer_member_id,
        subscriptions,
    })
}

/// Encode a CalendarView to canonical CSIL CBOR bytes.
pub fn encode_calendar_view(csil_v: &CalendarView) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_view(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarView.
pub fn decode_calendar_view(csil_data: &[u8]) -> Result<CalendarView, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_view(&csil_root)
}

/// Build the canonical CBOR value tree for a EventDecision.
fn csil_enc_event_decision(csil_v: &EventDecision) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("event_id"), cbor_text(&csil_v.event_id)));
    csil_entries.push((cbor_text("revision"), cbor_uint(csil_v.revision)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a EventDecision from a decoded CBOR value tree.
fn csil_dec_event_decision(csil_root: &CsilCborValue) -> Result<EventDecision, CsilCborError> {
    cbor_check_record(csil_root)?;
    let event_id = {
        let csil_field = cbor_require(csil_root, "event_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let revision = {
        let csil_field = cbor_require(csil_root, "revision")?;
        let csil_decode = cbor_as_u64;
        csil_decode(csil_field)?
    };
    Ok(EventDecision { event_id, revision })
}

/// Encode a EventDecision to canonical CSIL CBOR bytes.
pub fn encode_event_decision(csil_v: &EventDecision) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_event_decision(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a EventDecision.
pub fn decode_event_decision(csil_data: &[u8]) -> Result<EventDecision, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_event_decision(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarStatus.
fn csil_enc_calendar_status(csil_v: &CalendarStatus) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(7);
    csil_entries.push((cbor_text("ready"), cbor_bool(csil_v.ready)));
    csil_entries.push((cbor_text("enabled"), cbor_bool(csil_v.enabled)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("available"), cbor_bool(csil_v.available)));
    csil_entries.push((cbor_text("connected"), cbor_bool(csil_v.connected)));
    if let Some(csil_inner) = &csil_v.last_error {
        csil_entries.push((cbor_text("last_error"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.sync_pending_since {
        csil_entries.push((
            cbor_text("sync_pending_since"),
            csil_rt_enc_timestamp(csil_inner)?,
        ));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarStatus from a decoded CBOR value tree.
fn csil_dec_calendar_status(csil_root: &CsilCborValue) -> Result<CalendarStatus, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let available = {
        let csil_field = cbor_require(csil_root, "available")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let enabled = {
        let csil_field = cbor_require(csil_root, "enabled")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let ready = {
        let csil_field = cbor_require(csil_root, "ready")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let connected = {
        let csil_field = cbor_require(csil_root, "connected")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let last_error = match cbor_map_get(csil_root, "last_error") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let sync_pending_since = match cbor_map_get(csil_root, "sync_pending_since") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(CalendarStatus {
        house_id,
        available,
        enabled,
        ready,
        connected,
        last_error,
        sync_pending_since,
    })
}

/// Encode a CalendarStatus to canonical CSIL CBOR bytes.
pub fn encode_calendar_status(csil_v: &CalendarStatus) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_status(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarStatus.
pub fn decode_calendar_status(csil_data: &[u8]) -> Result<CalendarStatus, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_status(&csil_root)
}

/// Build the canonical CBOR value tree for a ConfigureCalendarRequest.
fn csil_enc_configure_calendar_request(
    csil_v: &ConfigureCalendarRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("enabled"), cbor_bool(csil_v.enabled)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ConfigureCalendarRequest from a decoded CBOR value tree.
fn csil_dec_configure_calendar_request(
    csil_root: &CsilCborValue,
) -> Result<ConfigureCalendarRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let enabled = {
        let csil_field = cbor_require(csil_root, "enabled")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    Ok(ConfigureCalendarRequest { house_id, enabled })
}

/// Encode a ConfigureCalendarRequest to canonical CSIL CBOR bytes.
pub fn encode_configure_calendar_request(
    csil_v: &ConfigureCalendarRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_configure_calendar_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ConfigureCalendarRequest.
pub fn decode_configure_calendar_request(
    csil_data: &[u8],
) -> Result<ConfigureCalendarRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_configure_calendar_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarConnectResponse.
fn csil_enc_calendar_connect_response(
    csil_v: &CalendarConnectResponse,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(1);
    csil_entries.push((cbor_text("url"), cbor_text(&csil_v.url)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarConnectResponse from a decoded CBOR value tree.
fn csil_dec_calendar_connect_response(
    csil_root: &CsilCborValue,
) -> Result<CalendarConnectResponse, CsilCborError> {
    cbor_check_record(csil_root)?;
    let url = {
        let csil_field = cbor_require(csil_root, "url")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(CalendarConnectResponse { url })
}

/// Encode a CalendarConnectResponse to canonical CSIL CBOR bytes.
pub fn encode_calendar_connect_response(
    csil_v: &CalendarConnectResponse,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_connect_response(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarConnectResponse.
pub fn decode_calendar_connect_response(
    csil_data: &[u8],
) -> Result<CalendarConnectResponse, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_connect_response(&csil_root)
}

/// Build the canonical CBOR value tree for a CompleteCalendarConnectRequest.
fn csil_enc_complete_calendar_connect_request(
    csil_v: &CompleteCalendarConnectRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("nonce"), cbor_text(&csil_v.nonce)));
    csil_entries.push((cbor_text("grant_id"), cbor_text(&csil_v.grant_id)));
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CompleteCalendarConnectRequest from a decoded CBOR value tree.
fn csil_dec_complete_calendar_connect_request(
    csil_root: &CsilCborValue,
) -> Result<CompleteCalendarConnectRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let grant_id = {
        let csil_field = cbor_require(csil_root, "grant_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let nonce = {
        let csil_field = cbor_require(csil_root, "nonce")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(CompleteCalendarConnectRequest {
        house_id,
        grant_id,
        nonce,
    })
}

/// Encode a CompleteCalendarConnectRequest to canonical CSIL CBOR bytes.
pub fn encode_complete_calendar_connect_request(
    csil_v: &CompleteCalendarConnectRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_complete_calendar_connect_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CompleteCalendarConnectRequest.
pub fn decode_complete_calendar_connect_request(
    csil_data: &[u8],
) -> Result<CompleteCalendarConnectRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_complete_calendar_connect_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarTrashEntry.
fn csil_enc_calendar_trash_entry(
    csil_v: &CalendarTrashEntry,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("event"), csil_enc_event(&csil_v.event)?));
    csil_entries.push((cbor_text("trash_id"), cbor_text(&csil_v.trash_id)));
    csil_entries.push((
        cbor_text("deleted_at"),
        csil_rt_enc_timestamp(&csil_v.deleted_at)?,
    ));
    csil_entries.push((
        cbor_text("expires_at"),
        csil_rt_enc_timestamp(&csil_v.expires_at)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarTrashEntry from a decoded CBOR value tree.
fn csil_dec_calendar_trash_entry(
    csil_root: &CsilCborValue,
) -> Result<CalendarTrashEntry, CsilCborError> {
    cbor_check_record(csil_root)?;
    let trash_id = {
        let csil_field = cbor_require(csil_root, "trash_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let event = {
        let csil_field = cbor_require(csil_root, "event")?;
        let csil_decode = csil_dec_event;
        csil_decode(csil_field)?
    };
    let deleted_at = {
        let csil_field = cbor_require(csil_root, "deleted_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let expires_at = {
        let csil_field = cbor_require(csil_root, "expires_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(CalendarTrashEntry {
        trash_id,
        event,
        deleted_at,
        expires_at,
    })
}

/// Encode a CalendarTrashEntry to canonical CSIL CBOR bytes.
pub fn encode_calendar_trash_entry(csil_v: &CalendarTrashEntry) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_trash_entry(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarTrashEntry.
pub fn decode_calendar_trash_entry(csil_data: &[u8]) -> Result<CalendarTrashEntry, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_trash_entry(&csil_root)
}

/// Build the canonical CBOR value tree for a RestoreCalendarEventRequest.
fn csil_enc_restore_calendar_event_request(
    csil_v: &RestoreCalendarEventRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("trash_id"), cbor_text(&csil_v.trash_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a RestoreCalendarEventRequest from a decoded CBOR value tree.
fn csil_dec_restore_calendar_event_request(
    csil_root: &CsilCborValue,
) -> Result<RestoreCalendarEventRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let trash_id = {
        let csil_field = cbor_require(csil_root, "trash_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(RestoreCalendarEventRequest { house_id, trash_id })
}

/// Encode a RestoreCalendarEventRequest to canonical CSIL CBOR bytes.
pub fn encode_restore_calendar_event_request(
    csil_v: &RestoreCalendarEventRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_restore_calendar_event_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a RestoreCalendarEventRequest.
pub fn decode_restore_calendar_event_request(
    csil_data: &[u8],
) -> Result<RestoreCalendarEventRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_restore_calendar_event_request(&csil_root)
}

/// Build the canonical CBOR value tree for a CalendarMigrationRow.
fn csil_enc_calendar_migration_row(
    csil_v: &CalendarMigrationRow,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    csil_entries.push((cbor_text("reason"), cbor_text(&csil_v.reason)));
    csil_entries.push((cbor_text("event_id"), cbor_text(&csil_v.event_id)));
    csil_entries.push((cbor_text("disposition"), cbor_text(&csil_v.disposition)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a CalendarMigrationRow from a decoded CBOR value tree.
fn csil_dec_calendar_migration_row(
    csil_root: &CsilCborValue,
) -> Result<CalendarMigrationRow, CsilCborError> {
    cbor_check_record(csil_root)?;
    let event_id = {
        let csil_field = cbor_require(csil_root, "event_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let disposition = {
        let csil_field = cbor_require(csil_root, "disposition")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let reason = {
        let csil_field = cbor_require(csil_root, "reason")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(CalendarMigrationRow {
        event_id,
        title,
        disposition,
        reason,
    })
}

/// Encode a CalendarMigrationRow to canonical CSIL CBOR bytes.
pub fn encode_calendar_migration_row(
    csil_v: &CalendarMigrationRow,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_calendar_migration_row(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CalendarMigrationRow.
pub fn decode_calendar_migration_row(
    csil_data: &[u8],
) -> Result<CalendarMigrationRow, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_calendar_migration_row(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectDeadlineRequest.
fn csil_enc_project_deadline_request(
    csil_v: &ProjectDeadlineRequest,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((
        cbor_text("range_end"),
        csil_rt_enc_timestamp(&csil_v.range_end)?,
    ));
    csil_entries.push((cbor_text("project_id"), cbor_text(&csil_v.project_id)));
    csil_entries.push((
        cbor_text("range_start"),
        csil_rt_enc_timestamp(&csil_v.range_start)?,
    ));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectDeadlineRequest from a decoded CBOR value tree.
fn csil_dec_project_deadline_request(
    csil_root: &CsilCborValue,
) -> Result<ProjectDeadlineRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let project_id = {
        let csil_field = cbor_require(csil_root, "project_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let range_start = {
        let csil_field = cbor_require(csil_root, "range_start")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let range_end = {
        let csil_field = cbor_require(csil_root, "range_end")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(ProjectDeadlineRequest {
        project_id,
        range_start,
        range_end,
    })
}

/// Encode a ProjectDeadlineRequest to canonical CSIL CBOR bytes.
pub fn encode_project_deadline_request(
    csil_v: &ProjectDeadlineRequest,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_deadline_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectDeadlineRequest.
pub fn decode_project_deadline_request(
    csil_data: &[u8],
) -> Result<ProjectDeadlineRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_deadline_request(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectDeadline.
fn csil_enc_project_deadline(csil_v: &ProjectDeadline) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("title"), cbor_text(&csil_v.title)));
    csil_entries.push((cbor_text("due_at"), csil_rt_enc_timestamp(&csil_v.due_at)?));
    csil_entries.push((cbor_text("task_id"), cbor_text(&csil_v.task_id)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectDeadline from a decoded CBOR value tree.
fn csil_dec_project_deadline(csil_root: &CsilCborValue) -> Result<ProjectDeadline, CsilCborError> {
    cbor_check_record(csil_root)?;
    let task_id = {
        let csil_field = cbor_require(csil_root, "task_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = {
        let csil_field = cbor_require(csil_root, "title")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let due_at = {
        let csil_field = cbor_require(csil_root, "due_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(ProjectDeadline {
        task_id,
        title,
        due_at,
    })
}

/// Encode a ProjectDeadline to canonical CSIL CBOR bytes.
pub fn encode_project_deadline(csil_v: &ProjectDeadline) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_deadline(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectDeadline.
pub fn decode_project_deadline(csil_data: &[u8]) -> Result<ProjectDeadline, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_deadline(&csil_root)
}

/// Build the canonical CBOR value tree for a ProjectDeadlineList.
fn csil_enc_project_deadline_list(
    csil_v: &ProjectDeadlineList,
) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(5);
    csil_entries.push((cbor_text("enabled"), cbor_bool(csil_v.enabled)));
    csil_entries.push((cbor_text("pending"), cbor_bool(csil_v.pending)));
    csil_entries.push((cbor_text("category"), cbor_text(&csil_v.category)));
    csil_entries.push((
        cbor_text("deadlines"),
        cbor_enc_array(&csil_v.deadlines, csil_enc_project_deadline)?,
    ));
    if let Some(csil_inner) = &csil_v.last_error {
        csil_entries.push((cbor_text("last_error"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a ProjectDeadlineList from a decoded CBOR value tree.
fn csil_dec_project_deadline_list(
    csil_root: &CsilCborValue,
) -> Result<ProjectDeadlineList, CsilCborError> {
    cbor_check_record(csil_root)?;
    let enabled = {
        let csil_field = cbor_require(csil_root, "enabled")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let pending = {
        let csil_field = cbor_require(csil_root, "pending")?;
        let csil_decode = cbor_as_bool;
        csil_decode(csil_field)?
    };
    let category = {
        let csil_field = cbor_require(csil_root, "category")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let last_error = match cbor_map_get(csil_root, "last_error") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let deadlines = {
        let csil_field = cbor_require(csil_root, "deadlines")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_project_deadline);
        csil_decode(csil_field)?
    };
    Ok(ProjectDeadlineList {
        enabled,
        pending,
        category,
        last_error,
        deadlines,
    })
}

/// Encode a ProjectDeadlineList to canonical CSIL CBOR bytes.
pub fn encode_project_deadline_list(
    csil_v: &ProjectDeadlineList,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_deadline_list(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectDeadlineList.
pub fn decode_project_deadline_list(
    csil_data: &[u8],
) -> Result<ProjectDeadlineList, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_deadline_list(&csil_root)
}

/// Build the canonical CBOR value tree for a AuditEntry.
fn csil_enc_audit_entry(csil_v: &AuditEntry) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(15);
    if let Some(csil_inner) = &csil_v.after {
        csil_entries.push((cbor_text("after"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("action"), cbor_text(&csil_v.action)));
    if let Some(csil_inner) = &csil_v.before {
        csil_entries.push((cbor_text("before"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.detail {
        csil_entries.push((cbor_text("detail"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("method"), cbor_text(&csil_v.method)));
    csil_entries.push((cbor_text("outcome"), cbor_text(&csil_v.outcome)));
    csil_entries.push((cbor_text("audit_id"), cbor_text(&csil_v.audit_id)));
    if let Some(csil_inner) = &csil_v.house_id {
        csil_entries.push((cbor_text("house_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((
        cbor_text("created_at"),
        csil_rt_enc_timestamp(&csil_v.created_at)?,
    ));
    if let Some(csil_inner) = &csil_v.resource_id {
        csil_entries.push((cbor_text("resource_id"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("actor_domain"), cbor_text(&csil_v.actor_domain)));
    csil_entries.push((cbor_text("service_name"), cbor_text(&csil_v.service_name)));
    csil_entries.push((cbor_text("actor_user_id"), cbor_text(&csil_v.actor_user_id)));
    if let Some(csil_inner) = &csil_v.resource_type {
        csil_entries.push((cbor_text("resource_type"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.actor_member_id {
        csil_entries.push((cbor_text("actor_member_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a AuditEntry from a decoded CBOR value tree.
fn csil_dec_audit_entry(csil_root: &CsilCborValue) -> Result<AuditEntry, CsilCborError> {
    cbor_check_record(csil_root)?;
    let audit_id = {
        let csil_field = cbor_require(csil_root, "audit_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = match cbor_map_get(csil_root, "house_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let actor_member_id = match cbor_map_get(csil_root, "actor_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let actor_domain = {
        let csil_field = cbor_require(csil_root, "actor_domain")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let actor_user_id = {
        let csil_field = cbor_require(csil_root, "actor_user_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let service_name = {
        let csil_field = cbor_require(csil_root, "service_name")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let method = {
        let csil_field = cbor_require(csil_root, "method")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let action = {
        let csil_field = cbor_require(csil_root, "action")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_type = match cbor_map_get(csil_root, "resource_type") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let resource_id = match cbor_map_get(csil_root, "resource_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let outcome = {
        let csil_field = cbor_require(csil_root, "outcome")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let before = match cbor_map_get(csil_root, "before") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let after = match cbor_map_get(csil_root, "after") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let detail = match cbor_map_get(csil_root, "detail") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let created_at = {
        let csil_field = cbor_require(csil_root, "created_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    Ok(AuditEntry {
        audit_id,
        house_id,
        actor_member_id,
        actor_domain,
        actor_user_id,
        service_name,
        method,
        action,
        resource_type,
        resource_id,
        outcome,
        before,
        after,
        detail,
        created_at,
    })
}

/// Encode a AuditEntry to canonical CSIL CBOR bytes.
pub fn encode_audit_entry(csil_v: &AuditEntry) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_audit_entry(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a AuditEntry.
pub fn decode_audit_entry(csil_data: &[u8]) -> Result<AuditEntry, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_audit_entry(&csil_root)
}

/// Build the canonical CBOR value tree for a AuditQuery.
fn csil_enc_audit_query(csil_v: &AuditQuery) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(8);
    if let Some(csil_inner) = &csil_v.limit {
        csil_entries.push((cbor_text("limit"), cbor_uint(*csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.since {
        csil_entries.push((cbor_text("since"), csil_rt_enc_timestamp(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.until {
        csil_entries.push((cbor_text("until"), csil_rt_enc_timestamp(csil_inner)?));
    }
    if let Some(csil_inner) = &csil_v.action {
        csil_entries.push((cbor_text("action"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.cursor {
        csil_entries.push((cbor_text("cursor"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.resource_type {
        csil_entries.push((cbor_text("resource_type"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.actor_member_id {
        csil_entries.push((cbor_text("actor_member_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a AuditQuery from a decoded CBOR value tree.
fn csil_dec_audit_query(csil_root: &CsilCborValue) -> Result<AuditQuery, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let actor_member_id = match cbor_map_get(csil_root, "actor_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let resource_type = match cbor_map_get(csil_root, "resource_type") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let action = match cbor_map_get(csil_root, "action") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let since = match cbor_map_get(csil_root, "since") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let until = match cbor_map_get(csil_root, "until") {
        Some(csil_field) => {
            let csil_decode = csil_as_timestamp;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let cursor = match cbor_map_get(csil_root, "cursor") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let limit = match cbor_map_get(csil_root, "limit") {
        Some(csil_field) => {
            let csil_decode = cbor_as_u64;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(AuditQuery {
        house_id,
        actor_member_id,
        resource_type,
        action,
        since,
        until,
        cursor,
        limit,
    })
}

/// Encode a AuditQuery to canonical CSIL CBOR bytes.
pub fn encode_audit_query(csil_v: &AuditQuery) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_audit_query(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a AuditQuery.
pub fn decode_audit_query(csil_data: &[u8]) -> Result<AuditQuery, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_audit_query(&csil_root)
}

/// Build the canonical CBOR value tree for a AuditPage.
fn csil_enc_audit_page(csil_v: &AuditPage) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((
        cbor_text("entries"),
        cbor_enc_array(&csil_v.entries, csil_enc_audit_entry)?,
    ));
    if let Some(csil_inner) = &csil_v.next_cursor {
        csil_entries.push((cbor_text("next_cursor"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a AuditPage from a decoded CBOR value tree.
fn csil_dec_audit_page(csil_root: &CsilCborValue) -> Result<AuditPage, CsilCborError> {
    cbor_check_record(csil_root)?;
    let entries = {
        let csil_field = cbor_require(csil_root, "entries")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_audit_entry);
        csil_decode(csil_field)?
    };
    let next_cursor = match cbor_map_get(csil_root, "next_cursor") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(AuditPage {
        entries,
        next_cursor,
    })
}

/// Encode a AuditPage to canonical CSIL CBOR bytes.
pub fn encode_audit_page(csil_v: &AuditPage) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_audit_page(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a AuditPage.
pub fn decode_audit_page(csil_data: &[u8]) -> Result<AuditPage, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_audit_page(&csil_root)
}

/// Build the canonical CBOR value tree for a TrashItem.
fn csil_enc_trash_item(csil_v: &TrashItem) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(7);
    if let Some(csil_inner) = &csil_v.title {
        csil_entries.push((cbor_text("title"), cbor_text(csil_inner)));
    }
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((
        cbor_text("deleted_at"),
        csil_rt_enc_timestamp(&csil_v.deleted_at)?,
    ));
    csil_entries.push((cbor_text("resource_id"), cbor_text(&csil_v.resource_id)));
    csil_entries.push((cbor_text("deleted_op_id"), cbor_text(&csil_v.deleted_op_id)));
    csil_entries.push((cbor_text("resource_type"), cbor_text(&csil_v.resource_type)));
    if let Some(csil_inner) = &csil_v.deleted_by_member_id {
        csil_entries.push((cbor_text("deleted_by_member_id"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TrashItem from a decoded CBOR value tree.
fn csil_dec_trash_item(csil_root: &CsilCborValue) -> Result<TrashItem, CsilCborError> {
    cbor_check_record(csil_root)?;
    let resource_type = {
        let csil_field = cbor_require(csil_root, "resource_type")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_id = {
        let csil_field = cbor_require(csil_root, "resource_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let title = match cbor_map_get(csil_root, "title") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let deleted_at = {
        let csil_field = cbor_require(csil_root, "deleted_at")?;
        let csil_decode = csil_as_timestamp;
        csil_decode(csil_field)?
    };
    let deleted_by_member_id = match cbor_map_get(csil_root, "deleted_by_member_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let deleted_op_id = {
        let csil_field = cbor_require(csil_root, "deleted_op_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(TrashItem {
        resource_type,
        resource_id,
        house_id,
        title,
        deleted_at,
        deleted_by_member_id,
        deleted_op_id,
    })
}

/// Encode a TrashItem to canonical CSIL CBOR bytes.
pub fn encode_trash_item(csil_v: &TrashItem) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_trash_item(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TrashItem.
pub fn decode_trash_item(csil_data: &[u8]) -> Result<TrashItem, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_trash_item(&csil_root)
}

/// Build the canonical CBOR value tree for a TrashPage.
fn csil_enc_trash_page(csil_v: &TrashPage) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(2);
    csil_entries.push((
        cbor_text("items"),
        cbor_enc_array(&csil_v.items, csil_enc_trash_item)?,
    ));
    if let Some(csil_inner) = &csil_v.next_cursor {
        csil_entries.push((cbor_text("next_cursor"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a TrashPage from a decoded CBOR value tree.
fn csil_dec_trash_page(csil_root: &CsilCborValue) -> Result<TrashPage, CsilCborError> {
    cbor_check_record(csil_root)?;
    let items = {
        let csil_field = cbor_require(csil_root, "items")?;
        let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_trash_item);
        csil_decode(csil_field)?
    };
    let next_cursor = match cbor_map_get(csil_root, "next_cursor") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(TrashPage { items, next_cursor })
}

/// Encode a TrashPage to canonical CSIL CBOR bytes.
pub fn encode_trash_page(csil_v: &TrashPage) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_trash_page(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TrashPage.
pub fn decode_trash_page(csil_data: &[u8]) -> Result<TrashPage, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_trash_page(&csil_root)
}

/// Build the canonical CBOR value tree for a RestoreRequest.
fn csil_enc_restore_request(csil_v: &RestoreRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(4);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    if let Some(csil_inner) = &csil_v.resource_id {
        csil_entries.push((cbor_text("resource_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.deleted_op_id {
        csil_entries.push((cbor_text("deleted_op_id"), cbor_text(csil_inner)));
    }
    if let Some(csil_inner) = &csil_v.resource_type {
        csil_entries.push((cbor_text("resource_type"), cbor_text(csil_inner)));
    }
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a RestoreRequest from a decoded CBOR value tree.
fn csil_dec_restore_request(csil_root: &CsilCborValue) -> Result<RestoreRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let deleted_op_id = match cbor_map_get(csil_root, "deleted_op_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let resource_type = match cbor_map_get(csil_root, "resource_type") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    let resource_id = match cbor_map_get(csil_root, "resource_id") {
        Some(csil_field) => {
            let csil_decode = cbor_as_text;
            Some(csil_decode(csil_field)?)
        }
        None => None,
    };
    Ok(RestoreRequest {
        house_id,
        deleted_op_id,
        resource_type,
        resource_id,
    })
}

/// Encode a RestoreRequest to canonical CSIL CBOR bytes.
pub fn encode_restore_request(csil_v: &RestoreRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_restore_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a RestoreRequest.
pub fn decode_restore_request(csil_data: &[u8]) -> Result<RestoreRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_restore_request(&csil_root)
}

/// Build the canonical CBOR value tree for a PurgeRequest.
fn csil_enc_purge_request(csil_v: &PurgeRequest) -> Result<CsilCborValue, CsilCborError> {
    let mut csil_entries: Vec<(CsilCborValue, CsilCborValue)> = Vec::with_capacity(3);
    csil_entries.push((cbor_text("house_id"), cbor_text(&csil_v.house_id)));
    csil_entries.push((cbor_text("resource_id"), cbor_text(&csil_v.resource_id)));
    csil_entries.push((cbor_text("resource_type"), cbor_text(&csil_v.resource_type)));
    Ok(CsilCborValue::Map(csil_entries))
}

/// Reconstruct a PurgeRequest from a decoded CBOR value tree.
fn csil_dec_purge_request(csil_root: &CsilCborValue) -> Result<PurgeRequest, CsilCborError> {
    cbor_check_record(csil_root)?;
    let house_id = {
        let csil_field = cbor_require(csil_root, "house_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_type = {
        let csil_field = cbor_require(csil_root, "resource_type")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    let resource_id = {
        let csil_field = cbor_require(csil_root, "resource_id")?;
        let csil_decode = cbor_as_text;
        csil_decode(csil_field)?
    };
    Ok(PurgeRequest {
        house_id,
        resource_type,
        resource_id,
    })
}

/// Encode a PurgeRequest to canonical CSIL CBOR bytes.
pub fn encode_purge_request(csil_v: &PurgeRequest) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_purge_request(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a PurgeRequest.
pub fn decode_purge_request(csil_data: &[u8]) -> Result<PurgeRequest, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_purge_request(&csil_root)
}

/// Encode a TaskStatus enum as its CBOR value.
fn csil_enc_task_status(csil_v: &TaskStatus) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        TaskStatus::Open => cbor_text("open"),
        TaskStatus::InProgress => cbor_text("in_progress"),
        TaskStatus::Done => cbor_text("done"),
        TaskStatus::Cancelled => cbor_text("cancelled"),
    })
}

/// Decode a bare literal value into a TaskStatus enum.
fn csil_dec_task_status(csil_v: &CsilCborValue) -> Result<TaskStatus, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "open" => Ok(TaskStatus::Open),
        "in_progress" => Ok(TaskStatus::InProgress),
        "done" => Ok(TaskStatus::Done),
        "cancelled" => Ok(TaskStatus::Cancelled),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown TaskStatus value {csil_other:?}"
        ))),
    }
}

/// Encode a TaskStatus to canonical CSIL CBOR bytes.
pub fn encode_task_status(csil_v: &TaskStatus) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task_status(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TaskStatus.
pub fn decode_task_status(csil_data: &[u8]) -> Result<TaskStatus, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task_status(&csil_root)
}

/// Encode a TargetType enum as its CBOR value.
fn csil_enc_target_type(csil_v: &TargetType) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        TargetType::Event => cbor_text("event"),
        TargetType::Task => cbor_text("task"),
        TargetType::Project => cbor_text("project"),
    })
}

/// Decode a bare literal value into a TargetType enum.
fn csil_dec_target_type(csil_v: &CsilCborValue) -> Result<TargetType, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "event" => Ok(TargetType::Event),
        "task" => Ok(TargetType::Task),
        "project" => Ok(TargetType::Project),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown TargetType value {csil_other:?}"
        ))),
    }
}

/// Encode a TargetType to canonical CSIL CBOR bytes.
pub fn encode_target_type(csil_v: &TargetType) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_target_type(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TargetType.
pub fn decode_target_type(csil_data: &[u8]) -> Result<TargetType, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_target_type(&csil_root)
}

/// Encode a AccessLevel enum as its CBOR value.
fn csil_enc_access_level(csil_v: &AccessLevel) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        AccessLevel::None => cbor_text("none"),
        AccessLevel::Read => cbor_text("read"),
        AccessLevel::Edit => cbor_text("edit"),
        AccessLevel::Full => cbor_text("full"),
    })
}

/// Decode a bare literal value into a AccessLevel enum.
fn csil_dec_access_level(csil_v: &CsilCborValue) -> Result<AccessLevel, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "none" => Ok(AccessLevel::None),
        "read" => Ok(AccessLevel::Read),
        "edit" => Ok(AccessLevel::Edit),
        "full" => Ok(AccessLevel::Full),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown AccessLevel value {csil_other:?}"
        ))),
    }
}

/// Encode a AccessLevel to canonical CSIL CBOR bytes.
pub fn encode_access_level(csil_v: &AccessLevel) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_access_level(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a AccessLevel.
pub fn decode_access_level(csil_data: &[u8]) -> Result<AccessLevel, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_access_level(&csil_root)
}

/// Encode a GranteeType enum as its CBOR value.
fn csil_enc_grantee_type(csil_v: &GranteeType) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        GranteeType::Member => cbor_text("member"),
        GranteeType::Group => cbor_text("group"),
    })
}

/// Decode a bare literal value into a GranteeType enum.
fn csil_dec_grantee_type(csil_v: &CsilCborValue) -> Result<GranteeType, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "member" => Ok(GranteeType::Member),
        "group" => Ok(GranteeType::Group),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown GranteeType value {csil_other:?}"
        ))),
    }
}

/// Encode a GranteeType to canonical CSIL CBOR bytes.
pub fn encode_grantee_type(csil_v: &GranteeType) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_grantee_type(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a GranteeType.
pub fn decode_grantee_type(csil_data: &[u8]) -> Result<GranteeType, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_grantee_type(&csil_root)
}

/// Encode a ResourceType enum as its CBOR value.
fn csil_enc_resource_type(csil_v: &ResourceType) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        ResourceType::Event => cbor_text("event"),
        ResourceType::Task => cbor_text("task"),
        ResourceType::House => cbor_text("house"),
    })
}

/// Decode a bare literal value into a ResourceType enum.
fn csil_dec_resource_type(csil_v: &CsilCborValue) -> Result<ResourceType, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "event" => Ok(ResourceType::Event),
        "task" => Ok(ResourceType::Task),
        "house" => Ok(ResourceType::House),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown ResourceType value {csil_other:?}"
        ))),
    }
}

/// Encode a ResourceType to canonical CSIL CBOR bytes.
pub fn encode_resource_type(csil_v: &ResourceType) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_resource_type(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ResourceType.
pub fn decode_resource_type(csil_data: &[u8]) -> Result<ResourceType, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_resource_type(&csil_root)
}

/// Encode a ProjectStatus enum as its CBOR value.
fn csil_enc_project_status(csil_v: &ProjectStatus) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        ProjectStatus::Active => cbor_text("active"),
        ProjectStatus::Archived => cbor_text("archived"),
    })
}

/// Decode a bare literal value into a ProjectStatus enum.
fn csil_dec_project_status(csil_v: &CsilCborValue) -> Result<ProjectStatus, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "active" => Ok(ProjectStatus::Active),
        "archived" => Ok(ProjectStatus::Archived),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown ProjectStatus value {csil_other:?}"
        ))),
    }
}

/// Encode a ProjectStatus to canonical CSIL CBOR bytes.
pub fn encode_project_status(csil_v: &ProjectStatus) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_project_status(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a ProjectStatus.
pub fn decode_project_status(csil_data: &[u8]) -> Result<ProjectStatus, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_project_status(&csil_root)
}

/// Encode a DependencyNodeType enum as its CBOR value.
fn csil_enc_dependency_node_type(
    csil_v: &DependencyNodeType,
) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        DependencyNodeType::Task => cbor_text("task"),
        DependencyNodeType::Project => cbor_text("project"),
    })
}

/// Decode a bare literal value into a DependencyNodeType enum.
fn csil_dec_dependency_node_type(
    csil_v: &CsilCborValue,
) -> Result<DependencyNodeType, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "task" => Ok(DependencyNodeType::Task),
        "project" => Ok(DependencyNodeType::Project),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown DependencyNodeType value {csil_other:?}"
        ))),
    }
}

/// Encode a DependencyNodeType to canonical CSIL CBOR bytes.
pub fn encode_dependency_node_type(csil_v: &DependencyNodeType) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_dependency_node_type(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a DependencyNodeType.
pub fn decode_dependency_node_type(csil_data: &[u8]) -> Result<DependencyNodeType, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_dependency_node_type(&csil_root)
}

/// Encode a RecurrenceFreq enum as its CBOR value.
fn csil_enc_recurrence_freq(csil_v: &RecurrenceFreq) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        RecurrenceFreq::Hourly => cbor_text("hourly"),
        RecurrenceFreq::Daily => cbor_text("daily"),
        RecurrenceFreq::Weekly => cbor_text("weekly"),
        RecurrenceFreq::Monthly => cbor_text("monthly"),
        RecurrenceFreq::Quarterly => cbor_text("quarterly"),
        RecurrenceFreq::Yearly => cbor_text("yearly"),
    })
}

/// Decode a bare literal value into a RecurrenceFreq enum.
fn csil_dec_recurrence_freq(csil_v: &CsilCborValue) -> Result<RecurrenceFreq, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "hourly" => Ok(RecurrenceFreq::Hourly),
        "daily" => Ok(RecurrenceFreq::Daily),
        "weekly" => Ok(RecurrenceFreq::Weekly),
        "monthly" => Ok(RecurrenceFreq::Monthly),
        "quarterly" => Ok(RecurrenceFreq::Quarterly),
        "yearly" => Ok(RecurrenceFreq::Yearly),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown RecurrenceFreq value {csil_other:?}"
        ))),
    }
}

/// Encode a RecurrenceFreq to canonical CSIL CBOR bytes.
pub fn encode_recurrence_freq(csil_v: &RecurrenceFreq) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_recurrence_freq(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a RecurrenceFreq.
pub fn decode_recurrence_freq(csil_data: &[u8]) -> Result<RecurrenceFreq, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_recurrence_freq(&csil_root)
}

/// Encode a MilestoneState enum as its CBOR value.
fn csil_enc_milestone_state(csil_v: &MilestoneState) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        MilestoneState::Done => cbor_text("done"),
        MilestoneState::Current => cbor_text("current"),
        MilestoneState::Future => cbor_text("future"),
    })
}

/// Decode a bare literal value into a MilestoneState enum.
fn csil_dec_milestone_state(csil_v: &CsilCborValue) -> Result<MilestoneState, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "done" => Ok(MilestoneState::Done),
        "current" => Ok(MilestoneState::Current),
        "future" => Ok(MilestoneState::Future),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown MilestoneState value {csil_other:?}"
        ))),
    }
}

/// Encode a MilestoneState to canonical CSIL CBOR bytes.
pub fn encode_milestone_state(csil_v: &MilestoneState) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_milestone_state(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a MilestoneState.
pub fn decode_milestone_state(csil_data: &[u8]) -> Result<MilestoneState, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_milestone_state(&csil_root)
}

/// Encode a CliLoginStatus enum as its CBOR value.
fn csil_enc_cli_login_status(csil_v: &CliLoginStatus) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        CliLoginStatus::Pending => cbor_text("pending"),
        CliLoginStatus::Denied => cbor_text("denied"),
        CliLoginStatus::Expired => cbor_text("expired"),
        CliLoginStatus::Complete => cbor_text("complete"),
    })
}

/// Decode a bare literal value into a CliLoginStatus enum.
fn csil_dec_cli_login_status(csil_v: &CsilCborValue) -> Result<CliLoginStatus, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "pending" => Ok(CliLoginStatus::Pending),
        "denied" => Ok(CliLoginStatus::Denied),
        "expired" => Ok(CliLoginStatus::Expired),
        "complete" => Ok(CliLoginStatus::Complete),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown CliLoginStatus value {csil_other:?}"
        ))),
    }
}

/// Encode a CliLoginStatus to canonical CSIL CBOR bytes.
pub fn encode_cli_login_status(csil_v: &CliLoginStatus) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_cli_login_status(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a CliLoginStatus.
pub fn decode_cli_login_status(csil_data: &[u8]) -> Result<CliLoginStatus, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_cli_login_status(&csil_root)
}

/// Encode a SessionKind enum as its CBOR value.
fn csil_enc_session_kind(csil_v: &SessionKind) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        SessionKind::Cli => cbor_text("cli"),
        SessionKind::Browser => cbor_text("browser"),
    })
}

/// Decode a bare literal value into a SessionKind enum.
fn csil_dec_session_kind(csil_v: &CsilCborValue) -> Result<SessionKind, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "cli" => Ok(SessionKind::Cli),
        "browser" => Ok(SessionKind::Browser),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown SessionKind value {csil_other:?}"
        ))),
    }
}

/// Encode a SessionKind to canonical CSIL CBOR bytes.
pub fn encode_session_kind(csil_v: &SessionKind) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_session_kind(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a SessionKind.
pub fn decode_session_kind(csil_data: &[u8]) -> Result<SessionKind, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_session_kind(&csil_root)
}

/// Encode a TaskState enum as its CBOR value.
fn csil_enc_task_state(csil_v: &TaskState) -> Result<CsilCborValue, CsilCborError> {
    Ok(match csil_v {
        TaskState::Open => cbor_text("open"),
        TaskState::Closed => cbor_text("closed"),
    })
}

/// Decode a bare literal value into a TaskState enum.
fn csil_dec_task_state(csil_v: &CsilCborValue) -> Result<TaskState, CsilCborError> {
    let csil_val = cbor_as_text(csil_v)?;
    match csil_val.as_str() {
        "open" => Ok(TaskState::Open),
        "closed" => Ok(TaskState::Closed),
        csil_other => Err(CsilCborError(format!(
            "csil cbor: unknown TaskState value {csil_other:?}"
        ))),
    }
}

/// Encode a TaskState to canonical CSIL CBOR bytes.
pub fn encode_task_state(csil_v: &TaskState) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = csil_enc_task_state(csil_v)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into a TaskState.
pub fn decode_task_state(csil_data: &[u8]) -> Result<TaskState, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    csil_dec_task_state(&csil_root)
}

/// Encode the house_get_house_request payload to canonical CSIL CBOR bytes.
pub fn encode_house_get_house_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the house_get_house_request payload.
pub fn decode_house_get_house_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the house_delete_house_request payload to canonical CSIL CBOR bytes.
pub fn encode_house_delete_house_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the house_delete_house_request payload.
pub fn decode_house_delete_house_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the house_list_houses_response payload to canonical CSIL CBOR bytes.
pub fn encode_house_list_houses_response(csil_v: &HouseItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_house)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the house_list_houses_response payload.
pub fn decode_house_list_houses_response(csil_data: &[u8]) -> Result<HouseItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_house);
    csil_decode(&csil_root)
}

/// Encode the member_get_member_request payload to canonical CSIL CBOR bytes.
pub fn encode_member_get_member_request(csil_v: &MemberID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the member_get_member_request payload.
pub fn decode_member_get_member_request(csil_data: &[u8]) -> Result<MemberID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the member_deactivate_member_request payload to canonical CSIL CBOR bytes.
pub fn encode_member_deactivate_member_request(
    csil_v: &MemberID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the member_deactivate_member_request payload.
pub fn decode_member_deactivate_member_request(
    csil_data: &[u8],
) -> Result<MemberID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the member_reactivate_member_request payload to canonical CSIL CBOR bytes.
pub fn encode_member_reactivate_member_request(
    csil_v: &MemberID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the member_reactivate_member_request payload.
pub fn decode_member_reactivate_member_request(
    csil_data: &[u8],
) -> Result<MemberID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the member_list_members_response payload to canonical CSIL CBOR bytes.
pub fn encode_member_list_members_response(csil_v: &MemberItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_member)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the member_list_members_response payload.
pub fn decode_member_list_members_response(csil_data: &[u8]) -> Result<MemberItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_member);
    csil_decode(&csil_root)
}

/// Encode the trusted_domain_remove_trusted_domain_request payload to canonical CSIL CBOR bytes.
pub fn encode_trusted_domain_remove_trusted_domain_request(
    csil_v: &TrustedDomainID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the trusted_domain_remove_trusted_domain_request payload.
pub fn decode_trusted_domain_remove_trusted_domain_request(
    csil_data: &[u8],
) -> Result<TrustedDomainID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the trusted_domain_list_trusted_domains_request payload to canonical CSIL CBOR bytes.
pub fn encode_trusted_domain_list_trusted_domains_request(
    csil_v: &HouseID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the trusted_domain_list_trusted_domains_request payload.
pub fn decode_trusted_domain_list_trusted_domains_request(
    csil_data: &[u8],
) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the trusted_domain_list_trusted_domains_response payload to canonical CSIL CBOR bytes.
pub fn encode_trusted_domain_list_trusted_domains_response(
    csil_v: &TrustedDomainItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_trusted_domain)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the trusted_domain_list_trusted_domains_response payload.
pub fn decode_trusted_domain_list_trusted_domains_response(
    csil_data: &[u8],
) -> Result<TrustedDomainItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_trusted_domain);
    csil_decode(&csil_root)
}

/// Encode the role_delete_role_request payload to canonical CSIL CBOR bytes.
pub fn encode_role_delete_role_request(csil_v: &RoleID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the role_delete_role_request payload.
pub fn decode_role_delete_role_request(csil_data: &[u8]) -> Result<RoleID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the role_list_roles_response payload to canonical CSIL CBOR bytes.
pub fn encode_role_list_roles_response(csil_v: &RoleItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_role)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the role_list_roles_response payload.
pub fn decode_role_list_roles_response(csil_data: &[u8]) -> Result<RoleItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_role);
    csil_decode(&csil_root)
}

/// Encode the role_list_member_roles_response payload to canonical CSIL CBOR bytes.
pub fn encode_role_list_member_roles_response(
    csil_v: &RoleItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_role)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the role_list_member_roles_response payload.
pub fn decode_role_list_member_roles_response(
    csil_data: &[u8],
) -> Result<RoleItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_role);
    csil_decode(&csil_root)
}

/// Encode the skill_delete_skill_request payload to canonical CSIL CBOR bytes.
pub fn encode_skill_delete_skill_request(csil_v: &SkillID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the skill_delete_skill_request payload.
pub fn decode_skill_delete_skill_request(csil_data: &[u8]) -> Result<SkillID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the skill_list_skills_response payload to canonical CSIL CBOR bytes.
pub fn encode_skill_list_skills_response(csil_v: &SkillItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_skill)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the skill_list_skills_response payload.
pub fn decode_skill_list_skills_response(csil_data: &[u8]) -> Result<SkillItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_skill);
    csil_decode(&csil_root)
}

/// Encode the skill_list_member_skills_response payload to canonical CSIL CBOR bytes.
pub fn encode_skill_list_member_skills_response(
    csil_v: &SkillItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_skill)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the skill_list_member_skills_response payload.
pub fn decode_skill_list_member_skills_response(
    csil_data: &[u8],
) -> Result<SkillItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_skill);
    csil_decode(&csil_root)
}

/// Encode the skill_list_group_skills_request payload to canonical CSIL CBOR bytes.
pub fn encode_skill_list_group_skills_request(csil_v: &GroupID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the skill_list_group_skills_request payload.
pub fn decode_skill_list_group_skills_request(csil_data: &[u8]) -> Result<GroupID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the skill_list_group_skills_response payload to canonical CSIL CBOR bytes.
pub fn encode_skill_list_group_skills_response(
    csil_v: &SkillItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_skill)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the skill_list_group_skills_response payload.
pub fn decode_skill_list_group_skills_response(
    csil_data: &[u8],
) -> Result<SkillItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_skill);
    csil_decode(&csil_root)
}

/// Encode the group_delete_group_request payload to canonical CSIL CBOR bytes.
pub fn encode_group_delete_group_request(csil_v: &GroupID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the group_delete_group_request payload.
pub fn decode_group_delete_group_request(csil_data: &[u8]) -> Result<GroupID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the group_list_groups_response payload to canonical CSIL CBOR bytes.
pub fn encode_group_list_groups_response(csil_v: &GroupItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_group)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the group_list_groups_response payload.
pub fn decode_group_list_groups_response(csil_data: &[u8]) -> Result<GroupItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_group);
    csil_decode(&csil_root)
}

/// Encode the group_list_group_members_response payload to canonical CSIL CBOR bytes.
pub fn encode_group_list_group_members_response(
    csil_v: &MemberItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_member)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the group_list_group_members_response payload.
pub fn decode_group_list_group_members_response(
    csil_data: &[u8],
) -> Result<MemberItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_member);
    csil_decode(&csil_root)
}

/// Encode the project_get_project_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_get_project_request(csil_v: &ProjectID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_get_project_request payload.
pub fn decode_project_get_project_request(csil_data: &[u8]) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_delete_project_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_delete_project_request(csil_v: &ProjectID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_delete_project_request payload.
pub fn decode_project_delete_project_request(csil_data: &[u8]) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_project_members_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_members_request(
    csil_v: &ProjectID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_members_request payload.
pub fn decode_project_list_project_members_request(
    csil_data: &[u8],
) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_project_members_response payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_members_response(
    csil_v: &MemberItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_member)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_members_response payload.
pub fn decode_project_list_project_members_response(
    csil_data: &[u8],
) -> Result<MemberItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_member);
    csil_decode(&csil_root)
}

/// Encode the project_list_project_owners_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_owners_request(
    csil_v: &ProjectID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_owners_request payload.
pub fn decode_project_list_project_owners_request(
    csil_data: &[u8],
) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_project_owners_response payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_owners_response(
    csil_v: &MemberItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_member)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_owners_response payload.
pub fn decode_project_list_project_owners_response(
    csil_data: &[u8],
) -> Result<MemberItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_member);
    csil_decode(&csil_root)
}

/// Encode the project_list_milestones_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_milestones_request(
    csil_v: &ProjectID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_milestones_request payload.
pub fn decode_project_list_milestones_request(
    csil_data: &[u8],
) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_milestones_response payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_milestones_response(
    csil_v: &MilestoneItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_milestone)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_milestones_response payload.
pub fn decode_project_list_milestones_response(
    csil_data: &[u8],
) -> Result<MilestoneItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_milestone);
    csil_decode(&csil_root)
}

/// Encode the project_delete_milestone_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_delete_milestone_request(
    csil_v: &MilestoneID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_delete_milestone_request payload.
pub fn decode_project_delete_milestone_request(
    csil_data: &[u8],
) -> Result<MilestoneID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_project_grants_request payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_grants_request(
    csil_v: &ProjectID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_grants_request payload.
pub fn decode_project_list_project_grants_request(
    csil_data: &[u8],
) -> Result<ProjectID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the project_list_project_grants_response payload to canonical CSIL CBOR bytes.
pub fn encode_project_list_project_grants_response(
    csil_v: &GrantItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_grant)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the project_list_project_grants_response payload.
pub fn decode_project_list_project_grants_response(
    csil_data: &[u8],
) -> Result<GrantItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_grant);
    csil_decode(&csil_root)
}

/// Encode the event_get_event_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_get_event_request(csil_v: &EventID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_get_event_request payload.
pub fn decode_event_get_event_request(csil_data: &[u8]) -> Result<EventID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_delete_event_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_delete_event_request(csil_v: &EventID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_delete_event_request payload.
pub fn decode_event_delete_event_request(csil_data: &[u8]) -> Result<EventID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_delete_event_and_future_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_delete_event_and_future_request(
    csil_v: &EventID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_delete_event_and_future_request payload.
pub fn decode_event_delete_event_and_future_request(
    csil_data: &[u8],
) -> Result<EventID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_list_events_response payload to canonical CSIL CBOR bytes.
pub fn encode_event_list_events_response(csil_v: &EventItems) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_event)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_list_events_response payload.
pub fn decode_event_list_events_response(csil_data: &[u8]) -> Result<EventItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_event);
    csil_decode(&csil_root)
}

/// Encode the event_get_calendar_view_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_get_calendar_view_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_get_calendar_view_request payload.
pub fn decode_event_get_calendar_view_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_recover_edit_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_recover_edit_request(csil_v: &EventID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_recover_edit_request payload.
pub fn decode_event_recover_edit_request(csil_data: &[u8]) -> Result<EventID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_list_local_events_request payload to canonical CSIL CBOR bytes.
pub fn encode_event_list_local_events_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_list_local_events_request payload.
pub fn decode_event_list_local_events_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the event_list_local_events_response payload to canonical CSIL CBOR bytes.
pub fn encode_event_list_local_events_response(
    csil_v: &EventItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_event)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the event_list_local_events_response payload.
pub fn decode_event_list_local_events_response(
    csil_data: &[u8],
) -> Result<EventItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_event);
    csil_decode(&csil_root)
}

/// Encode the calendar_get_status_request payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_get_status_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_get_status_request payload.
pub fn decode_calendar_get_status_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the calendar_begin_connect_request payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_begin_connect_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_begin_connect_request payload.
pub fn decode_calendar_begin_connect_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the calendar_disconnect_request payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_disconnect_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_disconnect_request payload.
pub fn decode_calendar_disconnect_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the calendar_preview_migration_request payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_preview_migration_request(
    csil_v: &HouseID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_preview_migration_request payload.
pub fn decode_calendar_preview_migration_request(
    csil_data: &[u8],
) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the calendar_preview_migration_response payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_preview_migration_response(
    csil_v: &CalendarMigrationRowItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_calendar_migration_row)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_preview_migration_response payload.
pub fn decode_calendar_preview_migration_response(
    csil_data: &[u8],
) -> Result<CalendarMigrationRowItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_calendar_migration_row);
    csil_decode(&csil_root)
}

/// Encode the calendar_list_trash_request payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_list_trash_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_list_trash_request payload.
pub fn decode_calendar_list_trash_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the calendar_list_trash_response payload to canonical CSIL CBOR bytes.
pub fn encode_calendar_list_trash_response(
    csil_v: &CalendarTrashEntryItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_calendar_trash_entry)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the calendar_list_trash_response payload.
pub fn decode_calendar_list_trash_response(
    csil_data: &[u8],
) -> Result<CalendarTrashEntryItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_calendar_trash_entry);
    csil_decode(&csil_root)
}

/// Encode the task_get_task_request payload to canonical CSIL CBOR bytes.
pub fn encode_task_get_task_request(csil_v: &TaskID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the task_get_task_request payload.
pub fn decode_task_get_task_request(csil_data: &[u8]) -> Result<TaskID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the task_delete_task_request payload to canonical CSIL CBOR bytes.
pub fn encode_task_delete_task_request(csil_v: &TaskID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the task_delete_task_request payload.
pub fn decode_task_delete_task_request(csil_data: &[u8]) -> Result<TaskID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the task_list_task_grants_request payload to canonical CSIL CBOR bytes.
pub fn encode_task_list_task_grants_request(csil_v: &TaskID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the task_list_task_grants_request payload.
pub fn decode_task_list_task_grants_request(csil_data: &[u8]) -> Result<TaskID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the task_list_task_grants_response payload to canonical CSIL CBOR bytes.
pub fn encode_task_list_task_grants_response(
    csil_v: &GrantItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_grant)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the task_list_task_grants_response payload.
pub fn decode_task_list_task_grants_response(
    csil_data: &[u8],
) -> Result<GrantItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_grant);
    csil_decode(&csil_root)
}

/// Encode the comment_get_comment_request payload to canonical CSIL CBOR bytes.
pub fn encode_comment_get_comment_request(csil_v: &CommentID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the comment_get_comment_request payload.
pub fn decode_comment_get_comment_request(csil_data: &[u8]) -> Result<CommentID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the comment_delete_comment_request payload to canonical CSIL CBOR bytes.
pub fn encode_comment_delete_comment_request(csil_v: &CommentID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the comment_delete_comment_request payload.
pub fn decode_comment_delete_comment_request(csil_data: &[u8]) -> Result<CommentID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the comment_list_comments_response payload to canonical CSIL CBOR bytes.
pub fn encode_comment_list_comments_response(
    csil_v: &CommentItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_comment)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the comment_list_comments_response payload.
pub fn decode_comment_list_comments_response(
    csil_data: &[u8],
) -> Result<CommentItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_comment);
    csil_decode(&csil_root)
}

/// Encode the notification_list_notifications_response payload to canonical CSIL CBOR bytes.
pub fn encode_notification_list_notifications_response(
    csil_v: &NotificationItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_notification)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the notification_list_notifications_response payload.
pub fn decode_notification_list_notifications_response(
    csil_data: &[u8],
) -> Result<NotificationItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_notification);
    csil_decode(&csil_root)
}

/// Encode the notification_unread_count_request payload to canonical CSIL CBOR bytes.
pub fn encode_notification_unread_count_request(
    csil_v: &HouseID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the notification_unread_count_request payload.
pub fn decode_notification_unread_count_request(
    csil_data: &[u8],
) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the notification_mark_read_request payload to canonical CSIL CBOR bytes.
pub fn encode_notification_mark_read_request(
    csil_v: &NotificationID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the notification_mark_read_request payload.
pub fn decode_notification_mark_read_request(
    csil_data: &[u8],
) -> Result<NotificationID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the notification_mark_all_read_request payload to canonical CSIL CBOR bytes.
pub fn encode_notification_mark_all_read_request(
    csil_v: &HouseID,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the notification_mark_all_read_request payload.
pub fn decode_notification_mark_all_read_request(
    csil_data: &[u8],
) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the share_delete_share_request payload to canonical CSIL CBOR bytes.
pub fn encode_share_delete_share_request(csil_v: &ShareID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the share_delete_share_request payload.
pub fn decode_share_delete_share_request(csil_data: &[u8]) -> Result<ShareID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

/// Encode the share_list_shares_by_resource_response payload to canonical CSIL CBOR bytes.
pub fn encode_share_list_shares_by_resource_response(
    csil_v: &ShareItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_share)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the share_list_shares_by_resource_response payload.
pub fn decode_share_list_shares_by_resource_response(
    csil_data: &[u8],
) -> Result<ShareItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_share);
    csil_decode(&csil_root)
}

/// Encode the member_audit_list_audits_for_member_response payload to canonical CSIL CBOR bytes.
pub fn encode_member_audit_list_audits_for_member_response(
    csil_v: &MemberAuditItems,
) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_enc_array(csil_v, csil_enc_member_audit)?;
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the member_audit_list_audits_for_member_response payload.
pub fn decode_member_audit_list_audits_for_member_response(
    csil_data: &[u8],
) -> Result<MemberAuditItems, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = |csil_v| cbor_dec_array(csil_v, csil_dec_member_audit);
    csil_decode(&csil_root)
}

/// Encode the settings_get_settings_request payload to canonical CSIL CBOR bytes.
pub fn encode_settings_get_settings_request(csil_v: &HouseID) -> Result<Vec<u8>, CsilCborError> {
    let csil_tree = cbor_text(csil_v);
    Ok(cbor_encode(&csil_tree))
}

/// Decode canonical CSIL CBOR bytes into the settings_get_settings_request payload.
pub fn decode_settings_get_settings_request(csil_data: &[u8]) -> Result<HouseID, CsilCborError> {
    let csil_root = cbor_decode(csil_data)?;
    let csil_decode = cbor_as_text;
    csil_decode(&csil_root)
}

pub fn encode_auth_begin_browser_login_reply(
    reply: Result<BeginBrowserLoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "BeginBrowserLoginResponse",
            encode_begin_browser_login_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_get_act_as_scope_set_reply(
    reply: Result<ActAsScopeSetResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "ActAsScopeSetResponse",
            encode_act_as_scope_set_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_exchange_act_as_credential_reply(
    reply: Result<ActAsTokenResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("ActAsTokenResponse", encode_act_as_token_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_login_reply(
    reply: Result<LoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("LoginResponse", encode_login_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_complete_reply(
    reply: Result<LoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("LoginResponse", encode_login_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_refresh_reply(
    reply: Result<LoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("LoginResponse", encode_login_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_logout_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_resume_session_reply(
    reply: Result<LoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("LoginResponse", encode_login_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_end_session_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_me_reply(
    reply: Result<MeResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("MeResponse", encode_me_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_begin_cli_login_reply(
    reply: Result<BeginCliLoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "BeginCliLoginResponse",
            encode_begin_cli_login_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_inspect_cli_login_reply(
    reply: Result<CliLoginRequestInfo, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "CliLoginRequestInfo",
            encode_cli_login_request_info(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_approve_cli_login_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_deny_cli_login_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_exchange_cli_login_reply(
    reply: Result<ExchangeCliLoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "ExchangeCliLoginResponse",
            encode_exchange_cli_login_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_refresh_session_reply(
    reply: Result<CliTokenResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CliTokenResponse", encode_cli_token_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_list_sessions_reply(
    reply: Result<CliSessionsResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CliSessionsResponse", encode_cli_sessions_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_auth_revoke_session_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_dev_auth_list_dev_users_reply(
    reply: Result<DevUsersResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("DevUsersResponse", encode_dev_users_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_dev_auth_dev_login_reply(
    reply: Result<LoginResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("LoginResponse", encode_login_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_house_create_house_reply(
    reply: Result<House, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("House", encode_house(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_house_get_house_reply(
    reply: Result<House, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("House", encode_house(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_house_update_house_reply(
    reply: Result<House, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("House", encode_house(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_house_delete_house_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_house_list_houses_reply(
    reply: Result<HouseItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("HouseItems", encode_house_list_houses_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_create_member_reply(
    reply: Result<Member, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Member", encode_member(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_get_member_reply(
    reply: Result<Member, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Member", encode_member(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_get_member_by_identity_reply(
    reply: Result<Member, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Member", encode_member(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_update_member_reply(
    reply: Result<Member, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Member", encode_member(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_deactivate_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_reactivate_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_list_members_reply(
    reply: Result<MemberItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("MemberItems", encode_member_list_members_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trusted_domain_add_trusted_domain_reply(
    reply: Result<TrustedDomain, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("TrustedDomain", encode_trusted_domain(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trusted_domain_remove_trusted_domain_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trusted_domain_list_trusted_domains_reply(
    reply: Result<TrustedDomainItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "TrustedDomainItems",
            encode_trusted_domain_list_trusted_domains_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trusted_domain_is_domain_trusted_reply(
    reply: Result<BoolResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("BoolResponse", encode_bool_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_create_role_reply(
    reply: Result<Role, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Role", encode_role(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_update_role_reply(
    reply: Result<Role, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Role", encode_role(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_delete_role_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_list_roles_reply(
    reply: Result<RoleItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("RoleItems", encode_role_list_roles_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_grant_role_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_revoke_role_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_role_list_member_roles_reply(
    reply: Result<RoleItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("RoleItems", encode_role_list_member_roles_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_create_skill_reply(
    reply: Result<Skill, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Skill", encode_skill(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_update_skill_reply(
    reply: Result<Skill, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Skill", encode_skill(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_delete_skill_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_list_skills_reply(
    reply: Result<SkillItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("SkillItems", encode_skill_list_skills_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_add_member_skill_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_remove_member_skill_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_list_member_skills_reply(
    reply: Result<SkillItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "SkillItems",
            encode_skill_list_member_skills_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_add_group_skill_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_remove_group_skill_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_skill_list_group_skills_reply(
    reply: Result<SkillItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "SkillItems",
            encode_skill_list_group_skills_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_create_group_reply(
    reply: Result<Group, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Group", encode_group(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_update_group_reply(
    reply: Result<Group, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Group", encode_group(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_delete_group_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_list_groups_reply(
    reply: Result<GroupItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("GroupItems", encode_group_list_groups_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_add_group_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_remove_group_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_group_list_group_members_reply(
    reply: Result<MemberItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "MemberItems",
            encode_group_list_group_members_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_create_project_reply(
    reply: Result<Project, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Project", encode_project(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_get_project_reply(
    reply: Result<Project, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Project", encode_project(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_update_project_reply(
    reply: Result<Project, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Project", encode_project(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_delete_project_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_projects_reply(
    reply: Result<ProjectList, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("ProjectList", encode_project_list(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_project_tasks_reply(
    reply: Result<TaskList, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("TaskList", encode_task_list(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_add_project_task_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_remove_project_task_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_set_project_task_position_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_project_members_reply(
    reply: Result<MemberItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "MemberItems",
            encode_project_list_project_members_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_add_project_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_remove_project_member_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_project_owners_reply(
    reply: Result<MemberItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "MemberItems",
            encode_project_list_project_owners_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_add_project_owner_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_remove_project_owner_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_milestones_reply(
    reply: Result<MilestoneItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "MilestoneItems",
            encode_project_list_milestones_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_create_milestone_reply(
    reply: Result<Milestone, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Milestone", encode_milestone(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_update_milestone_reply(
    reply: Result<Milestone, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Milestone", encode_milestone(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_delete_milestone_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_set_project_visibility_reply(
    reply: Result<Project, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Project", encode_project(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_list_project_grants_reply(
    reply: Result<GrantItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "GrantItems",
            encode_project_list_project_grants_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_put_project_grant_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_project_delete_project_grant_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_create_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_get_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_update_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_delete_event_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_delete_event_and_future_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_list_events_reply(
    reply: Result<EventItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EventItems", encode_event_list_events_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_get_calendar_view_reply(
    reply: Result<CalendarView, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CalendarView", encode_calendar_view(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_set_calendar_view_reply(
    reply: Result<CalendarView, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CalendarView", encode_calendar_view(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_accept_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_recover_edit_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_decline_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_event_list_local_events_reply(
    reply: Result<EventItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "EventItems",
            encode_event_list_local_events_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_list_project_deadlines_reply(
    reply: Result<ProjectDeadlineList, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("ProjectDeadlineList", encode_project_deadline_list(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_get_status_reply(
    reply: Result<CalendarStatus, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CalendarStatus", encode_calendar_status(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_configure_calendar_reply(
    reply: Result<CalendarStatus, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CalendarStatus", encode_calendar_status(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_begin_connect_reply(
    reply: Result<CalendarConnectResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "CalendarConnectResponse",
            encode_calendar_connect_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_complete_connect_reply(
    reply: Result<CalendarStatus, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("CalendarStatus", encode_calendar_status(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_disconnect_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_preview_migration_reply(
    reply: Result<CalendarMigrationRowItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "CalendarMigrationRowItems",
            encode_calendar_preview_migration_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_list_trash_reply(
    reply: Result<CalendarTrashEntryItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "CalendarTrashEntryItems",
            encode_calendar_list_trash_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_calendar_restore_event_reply(
    reply: Result<Event, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Event", encode_event(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_create_task_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_get_task_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_update_task_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_delete_task_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_list_tasks_reply(
    reply: Result<TaskList, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("TaskList", encode_task_list(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_create_personal_task_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_set_task_visibility_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_list_task_grants_reply(
    reply: Result<GrantItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("GrantItems", encode_task_list_task_grants_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_put_task_grant_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_task_delete_task_grant_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_dependency_add_dependency_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_dependency_remove_dependency_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_dependency_get_dependencies_reply(
    reply: Result<DependencyGraph, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("DependencyGraph", encode_dependency_graph(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_comment_create_comment_reply(
    reply: Result<Comment, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Comment", encode_comment(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_comment_get_comment_reply(
    reply: Result<Comment, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Comment", encode_comment(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_comment_update_comment_reply(
    reply: Result<Comment, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Comment", encode_comment(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_comment_delete_comment_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_comment_list_comments_reply(
    reply: Result<CommentItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "CommentItems",
            encode_comment_list_comments_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_notification_list_notifications_reply(
    reply: Result<NotificationItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "NotificationItems",
            encode_notification_list_notifications_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_notification_unread_count_reply(
    reply: Result<NotificationUnreadCount, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "NotificationUnreadCount",
            encode_notification_unread_count(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_notification_mark_read_reply(
    reply: Result<Notification, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Notification", encode_notification(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_notification_mark_all_read_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_share_create_share_reply(
    reply: Result<Share, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Share", encode_share(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_share_delete_share_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_share_list_shares_by_resource_reply(
    reply: Result<ShareItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "ShareItems",
            encode_share_list_shares_by_resource_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_share_check_access_reply(
    reply: Result<Share, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Share", encode_share(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_member_audit_list_audits_for_member_reply(
    reply: Result<MemberAuditItems, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => (
            "MemberAuditItems",
            encode_member_audit_list_audits_for_member_response(&value)?,
        ),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_settings_get_settings_reply(
    reply: Result<EffectiveSettings, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EffectiveSettings", encode_effective_settings(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_settings_update_settings_reply(
    reply: Result<EffectiveSettings, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EffectiveSettings", encode_effective_settings(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_bug_report_bug_reply(
    reply: Result<Task, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("Task", encode_task(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_audit_query_audit_reply(
    reply: Result<AuditPage, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("AuditPage", encode_audit_page(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trash_list_trash_reply(
    reply: Result<TrashPage, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("TrashPage", encode_trash_page(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trash_restore_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}

pub fn encode_trash_purge_reply(
    reply: Result<EmptyResponse, ServiceError>,
) -> Result<(&'static str, Vec<u8>), CsilCborError> {
    Ok(match reply {
        Ok(value) => ("EmptyResponse", encode_empty_response(&value)?),
        Err(value) => ("ServiceError", encode_service_error(&value)?),
    })
}
