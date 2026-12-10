//! Text-directive syntax applied to exact source text.

use std::ops::Range;

use percent_encoding::percent_decode_str;

use crate::SelectError;

fn decode(term: &str) -> Option<String> {
    if term.is_empty() || term.contains(['&', '#']) {
        return None;
    }
    let bytes = term.as_bytes();
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'%'
            && !bytes
                .get(i + 1..i + 3)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
        {
            return None;
        }
    }
    Some(percent_decode_str(term).decode_utf8().ok()?.into_owned())
}

fn second_match(text: &str, term: &str, first: usize) -> Option<usize> {
    // Advance one character so overlapping matches count as distinct.
    let next = first + term.chars().next()?.len_utf8();
    text[next..].find(term).map(|i| next + i)
}

pub(crate) fn resolve(text: &str, directive: &str) -> Result<Range<usize>, SelectError> {
    let invalid = || SelectError::InvalidSelection("text fragment", directive.into());
    let query = directive.strip_prefix('#').unwrap_or(directive);
    let query = query.strip_prefix(":~:").unwrap_or(query);
    let query = match query.strip_prefix("text=") {
        Some(query) => query,
        None if query == directive => directive,
        None => return Err(invalid()),
    };
    let (start, end) = match query.split_once(',') {
        Some((start, end))
            if !end.contains(',') && !start.ends_with('-') && !end.starts_with('-') =>
        {
            (
                decode(start).ok_or_else(invalid)?,
                Some(decode(end).ok_or_else(invalid)?),
            )
        }
        Some(_) => return Err(invalid()),
        None => (decode(query).ok_or_else(invalid)?, None),
    };
    let missing = || SelectError::NoMatch("text fragment", directive.into());
    let ambiguous = || SelectError::AmbiguousSelection("text fragment", directive.into());
    let first = text.find(&start).ok_or_else(missing)?;
    let after_start = first + start.len();
    let Some(end) = end else {
        return if second_match(text, &start, first).is_some() {
            Err(ambiguous())
        } else {
            Ok(first..after_start)
        };
    };
    let end_start = after_start + text[after_start..].find(&end).ok_or_else(missing)?;
    if second_match(text, &end, end_start).is_some()
        || second_match(text, &start, first).is_some_and(|i| i + start.len() <= end_start)
    {
        return Err(ambiguous());
    }
    Ok(first..end_start + end.len())
}
