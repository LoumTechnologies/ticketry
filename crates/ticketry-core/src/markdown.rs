//! Markdown body utilities used by body-rule validation (task-99).
//!
//! Uses `pulldown-cmark` to parse headings so that headings inside fenced code
//! blocks are excluded — a naive line-scan would count `## Goals` inside a
//! ````code block```` as a match, which is incorrect.

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::config::{BodyRule, BodyRuleType, Severity};

/// A heading found in a Markdown body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownHeading {
    /// ATX heading level (1–6).
    pub level: u8,
    /// Plain text content of the heading (concatenation of all inline text spans).
    pub text: String,
}

/// Extract all headings from a Markdown string using a proper parser.
///
/// Headings inside fenced code blocks are NOT returned — pulldown-cmark handles
/// this correctly out of the box.
pub fn extract_headings(markdown: &str) -> Vec<MarkdownHeading> {
    let parser = Parser::new_ext(markdown, Options::empty());
    let mut headings = Vec::new();
    let mut current_level: Option<u8> = None;
    let mut current_text = String::new();

    for event in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current_level = Some(heading_level_to_u8(level));
                current_text.clear();
            }
            Event::Text(text) if current_level.is_some() => {
                current_text.push_str(&text);
            }
            Event::Code(text) if current_level.is_some() => {
                // Inline code inside a heading contributes to the text.
                current_text.push_str(&text);
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(level) = current_level.take() {
                    headings.push(MarkdownHeading {
                        level,
                        text: current_text.trim().to_string(),
                    });
                }
                current_text.clear();
            }
            _ => {}
        }
    }

    headings
}

fn heading_level_to_u8(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

/// A single body-rule violation: the rule that was violated.
#[derive(Debug, Clone)]
pub struct BodyRuleViolation<'a> {
    /// The rule that was not satisfied.
    pub rule: &'a BodyRule,
}

/// Check a ticket body against a slice of body rules.
///
/// Returns one [`BodyRuleViolation`] per rule that is not satisfied. When
/// `rules` is empty this is a guaranteed no-op (zero allocation).
///
/// Heading match is case-insensitive. Only headings at exactly the specified
/// `level` are considered. Headings inside fenced code blocks are excluded
/// (pulldown-cmark parses them away).
pub fn body_rule_violations<'a>(body: &str, rules: &'a [BodyRule]) -> Vec<BodyRuleViolation<'a>> {
    if rules.is_empty() {
        return Vec::new();
    }

    let headings = extract_headings(body);

    rules
        .iter()
        .filter(|rule| !rule_satisfied(rule, &headings))
        .map(|rule| BodyRuleViolation { rule })
        .collect()
}

/// Returns `true` when the body contains a heading that satisfies `rule`.
fn rule_satisfied(rule: &BodyRule, headings: &[MarkdownHeading]) -> bool {
    match rule.rule_type {
        BodyRuleType::RequiredHeading => {
            let target = rule.heading.to_lowercase();
            headings
                .iter()
                .any(|h| h.level == rule.level && h.text.to_lowercase() == target)
        }
    }
}

/// Map a config [`Severity`] to a human-readable label string.
pub fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warn => "warning",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BodyRule, BodyRuleType, Severity};

    fn rule(heading: &str, level: u8, severity: Severity) -> BodyRule {
        BodyRule {
            rule_type: BodyRuleType::RequiredHeading,
            heading: heading.to_string(),
            level,
            severity,
        }
    }

    // ── extract_headings ─────────────────────────────────────────────────────

    #[test]
    fn extracts_atx_headings() {
        let md = "# H1\n\nSome text.\n\n## H2\n\n### H3\n";
        let h = extract_headings(md);
        assert_eq!(h.len(), 3);
        assert_eq!(
            h[0],
            MarkdownHeading {
                level: 1,
                text: "H1".into()
            }
        );
        assert_eq!(
            h[1],
            MarkdownHeading {
                level: 2,
                text: "H2".into()
            }
        );
        assert_eq!(
            h[2],
            MarkdownHeading {
                level: 3,
                text: "H3".into()
            }
        );
    }

    #[test]
    fn headings_inside_fenced_code_blocks_are_excluded() {
        let md = "```\n## Not a heading\n```\n\n## Real Heading\n";
        let h = extract_headings(md);
        assert_eq!(h.len(), 1, "only the real heading should be found");
        assert_eq!(h[0].text, "Real Heading");
        assert_eq!(h[0].level, 2);
    }

    #[test]
    fn headings_inside_indented_code_blocks_are_excluded() {
        let md = "    ## Not a heading (indented code)\n\n## Real Heading\n";
        let h = extract_headings(md);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "Real Heading");
    }

    // ── body_rule_violations ─────────────────────────────────────────────────

    #[test]
    fn no_violations_when_rules_empty() {
        let violations = body_rule_violations("# Anything\n", &[]);
        assert!(violations.is_empty());
    }

    #[test]
    fn no_violation_when_heading_present() {
        let rules = [rule("Goals", 2, Severity::Error)];
        let md = "## Goals\n\nSome content.";
        let violations = body_rule_violations(md, &rules);
        assert!(violations.is_empty());
    }

    #[test]
    fn violation_when_heading_absent() {
        let rules = [rule("Goals", 2, Severity::Error)];
        let md = "## Background\n\nNo goals here.";
        let violations = body_rule_violations(md, &rules);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule.heading, "Goals");
    }

    #[test]
    fn match_is_case_insensitive() {
        let rules = [rule("Goals", 2, Severity::Error)];
        let md = "## goals\n\nContent.";
        let violations = body_rule_violations(md, &rules);
        assert!(
            violations.is_empty(),
            "lowercase heading should satisfy rule"
        );
    }

    #[test]
    fn wrong_level_does_not_satisfy_rule() {
        let rules = [rule("Goals", 2, Severity::Error)];
        let md = "# Goals\n\nContent.";
        let violations = body_rule_violations(md, &rules);
        assert_eq!(violations.len(), 1, "h1 should not satisfy an h2 rule");
    }

    #[test]
    fn heading_in_fenced_code_block_does_not_satisfy_rule() {
        let rules = [rule("Goals", 2, Severity::Error)];
        let md = "```\n## Goals\n```\n\nNo real heading.";
        let violations = body_rule_violations(md, &rules);
        assert_eq!(
            violations.len(),
            1,
            "fenced-code heading must not satisfy rule"
        );
    }

    #[test]
    fn warning_severity_rule_produces_violation_with_warn_severity() {
        let rules = [rule("Summary", 2, Severity::Warn)];
        let md = "## Background\n";
        let violations = body_rule_violations(md, &rules);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].rule.severity, Severity::Warn);
    }
}
