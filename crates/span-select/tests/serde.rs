#![cfg(feature = "serde")]
#![allow(clippy::unwrap_used)]

use span_select::Selector;

#[derive(serde::Deserialize, serde::Serialize, Debug, PartialEq)]
struct Wrapper {
    select: Selector,
}

#[test]
fn toml_shorthand_and_inline_tables() {
    let cases = [
        (
            "select = \"lines:40-58\"",
            Selector::Lines("40-58".parse().unwrap()),
        ),
        (
            "select = { lines = \"40-58\" }",
            Selector::Lines("40-58".parse().unwrap()),
        ),
        (
            "select = { lines = 7 }",
            Selector::Lines("7".parse().unwrap()),
        ),
        (
            "select = \"heading:## Impact\"",
            Selector::Heading("## Impact".into()),
        ),
        (
            "select = { heading = \"## Impact\" }",
            Selector::Heading("## Impact".into()),
        ),
        ("select = \"json:/a/0\"", Selector::Json("/a/0".into())),
        (
            "select = { json = \"/a/0\" }",
            Selector::Json("/a/0".into()),
        ),
        ("select = \"jsonl:/1/a\"", Selector::Jsonl("/1/a".into())),
        (
            "select = { jsonl = \"/1/a\" }",
            Selector::Jsonl("/1/a".into()),
        ),
        ("select = \"yaml:/a/0\"", Selector::Yaml("/a/0".into())),
        (
            "select = { yaml = \"/a/0\" }",
            Selector::Yaml("/a/0".into()),
        ),
        ("select = \"toml:/a/0\"", Selector::Toml("/a/0".into())),
        (
            "select = { toml = \"/a/0\" }",
            Selector::Toml("/a/0".into()),
        ),
        ("select = \"xpath://p\"", Selector::XPath("//p".into())),
        (
            "select = { xpath = \"//p\" }",
            Selector::XPath("//p".into()),
        ),
        ("select = \"css:#intro\"", Selector::Css("#intro".into())),
        (
            "select = { css = \"#intro\" }",
            Selector::Css("#intro".into()),
        ),
        (
            "select = \"csv:cell=2,3\"",
            Selector::Csv("cell=2,3".into()),
        ),
        (
            "select = { csv = \"cell=2,3\" }",
            Selector::Csv("cell=2,3".into()),
        ),
        ("select = \"tsv:row=3\"", Selector::Tsv("row=3".into())),
        (
            "select = { tsv = \"row=3\" }",
            Selector::Tsv("row=3".into()),
        ),
        (
            "select = \"text:#:~:text=Intro\"",
            Selector::Text("#:~:text=Intro".into()),
        ),
        (
            "select = { text = \"#:~:text=Intro\" }",
            Selector::Text("#:~:text=Intro".into()),
        ),
        (
            "select = \"marker:intro\"",
            Selector::Marker("intro".into()),
        ),
        (
            "select = { marker = \"intro\" }",
            Selector::Marker("intro".into()),
        ),
    ];
    for (input, want) in cases {
        let got: Wrapper = toml::from_str(input).unwrap();
        assert_eq!(got.select, want, "{input}");
        let back = toml::to_string(&got).unwrap();
        let again: Wrapper = toml::from_str(&back).unwrap();
        assert_eq!(again.select, want);
    }
    assert!(toml::from_str::<Wrapper>("select = \"lines:0-1\"").is_err());
    assert!(toml::from_str::<Wrapper>("select = \"nope:1\"").is_err());
    assert!(toml::from_str::<Wrapper>("select = \"no-colon\"").is_err());
    assert!(toml::from_str::<Wrapper>("select = { lines = \"0-1\" }").is_err());
    assert!(
        toml::from_str::<Wrapper>("select = { lines = 0 }")
            .unwrap_err()
            .to_string()
            .contains("line numbers start at 1")
    );
    assert!(toml::from_str::<Wrapper>("select = { nope = 1 }").is_err());
    assert!(toml::from_str::<Wrapper>("select = { whole = true }").is_err());
    assert!(toml::from_str::<Wrapper>("select = { json_pointer = \"/a\" }").is_err());
}

#[cfg(feature = "schemars")]
#[test]
fn line_range_schema_advertises_inclusive_text_ranges_and_positive_integers() {
    use schemars::JsonSchema as _;
    use serde_json::json;
    use span_select::LineRange;

    assert_eq!(LineRange::schema_name(), "LineRange");
    let schema = serde_json::to_value(schemars::schema_for!(LineRange)).unwrap();
    let types = schema["anyOf"].as_array().unwrap();
    assert_eq!(types.len(), 2);
    assert_eq!(
        types[0],
        json!({"type": "string", "pattern": r"^\s*[1-9][0-9]*\s*(-\s*[1-9][0-9]*\s*)?$"})
    );
    assert_eq!(types[1], json!({"type": "integer", "minimum": 1}));
}
