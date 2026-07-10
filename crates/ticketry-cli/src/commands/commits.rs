use anyhow::Result;
use clap::Args;
use colored::Colorize;

#[derive(Args)]
pub struct CommitsArgs {
    /// Ticket IDs or slugs to find commits for (one or more)
    pub ids: Vec<String>,

    /// Branch to look in (defaults to current branch)
    #[arg(short, long)]
    pub branch: Option<String>,

    /// Mainline branch for graph context (default: auto-detect master or main)
    #[arg(short = 'M', long)]
    pub main_branch: Option<String>,

    /// Maximum number of commits to show
    #[arg(short = 'n', long)]
    pub max_count: Option<usize>,

    /// Hide merge commits (only show ticket-matched commits)
    #[arg(long)]
    pub no_merges: bool,

    /// Plain text output without colour (suitable for AI/script consumption)
    #[arg(long)]
    pub plain: bool,
}

/// Strip git's trailing spaces from the graph, then right-pad to `width`.
/// This normalises merge-commit spacing so all `*` and `|` markers land
/// at the same columns regardless of git's per-commit padding decisions.
fn pad_graph(raw: &str, width: usize) -> String {
    let trimmed = raw.trim_end();
    format!("{:width$}", trimmed, width = width)
}

/// Unmerged commits that git drew on the mainline (a bare `*` at column 0)
/// are visually pulled onto a side lane: prepend a master-line pipe so the
/// marker aligns with the branch's other `| *` commits instead of sitting
/// flush-left like a merged mainline commit.
fn side_lane(graph: &str, merged: bool) -> String {
    if !merged && graph.starts_with('*') {
        format!("| {graph}")
    } else {
        graph.to_string()
    }
}

/// Append worktree checkout status to a branch name for display.
fn format_branch_with_worktree(
    b: &str,
    wts: &std::collections::HashMap<String, std::path::PathBuf>,
) -> String {
    match wts.get(b) {
        Some(p) => format!("{} [worktree: {}]", b, p.display()),
        None => format!("{} [no worktree]", b),
    }
}

pub fn run(args: CommitsArgs) -> Result<()> {
    let (repo_root, _, db, current_branch) = super::open_db()?;
    let worktrees: std::collections::HashMap<String, std::path::PathBuf> =
        ticketry_core::git::list_worktrees(&repo_root).unwrap_or_default();
    let branch = args.branch.unwrap_or(current_branch);

    // Detect mainline branch: explicit flag, or auto-detect master/main
    let main_branch = args.main_branch.unwrap_or_else(|| {
        let branches = ticketry_core::git::list_local_branches(&repo_root).unwrap_or_default();
        if branches.iter().any(|b| b == "master") {
            "master".to_string()
        } else if branches.iter().any(|b| b == "main") {
            "main".to_string()
        } else {
            // Fall back to current branch
            branch.clone()
        }
    });

    // Resolve all tickets
    let mut tickets = Vec::new();
    let mut all_descendants: std::collections::HashSet<String> = std::collections::HashSet::new();
    for id in &args.ids {
        let ticket = super::status::resolve_ticket(&db, &repo_root, id, &branch)?;
        let descendants = db.get_descendant_ids(&ticket.id, &branch)?;
        all_descendants.extend(descendants);
        tickets.push(ticket);
    }

    let ticket_ids: Vec<&str> = tickets.iter().map(|t| t.id.as_str()).collect();

    let commits_with_gaps = ticketry_core::find_ticket_commits_with_gaps(
        &db,
        &repo_root,
        &ticket_ids,
        &branch,
        args.max_count,
    )?;

    // Per-branch count of ticket-matched commits not yet merged to the
    // mainline. Computed up-front so rich labels, plain summary, and the
    // bottom summary share the same numbers.
    let mut unmerged: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (c, is_match) in &commits_with_gaps {
        let effective = *is_match && !(args.no_merges && c.is_merge);
        if !effective || c.is_merge || c.merged {
            continue;
        }
        for branch in branch_refs(&c.refs, &main_branch) {
            *unmerged.entry(branch.to_string()).or_insert(0) += 1;
        }
    }

    if args.plain {
        println!("ticket_count: {}", tickets.len());
        for t in &tickets {
            println!("ticket: {} {} {}", t.id, t.slug, t.title);
        }
        if !all_descendants.is_empty() {
            println!("descendant_count: {}", all_descendants.len());
        }
        let matching: Vec<_> = commits_with_gaps.iter().filter(|(_, m)| *m).collect();
        println!("commit_count: {}", matching.len());
        // Compute column widths for aligned plain output
        let hash_width = matching
            .iter()
            .map(|(c, _)| c.short_hash.len())
            .max()
            .unwrap_or(7);
        let author_width = matching
            .iter()
            .map(|(c, _)| c.author.len())
            .max()
            .unwrap_or(6);
        let date_width = matching
            .iter()
            .map(|(c, _)| c.date.len())
            .max()
            .unwrap_or(10);
        for (c, _) in &matching {
            println!(
                "{:hash_width$}  {:author_width$}  {:date_width$}  {}",
                c.short_hash,
                c.author,
                c.date,
                c.subject,
                hash_width = hash_width,
                author_width = author_width,
                date_width = date_width,
            );
        }
        for (branch_name, count) in &unmerged {
            let worktree = worktrees
                .get(branch_name)
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            println!("unmerged_branch: {branch_name}  count:{count}  worktree:{worktree}");
        }
        return Ok(());
    }

    // ── Coloured, graph-like output ─────────────────────────────────────
    let sep = "─".repeat(60);

    // Header
    println!("{}", sep.dimmed());
    if tickets.len() == 1 {
        let t = &tickets[0];
        print!(
            "  {} {}",
            "Commits for".bold(),
            format!("{} ({})", t.slug.cyan().bold(), t.title).bold()
        );
    } else {
        print!(
            "  {} {} tickets",
            "Commits for".bold(),
            tickets.len().to_string().bold()
        );
    }
    // Show main branch label
    println!("  {} {}", "on".dimmed(), main_branch.blue().bold());
    if !all_descendants.is_empty() {
        let mut desc_slugs: Vec<String> = Vec::new();
        for id in &all_descendants {
            if let Ok(t) = db.get_ticket(id, &branch) {
                desc_slugs.push(t.slug);
            }
        }
        desc_slugs.sort();
        println!(
            "  {} {}",
            "Including descendants:".dimmed(),
            desc_slugs.join(", ")
        );
    }
    println!("{}", sep.dimmed());

    let match_count = commits_with_gaps
        .iter()
        .filter(|(c, m)| *m && !(args.no_merges && c.is_merge))
        .count();

    let non_merge_match_count = commits_with_gaps
        .iter()
        .filter(|(c, m)| *m && !c.is_merge)
        .count();

    if match_count == 0 {
        println!("  No commits found matching this ticket or its descendants.");
        return Ok(());
    }

    // Build list of (slug, UUID) pairs for all tickets and descendants
    let mut slug_uuid_pairs: Vec<(String, String)> = tickets
        .iter()
        .map(|t| (t.slug.clone(), t.id.clone()))
        .collect();
    for id in &all_descendants {
        if let Ok(t) = db.get_ticket(id, &branch) {
            slug_uuid_pairs.push((t.slug, t.id));
        }
    }
    slug_uuid_pairs.sort();
    slug_uuid_pairs.dedup();

    // Compute column width: max single slug or all slugs joined (for file-only matches)
    let all_joined_len = slug_uuid_pairs
        .iter()
        .map(|(s, _)| s.as_str())
        .collect::<Vec<_>>()
        .join(", ")
        .len();
    let max_single = slug_uuid_pairs
        .iter()
        .map(|(s, _)| s.len())
        .max()
        .unwrap_or(0)
        .max(5);
    let slug_col_width = all_joined_len.max(max_single + 2);

    // Compute author column width from visible commits
    let author_col_width = commits_with_gaps
        .iter()
        .filter(|(c, m)| *m && !(args.no_merges && c.is_merge))
        .map(|(c, _)| c.author.len())
        .max()
        .unwrap_or(0)
        .max(6);

    // Compute max graph width so hashes align regardless of branch topology.
    // Strip git's per-commit trailing spaces first so merge-commits don't
    // inflate the column.
    let graph_width = commits_with_gaps
        .iter()
        .flat_map(|(c, _)| {
            let mut widths = vec![side_lane(&c.graph, c.merged).trim_end().len()];
            widths.extend(c.pre_graph.iter().map(|p| p.len()));
            widths
        })
        .max()
        .unwrap_or(0);

    let mut gap_graph = String::new();
    let mut gap_count: usize = 0;
    let mut seen_first_match = false;
    for (c, is_match) in &commits_with_gaps {
        let effective_match = *is_match && !(args.no_merges && c.is_merge);
        if effective_match {
            // Print ellipsis for collapsed non-matching commits before this match.
            if seen_first_match && gap_count > 0 {
                let summary = format!(
                    "... ({} unrelated commit{})",
                    gap_count,
                    if gap_count == 1 { "" } else { "s" },
                );
                let padded = pad_graph(&gap_graph, graph_width);
                println!("{} {}", colorize_graph(&padded, true), summary.dimmed());
            }
            gap_graph.clear();
            gap_count = 0;
            seen_first_match = true;

            // Print pre-graph lines (|\, |/, etc.) above this commit
            for pg in &c.pre_graph {
                let padded = pad_graph(pg, graph_width);
                println!("{}", colorize_graph(&padded, c.merged));
            }

            // Determine which slugs need annotating (matched but not visible in subject).
            // Merge commits are structural — skip slug annotation for cleaner display.
            let needed = if c.is_merge {
                Vec::new()
            } else {
                slugs_not_visible_in_subject(&c.subject, &c.body, &slug_uuid_pairs)
            };

            // Highlight slugs visible in the subject
            let highlighted_subject = highlight_slugs(&c.subject, &slug_uuid_pairs);

            // Color hash by merge status: green = merged, red = unmerged
            let hash_color = if c.merged {
                c.short_hash.green().bold()
            } else {
                c.short_hash.red().bold()
            };

            // Branch-tip label on its own line above the commit. Carries the
            // branch name (and, for unmerged branches, the not-yet-merged
            // count) so long ref names don't push the data columns around.
            let padded = pad_graph(&side_lane(&c.graph, c.merged), graph_width);
            let names = branch_refs(&c.refs, &main_branch);
            if !names.is_empty() {
                let joined = names
                    .iter()
                    .map(|b| format_branch_with_worktree(b, &worktrees))
                    .collect::<Vec<_>>()
                    .join(", ");
                // Merged branches keep the `*` for graph neatness; unmerged
                // branches blank it so there's breathing room above the tip.
                let label_graph = if c.merged {
                    padded.clone()
                } else {
                    padded.replace('*', " ")
                };
                let branch_color: fn(colored::ColoredString) -> colored::ColoredString = if c.merged
                {
                    |s| s.green().bold()
                } else {
                    |s| s.red().bold()
                };
                let text = if c.merged {
                    branch_color(joined.into()).to_string()
                } else {
                    let count: usize = names
                        .iter()
                        .map(|b| unmerged.get(*b).copied().unwrap_or(0))
                        .sum();
                    format!(
                        "{} {}",
                        branch_color(joined.into()),
                        format!(
                            "({count} commit{} not yet merged to {main_branch})",
                            if count == 1 { "" } else { "s" },
                        )
                        .dimmed(),
                    )
                };
                println!("{} {}", colorize_graph(&label_graph, c.merged), text);
            }

            // Print: graph  hash  author  [slugs]  subject
            let colored = colorize_graph(&padded, c.merged);
            print!("{} {}", colored, hash_color);
            // Author column (left-aligned, fixed width)
            print!(
                "  {:author_width$}",
                c.author.dimmed(),
                author_width = author_col_width
            );
            // Slug annotation column
            if needed.is_empty() {
                print!("  {:width$}", "", width = slug_col_width);
            } else {
                let label = needed.join(", ");
                if label.len() < slug_col_width {
                    print!("  {:width$}", label.dimmed(), width = slug_col_width);
                } else {
                    print!("  {} ", label.dimmed());
                }
            }
            print!(" {}", highlighted_subject);
            println!();
        } else {
            gap_graph = c.graph.clone();
            gap_count += 1;
        }
    }
    // Trailing ellipsis for non-matching commits after the last match
    if seen_first_match && gap_count > 0 {
        let summary = format!(
            "... ({} unrelated commit{})",
            gap_count,
            if gap_count == 1 { "" } else { "s" },
        );
        let padded = pad_graph(&gap_graph, graph_width);
        println!("{} {}", colorize_graph(&padded, true), summary.dimmed());
    }

    println!("{}", sep.dimmed());
    println!("  {} matching commit(s).", non_merge_match_count);

    // Summarise unmerged branches (same numbers as the in-graph labels).
    for (branch, count) in &unmerged {
        println!(
            "  {} on {} ({})",
            format!("{count} commit(s)").red().bold(),
            format_branch_with_worktree(branch, &worktrees).red().bold(),
            format!("not yet merged to {main_branch}").dimmed()
        );
    }

    Ok(())
}

/// Color a git graph string.
/// - Master/main-line commits: blue `*` (bold) and blue pipes.
/// - Unmerged commits: red `*` (bold), pipes are blue (master line).
fn colorize_graph(graph: &str, merged: bool) -> String {
    use colored::Color;
    use colored::Colorize;

    let star_color = if merged { Color::Blue } else { Color::Red };
    let pipe_color = Color::Blue;

    let mut result = String::new();
    for ch in graph.chars() {
        if ch == ' ' {
            result.push(' ');
            continue;
        }
        let styled = match ch {
            '*' => ch.to_string().color(star_color).bold().to_string(),
            _ => ch.to_string().color(pipe_color).to_string(),
        };
        result.push_str(&styled);
    }

    result
}

/// Extract displayable local branch names from a commit's ref string,
/// skipping the mainline, remote-tracking refs, tags, and the bare HEAD
/// marker. Used to label branch tips in the graph.
fn branch_refs<'a>(refs: &'a str, main_branch: &str) -> Vec<&'a str> {
    refs.split(", ")
        .map(|p| p.trim().trim_start_matches("HEAD -> "))
        .filter(|b| {
            !b.is_empty()
                && *b != main_branch
                && !b.starts_with("origin/")
                && !b.starts_with("tag: ")
        })
        .collect()
}

/// Highlight known ticket slugs within a subject line using ANSI colour.
/// Preserves original case; matches case-insensitively.
fn highlight_slugs(subject: &str, slug_uuid_pairs: &[(String, String)]) -> String {
    // Slugs are ASCII, so scan the ORIGINAL subject bytes with
    // `eq_ignore_ascii_case` windows. Re-lowercasing the whole subject (via
    // `to_lowercase()`) can change its byte length for some characters (e.g.
    // `İ` U+0130), shifting match offsets and mis-highlighting or panicking on
    // a char boundary when slicing the original string.
    let bytes = subject.as_bytes();

    // Collect all (start, end) spans where a slug matches
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (slug, _) in slug_uuid_pairs {
        let slug_bytes = slug.as_bytes();
        let slen = slug_bytes.len();
        if slen == 0 || slen > bytes.len() {
            continue;
        }
        let mut start = 0;
        while start + slen <= bytes.len() {
            if bytes[start..start + slen].eq_ignore_ascii_case(slug_bytes) {
                let end = start + slen;
                spans.push((start, end));
                start = end;
            } else {
                start += 1;
            }
        }
    }

    if spans.is_empty() {
        return subject.to_string();
    }

    // Sort by position, remove overlaps (keep longest)
    spans.sort_by_key(|s| (s.0, s.1));
    let mut filtered: Vec<(usize, usize)> = Vec::new();
    for span in spans {
        if let Some(last) = filtered.last_mut() {
            if span.0 < last.1 {
                // Overlap: keep the longer span
                if span.1 - span.0 > last.1 - last.0 {
                    *last = span;
                }
                continue;
            }
        }
        filtered.push(span);
    }

    // Build highlighted string
    let mut result = String::new();
    let mut cursor = 0;
    for (start, end) in &filtered {
        result.push_str(&subject[cursor..*start]);
        let slug_text = &subject[*start..*end];
        use colored::Colorize;
        result.push_str(&format!("{}", slug_text.cyan().bold()));
        cursor = *end;
    }
    result.push_str(&subject[cursor..]);

    result
}

/// Return slugs whose slug or UUID matched in the full commit message
/// but whose slug is NOT visible in the subject line (case-insensitive).
/// If no slug or UUID appears in the message at all (file-only match),
/// returns all slugs — the commit touched ticket files without naming them.
fn slugs_not_visible_in_subject(
    subject: &str,
    body: &str,
    slug_uuid_pairs: &[(String, String)],
) -> Vec<String> {
    let subject_lower = subject.to_lowercase();
    let full_lower = format!("{}\n{}", subject, body).to_lowercase();

    let mut needed = Vec::new();
    let mut any_message_match = false;

    for (slug, uuid) in slug_uuid_pairs {
        let slug_lower = slug.to_lowercase();
        let uuid_lower = uuid.to_lowercase();

        // Did this ticket match at all? (slug or UUID in full message)
        let matched = full_lower.contains(&slug_lower) || full_lower.contains(&uuid_lower);
        if !matched {
            continue;
        }
        any_message_match = true;

        // Is the slug visible in the subject line?
        if subject_lower.contains(&slug_lower) {
            continue; // slug is already visible, skip
        }

        // UUID in subject but slug not, or matched in body only
        needed.push(slug.clone());
    }

    // File-only match: no slugs/UUIDs in the message at all
    if !any_message_match {
        for (slug, _) in slug_uuid_pairs {
            needed.push(slug.clone());
        }
    }

    needed.sort();
    needed.dedup();
    needed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_graph_trims_trailing_spaces_and_pads() {
        assert_eq!(pad_graph("*   ", 5), "*    ");
        assert_eq!(pad_graph("| *", 6), "| *   ");
    }

    #[test]
    fn side_lane_prepends_pipe_for_unmerged_mainline_star() {
        assert_eq!(side_lane("* abc", false), "| * abc");
        assert_eq!(side_lane("| * abc", false), "| * abc");
        assert_eq!(side_lane("* abc", true), "* abc");
    }

    #[test]
    fn branch_refs_skips_mainline_remote_and_tags() {
        let refs = "HEAD -> main, feature-x, origin/feature-x, tag: v1.0";
        assert_eq!(branch_refs(refs, "main"), vec!["feature-x"]);
    }

    #[test]
    fn branch_refs_empty_when_only_mainline() {
        assert!(branch_refs("HEAD -> main", "main").is_empty());
    }

    #[test]
    fn format_branch_with_worktree_shows_path_when_checked_out() {
        let mut wts = std::collections::HashMap::new();
        wts.insert(
            "feature-x".to_string(),
            std::path::PathBuf::from("/tmp/wt-feature"),
        );
        assert_eq!(
            format_branch_with_worktree("feature-x", &wts),
            "feature-x [worktree: /tmp/wt-feature]"
        );
    }

    #[test]
    fn format_branch_with_worktree_notes_absence() {
        let wts = std::collections::HashMap::new();
        assert_eq!(
            format_branch_with_worktree("feature-y", &wts),
            "feature-y [no worktree]"
        );
    }

    #[test]
    fn highlight_slugs_preserves_case_and_keeps_slug_text() {
        let pairs = vec![
            ("task-42".to_string(), "uuid-42".to_string()),
            ("TASK-99".to_string(), "uuid-99".to_string()),
        ];
        let subject = "fix task-42 and TASK-99";
        let out = highlight_slugs(subject, &pairs);
        assert!(out.contains("task-42"));
        assert!(out.contains("TASK-99"));
        // Non-slug text is preserved verbatim.
        assert!(out.contains("fix "));
        assert!(out.contains(" and "));
    }

    #[test]
    fn highlight_slugs_non_ascii_before_slug_does_not_panic() {
        // `İ` (U+0130) grows in byte length under `to_lowercase()`, which used
        // to shift match offsets and could panic on a char boundary. Scanning
        // the original bytes keeps offsets valid.
        let pairs = vec![("task-42".to_string(), "uuid-42".to_string())];
        let subject = "İstanbul task-42 fix";
        let out = highlight_slugs(subject, &pairs);
        assert!(out.contains("task-42"));
        // The non-ASCII prefix is preserved verbatim.
        assert!(out.contains("İstanbul"));
    }

    #[test]
    fn highlight_slugs_no_match_returns_original() {
        let pairs = vec![("task-1".to_string(), "uuid-1".to_string())];
        assert_eq!(
            highlight_slugs("unrelated subject", &pairs),
            "unrelated subject"
        );
    }

    #[test]
    fn slugs_not_visible_in_subject_detects_body_only_match() {
        let pairs = vec![("task-42".to_string(), "uuid-42".to_string())];
        let needed =
            slugs_not_visible_in_subject("generic commit message", "refs task-42 in body", &pairs);
        assert_eq!(needed, vec!["task-42"]);
    }

    #[test]
    fn slugs_not_visible_in_subject_skips_when_slug_in_subject() {
        let pairs = vec![("task-42".to_string(), "uuid-42".to_string())];
        let needed = slugs_not_visible_in_subject("task-42: fix bug", "", &pairs);
        assert!(needed.is_empty());
    }

    #[test]
    fn slugs_not_visible_in_subject_file_only_match_lists_all() {
        let pairs = vec![
            ("task-a".to_string(), "uuid-a".to_string()),
            ("task-b".to_string(), "uuid-b".to_string()),
        ];
        let needed = slugs_not_visible_in_subject("unrelated", "no ticket refs", &pairs);
        assert_eq!(needed, vec!["task-a", "task-b"]);
    }

    #[test]
    fn colorize_graph_preserves_graph_characters() {
        let out = colorize_graph("| *  ", true);
        assert!(out.contains('|'));
        assert!(out.contains('*'));
        // Spaces between markers are preserved.
        assert!(out.contains(' '));
    }
}
