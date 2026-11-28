use std::cmp::Ordering;
use std::fmt;

use crate::error::{CoreError, Result};

/// Tipi di dato supportati per la scansione e la modifica in memoria (incluso `All` in stile Cheat Engine).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ValueType {
    All,
    U8,
    U16,
    #[default]
    U32,
    U64,
    F32,
    F64,
    Boolean,
    Utf8String,
    ByteArray,
}

impl ValueType {
    pub const ALL: &'static [ValueType] = &[
        ValueType::All,
        ValueType::U8,
        ValueType::U16,
        ValueType::U32,
        ValueType::U64,
        ValueType::F32,
        ValueType::F64,
        ValueType::Boolean,
        ValueType::Utf8String,
        ValueType::ByteArray,
    ];

    /// Tipi concreti utilizzabili per una singola cella della Cheat List.
    pub const CONCRETE_TYPES: &'static [ValueType] = &[
        ValueType::U8,
        ValueType::U16,
        ValueType::U32,
        ValueType::U64,
        ValueType::F32,
        ValueType::F64,
        ValueType::Boolean,
        ValueType::Utf8String,
        ValueType::ByteArray,
    ];

    /// Etichetta mostrata nella UI.
    pub fn label(&self) -> &'static str {
        match self {
            ValueType::All => "All",
            ValueType::U8 => "1 Byte",
            ValueType::U16 => "2 Bytes",
            ValueType::U32 => "4 Bytes",
            ValueType::U64 => "8 Bytes",
            ValueType::F32 => "Float",
            ValueType::F64 => "Double",
            ValueType::Boolean => "Boolean",
            ValueType::Utf8String => "String (UTF-8)",
            ValueType::ByteArray => "Byte Array (AOB)",
        }
    }

    /// Allineamento naturale in memoria (in byte) per la scansione veloce.
    #[inline]
    pub fn alignment(&self) -> usize {
        match self {
            ValueType::All
            | ValueType::U8
            | ValueType::Boolean
            | ValueType::Utf8String
            | ValueType::ByteArray => 1,
            ValueType::U16 => 2,
            ValueType::U32 | ValueType::F32 => 4,
            ValueType::U64 | ValueType::F64 => 8,
        }
    }

    /// Dimensione fissa in byte (se applicabile).
    #[inline]
    pub fn fixed_size(&self) -> Option<usize> {
        match self {
            ValueType::U8 | ValueType::Boolean => Some(1),
            ValueType::U16 => Some(2),
            ValueType::U32 | ValueType::F32 => Some(4),
            ValueType::U64 | ValueType::F64 => Some(8),
            ValueType::All | ValueType::Utf8String | ValueType::ByteArray => None,
        }
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// Modalità di confronto complete in stile Cheat Engine.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScanType {
    #[default]
    ExactValue,
    BiggerThan,
    SmallerThan,
    ValueBetween,
    UnknownInitialValue,
    Increased,
    IncreasedBy,
    Decreased,
    DecreasedBy,
    Changed,
    Unchanged,
}

impl ScanType {
    /// Tipi di scansione validi per la prima scansione (First Scan / New Scan) su tipi numerici.
    pub const FIRST_SCAN_TYPES: &'static [ScanType] = &[
        ScanType::ExactValue,
        ScanType::BiggerThan,
        ScanType::SmallerThan,
        ScanType::ValueBetween,
        ScanType::UnknownInitialValue,
    ];

    /// Tutti i tipi di scansione validi per Next Scan su tipi numerici.
    pub const ALL: &'static [ScanType] = &[
        ScanType::ExactValue,
        ScanType::BiggerThan,
        ScanType::SmallerThan,
        ScanType::ValueBetween,
        ScanType::Increased,
        ScanType::IncreasedBy,
        ScanType::Decreased,
        ScanType::DecreasedBy,
        ScanType::Changed,
        ScanType::Unchanged,
    ];

    const FIRST_SCAN_EXACT_ONLY: &'static [ScanType] = &[ScanType::ExactValue];
    const FIRST_SCAN_BOOL_TYPES: &'static [ScanType] =
        &[ScanType::ExactValue, ScanType::UnknownInitialValue];
    const NEXT_SCAN_NON_NUMERIC: &'static [ScanType] =
        &[ScanType::ExactValue, ScanType::Changed, ScanType::Unchanged];

    /// Restituisce l'insieme di modalità di scansione compatibili con `value_type` e lo stato della sessione.
    pub fn valid_types(value_type: ValueType, has_active_scan: bool) -> &'static [ScanType] {
        match (value_type, has_active_scan) {
            (ValueType::Utf8String | ValueType::ByteArray, false) => Self::FIRST_SCAN_EXACT_ONLY,
            (ValueType::Utf8String | ValueType::ByteArray, true) => Self::NEXT_SCAN_NON_NUMERIC,
            (ValueType::Boolean, false) => Self::FIRST_SCAN_BOOL_TYPES,
            (ValueType::Boolean, true) => Self::NEXT_SCAN_NON_NUMERIC,
            (_, false) => Self::FIRST_SCAN_TYPES,
            (_, true) => Self::ALL,
        }
    }

    pub fn label_en(&self) -> &'static str {
        match self {
            ScanType::ExactValue => "Exact Value",
            ScanType::BiggerThan => "Bigger than...",
            ScanType::SmallerThan => "Smaller than...",
            ScanType::ValueBetween => "Value between...",
            ScanType::UnknownInitialValue => "Unknown initial value",
            ScanType::Increased => "Increased value",
            ScanType::IncreasedBy => "Increased value by...",
            ScanType::Decreased => "Decreased value",
            ScanType::DecreasedBy => "Decreased value by...",
            ScanType::Changed => "Changed value",
            ScanType::Unchanged => "Unchanged value",
        }
    }

    pub fn label_it(&self) -> &'static str {
        match self {
            ScanType::ExactValue => "Valore Esatto",
            ScanType::BiggerThan => "Maggiore di...",
            ScanType::SmallerThan => "Minore di...",
            ScanType::ValueBetween => "Valore tra...",
            ScanType::UnknownInitialValue => "Valore iniziale ignoto",
            ScanType::Increased => "Valore aumentato",
            ScanType::IncreasedBy => "Aumentato di...",
            ScanType::Decreased => "Valore diminuito",
            ScanType::DecreasedBy => "Diminuito di...",
            ScanType::Changed => "Valore cambiato",
            ScanType::Unchanged => "Valore invariato",
        }
    }

    pub fn label(&self) -> &'static str {
        self.label_en()
    }

    pub fn requires_target_value(&self) -> bool {
        matches!(
            self,
            ScanType::ExactValue
                | ScanType::BiggerThan
                | ScanType::SmallerThan
                | ScanType::ValueBetween
                | ScanType::IncreasedBy
                | ScanType::DecreasedBy
        )
    }

    pub fn requires_secondary_value(&self) -> bool {
        matches!(self, ScanType::ValueBetween)
    }
}

impl fmt::Display for ScanType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.label())
    }
}

/// Direzione della variazione del valore (usata per le frecce verde ↑ e rossa ↓ nella UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueTrend {
    Unchanged,
    Increased,
    Decreased,
}

/// Valore tipizzato per lettura, scrittura e confronto.
#[derive(Debug, Clone, PartialEq)]
pub enum ScanValue {
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Boolean(bool),
    Utf8String(String),
    ByteArray(Vec<u8>),
}

fn parse_u64_flexible(
    s: &str,
    force_hex: bool,
) -> std::result::Result<u64, std::num::ParseIntError> {
    let clean = s.trim().replace('_', "");
    if let Some(hex) = clean
        .strip_prefix("0x")
        .or_else(|| clean.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
    } else if force_hex {
        u64::from_str_radix(&clean, 16)
    } else {
        clean.parse::<u64>()
    }
}

fn parse_byte_array(input: &str) -> Option<Vec<u8>> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.contains([' ', ',', '\t']) {
        let mut out = Vec::new();
        for tok in trimmed.split([' ', ',', '\t']).filter(|t| !t.is_empty()) {
            let hex = tok
                .strip_prefix("0x")
                .or_else(|| tok.strip_prefix("0X"))
                .unwrap_or(tok);
            let b = u8::from_str_radix(hex, 16).ok()?;
            out.push(b);
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    } else {
        let hex = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        if !hex.len().is_multiple_of(2) {
            return None;
        }
        let mut out = Vec::with_capacity(hex.len() / 2);
        for i in (0..hex.len()).step_by(2) {
            let b = u8::from_str_radix(&hex[i..i + 2], 16).ok()?;
            out.push(b);
        }
        Some(out)
    }
}

impl ScanValue {
    pub fn parse(value_type: ValueType, input: &str) -> Result<Self> {
        Self::parse_with_radix(value_type, input, false)
    }

    pub fn parse_with_radix(value_type: ValueType, input: &str, force_hex: bool) -> Result<Self> {
        let s = input.trim();
        let make_err = || CoreError::InvalidValueInput {
            value_type: value_type.label().to_string(),
            input: input.to_string(),
        };

        match value_type {
            ValueType::All => {
                let candidates = Self::parse_all_candidates(input, force_hex)?;
                candidates.into_iter().next().ok_or_else(make_err)
            }
            ValueType::U8 => {
                let v = parse_u64_flexible(s, force_hex).map_err(|_| make_err())?;
                let v8 = u8::try_from(v).map_err(|_| make_err())?;
                Ok(ScanValue::U8(v8))
            }
            ValueType::U16 => {
                let v = parse_u64_flexible(s, force_hex).map_err(|_| make_err())?;
                let v16 = u16::try_from(v).map_err(|_| make_err())?;
                Ok(ScanValue::U16(v16))
            }
            ValueType::U32 => {
                let v = parse_u64_flexible(s, force_hex).map_err(|_| make_err())?;
                let v32 = u32::try_from(v).map_err(|_| make_err())?;
                Ok(ScanValue::U32(v32))
            }
            ValueType::U64 => {
                let v = parse_u64_flexible(s, force_hex).map_err(|_| make_err())?;
                Ok(ScanValue::U64(v))
            }
            ValueType::F32 => {
                let v = if force_hex || s.starts_with("0x") || s.starts_with("0X") {
                    parse_u64_flexible(s, true).map_err(|_| make_err())? as f32
                } else {
                    s.parse::<f32>().map_err(|_| make_err())?
                };
                if !v.is_finite() {
                    return Err(make_err());
                }
                Ok(ScanValue::F32(v))
            }
            ValueType::F64 => {
                let v = if force_hex || s.starts_with("0x") || s.starts_with("0X") {
                    parse_u64_flexible(s, true).map_err(|_| make_err())? as f64
                } else {
                    s.parse::<f64>().map_err(|_| make_err())?
                };
                if !v.is_finite() {
                    return Err(make_err());
                }
                Ok(ScanValue::F64(v))
            }
            ValueType::Boolean => match s.to_lowercase().as_str() {
                "true" | "1" | "on" | "yes" => Ok(ScanValue::Boolean(true)),
                "false" | "0" | "off" | "no" => Ok(ScanValue::Boolean(false)),
                _ => Err(make_err()),
            },
            ValueType::Utf8String => {
                if input.is_empty() {
                    return Err(make_err());
                }
                Ok(ScanValue::Utf8String(input.to_string()))
            }
            ValueType::ByteArray => {
                let bytes = parse_byte_array(s).ok_or_else(make_err)?;
                Ok(ScanValue::ByteArray(bytes))
            }
        }
    }

    /// Effettua il parsing del valore target per `Next Scan` gestendo correttamente `ValueType::All`
    /// sia con input decimale, esadecimale, virgola mobile o stringa.
    pub fn parse_next_scan_target(
        value_type: ValueType,
        input: &str,
        force_hex: bool,
    ) -> Result<Self> {
        if value_type != ValueType::All {
            return Self::parse_with_radix(value_type, input, force_hex);
        }

        let s = input.trim();
        if s.is_empty() {
            return Err(CoreError::InvalidValueInput {
                value_type: ValueType::All.label().to_string(),
                input: input.to_string(),
            });
        }

        if force_hex || s.starts_with("0x") || s.starts_with("0X") {
            if let Ok(v) = parse_u64_flexible(s, true) {
                return Ok(ScanValue::U64(v));
            }
            if let Ok(aob) = Self::parse_with_radix(ValueType::ByteArray, s, true) {
                return Ok(aob);
            }
        } else {
            if let Ok(v) = s.parse::<u64>() {
                return Ok(ScanValue::U64(v));
            }
            if let Ok(v) = s.parse::<f64>() {
                if v.is_finite() {
                    return Ok(ScanValue::F64(v));
                }
            }
            if let Ok(b) = Self::parse_with_radix(ValueType::Boolean, s, false) {
                return Ok(b);
            }
        }

        Ok(ScanValue::Utf8String(input.to_string()))
    }

    /// Genera tutti i candidati tipizzati per una scansione `ValueType::All` (in stile Cheat Engine).
    pub fn parse_all_candidates(input: &str, force_hex: bool) -> Result<Vec<Self>> {
        let s = input.trim();
        if s.is_empty() {
            return Err(CoreError::InvalidValueInput {
                value_type: ValueType::All.label().to_string(),
                input: input.to_string(),
            });
        }

        let is_hex_mode = force_hex || s.starts_with("0x") || s.starts_with("0X");
        let candidate_types: &[ValueType] = if is_hex_mode {
            &[
                ValueType::U32,
                ValueType::U64,
                ValueType::U16,
                ValueType::U8,
                ValueType::F32,
                ValueType::F64,
            ]
        } else {
            &[
                ValueType::U32,
                ValueType::F32,
                ValueType::F64,
                ValueType::U64,
                ValueType::U16,
                ValueType::U8,
                ValueType::Boolean,
            ]
        };

        let mut out = Vec::new();
        for &vt in candidate_types {
            if let Ok(val) = Self::parse_with_radix(vt, s, force_hex) {
                if !out.contains(&val) {
                    out.push(val);
                }
            }
        }

        if out.is_empty() {
            if let Ok(aob) = Self::parse_with_radix(ValueType::ByteArray, s, force_hex) {
                out.push(aob);
            }
            if let Ok(utf8) = Self::parse_with_radix(ValueType::Utf8String, input, false) {
                out.push(utf8);
            }
        }

        if out.is_empty() {
            return Err(CoreError::InvalidValueInput {
                value_type: ValueType::All.label().to_string(),
                input: input.to_string(),
            });
        }

        Ok(out)
    }

    pub fn value_type(&self) -> ValueType {
        match self {
            ScanValue::U8(_) => ValueType::U8,
            ScanValue::U16(_) => ValueType::U16,
            ScanValue::U32(_) => ValueType::U32,
            ScanValue::U64(_) => ValueType::U64,
            ScanValue::F32(_) => ValueType::F32,
            ScanValue::F64(_) => ValueType::F64,
            ScanValue::Boolean(_) => ValueType::Boolean,
            ScanValue::Utf8String(_) => ValueType::Utf8String,
            ScanValue::ByteArray(_) => ValueType::ByteArray,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            ScanValue::U8(v) => vec![*v],
            ScanValue::U16(v) => v.to_ne_bytes().to_vec(),
            ScanValue::U32(v) => v.to_ne_bytes().to_vec(),
            ScanValue::U64(v) => v.to_ne_bytes().to_vec(),
            ScanValue::F32(v) => v.to_ne_bytes().to_vec(),
            ScanValue::F64(v) => v.to_ne_bytes().to_vec(),
            ScanValue::Boolean(v) => vec![u8::from(*v)],
            ScanValue::Utf8String(s) => s.as_bytes().to_vec(),
            ScanValue::ByteArray(b) => b.clone(),
        }
    }

    pub fn from_bytes(value_type: ValueType, bytes: &[u8]) -> Option<Self> {
        match value_type {
            ValueType::All => None,
            ValueType::U8 => Some(ScanValue::U8(*bytes.first()?)),
            ValueType::U16 => Some(ScanValue::U16(u16::from_ne_bytes(
                bytes.get(..2)?.try_into().ok()?,
            ))),
            ValueType::U32 => Some(ScanValue::U32(u32::from_ne_bytes(
                bytes.get(..4)?.try_into().ok()?,
            ))),
            ValueType::U64 => Some(ScanValue::U64(u64::from_ne_bytes(
                bytes.get(..8)?.try_into().ok()?,
            ))),
            ValueType::F32 => {
                let v = f32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
                if v.is_finite() {
                    Some(ScanValue::F32(v))
                } else {
                    None
                }
            }
            ValueType::F64 => {
                let v = f64::from_ne_bytes(bytes.get(..8)?.try_into().ok()?);
                if v.is_finite() {
                    Some(ScanValue::F64(v))
                } else {
                    None
                }
            }
            ValueType::Boolean => match *bytes.first()? {
                0 => Some(ScanValue::Boolean(false)),
                1 => Some(ScanValue::Boolean(true)),
                _ => None,
            },
            ValueType::Utf8String => {
                let s = std::str::from_utf8(bytes).ok()?;
                Some(ScanValue::Utf8String(s.to_string()))
            }
            ValueType::ByteArray => Some(ScanValue::ByteArray(bytes.to_vec())),
        }
    }

    #[inline]
    pub fn byte_len(&self) -> usize {
        match self {
            ScanValue::U8(_) | ScanValue::Boolean(_) => 1,
            ScanValue::U16(_) => 2,
            ScanValue::U32(_) | ScanValue::F32(_) => 4,
            ScanValue::U64(_) | ScanValue::F64(_) => 8,
            ScanValue::Utf8String(s) => s.len(),
            ScanValue::ByteArray(b) => b.len(),
        }
    }

    /// Converte il valore in `f64` per confronti numerici e tracciamento nei grafici `egui_plot`.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ScanValue::U8(v) => Some(*v as f64),
            ScanValue::U16(v) => Some(*v as f64),
            ScanValue::U32(v) => Some(*v as f64),
            ScanValue::U64(v) => Some(*v as f64),
            ScanValue::F32(v) => Some(*v as f64),
            ScanValue::F64(v) => Some(*v),
            ScanValue::Boolean(v) => Some(if *v { 1.0 } else { 0.0 }),
            ScanValue::Utf8String(_) | ScanValue::ByteArray(_) => None,
        }
    }

    /// Converte i tipi interi senza segno in `u64` per confronti cross-type senza perdita di precisione.
    fn as_u64_exact(&self) -> Option<u64> {
        match self {
            ScanValue::U8(v) => Some(*v as u64),
            ScanValue::U16(v) => Some(*v as u64),
            ScanValue::U32(v) => Some(*v as u64),
            ScanValue::U64(v) => Some(*v),
            _ => None,
        }
    }

    pub fn cmp_values(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (ScanValue::U8(a), ScanValue::U8(b)) => Some(a.cmp(b)),
            (ScanValue::U16(a), ScanValue::U16(b)) => Some(a.cmp(b)),
            (ScanValue::U32(a), ScanValue::U32(b)) => Some(a.cmp(b)),
            (ScanValue::U64(a), ScanValue::U64(b)) => Some(a.cmp(b)),
            (ScanValue::F32(a), ScanValue::F32(b)) => {
                if (a - b).abs() <= 1e-4 {
                    Some(Ordering::Equal)
                } else {
                    a.partial_cmp(b)
                }
            }
            (ScanValue::F64(a), ScanValue::F64(b)) => {
                if (a - b).abs() <= 1e-7 {
                    Some(Ordering::Equal)
                } else {
                    a.partial_cmp(b)
                }
            }
            (ScanValue::Boolean(a), ScanValue::Boolean(b)) => Some(a.cmp(b)),
            (ScanValue::Utf8String(a), ScanValue::Utf8String(b)) => Some(a.cmp(b)),
            (ScanValue::ByteArray(a), ScanValue::ByteArray(b)) => Some(a.cmp(b)),
            _ => {
                // Confronto esatto fra interi di ampiezza diversa (es. U32 vs U64 in ValueType::All)
                if let (Some(ua), Some(ub)) = (self.as_u64_exact(), other.as_u64_exact()) {
                    return Some(ua.cmp(&ub));
                }
                // Confronto cross-type tramite f64 (es. F32 vs F64 / U32 vs F64)
                let fa = self.as_f64()?;
                let fb = other.as_f64()?;
                if (fa - fb).abs() <= 1e-5 {
                    Some(Ordering::Equal)
                } else {
                    fa.partial_cmp(&fb)
                }
            }
        }
    }
}

impl fmt::Display for ScanValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanValue::U8(v) => write!(f, "{}", v),
            ScanValue::U16(v) => write!(f, "{}", v),
            ScanValue::U32(v) => write!(f, "{}", v),
            ScanValue::U64(v) => write!(f, "{}", v),
            ScanValue::F32(v) => {
                if (v.fract()).abs() < 1e-4 {
                    write!(f, "{:.0}", v)
                } else {
                    write!(f, "{:.2}", v)
                }
            }
            ScanValue::F64(v) => {
                if (v.fract()).abs() < 1e-7 {
                    write!(f, "{:.0}", v)
                } else {
                    write!(f, "{:.4}", v)
                }
            }
            ScanValue::Boolean(v) => write!(f, "{}", v),
            ScanValue::Utf8String(s) => write!(f, "{}", s),
            ScanValue::ByteArray(bytes) => {
                let hex: Vec<String> = bytes.iter().map(|b| format!("{:02X}", b)).collect();
                write!(f, "{}", hex.join(" "))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_roundtrips_all_scan_value_types() {
        let u32_val = ScanValue::parse(ValueType::U32, "2675").unwrap();
        assert_eq!(u32_val, ScanValue::U32(2675));
        assert_eq!(
            ScanValue::from_bytes(ValueType::U32, &u32_val.to_bytes()),
            Some(ScanValue::U32(2675))
        );

        let hex_u64 = ScanValue::parse(ValueType::U64, "0x1000").unwrap();
        assert_eq!(hex_u64, ScanValue::U64(4096));

        let bool_val = ScanValue::parse(ValueType::Boolean, "true").unwrap();
        assert_eq!(bool_val, ScanValue::Boolean(true));
        assert_eq!(bool_val.to_bytes(), vec![1u8]);

        let str_val = ScanValue::parse(ValueType::Utf8String, "OxideScan").unwrap();
        assert_eq!(str_val.to_bytes(), b"OxideScan");

        let aob_val = ScanValue::parse(ValueType::ByteArray, "DE AD BE EF").unwrap();
        assert_eq!(aob_val, ScanValue::ByteArray(vec![0xDE, 0xAD, 0xBE, 0xEF]));
    }

    #[test]
    fn parse_all_candidates_generates_multi_type_targets_for_numeric_input() {
        let candidates = ScanValue::parse_all_candidates("100", false).unwrap();
        assert!(candidates.contains(&ScanValue::U8(100)));
        assert!(candidates.contains(&ScanValue::U16(100)));
        assert!(candidates.contains(&ScanValue::U32(100)));
        assert!(candidates.contains(&ScanValue::U64(100)));
        assert!(candidates.contains(&ScanValue::F32(100.0)));
        assert!(candidates.contains(&ScanValue::F64(100.0)));
    }

    #[test]
    fn parse_all_candidates_respects_hex_mode_for_floats_and_integers() {
        // 0x64 = 100 in decimale: sia gli interi sia i float devono corrispondere a 100 (non 64.0!)
        let candidates = ScanValue::parse_all_candidates("64", true).unwrap();
        assert!(candidates.contains(&ScanValue::U32(100)));
        assert!(candidates.contains(&ScanValue::F32(100.0)));
        assert!(!candidates.contains(&ScanValue::F32(64.0)));
    }

    #[test]
    fn parse_next_scan_target_handles_all_hex_and_strings() {
        assert_eq!(
            ScanValue::parse_next_scan_target(ValueType::All, "FF", true).unwrap(),
            ScanValue::U64(255)
        );
        assert_eq!(
            ScanValue::parse_next_scan_target(ValueType::All, "12.5", false).unwrap(),
            ScanValue::F64(12.5)
        );
        assert_eq!(
            ScanValue::parse_next_scan_target(ValueType::All, "HeroName", false).unwrap(),
            ScanValue::Utf8String("HeroName".to_string())
        );
    }

    #[test]
    fn scan_type_valid_types_restricts_non_numeric_types() {
        assert_eq!(
            ScanType::valid_types(ValueType::Utf8String, false),
            &[ScanType::ExactValue]
        );
        assert_eq!(
            ScanType::valid_types(ValueType::ByteArray, true),
            &[ScanType::ExactValue, ScanType::Changed, ScanType::Unchanged]
        );
        assert!(ScanType::valid_types(ValueType::U32, true).contains(&ScanType::IncreasedBy));
    }
}
