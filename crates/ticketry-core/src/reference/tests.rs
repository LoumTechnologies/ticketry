use std::path::Path;

use super::normalize::compute_relative_path;
use super::{normalize_file, TicketIndex};

    fn make_index(slug_path_pairs: &[(&str, &str)]) -> TicketIndex {
        let mut idx = TicketIndex::default();
        for (slug, path) in slug_path_pairs {
            idx.slug_to_path.insert(slug.to_string(), path.to_string());
        }
        idx
    }

    #[test]
    fn test_compute_relative_path() {
        assert_eq!(
            compute_relative_path(Path::new(""), "work/task-42.task.md"),
            "work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("."), "work/task-42.task.md"),
            "work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("docs"), "work/task-42.task.md"),
            "../work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("docs/sub"), "work/task-42.task.md"),
            "../../work/task-42.task.md"
        );
        assert_eq!(
            compute_relative_path(Path::new("work"), "work/task-42.task.md"),
            "../work/task-42.task.md"
        );
    }

    #[test]
    fn test_bare_ref_is_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See task-42 for details.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.bare_refs_fixed, 1);
        assert_eq!(result.stale_links_fixed, 0);
        assert!(result
            .content
            .contains("[task-42](../work/task-42.task.md)"));
    }

    #[test]
    fn test_existing_link_not_modified() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See [task-42](task-42.task.md) for details.",
            &idx,
            Path::new("work/readme.md"),
        );

        assert!(!result.is_modified());
        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_stale_link_is_updated() {
        let idx = make_index(&[("task-42", "work/new-path.task.md")]);
        let result = normalize_file(
            "See [task-42](old-path.task.md) for details.",
            &idx,
            Path::new("readme.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.stale_links_fixed, 1);
        assert!(result.content.contains("[task-42](work/new-path.task.md)"));
    }

    #[test]
    fn test_uuid_is_linked() {
        let idx = {
            let mut i = TicketIndex::default();
            i.id_to_path.insert(
                "550e8400-e29b-41d4-a716-446655440000".to_string(),
                "work/task-42.task.md".to_string(),
            );
            i
        };
        let result = normalize_file(
            "The ticket 550e8400-e29b-41d4-a716-446655440000 is important.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert!(result.is_modified());
        assert_eq!(result.bare_refs_fixed, 1);
    }

    #[test]
    fn test_inline_code_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "Run `ticketry show task-42` to see details.",
            &idx,
            Path::new("readme.md"),
        );

        assert!(!result.is_modified());
        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_fenced_code_block_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let content = "Here is an example:\n\n```\ntask-42 is a ticket\n```\n\nBack to task-42.";
        let result = normalize_file(content, &idx, Path::new("readme.md"));

        assert_eq!(result.bare_refs_fixed, 1);
        // The first "task-42" in the fenced block should remain bare
        assert!(result.content.contains("```\ntask-42 is a ticket\n```"));
        // The second should be linked
        assert!(result.content.contains("[task-42]("));
    }

    #[test]
    fn test_multiple_bare_refs() {
        let idx = make_index(&[
            ("task-42", "work/task-42.task.md"),
            ("task-43", "work/task-43.task.md"),
        ]);
        let result = normalize_file(
            "See task-42 and task-43 for related work.",
            &idx,
            Path::new("docs/design.md"),
        );

        assert_eq!(result.bare_refs_fixed, 2);
        assert!(result.content.contains("[task-42]"));
        assert!(result.content.contains("[task-43]"));
    }

    #[test]
    fn test_empty_index_no_changes() {
        let idx = TicketIndex::default();
        let result = normalize_file("See task-42 for details.", &idx, Path::new("readme.md"));
        assert!(!result.is_modified());
    }

    #[test]
    fn test_child_slug_is_linked() {
        let idx = make_index(&[("task-51.1", "work/task-51.1.task.md")]);
        let result = normalize_file(
            "The subtask task-51.1 is done.",
            &idx,
            Path::new("readme.md"),
        );

        assert_eq!(result.bare_refs_fixed, 1);
        assert!(result.content.contains("[task-51.1]"));
    }

    #[test]
    fn test_url_containing_slug_not_linked() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let result = normalize_file(
            "See https://example.com/task-42 for online version.",
            &idx,
            Path::new("readme.md"),
        );

        assert_eq!(result.bare_refs_fixed, 0);
    }

    #[test]
    fn test_yaml_frontmatter_not_modified() {
        let idx = make_index(&[("task-42", "work/task-42.task.md")]);
        let content = "---\nid: 550e8400-e29b-41d4-a716-446655440000\nslug: task-42\nstatus: todo\ntitle: Test\ncreated_at: '2024-01-01T00:00:00Z'\nupdated_at: '2024-01-01T00:00:00Z'\n---\n\nSee task-42 for details.";
        let result = normalize_file(content, &idx, Path::new("work/test.task.md"));

        // Only the bare reference AFTER frontmatter should be linked
        assert_eq!(result.bare_refs_fixed, 1);
        assert!(result.content.contains("slug: task-42")); // unchanged in YAML
        assert!(result.content.contains("id: 550e8400")); // unchanged in YAML
        assert!(result.content.contains("[task-42]")); // linked in body
    }

    #[test]
    fn test_slug_prefix_not_confused() {
        // task-7 must not corrupt an existing link to task-78
        let idx = make_index(&[
            ("task-7", "work/done/task-7.task.md"),
            ("task-78", "work/task-78.task.md"),
        ]);
        let result = normalize_file(
            "See [task-78](work/task-78.task.md) for details.",
            &idx,
            Path::new("progress.md"),
        );

        assert!(!result.is_modified(), "link should not be changed");
        assert!(result.content.contains("[task-78](work/task-78.task.md)"));
    }

    #[test]
    fn test_image_syntax_not_treated_as_link() {
        let idx = make_index(&[("task-1", "work/task-1.task.md")]);
        let result = normalize_file(
            "![ticketry commits task-1](docs/screenshot.gif)",
            &idx,
            Path::new("README.md"),
        );

        // The image URL should NOT be replaced with ticket file path
        assert_eq!(result.stale_links_fixed, 0);
        assert_eq!(result.bare_refs_fixed, 0);
        assert!(result
            .content
            .contains("![ticketry commits task-1](docs/screenshot.gif)"));
    }
