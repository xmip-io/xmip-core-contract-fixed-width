#![forbid(unsafe_code)]
// A Party's bytes, and the copybook that comes with them, are read here:
// every offset, length and index is checked and refused when it does not
// fit, never wrapped or a panic; the tests' own made-up bytes are left to
// them.
#![cfg_attr(
    not(test),
    warn(clippy::arithmetic_side_effects, clippy::indexing_slicing)
)]

//! The fixed-width content contract — a technology of `xmip-core-contract`.
//!
//! Two claims, decided 2026-09-07: **well-formedness is a given** — the Stream
//! is text — and **conformance is a given once a contract is named**: a Receive
//! or Send Location that refers to this contract with a layout bound has every
//! record held to it.
//!
//! The layout language is the COBOL copybook, because that is what fixed-width
//! files come with: a mainframe hands over a `.cpy` beside the data, and the
//! flat-file schemas of the products Xmip replaces were hand-transcriptions of
//! it. [`copybook`] documents the subset read. Records are lines when the text
//! has line breaks, and consecutive record-length slices when it does not.
//!
//! **Built with its `declaration` feature alone** the crate is
//! [`declaration`].

#[cfg(feature = "declaration")]
pub mod declaration;

#[cfg(feature = "default")]
pub mod copybook;

#[cfg(feature = "default")]
use contract::{
    Contract, ContractDescriptor, ContractError, ContractFactory, ContractId, ValidationIssue,
    ValidationResult,
};
#[cfg(feature = "default")]
use copybook::{Field, Layout};
#[cfg(feature = "default")]
use stream::BaseStream;
#[cfg(feature = "default")]
use xcore::settings::Settings;

/// The fixed-width contract, bare or bound to a layout.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct FixedWidth {
    descriptor: ContractDescriptor,
    layout: Option<Layout>,
}

#[cfg(feature = "default")]
impl FixedWidth {
    /// Text only.
    #[must_use]
    pub fn new() -> Self {
        Self {
            descriptor: descriptor("fixed-width".to_string()),
            layout: None,
        }
    }

    /// Text laid out by the copybook `text`.
    ///
    /// # Errors
    /// The copybook must be within the subset [`copybook`] documents.
    pub fn with_copybook(text: &str) -> Result<Self, ContractError> {
        let layout = Layout::parse(text)?;
        Ok(Self {
            descriptor: descriptor(format!("fixed-width:{}", layout.record_name())),
            layout: Some(layout),
        })
    }

    /// Whether a layout is bound.
    #[must_use]
    pub fn is_bound(&self) -> bool {
        self.layout.is_some()
    }
}

#[cfg(feature = "default")]
impl Default for FixedWidth {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "default")]
fn descriptor(id: String) -> ContractDescriptor {
    ContractDescriptor {
        id: ContractId(id),
        version: "1".to_string(),
        representation: codec::mime::PLAIN_TEXT.to_string(),
    }
}

#[cfg(feature = "default")]
impl Contract for FixedWidth {
    fn descriptor(&self) -> &ContractDescriptor {
        &self.descriptor
    }

    fn identify(&self, stream: &BaseStream) -> Result<bool, ContractError> {
        // Text is the claim; a layout narrows nothing here, so a wrong-length
        // file is reported by validate rather than silently unclaimed.
        Ok(contract::text(stream)?.is_ok())
    }

    fn validate(&self, stream: &BaseStream) -> Result<ValidationResult, ContractError> {
        let text = match contract::text(stream)? {
            Ok(text) => text,
            Err(error) => {
                return Ok(ValidationResult::of(vec![ValidationIssue::at(
                    "malformed",
                    format!("not UTF-8 text: {error}"),
                    format!("byte {}", error.valid_up_to()),
                )]));
            }
        };
        let Some(layout) = &self.layout else {
            return Ok(ValidationResult::of(Vec::new()));
        };
        let mut issues = Vec::new();
        // No record holds more characters than the text has bytes, whatever
        // length the copybook declares.
        let mut starts = Vec::with_capacity(layout.record_length().min(text.len()));
        for (record, ordinal) in records(text, layout.record_length()).zip(1..) {
            check_record(layout, record, ordinal, &mut starts, &mut issues);
        }
        Ok(ValidationResult::of(issues))
    }
}

/// Records are lines when the text has any, else slices of the record length.
#[cfg(feature = "default")]
fn records(text: &str, length: usize) -> Box<dyn Iterator<Item = &str> + '_> {
    if text.contains('\n') {
        Box::new(
            text.lines()
                .map(|line| line.trim_suffix('\r'))
                .filter(|line| !line.is_empty()),
        )
    } else {
        // `length` characters from every `length`th, the last what remains;
        // a layout of no characters cuts an empty record at each one.
        let step = length.max(1);
        let mut rest = text;
        Box::new(std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let cut = |characters: usize| {
                rest.char_indices()
                    .nth(characters)
                    .map_or(rest.len(), |(at, _)| at)
            };
            let end = cut(length);
            let next = if step == length { end } else { cut(step) };
            let record = rest.get(..end)?;
            rest = rest.get(next..)?;
            Some(record)
        }))
    }
}

/// `record`, the `ordinal`th, held to `layout`: its length in characters,
/// then each field, borrowed from the record by where its characters start
/// (`starts`, the one buffer every record of a Stream fills in turn).
#[cfg(feature = "default")]
fn check_record(
    layout: &Layout,
    record: &str,
    ordinal: usize,
    starts: &mut Vec<usize>,
    out: &mut Vec<ValidationIssue>,
) {
    starts.clear();
    starts.extend(record.char_indices().map(|(at, _)| at));
    let characters = starts.len();
    let at = format!("record {ordinal}");
    if characters != layout.record_length() {
        let message = format!(
            "is {characters} characters, the layout is {}",
            layout.record_length()
        );
        out.push(ValidationIssue::at("length", message, at));
        return;
    }
    // The byte character `n` starts at; one past the last is the record's end.
    let byte = |n: usize| {
        if n == characters {
            Some(record.len())
        } else {
            starts.get(n).copied()
        }
    };
    for field in layout.fields() {
        let value = field
            .offset
            .checked_add(field.length)
            .and_then(|end| record.get(byte(field.offset)?..byte(end)?));
        let departed = match value {
            Some(value) => departure(field, value),
            // The copybook lays every field inside the record length, which
            // this record has; a field past it is reported, never sliced.
            None => Some(format!("lies past the record's {characters} characters")),
        };
        if let Some(message) = departed {
            out.push(ValidationIssue::at(
                "value",
                message,
                format!("{at} / {}", field.name),
            ));
        }
    }
}

/// Why a value does not fit its field, or `None` when it does.
#[cfg(feature = "default")]
fn departure(field: &Field, value: &str) -> Option<String> {
    if !field.numeric {
        return None;
    }
    let trimmed = value.trim();
    if trimmed.is_empty() {
        // An unused occurrence is blank on every mainframe file ever handed over.
        return None;
    }
    let digits = trimmed
        .trim_start_matches(['+', '-'])
        .trim_end_matches(['+', '-']);
    // The signs trimmed off its two ends: `digits` lies within `trimmed`.
    let signs = trimmed.len().abs_diff(digits.len());
    if signs > 1 || (signs == 1 && !field.signed) {
        return Some(format!("{trimmed:?} carries a sign the picture does not"));
    }
    if !digits
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return Some(format!("{trimmed:?} is not numeric"));
    }
    None
}

/// Loads the contract a Location names: an empty reference is the bare
/// contract, anything else is the path of a copybook file.
#[cfg(feature = "default")]
#[derive(Debug)]
pub struct FixedWidthFactory;

#[cfg(feature = "default")]
impl ContractFactory for FixedWidthFactory {
    fn technology(&self) -> &'static str {
        declaration::NAME
    }

    fn settings(&self) -> &'static Settings {
        declaration::SETTINGS
    }

    fn load(&self, reference: &str) -> Result<Box<dyn Contract>, ContractError> {
        if reference.trim().is_empty() {
            return Ok(Box::new(FixedWidth::new()));
        }
        let text = std::fs::read_to_string(reference).map_err(|error| ContractError {
            message: format!("cannot read copybook {reference}: {error}"),
        })?;
        Ok(Box::new(FixedWidth::with_copybook(&text)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use contract::fixture::stream;
    use stream::XmipStream;
    use xcore::XmipStreamId;

    const ORDER: &str = "
       01  ORDER-RECORD.
           05  ORDER-ID        PIC X(6).
           05  CUSTOMER        PIC X(10).
           05  LINE-COUNT      PIC 9(2).
           05  ORDER-LINE      OCCURS 2 TIMES.
               10  SKU         PIC X(4).
               10  QTY         PIC S9(3).
           05  TOTAL           PIC 9(5)V99.
    ";

    #[test]
    fn bare_contract_holds_text_only() {
        assert!(
            FixedWidth::new()
                .validate(&stream("anything"))
                .expect("a Stream in memory should be judged")
                .valid
        );
        let broken = FixedWidth::new()
            .validate(&stream_bytes(&[0xff]))
            .expect("a Stream in memory should be judged");
        assert_eq!(broken.issues[0].code, "malformed");
    }

    fn stream_bytes(bytes: &[u8]) -> XmipStream {
        XmipStream::new(XmipStreamId::new(1), bytes.to_vec(), None)
    }

    #[test]
    fn bound_contract_holds_conforming_records() {
        let bound = FixedWidth::with_copybook(ORDER).expect("the order copybook should bind");
        assert_eq!(bound.descriptor().id.0, "fixed-width:ORDER-RECORD");
        // ORDER-ID CUSTOMER   LC SKU QTY SKU QTY TOTAL — a blank second line is
        // an unused occurrence, which every mainframe file has.
        let text =
            "A00001ACME      02X001+02X0020100001500\nA00002BOLT      01X003-01       0000099\n";
        let held = bound
            .validate(&stream(text))
            .expect("a Stream in memory should be judged");
        assert!(held.valid, "issues: {:?}", held.issues);
    }

    #[test]
    fn bound_contract_names_the_record_and_field_that_departs() {
        let bound = FixedWidth::with_copybook(ORDER).expect("the order copybook should bind");
        let text = "A00001ACME      02X001+02X0020100001500\nshort\n\
                    A00003ACME      xxX001  1X00201000015AB\n";
        let held = bound
            .validate(&stream(text))
            .expect("a Stream in memory should be judged");
        let seen: Vec<(&str, &str)> = held
            .issues
            .iter()
            .map(|i| (i.code.as_ref(), i.path.as_deref().unwrap_or("")))
            .collect();
        assert_eq!(
            seen,
            [
                ("length", "record 2"),
                ("value", "record 3 / LINE-COUNT"),
                ("value", "record 3 / TOTAL"),
            ],
            "{:?}",
            held.issues
        );
    }

    #[test]
    fn records_without_line_breaks_are_sliced_to_the_layout() {
        let bound = FixedWidth::with_copybook(ORDER).expect("the order copybook should bind");
        let one = "A00001ACME      02X001+02X0020100001500";
        let text = format!("{one}{one}");
        assert!(
            bound
                .validate(&stream(&text))
                .expect("a Stream in memory should be judged")
                .valid
        );
        let short = format!("{one}A0");
        let held = bound
            .validate(&stream(&short))
            .expect("a Stream in memory should be judged");
        assert_eq!(held.issues[0].path.as_deref(), Some("record 2"));
    }

    #[test]
    fn the_factory_loads_bare_and_bound() {
        let factory = FixedWidthFactory;
        assert_eq!(factory.technology(), "fixed-width");
        let bare = factory
            .load("")
            .expect("an empty reference should load the bare contract");
        assert_eq!(bare.descriptor().id.0, "fixed-width");
        let dir = file::temporary::Folder::new("fixed-width");
        let file = dir.join("order.cpy");
        std::fs::write(&file, ORDER).expect("the copybook should be written to the test's folder");
        let bound = factory
            .load(file.to_str().expect("the test's folder should be UTF-8"))
            .expect("the copybook file should bind");
        assert_eq!(bound.descriptor().id.0, "fixed-width:ORDER-RECORD");
        let missing = dir.join("missing.cpy");
        assert!(
            factory
                .load(missing.to_str().expect("the test's folder should be UTF-8"))
                .is_err()
        );
    }

    #[test]
    fn fixed_width_declares_its_settings_and_reads_through_them() {
        use declaration::SETTINGS;
        use xcore::settings::{Applies, given};
        SETTINGS.assert_sound();
        assert!(FixedWidthFactory.open(Applies::Both, &[]).is_ok(), "bare");
        let unread = FixedWidthFactory
            .open(
                Applies::Receive,
                &[given("reference", "/no/such/order.cpy")],
            )
            .err()
            .expect("a file that cannot be read should be refused");
        assert!(
            unread.message.contains("/no/such/order.cpy"),
            "{}",
            unread.message
        );
        let refused = FixedWidthFactory
            .open(Applies::Send, &[given("unheard_of", "x")])
            .err()
            .expect("an unknown setting should be refused");
        assert!(
            refused.message.contains("unheard_of"),
            "{}",
            refused.message
        );
    }
}
