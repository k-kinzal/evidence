//! JSON-compatible YAML nodes with ranges in the YAML source.

use std::collections::BTreeMap;
use std::ops::Range;

use saphyr::Scalar;
use saphyr_parser::{Event, Parser, ScalarStyle, ScanError, Span as YamlSpan};
use serde_json::Value;

use crate::{SelectError, json};

struct Node {
    bytes: Range<usize>,
    data: Data,
}

enum Data {
    Scalar(Value),
    Array(Vec<Node>),
    Object(BTreeMap<String, Node>),
}

impl Node {
    fn child(&self, token: &str) -> Option<&Self> {
        match &self.data {
            Data::Object(map) => map.get(token),
            Data::Array(items) => items.get(json::array_index(token)?),
            Data::Scalar(_) => None,
        }
    }

    fn value(&self) -> Value {
        match &self.data {
            Data::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, node)| (key.clone(), node.value()))
                    .collect(),
            ),
            Data::Array(items) => Value::Array(items.iter().map(Self::value).collect()),
            Data::Scalar(value) => value.clone(),
        }
    }
}

fn invalid(message: impl Into<String>) -> SelectError {
    SelectError::InvalidDocument("YAML", message.into())
}

fn next<'a>(
    events: &mut impl Iterator<Item = Result<(Event<'a>, YamlSpan), ScanError>>,
) -> Result<(Event<'a>, YamlSpan), SelectError> {
    events
        .next()
        .ok_or_else(|| invalid("unexpected end of events"))?
        .map_err(|e| invalid(e.to_string()))
}

fn integer(raw: &str) -> Option<Result<Value, SelectError>> {
    let (digits, radix) = if let Some(hex) = raw.strip_prefix("0x") {
        (hex, 16)
    } else if let Some(octal) = raw.strip_prefix("0o") {
        (octal, 8)
    } else {
        (raw.strip_prefix(['+', '-']).unwrap_or(raw), 10)
    };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let number = if radix == 10 { raw } else { digits };
    Some(
        i64::from_str_radix(number, radix)
            .map(Value::from)
            .or_else(|_| u64::from_str_radix(number, radix).map(Value::from))
            .map_err(|_| invalid("integer outside the supported 64-bit range")),
    )
}

fn node<'a>(
    text: &str,
    chars: &[usize],
    events: &mut impl Iterator<Item = Result<(Event<'a>, YamlSpan), ScanError>>,
    (event, span): (Event<'a>, YamlSpan),
    depth: usize,
) -> Result<Node, SelectError> {
    if depth == 128 {
        return Err(invalid("nesting exceeds 128 levels"));
    }
    // The parser's marks are character indices and may include its virtual EOF newline.
    let byte = |index: usize| chars[index.min(chars.len() - 1)];
    let mut start = byte(span.start.index());
    let collection_end = |close: YamlSpan, last: usize| {
        if close.is_empty() {
            last
        } else {
            byte(close.end.index())
        }
    };
    let (data, end) = match event {
        Event::Scalar(raw, style, 0, None) => {
            let inferred_null = raw.is_empty() && style == ScalarStyle::Plain;
            let end = if inferred_null {
                // Empty mapping values are sometimes marked at their colon.
                if text.as_bytes().get(start) == Some(&b':') {
                    start += 1;
                }
                start
            } else {
                let end = byte(span.end.index());
                if matches!(style, ScalarStyle::SingleQuoted | ScalarStyle::DoubleQuoted) {
                    // The scanner may include whitespace after the closing quote.
                    let source = text
                        .get(start..end)
                        .ok_or_else(|| invalid("invalid scalar span"))?;
                    let quote = source.as_bytes()[0];
                    let mut chars = source.char_indices().skip(1).peekable();
                    let end = loop {
                        let (i, c) = chars
                            .next()
                            .ok_or_else(|| invalid("unterminated quoted scalar"))?;
                        if c == '\\' && style == ScalarStyle::DoubleQuoted {
                            chars.next();
                        } else if c == char::from(quote) {
                            if style == ScalarStyle::SingleQuoted
                                && chars.next_if(|(_, next)| *next == c).is_some()
                            {
                                continue;
                            }
                            break i + 1;
                        }
                    };
                    start + end
                } else {
                    end
                }
            };
            let value = if style == ScalarStyle::Plain
                && let Some(value) = integer(&raw)
            {
                value?
            } else {
                let scalar = Scalar::parse_from_cow_and_metadata(raw, style, None)
                    .ok_or_else(|| invalid("invalid scalar"))?;
                match scalar {
                    Scalar::Null => Value::Null,
                    Scalar::Boolean(b) => Value::Bool(b),
                    Scalar::Integer(n) => Value::from(n),
                    Scalar::FloatingPoint(n) => Value::Number(
                        serde_json::Number::from_f64(n.into_inner())
                            .ok_or_else(|| invalid("non-finite number"))?,
                    ),
                    Scalar::String(s) => Value::String(s.into_owned()),
                }
            };
            (Data::Scalar(value), end)
        }
        Event::SequenceStart(0, None) => {
            let mut items = Vec::new();
            let mut last = start;
            let end = loop {
                let event = next(events)?;
                if event.0 == Event::SequenceEnd {
                    break collection_end(event.1, last);
                }
                let item = node(text, chars, events, event, depth + 1)?;
                last = item.bytes.end;
                items.push(item);
            };
            (Data::Array(items), end)
        }
        Event::MappingStart(0, None) => {
            let mut entries = BTreeMap::new();
            let mut last = start;
            let end = loop {
                let event = next(events)?;
                if event.0 == Event::MappingEnd {
                    break collection_end(event.1, last);
                }
                let key = node(text, chars, events, event, depth + 1)?;
                let Data::Scalar(Value::String(key)) = key.data else {
                    return Err(invalid("mapping keys must be strings"));
                };
                let event = next(events)?;
                let value = node(text, chars, events, event, depth + 1)?;
                last = value.bytes.end;
                if entries.insert(key, value).is_some() {
                    return Err(invalid("duplicate mapping key"));
                }
            };
            (Data::Object(entries), end)
        }
        _ => {
            return Err(invalid(
                "anchors, aliases, and explicit tags are unsupported",
            ));
        }
    };
    Ok(Node {
        bytes: start..end,
        data,
    })
}

pub(crate) fn resolve(text: &str, pointer: &str) -> Result<(Range<usize>, String), SelectError> {
    let tokens = json::tokens(pointer)?;
    let mut events = Parser::new_from_str(text);
    next(&mut events)?; // StreamStart
    if !matches!(next(&mut events)?.0, Event::DocumentStart(_)) {
        return Err(invalid("expected one YAML document"));
    }
    let chars: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let event = next(&mut events)?;
    let root = node(text, &chars, &mut events, event, 0)?;
    next(&mut events)?; // DocumentEnd
    if next(&mut events)?.0 != Event::StreamEnd {
        return Err(invalid("expected one YAML document"));
    }
    let selected = tokens
        .iter()
        .try_fold(&root, |parent, token| parent.child(token))
        .ok_or_else(|| SelectError::PointerNotFound(pointer.to_owned()))?;
    text.get(selected.bytes.clone())
        .ok_or_else(|| invalid("invalid source span"))?;
    Ok((selected.bytes.clone(), selected.value().to_string()))
}
