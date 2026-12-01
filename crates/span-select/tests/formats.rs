#![allow(clippy::unwrap_used)]

use span_select::{SelectError, Selector};

#[cfg(feature = "yaml")]
#[test]
fn yaml_keeps_source_ranges_and_compares_values() {
    let yaml =
        "先頭: 無視\nitems:\n  - 'a/b':\n      '~x': [ 1, \"高\" ]\n    active: true\nother: x\n";
    let pointer = Selector::YamlPointer("/items/0/a~1b/~0x".into());
    let (span, content) = pointer.resolve_with_content(yaml).unwrap();
    assert_eq!(span.text(yaml), "[ 1, \"高\" ]");
    assert_eq!(span.lines, 4..=4);
    assert_eq!(content, r#"[1,"高"]"#);

    let object = Selector::YamlPointer("/items/0".into());
    let (span, content) = object.resolve_with_content(yaml).unwrap();
    assert_eq!(
        span.text(yaml),
        "'a/b':\n      '~x': [ 1, \"高\" ]\n    active: true"
    );
    assert_eq!(content, r#"{"a/b":{"~x":[1,"高"]},"active":true}"#);
    assert_eq!(
        object
            .resolve_with_content("items: [{active: true, 'a/b': {'~x': [1, 高]}}]")
            .unwrap()
            .1,
        content,
    );
    let block = "quote: |\n  日本語\n  two\nnext: x\n";
    let (span, value) = Selector::YamlPointer("/quote".into())
        .resolve_with_content(block)
        .unwrap();
    assert_eq!(span.text(block), "|\n  日本語\n  two\n");
    assert_eq!(value, r#""日本語\ntwo\n""#);
    assert_eq!(
        Selector::YamlPointer("/q/0".into())
            .extract("q: [\"青\" , '白'  ]")
            .unwrap(),
        "\"青\""
    );
    assert_eq!(
        Selector::YamlPointer("/mapping".into())
            .extract("mapping:\n  a:\nnext: x")
            .unwrap(),
        "a:"
    );
    assert_eq!(
        Selector::YamlPointer("/max".into())
            .resolve_with_content("max: 0xffffffffffffffff")
            .unwrap()
            .1,
        "18446744073709551615"
    );
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_rejects_ambiguous_or_non_json_documents() {
    let root = Selector::YamlPointer(String::new());
    for invalid in [
        "x: 1\n'x': 2",
        "1: numeric key",
        "x: .inf",
        "x: 18446744073709551616",
        "[unclosed",
        "---\nx: 1\n---\nx: 2",
        "x: &alias 1\ny: *alias",
        "x: !custom 1",
    ] {
        assert!(
            matches!(
                root.resolve(invalid),
                Err(SelectError::InvalidDocument("YAML", _))
            ),
            "{invalid:?}"
        );
    }
    assert!(
        Selector::YamlPointer("/a/~2".into())
            .resolve("a: 1")
            .is_err()
    );
    assert!(
        Selector::YamlPointer("/a/01".into())
            .resolve("a: [1,2]")
            .is_err()
    );
}

#[test]
fn toml_pointers_cover_dotted_keys_inline_values_and_tables() {
    let toml = "top.\"a/b\" = [{ label = '青', port = 80 }]\n\n[first]\na = 0x10\n\n[[workers]]\nid = 1\n\n[[workers]]\nid = 2\n";
    let label = Selector::TomlPointer("/top/a~1b/0/label".into());
    assert_eq!(label.extract(toml).unwrap(), "'青'");
    let table = Selector::TomlPointer("/first".into());
    let (span, value) = table.resolve_with_content(toml).unwrap();
    assert_eq!(span.text(toml), "[first]\na = 0x10");
    assert_eq!(
        value,
        table.resolve_with_content("[first]\na=16").unwrap().1
    );
    assert_eq!(
        Selector::TomlPointer("/workers/1".into())
            .extract(toml)
            .unwrap(),
        "[[workers]]\nid = 2"
    );
    assert_eq!(
        Selector::TomlPointer("/workers".into())
            .extract(toml)
            .unwrap(),
        "[[workers]]\nid = 1\n\n[[workers]]\nid = 2"
    );
    assert!(matches!(
        Selector::TomlPointer("/a".into()).resolve("[a]\nb=1\n[other]\nx=0\n[a.child]\ny=2"),
        Err(SelectError::NoSourceRange("TOML", _))
    ));
    assert!(matches!(
        Selector::TomlPointer("/a".into()).resolve("[[a]]\nb=1\n[other]\nx=0\n[[a]]\nb=2"),
        Err(SelectError::NoSourceRange("TOML", _))
    ));
}

#[test]
fn json_lines_pointers_use_logical_records_and_original_line_numbers() {
    let text = "  {\"q\":1}\r\n\r\n { \"q\" : [ \"高\" ] } \r\n";
    let selector = Selector::JsonlPointer("/1/q/0".into());
    let (span, value) = selector.resolve_with_content(text).unwrap();
    assert_eq!(span.lines, 3..=3);
    assert_eq!(span.text(text), r#""高""#);
    assert_eq!(value, r#""高""#);
    assert_eq!(
        Selector::JsonlPointer(String::new())
            .resolve_with_content(text)
            .unwrap()
            .1,
        r#"[{"q":1},{"q":["高"]}]"#
    );
    assert!(selector.resolve(&format!("{text}{{broken}}")).is_err());
    assert!(
        Selector::JsonlPointer("/0/q".into())
            .resolve("{\"q\":1,\"q\":2}")
            .is_err()
    );
}

#[cfg(feature = "xml")]
#[test]
fn xml_xpath_selects_original_nodes_and_resolves_root_namespace_prefixes() {
    let xml = "<?xml version='1.0'?>\n<root xmlns:x='urn:test'><!--note--><x:item id='2'>青&amp;白</x:item><x:item id='3'/></root>";
    let selector = Selector::XPath("//x:item[@id='2']".into());
    assert_eq!(
        selector.extract(xml).unwrap(),
        "<x:item id='2'>青&amp;白</x:item>"
    );
    assert_eq!(
        Selector::XPath("//x:item[1]/@id".into())
            .extract(xml)
            .unwrap(),
        "id='2'"
    );
    assert_eq!(
        Selector::XPath("//x:item[1]/text()".into())
            .extract(xml)
            .unwrap(),
        "青&amp;白"
    );
    assert_eq!(
        Selector::XPath("/r/text()".into())
            .extract("<r>a<![CDATA[<b>]]>c<child/></r>")
            .unwrap(),
        "a<![CDATA[<b>]]>c"
    );
    assert_eq!(
        Selector::XPath("//comment()".into()).extract(xml).unwrap(),
        "<!--note-->"
    );
    assert_eq!(Selector::XPath("/".into()).extract(xml).unwrap(), xml);
    assert!(matches!(
        Selector::XPath("//x:item".into()).resolve(xml),
        Err(SelectError::AmbiguousSelection("XPath", _))
    ));
    assert!(matches!(
        Selector::XPath("count(//x:item)".into()).resolve(xml),
        Err(SelectError::InvalidSelection("XPath", _))
    ));
    assert!(Selector::XPath("//*[".into()).resolve(xml).is_err());
    assert!(
        Selector::XPath("/*".into())
            .resolve("<!DOCTYPE r [<!ENTITY x SYSTEM 'file:///no-access'>]><r>&x;</r>")
            .is_err()
    );
}

#[cfg(feature = "html")]
#[test]
fn html_css_selects_unique_explicit_markup() {
    let html = "<!doctype html><main>\n<p class='summary'>青 &amp; 白 <em>7</em></p>\n<img id=photo src=example>\n<p class=other>ignored</p>\n</main>";
    let selector = Selector::Css("main > p.summary".into());
    let (span, value) = selector.resolve_with_content(html).unwrap();
    assert_eq!(span.lines, 2..=2);
    assert_eq!(
        span.text(html),
        "<p class='summary'>青 &amp; 白 <em>7</em></p>"
    );
    assert_eq!(value, span.text(html));
    assert_eq!(
        Selector::Css("#photo".into()).extract(html).unwrap(),
        "<img id=photo src=example>"
    );
    assert!(matches!(
        Selector::Css("p".into()).resolve(html),
        Err(SelectError::AmbiguousSelection("CSS", _))
    ));
    assert!(matches!(
        Selector::Css("p".into()).resolve("<p>implicit"),
        Err(SelectError::NoSourceRange("CSS", _))
    ));
    assert!(Selector::Css("[".into()).resolve(html).is_err());
}

#[test]
fn tabular_fragments_use_logical_rows_and_decode_only_selected_fields() {
    let csv = "\u{feff}id,value,other\r\n\r\n2,\"青,白\r\n\"\"quoted\"\"\",\r\n3,last,kept\r\n";
    let cell = Selector::Csv("cell=2,2".into());
    let (span, value) = cell.resolve_with_content(csv).unwrap();
    assert_eq!(span.lines, 3..=4);
    assert_eq!(span.text(csv), "\"青,白\r\n\"\"quoted\"\"\"");
    assert_eq!(value, r#""青,白\r\n\"quoted\"""#);
    let empty = Selector::Csv("cell=2,3".into());
    assert_eq!(empty.extract(csv).unwrap(), "");
    let rows = Selector::Csv("#row=2-3".into());
    assert_eq!(
        rows.extract(csv).unwrap(),
        "2,\"青,白\r\n\"\"quoted\"\"\",\r\n3,last,kept"
    );

    let tab = Selector::Tsv("cell=2,2".into());
    let (s, val) = tab.resolve_with_content("id\tvalue\n1\t\"青\"\n").unwrap();
    assert_eq!(s.lines, 2..=2);
    assert_eq!(
        val,
        tab.resolve_with_content("id\tvalue\n1\t青\n").unwrap().1
    );
    assert!(Selector::Csv("row=0".into()).resolve(csv).is_err());
    assert!(Selector::Csv("col=1".into()).resolve(csv).is_err());
    assert!(Selector::Csv("row=2-4".into()).resolve(csv).is_err());
    assert!(cell.resolve("a,b\n1,2\n3,\"unterminated").is_err());
    assert!(cell.resolve("a,b\n1,2\n3\n").is_err());
}

#[test]
fn text_directives_use_exact_source_and_refuse_multiple_matching_ranges() {
    let md = "# Heading\n\nHere is *青*, and **白** after it.\n";
    let selector = Selector::TextFragment("#:~:text=%2A%E9%9D%92%2A,%2A%2A%E7%99%BD%2A%2A".into());
    assert_eq!(selector.extract(md).unwrap(), "*青*, and **白**");
    assert_eq!(
        Selector::TextFragment("text=%2C".into())
            .extract(md)
            .unwrap(),
        ","
    );
    assert!(matches!(
        Selector::TextFragment("text=aa".into()).resolve("aaa"),
        Err(SelectError::AmbiguousSelection(_, _))
    ));
    assert!(
        Selector::TextFragment("text=start,end".into())
            .resolve("start end and end")
            .is_err()
    );
    assert!(
        Selector::TextFragment("text=%E9".into())
            .resolve(md)
            .is_err()
    );
    assert!(
        Selector::TextFragment("text=%Q0".into())
            .resolve(md)
            .is_err()
    );
}
