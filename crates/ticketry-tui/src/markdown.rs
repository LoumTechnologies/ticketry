use ratatui::text::{Line, Span};
use ratatui::style::{Modifier, Style};
use ticketry_core::resolve_transclusions;
use crate::theme::Theme;

const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
const ITALIC: Style = Style::new().add_modifier(Modifier::ITALIC);

// ── Lightweight Markdown → ratatui Lines ────────────────────────────────────

/// Parse a Markdown string into styled ratatui Lines.
pub(crate) fn markdown_to_lines(md: &str, theme: &Theme) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();

    for raw in md.lines() {
        let trimmed = raw.trim();

        // ── Blank line ────────────────────────────────────────────
        if trimmed.is_empty() {
            lines.push(Line::from(""));
            continue;
        }

        // ── Heading ───────────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("### ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.add_modifier(Modifier::UNDERLINED).fg(theme.heading),
            )));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.fg(theme.heading),
            )));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            lines.push(Line::from(Span::styled(
                rest.to_string(),
                BOLD.add_modifier(Modifier::UNDERLINED).fg(theme.heading),
            )));
            continue;
        }

        // ── Horizontal rule ───────────────────────────────────────
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            lines.push(Line::from(Span::styled(
                "─".repeat(40),
                Style::default().fg(theme.muted),
            )));
            continue;
        }

        // ── Blockquote ────────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("> ") {
            lines.push(Line::from(vec![
                Span::styled("│ ", Style::default().fg(theme.muted)),
                Span::styled(rest.to_string(), ITALIC.add_modifier(Modifier::DIM)),
            ]));
            continue;
        }

        // ── Unordered list ────────────────────────────────────────
        if let Some(rest) = trimmed.strip_prefix("- ") {
            lines.push(Line::from(inline_spans(&format!("  • {rest}"), theme)));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("* ") {
            lines.push(Line::from(inline_spans(&format!("  • {rest}"), theme)));
            continue;
        }

        // ── Ordered list ──────────────────────────────────────────
        if let Some(rest) = strip_ordered_prefix(trimmed) {
            let prefix_end = trimmed.find(". ").unwrap() + 2;
            let num = &trimmed[..prefix_end];
            lines.push(Line::from(inline_spans(&format!("  {num}{rest}"), theme)));
            continue;
        }

        // ── Inline code block (backtick fence) — skip for now ─────
        if trimmed.starts_with("```") {
            lines.push(Line::from(Span::styled(
                "[code block]",
                Style::default().fg(theme.muted),
            )));
            continue;
        }

        // ── Plain paragraph ───────────────────────────────────────
        lines.push(Line::from(inline_spans(raw, theme)));
    }

    lines
}

/// Parse inline Markdown into styled Spans (bold, italic, code, links).
fn inline_spans(text: &str, theme: &Theme) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut buf = String::new();

    while i < len {
        // ── ** bold ** ──────────────────────────────────────
        if i + 1 < len && chars[i] == '*' && chars[i + 1] == '*' {
            flush_buf(&mut spans, &mut buf);
            i += 2; // skip **
            let mut bold_text = String::new();
            while i + 1 < len && !(chars[i] == '*' && chars[i + 1] == '*') {
                bold_text.push(chars[i]);
                i += 1;
            }
            if i + 1 < len {
                i += 2; // skip closing **
            }
            if !bold_text.is_empty() {
                spans.push(Span::styled(bold_text, BOLD));
            }
            continue;
        }

        // ── __ bold __ ──────────────────────────────────────
        if i + 1 < len && chars[i] == '_' && chars[i + 1] == '_' {
            flush_buf(&mut spans, &mut buf);
            i += 2;
            let mut bold_text = String::new();
            while i + 1 < len && !(chars[i] == '_' && chars[i + 1] == '_') {
                bold_text.push(chars[i]);
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            }
            if !bold_text.is_empty() {
                spans.push(Span::styled(bold_text, BOLD));
            }
            continue;
        }

        // ── * italic * ──────────────────────────────────────
        if chars[i] == '*' && (i + 1 >= len || chars[i + 1] != '*') {
            // Not **, so treat as italic delimiter
            flush_buf(&mut spans, &mut buf);
            i += 1; // skip *
            let mut it_text = String::new();
            while i < len && chars[i] != '*' {
                it_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1; // skip closing *
            }
            if !it_text.is_empty() {
                spans.push(Span::styled(it_text, ITALIC));
            }
            continue;
        }

        // ── _ italic _ ──────────────────────────────────────
        if chars[i] == '_' && (i + 1 >= len || chars[i + 1] != '_') {
            flush_buf(&mut spans, &mut buf);
            i += 1;
            let mut it_text = String::new();
            while i < len && chars[i] != '_' {
                it_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1;
            }
            if !it_text.is_empty() {
                spans.push(Span::styled(it_text, ITALIC));
            }
            continue;
        }

        // ── ` inline code ` ────────────────────────────────
        if chars[i] == '`' {
            flush_buf(&mut spans, &mut buf);
            i += 1;
            let mut code_text = String::new();
            while i < len && chars[i] != '`' {
                code_text.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1; // skip closing `
            }
            if !code_text.is_empty() {
                spans.push(Span::styled(
                    code_text,
                    Style::default()
                        .fg(theme.code_fg)
                        .bg(theme.code_bg)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            continue;
        }

        // ── [ link ]( url ) ─────────────────────────────────
        if chars[i] == '[' {
            flush_buf(&mut spans, &mut buf);
            i += 1; // skip [
            let mut link_text = String::new();
            while i < len && chars[i] != ']' {
                link_text.push(chars[i]);
                i += 1;
            }
            i += 1; // skip ]
                    // Skip the (url) portion
            if i < len && chars[i] == '(' {
                i += 1;
                while i < len && chars[i] != ')' {
                    i += 1;
                }
                if i < len {
                    i += 1; // skip )
                }
            }
            if !link_text.is_empty() {
                spans.push(Span::styled(
                    link_text,
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::UNDERLINED),
                ));
            }
            continue;
        }

        buf.push(chars[i]);
        i += 1;
    }

    flush_buf(&mut spans, &mut buf);
    spans
}

fn flush_buf(spans: &mut Vec<Span<'static>>, buf: &mut String) {
    if !buf.is_empty() {
        spans.push(Span::raw(buf.clone()));
        buf.clear();
    }
}

/// Resolve `@path` transclusions then render the body as styled lines.
pub(crate) fn description_lines(
    description: &str,
    repo_root: &std::path::Path,
    theme: &Theme,
) -> Vec<Line<'static>> {
    let resolved = resolve_transclusions(description, repo_root);
    markdown_to_lines(&resolved, theme)
}

fn strip_ordered_prefix(s: &str) -> Option<&str> {
    let dot = s.find(". ")?;
    let num_part = &s[..dot];
    if num_part.chars().all(|c| c.is_ascii_digit()) {
        Some(&s[dot + 2..])
    } else {
        None
    }
}
