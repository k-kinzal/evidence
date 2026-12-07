use super::*;

#[test]
fn coverage_statuses_have_the_same_labels_in_plain_and_colored_output() {
    let plain = Out {
        json: false,
        color: false,
    };
    let colored = Out {
        json: false,
        color: true,
    };
    for (status, label, color) in [
        (LineStatus::Uncovered, "uncovered", 35),
        (LineStatus::Matched, "matched  ", 32),
        (LineStatus::Suspect, "suspect  ", 33),
        (LineStatus::Stale, "stale    ", 33),
        (LineStatus::Broken, "broken   ", 31),
    ] {
        assert_eq!(plain.line_status(status), label);
        assert_eq!(
            colored.line_status(status),
            format!("\x1b[{color}m{label}\x1b[0m")
        );
    }
    for (status, label, color) in [
        (UsageStatus::Unused, "unused   ", 35),
        (UsageStatus::Matched, "matched  ", 32),
        (UsageStatus::Suspect, "suspect  ", 33),
        (UsageStatus::Stale, "stale    ", 33),
        (UsageStatus::Broken, "broken   ", 31),
    ] {
        assert_eq!(plain.usage_status(status), label);
        assert_eq!(
            colored.usage_status(status),
            format!("\x1b[{color}m{label}\x1b[0m")
        );
    }
    for (status, label, color) in [
        (ClaimHealth::Matched, "matched ", 32),
        (ClaimHealth::Suspect, "suspect ", 33),
        (ClaimHealth::Stale, "stale   ", 33),
        (ClaimHealth::Broken, "broken  ", 31),
    ] {
        assert_eq!(plain.claim(status), label);
        assert_eq!(
            colored.claim(status),
            format!("\x1b[{color}m{label}\x1b[0m")
        );
    }
}
