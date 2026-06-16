use crate::markdown::{description_lines, markdown_to_lines};
use crate::theme::Theme;

#[test]
fn test_markdown_parser() {
    let input = "\
# Big Heading

This has **bold** and *italic* and `code` inline.

## Subheading

- list item with **bold**
- another with *italic*

> blockquote text

---

[link text](https://example.com)";

    let lines = markdown_to_lines(input, &Theme::dark());

    // Heading
    assert!(lines[0].to_string().contains("Big Heading"));

    // Bold
    assert!(lines[2].to_string().contains("bold"));

    // List items
    let list1 = lines[6].to_string();
    assert!(list1.contains("•"), "expected bullet: {list1}");

    // Blockquote
    let bq = lines[9].to_string();
    assert!(bq.contains("│"), "expected blockquote bar: {bq}");

    // Horizontal rule
    assert!(lines[11].to_string().contains("─"));

    // Link
    assert!(lines[13].to_string().contains("link text"));
}

#[test]
fn description_lines_resolve_includes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let snippet = root.join("snippet.md");
    std::fs::write(&snippet, "Included **bold** text.\n").unwrap();

    let body = "See below:\n\n@snippet.md\n";
    let lines = description_lines(body, root, &Theme::dark());
    let rendered = lines
        .iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>()
        .join("\n");

    assert!(rendered.contains("See below"));
    assert!(
        rendered.contains("bold"),
        "expected included content: {rendered}"
    );
    assert!(!rendered.contains("@snippet.md"));
}

#[test]
fn description_lines_missing_include_shows_marker() {
    let tmp = tempfile::tempdir().unwrap();
    let body = "@no-such-file.md\n";
    let lines = description_lines(body, tmp.path(), &Theme::dark());
    let rendered = lines
        .iter()
        .map(|l| l.to_string())
        .collect::<Vec<_>>()
        .join("\n");

    // Brackets are stripped by the inline link parser; the marker text remains visible.
    assert!(rendered.contains("missing include: no-such-file.md"));
    assert!(!rendered.contains("@no-such-file.md"));
}
