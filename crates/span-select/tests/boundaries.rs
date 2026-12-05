#![allow(clippy::float_cmp, clippy::unwrap_used)]

use std::collections::BTreeMap;

use span_select::{Coverage, LineRange, Segment, SelectError, Selector, Span, find_unique};

#[test]
fn coverage_resolves_overlap_and_excludes_blank_lines_from_the_ratio() {
    let text = "first\nsecond\n \nlast\nopen\n";
    let low = Selector::Lines("1-4".parse().unwrap())
        .resolve(text)
        .unwrap();
    let high = Selector::Lines("2-3".parse().unwrap())
        .resolve(text)
        .unwrap();
    for spans in [[(low.clone(), 1), (high.clone(), 2)], [(high, 2), (low, 1)]] {
        let coverage = Coverage::new(text, spans);
        assert_eq!(
            coverage
                .lines()
                .iter()
                .map(|l| (l.number, l.text, l.status, l.blank))
                .collect::<Vec<_>>(),
            [
                (1, "first", Some(1), false),
                (2, "second", Some(2), false),
                (3, " ", Some(2), true),
                (4, "last", Some(1), false),
                (5, "open", None, false),
            ],
        );
        assert_eq!(
            coverage.counts(),
            BTreeMap::from([(None, 1), (Some(1), 2), (Some(2), 1)])
        );
        assert_eq!(coverage.ratio(|s| s == Some(&2)), 0.25);
        assert_eq!(coverage.ratio(|s| s.is_none()), 0.25);
        assert_eq!(
            coverage.segments(),
            [
                Segment {
                    lines: 1..=1,
                    status: Some(1)
                },
                Segment {
                    lines: 2..=3,
                    status: Some(2)
                },
                Segment {
                    lines: 4..=4,
                    status: Some(1)
                },
                Segment {
                    lines: 5..=5,
                    status: None
                },
            ]
        );
    }
    let text = "a\n\nb\n\nc";
    let a = Selector::Lines("1".parse().unwrap()).resolve(text).unwrap();
    let b = Selector::Lines("3".parse().unwrap()).resolve(text).unwrap();
    let coverage = Coverage::new(text, [(a, 2), (b, 2)]);
    assert_eq!(
        coverage.segments(),
        [
            Segment {
                lines: 1..=4,
                status: Some(2)
            },
            Segment {
                lines: 5..=5,
                status: None
            }
        ]
    );
    for text in ["", "\n \t\n"] {
        let empty = Coverage::<u8>::new(text, []);
        assert!(empty.counts().is_empty());
        assert_eq!(empty.ratio(|_| false), 1.0);
    }
}

#[test]
fn line_selectors_preserve_boundaries_on_crlf_and_without_a_final_newline() {
    let text = "é\r\n\r\n末行";
    let index = span_select::LineIndex::new(text);
    assert_eq!(index.line_count(), 3);
    assert_eq!(index.line_range(2), 4..6);
    assert_eq!(index.line_of(5), 2);
    assert_eq!(index.line_of(text.len()), 3);
    assert_eq!(index.line_range(3), 6..text.len());
    let range = " 2 - 3 ".parse::<LineRange>().unwrap();
    assert_eq!(range.to_string(), "2-3");
    assert_eq!(LineRange::new(3, 3).unwrap().to_string(), "3");
    assert_eq!(Selector::Lines(range).extract(text).unwrap(), "\r\n末行");
    assert!(matches!(
        Selector::Lines(LineRange { start: 2, end: 4 }).resolve(text),
        Err(SelectError::LinesOutOfRange {
            start: 2,
            end: 4,
            len: 3
        })
    ));
    for range in ["0", "5-2", "2-", "hello", "1-2-3"] {
        assert!(range.parse::<LineRange>().is_err(), "{range}");
    }
    assert_eq!(Span::from_bytes(text, 4..4).lines, 2..=2);
    assert_eq!(Span::from_bytes(text, 0..4).lines, 1..=1);
    assert_eq!(Span::from_bytes("", 0..0).lines, 1..=1);
    assert_eq!(Selector::Whole(true).extract(text).unwrap(), text);
    for (selector, printed) in [
        (Selector::Whole(true), "whole"),
        (Selector::Lines(range), "lines=2-3"),
        (Selector::Heading("## Fruit".into()), "heading=## Fruit"),
        (Selector::JsonPointer("/0".into()), "json_pointer=/0"),
        (Selector::Marker("fruit".into()), "marker=fruit"),
    ] {
        assert_eq!(selector.to_string(), printed);
    }
}

#[test]
fn reanchoring_prefers_exact_content_and_reports_ambiguity() {
    let exact = "  line one\n  line two \n\nline one\nline two\n";
    let wanted = "line one\nline two";
    let span = find_unique(exact, wanted).unwrap();
    assert_eq!(span.lines, 4..=5);
    assert_eq!(span.text(exact), wanted);
    let shifted = "prefix\n  line one\n  line two \nsuffix";
    let span = find_unique(shifted, wanted).unwrap();
    assert_eq!(span.lines, 2..=3);
    assert_eq!(span.text(shifted), "  line one\n  line two \n");
    let equal_height = "  line one\n  line two \n";
    let span = find_unique(equal_height, wanted).unwrap();
    assert_eq!(span.lines, 1..=2);
    assert_eq!(span.text(equal_height), equal_height);
    assert_eq!(
        find_unique("line one", wanted),
        Err(SelectError::ContentNotFound)
    );
    assert_eq!(
        find_unique("abc abc abc", "abc"),
        Err(SelectError::ContentAmbiguous(3))
    );
    assert_eq!(
        find_unique("  first\n  first\n", "first\n\n"),
        Err(SelectError::ContentNotFound)
    );
    assert_eq!(find_unique("doc", ""), Err(SelectError::ContentNotFound));
    assert_eq!(
        find_unique("  a\n  b\n  a\n  b\n", "a\nb"),
        Err(SelectError::ContentAmbiguous(2)),
    );
}

#[test]
fn json_selection_advances_through_whitespace_escapes_and_numeric_exponents() {
    let document = " \t\r\n{\"label\":\"first\\tline\",\"price\\u0024\":-1234.50e+02}\n";
    let (finished, result) = std::sync::mpsc::channel();
    let parser = std::thread::spawn(move || {
        finished
            .send(Selector::JsonPointer("/price$".into()).resolve(document))
            .unwrap();
    });
    let completed = result.recv_timeout(std::time::Duration::from_secs(5));
    assert!(completed.is_ok(), "selection of a short JSON value stalled");
    let span = completed.unwrap().unwrap();
    parser.join().unwrap();
    assert_eq!(span.lines, 2..=2);
    assert_eq!(span.text(document), "-1234.50e+02");
}

#[test]
fn marker_pairs_match_complete_names_and_require_a_nonempty_unique_range() {
    let selector = Selector::Marker("x".into());
    let document = "span:x-long\nspan:x_extra\nspan:xα\nspan:x\nbody\n/span:x\n";
    let span = selector.resolve(document).unwrap();
    assert_eq!(span.lines, 5..=5);
    assert_eq!(span.text(document), "body\n");
    for (document, reason) in [
        ("/span:x\nbody\n", "begin or end marker missing"),
        ("span:x\n/span:x\n", "marker encloses no lines"),
        ("/span:x\nbody\nspan:x\n", "marker encloses no lines"),
        ("span:x\nbody\nspan:x\n/span:x\n", "duplicate begin marker"),
        ("span:x\nbody\n/span:x\n/span:x\n", "duplicate end marker"),
    ] {
        assert_eq!(
            selector.resolve(document),
            Err(SelectError::Marker("x".into(), reason))
        );
    }
}

#[test]
fn heading_queries_distinguish_level_prefixes_from_inline_code() {
    let document = "# Report\n\n  ## Fruit `#tag`\n\npear\n\n### Details\n\nripe\n\n# Next\n\nnot part of the section\n";
    let section = Selector::Heading("  ## Fruit #tag  ".into())
        .resolve(document)
        .unwrap();
    assert_eq!(section.lines, 3..=10);
    assert_eq!(
        section.text(document),
        "  ## Fruit `#tag`\n\npear\n\n### Details\n\nripe\n\n"
    );
    assert_eq!(
        Selector::Heading("## Details".into()).resolve(document),
        Err(SelectError::HeadingNotFound("## Details".into()))
    );
    let tagged = "## `#tag`\n\nbody\n";
    assert_eq!(
        Selector::Heading("#tag".into()).extract(tagged).unwrap(),
        tagged
    );
    let padded_code = "## `  Fruit  `\n\nbody\n";
    assert_eq!(
        Selector::Heading("Fruit".into())
            .extract(padded_code)
            .unwrap(),
        padded_code
    );
}

#[test]
fn json_pointer_decodes_member_names_without_rewriting_the_selected_bytes() {
    let document = r#"{
      "\uD83D\uDE03": -1.25E+04,
      "a\b\f\n\r\t\u002f\u007e\/\\\"": [true, false, {}, [], null],
      "": "empty key"
    }"#;
    for (pointer, expected) in [
        ("/😃", "-1.25E+04"),
        ("/a\u{8}\u{c}\n\r\t~1~0~1\\\"/1", "false"),
        ("/a\u{8}\u{c}\n\r\t~1~0~1\\\"/2", "{}"),
        ("/a\u{8}\u{c}\n\r\t~1~0~1\\\"/3", "[]"),
        ("/a\u{8}\u{c}\n\r\t~1~0~1\\\"/4", "null"),
        ("/", "\"empty key\""),
    ] {
        assert_eq!(
            Selector::JsonPointer(pointer.into())
                .extract(document)
                .unwrap(),
            expected
        );
    }
    for (document, pointer) in [
        ("{}", "/absent"),
        (r#"{"present":1}"#, "/absent"),
        ("[]", "/0"),
        ("[1]", "/name"),
        ("[1]", "/01"),
        ("null", "/child"),
    ] {
        let result = Selector::JsonPointer(pointer.into()).resolve(document);
        assert_eq!(result, Err(SelectError::PointerNotFound(pointer.into())));
    }
    for pointer in ["x", "/~", "/~2"] {
        let result = Selector::JsonPointer(pointer.into()).resolve(document);
        assert_eq!(result, Err(SelectError::InvalidPointer(pointer.into())));
    }
}

#[test]
fn json_pointer_errors_identify_the_invalid_token() {
    for (document, pointer, expected) in [
        (r#""\u12"#, "", "truncated unicode escape"),
        (r#""\u0XX0""#, "", "invalid hex"),
        (r#""\uD800""#, "", "unpaired surrogate"),
        (r#""\uD800\u0000""#, "", "invalid low surrogate"),
        (r#""\uDC00""#, "", "invalid unicode escape"),
        (r#""\x""#, "", "invalid escape"),
        ("\"str\\", "", "unterminated escape"),
        ("\"str", "", "unterminated string"),
        ("tru", "", "invalid literal"),
        ("[1 2]", "", "expected `,` or `]`"),
        ("[1 2]", "/1", "expected `,` or `]`"),
        (r#"{"a": 1 "b": 2}"#, "/b", "expected `,` or `}`"),
        (r#"{"a": 1 "b": 2}"#, "", "expected `,` or `}`"),
        (r#"{"a" 1}"#, "/a", "expected `:`"),
    ] {
        let error = Selector::JsonPointer(pointer.into())
            .resolve(document)
            .unwrap_err();
        assert!(
            matches!(error, SelectError::InvalidJson { message, .. } if message == expected),
            "{document} at {pointer}: {error}"
        );
    }
}

#[test]
fn markdown_outline_delimited_records_and_command_marker_display() {
    use span_select::{delimited_records, markdown_outline};

    let md = "# Title\n\n```md\n## Ignored\n```\n\n## Section\n### Sub\n";
    assert_eq!(markdown_outline(md), ["# Title", "## Section", "### Sub"]);

    let rows = delimited_records("a,b\n\"x,y\",z\n", b',').unwrap();
    assert_eq!(rows, vec![vec!["a", "b"], vec!["x,y", "z"]]);
    assert!(delimited_records("a;b\n", b';').is_err());

    assert_eq!(
        Selector::CommandMarker("part-1".into()).to_string(),
        "command_marker=part-1"
    );
    assert_eq!(Selector::Whole(true).extract("hello\n").unwrap(), "hello\n");
    assert_eq!(Selector::Whole(false).to_string(), "whole");
}
