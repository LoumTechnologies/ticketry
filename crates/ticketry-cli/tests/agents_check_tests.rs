/// Integration tests for `ticketry agents --check` and module install.
use std::fs;
use std::path::Path;
use std::process::Command;

use ticketry_core::agents::{
    install_module, module_rel_path, render_agents_section, render_product_module, upsert_section,
    CONFIG_MODULE_ID, PRODUCT_MODULE_ID, SECTION_END, SECTION_START,
};

fn temp_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("tempdir");
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();

    git(&repo, &["init", "-b", "master"]);
    git(&repo, &["config", "user.name", "Test Human"]);
    git(&repo, &["config", "user.email", "human@test.com"]);

    (dir, repo)
}

fn git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git command");
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        panic!("git {:?} failed: {stderr}", args);
    }
}

fn write_config(repo: &Path) {
    let content = r#"[statuses]
list = ["todo", "done"]
default = "todo"

[ticket]
id_prefix = "task"
milestone_prefix = "milestone"
default_location = "work"
"#;
    fs::write(repo.join(".ticketry.toml"), content).unwrap();
}

fn ticketry(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ticketry"))
        .args(args)
        .current_dir(repo)
        .output()
        .expect("ticketry command")
}

#[test]
fn agents_check_warns_on_stale_standalone_module() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let module = repo.join(".instructions/ticketry-config.md");
    fs::create_dir_all(module.parent().unwrap()).unwrap();
    fs::write(&module, "## Ticket Types\n\nstale content from yesterday\n").unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "check must not block commits, stderr={stderr}"
    );
    assert!(stderr.contains(
        "WARNING: .instructions/ticketry-config.md has a stale ticketry agents section."
    ));
    assert!(stderr.contains("ticketry agents --output .instructions/ticketry-config.md"));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}

#[test]
fn agents_check_is_silent_without_module() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    fs::write(repo.join("AGENTS.md"), "# Custom doc without markers\n").unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.is_empty());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
}

#[test]
fn agents_check_is_silent_when_module_up_to_date() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    let current = render_agents_section(&config, Some(&repo));
    install_module(&repo, CONFIG_MODULE_ID, &current).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.is_empty());
}

#[test]
fn agents_check_warns_on_legacy_marker_section() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let stale_body = "## Ticket Types\n\nstale content from yesterday\n";
    let content = upsert_section("# Agents\n\n", stale_body);
    fs::write(repo.join("AGENTS.md"), content).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.contains("WARNING: AGENTS.md has a stale ticketry agents section."));
    assert!(stderr.contains(&format!(
        "ticketry agents --output {}",
        module_rel_path(CONFIG_MODULE_ID)
    )));
}

#[test]
fn agents_check_checks_workflow_md_when_present() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    let current = render_agents_section(&config, Some(&repo));
    install_module(&repo, CONFIG_MODULE_ID, &current).unwrap();

    let stale = upsert_section("# Workflow\n\n", "## Ticket Types\n\nold\n");
    fs::write(repo.join("WORKFLOW.md"), stale).unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(out.status.success());
    assert!(stderr.contains("WARNING: WORKFLOW.md has a stale ticketry agents section."));
}

#[test]
fn agents_output_default_writes_standalone_module() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let out = ticketry(&repo, &["agents", "--output"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let module = repo.join(".instructions/ticketry-config.md");
    assert!(module.is_file());
    let body = fs::read_to_string(&module).unwrap();
    assert!(body.contains("## Ticket Types"));
    assert!(!body.contains(SECTION_START));
    assert!(!body.contains(SECTION_END));

    let agents = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(agents.contains("@.instructions/ticketry-config.md"));

    let claude = fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(claude.lines().any(|l| l.trim() == "@AGENTS.md"));

    let check = ticketry(&repo, &["agents", "--check"]);
    assert!(check.status.success());
    assert!(String::from_utf8_lossy(&check.stderr).is_empty());
}

#[test]
fn agents_output_legacy_path_still_uses_markers() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let before = "# My custom intro\n\nKeep this paragraph.\n\n";
    let after = "\n\n## Unrelated section\n\nStill here.\n";
    let stale = format!("{before}{SECTION_START}\n## Ticket Types\n\nold\n{SECTION_END}{after}");
    fs::write(repo.join("AGENTS.md"), stale).unwrap();

    let out = ticketry(&repo, &["agents", "--output", "AGENTS.md"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let updated = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(updated.starts_with(before.trim_end()));
    assert!(updated.contains("## Unrelated section"));
    assert!(updated.contains(SECTION_START));
    assert!(updated.contains(SECTION_END));
    assert!(!updated.contains("## Ticket Types\n\nold"));
}

#[test]
fn init_installs_instruction_modules() {
    let (_dir, repo) = temp_repo();

    let out = ticketry(&repo, &["init"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(repo.join(".instructions/ticketry.md").is_file());
    assert!(repo.join(".instructions/ticketry-config.md").is_file());

    let agents = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(agents.contains("@.instructions/ticketry.md"));
    assert!(agents.contains("@.instructions/ticketry-config.md"));
    assert!(!agents.contains("[//]: # (END TICKETRY DESCRIPTION)"));
    assert!(!agents.contains("<!-- ticketry:agents:start -->"));

    let claude = fs::read_to_string(repo.join("CLAUDE.md")).unwrap();
    assert!(claude.lines().any(|l| l.trim() == "@AGENTS.md"));
    assert!(!claude.contains("@.instructions/"));

    let product = fs::read_to_string(repo.join(".instructions/ticketry.md")).unwrap();
    assert!(product.contains("# Ticketry — ticket management"));
    assert!(!product.contains("[//]: # (END TICKETRY DESCRIPTION)"));
}

#[test]
fn init_migrates_legacy_embedded_product_section() {
    let (_dir, repo) = temp_repo();

    let legacy = r#"## Ticketry — ticket management

old product body

[//]: # (END TICKETRY DESCRIPTION)

<!-- EXEDOCS -->
## Keep this
"#;
    fs::write(repo.join("AGENTS.md"), legacy).unwrap();
    fs::write(repo.join("CLAUDE.md"), "@AGENTS.md\n").unwrap();

    let out = ticketry(&repo, &["init"]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let agents = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(agents.contains("<!-- EXEDOCS -->"));
    assert!(agents.contains("## Keep this"));
    assert!(!agents.contains("old product body"));
    assert!(!agents.contains("[//]: # (END TICKETRY DESCRIPTION)"));
    assert!(agents.contains("@.instructions/ticketry.md"));
    assert!(repo.join(".instructions/ticketry.md").is_file());
}

// ── Product module (.instructions/ticketry.md) ───────────────────────────────
//
// The product manual is generated content, like the config summary. These pin
// the two ways that broke before: `agents --output` wrote the *config* body
// into the product module, and `--check` never looked at the product module at
// all, so it drifted silently.

#[test]
fn agents_output_writes_the_product_body_to_the_product_module() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let rel = module_rel_path(PRODUCT_MODULE_ID);
    let out = ticketry(&repo, &["agents", "--output", &rel]);
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );

    let written = fs::read_to_string(repo.join(&rel)).unwrap();
    // The product manual, not the config section.
    assert!(
        written.starts_with("# Ticketry — ticket management"),
        "product module got the wrong body:\n{written}"
    );
    assert!(
        !written.contains("## Ticket Types"),
        "product module must not receive the config section"
    );
}

#[test]
fn product_and_config_modules_get_different_bodies() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    ticketry(
        &repo,
        &["agents", "--output", &module_rel_path(PRODUCT_MODULE_ID)],
    );
    ticketry(
        &repo,
        &["agents", "--output", &module_rel_path(CONFIG_MODULE_ID)],
    );

    let product = fs::read_to_string(repo.join(module_rel_path(PRODUCT_MODULE_ID))).unwrap();
    let config = fs::read_to_string(repo.join(module_rel_path(CONFIG_MODULE_ID))).unwrap();
    assert_ne!(product, config);
}

#[test]
fn product_module_documents_how_to_install_ticketry() {
    // A fresh cloud session clones the repo without the binary; the generated
    // manual has to say how to get it.
    let (_dir, repo) = temp_repo();
    write_config(&repo);
    ticketry(
        &repo,
        &["agents", "--output", &module_rel_path(PRODUCT_MODULE_ID)],
    );

    let body = fs::read_to_string(repo.join(module_rel_path(PRODUCT_MODULE_ID))).unwrap();
    assert!(body.contains("install.sh"), "missing install instructions");
    assert!(
        body.contains("cargo install --git"),
        "missing from-source fallback"
    );
}

#[test]
fn agents_check_is_quiet_for_a_freshly_written_product_module() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    install_module(&repo, PRODUCT_MODULE_ID, &render_product_module(&config)).unwrap();
    install_module(
        &repo,
        CONFIG_MODULE_ID,
        &render_agents_section(&config, Some(&repo)),
    )
    .unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("stale"),
        "in-sync modules must not warn, got: {stderr}"
    );
}

#[test]
fn agents_check_warns_when_the_product_module_is_edited_by_hand() {
    let (_dir, repo) = temp_repo();
    write_config(&repo);

    let config = ticketry_core::Config::load(&repo).unwrap();
    install_module(&repo, PRODUCT_MODULE_ID, &render_product_module(&config)).unwrap();
    fs::write(
        repo.join(module_rel_path(PRODUCT_MODULE_ID)),
        "hand-edited, not generated\n",
    )
    .unwrap();

    let out = ticketry(&repo, &["agents", "--check"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(&module_rel_path(PRODUCT_MODULE_ID)),
        "hand edits to the product module must be reported, got: {stderr}"
    );
    // `--check` never blocks a commit.
    assert!(out.status.success());
}
