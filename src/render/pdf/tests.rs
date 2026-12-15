//! Tests for building PDFs and reading LaTeX's errors.

use std::process::Command;

use super::*;

#[test]
fn test_latex_errors_picks_marked_lines_or_the_tail() {
    let log = "This is XeTeX\n./cv.tex:12: Undefined control sequence.\n! Emergency stop.\nmore\n";
    assert_eq!(
        latex_errors(log, ""),
        "./cv.tex:12: Undefined control sequence.\n! Emergency stop."
    );
    let plain = (1..=20)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let tail = latex_errors(&plain, "ignored");
    assert!(
        tail.starts_with("line 9\n") && tail.ends_with("line 20"),
        "{tail}"
    );
    assert_eq!(latex_errors("", ""), "no log was written");
}

#[test]
fn test_latexmk_dates_the_pdf_only_when_asked() {
    let dir = Path::new("/nowhere");
    let env = |command: &Command| -> Vec<(String, String)> {
        let pairs = command
            .get_envs()
            .filter_map(|(key, value)| Some((key, value?)));
        pairs
            .map(|(key, value)| (key.to_string_lossy().into(), value.to_string_lossy().into()))
            .collect()
    };
    let dated = env(&latexmk("latexmk", dir, Some(1_700_000_000)));
    assert_eq!(
        dated,
        [
            ("FORCE_SOURCE_DATE".into(), "1".into()),
            ("SOURCE_DATE_EPOCH".into(), "1700000000".into())
        ]
    );
    assert_eq!(env(&latexmk("latexmk", dir, None)), Vec::new());
}

#[test]
fn test_build_missing_program_says_not_installed() {
    let err = build("vitae-no-such-latexmk", "", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("not installed"), "{err}");
}

#[test]
fn test_latex_errors_falls_back_to_stderr() {
    assert_eq!(
        latex_errors("", "Latexmk: could not find xelatex\n"),
        "Latexmk: could not find xelatex"
    );
}

#[test]
fn test_is_error_line_catches_package_errors() {
    let cases = [
        ("! Emergency stop.", true),
        ("./cv.tex:12: Undefined control sequence.", true),
        (
            "/usr/share/texlive/fontspec.sty:331: Font \\TU/lmr/m/n/10 not loadable",
            true,
        ),
        ("Package hyperref Warning: Token not allowed", false),
        ("(./cv.aux)", false),
        ("Output written on cv.pdf (2 pages).", false),
        ("time: 12:30: noon", false),
    ];
    for (line, expected) in cases {
        assert_eq!(is_error_line(line), expected, "{line}");
    }
}
