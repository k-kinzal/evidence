//! Evidence file parsing must never panic. Rendered definitions must round-trip.
#![no_main]

use std::path::Path;

use evidence::format::{parse, render};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let path = Path::new("fuzz.json.evid");
    if let Some(file) = parse(text, path).file
        && let Ok(rendered) = render(&file)
    {
        assert_eq!(parse(&rendered, path).file, Some(file), "{rendered}");
    }
});
