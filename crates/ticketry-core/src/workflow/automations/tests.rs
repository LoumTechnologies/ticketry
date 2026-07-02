use super::*;
use crate::config::{Action, Automation, Target, Trigger};
use crate::db::Database;
use crate::ticket::Ticket;
use serde_json::{json, Value as JsonValue};
use std::collections::BTreeMap as StdBTreeMap;
use std::path::PathBuf;
use tempfile::TempDir;

// ── Test helpers ──────────────────────────────────────────────────────────

fn open_temp_db(dir: &TempDir) -> Database {
    let db_path = dir.path().join(".ticketry").join("index.db");
    Database::open(&db_path).unwrap()
}

fn mk_ticket(id: &str, slug: &str, status: &str, branch: &str) -> Ticket {
    Ticket {
        id: id.to_string(),
        slug: slug.to_string(),
        status: status.to_string(),
        parent_id: None,
        is_milestone: false,
        title: "T".to_string(),
        assignee: None,
        labels: vec![],
        milestones: vec![],
        relations: StdBTreeMap::new(),
        depends_on: vec![],
        priority: None,
        acceptance_criteria: vec![],
        plan: None,
        notes: vec![],
        final_summary: None,
        references: vec![],
        ticket_type: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        extra: std::collections::HashMap::new(),
        path: PathBuf::from(format!("work/{slug}.task.md")),
        branch: branch.to_string(),
        description: String::new(),
    }
}

fn mk_ticket_with_parent(
    id: &str,
    slug: &str,
    status: &str,
    parent_id: &str,
    branch: &str,
) -> Ticket {
    let mut t = mk_ticket(id, slug, status, branch);
    t.parent_id = Some(parent_id.to_string());
    t
}

fn test_config() -> crate::Config {
    toml::from_str(
        r#"[statuses]
list = ["draft", "todo", "in-progress", "done", "blocked", "archived", "cancelled"]
default = "todo"
terminal = ["done", "archived", "cancelled"]
"#,
    )
    .expect("test config parses")
}

// ── trigger_matches ───────────────────────────────────────────────────────

#[test]
fn trigger_status_becomes_matches_correct_status() {
    let trigger = Trigger::StatusBecomes {
        status_becomes: "done".to_string(),
    };
    let ev = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    assert!(trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_status_becomes_no_match_on_different_status() {
    let trigger = Trigger::StatusBecomes {
        status_becomes: "done".to_string(),
    };
    let ev = AutomationEvent::StatusBecame {
        new_status: "in-progress".to_string(),
    };
    assert!(!trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_status_becomes_is_case_insensitive() {
    let trigger = Trigger::StatusBecomes {
        status_becomes: "Done".to_string(),
    };
    let ev = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    assert!(trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_field_becomes_matches_correct_field_and_value() {
    let trigger = Trigger::FieldBecomes {
        field: "priority".to_string(),
        becomes: toml::Value::String("high".to_string()),
    };
    let ev = AutomationEvent::FieldBecame {
        field: "priority".to_string(),
        new_value: toml::Value::String("high".to_string()),
    };
    assert!(trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_field_becomes_no_match_on_wrong_value() {
    let trigger = Trigger::FieldBecomes {
        field: "priority".to_string(),
        becomes: toml::Value::String("high".to_string()),
    };
    let ev = AutomationEvent::FieldBecame {
        field: "priority".to_string(),
        new_value: toml::Value::String("low".to_string()),
    };
    assert!(!trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_field_becomes_present_matches() {
    let trigger = Trigger::FieldBecomesPresent {
        field: "reviewer".to_string(),
        becomes_present: true,
    };
    let ev = AutomationEvent::FieldBecamePresent {
        field: "reviewer".to_string(),
    };
    assert!(trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_field_becomes_present_no_match_on_different_field() {
    let trigger = Trigger::FieldBecomesPresent {
        field: "reviewer".to_string(),
        becomes_present: true,
    };
    let ev = AutomationEvent::FieldBecamePresent {
        field: "assignee".to_string(),
    };
    assert!(!trigger_matches(&trigger, &ev));
}

#[test]
fn trigger_cross_type_no_match() {
    // A StatusBecames trigger never matches a FieldBecame event.
    let trigger = Trigger::StatusBecomes {
        status_becomes: "done".to_string(),
    };
    let ev = AutomationEvent::FieldBecame {
        field: "status".to_string(),
        new_value: toml::Value::String("done".to_string()),
    };
    assert!(!trigger_matches(&trigger, &ev));
}

// ── condition filter ──────────────────────────────────────────────────────

#[test]
fn condition_filter_gates_automation_present_match() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    // Automation fires when status→done AND field "reviewed" is present.
    let automation = Automation {
        code: "close-if-reviewed".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: Some(Condition {
            field: Some("reviewed".to_string()),
            present: Some(true),
            ..Default::default()
        }),
        then: Action::SetStatus {
            on: Target::Current,
            relation: None,
            set_status: "archived".to_string(),
        },
    };

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000001";
    let t = mk_ticket(ticket_id, "task-1", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };

    // Fields WITH "reviewed" → automation fires.
    let fields_with = fields_of(&[("reviewed", json!(true))]);
    let out = fire_automations(
        ticket_id,
        &fields_with,
        &event,
        std::slice::from_ref(&automation),
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert_eq!(out.len(), 1, "condition holds → effect emitted");
    assert_eq!(out[0].automation_code, "close-if-reviewed");

    // Fields WITHOUT "reviewed" → automation blocked.
    let fields_without = fields_of(&[]);
    let out2 = fire_automations(
        ticket_id,
        &fields_without,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(out2.is_empty(), "condition fails → no effect");
}

// ── on = "parent" target resolution ──────────────────────────────────────

#[test]
fn target_parent_resolves_via_parent_id() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let parent_id = "aaaaaaaa-0000-0000-0000-000000000010";
    let child_id = "aaaaaaaa-0000-0000-0000-000000000011";

    let parent = mk_ticket(parent_id, "task-1", "in-progress", branch);
    let child = mk_ticket_with_parent(child_id, "task-1.1", "done", parent_id, branch);

    db.upsert_ticket(&parent).unwrap();
    db.upsert_ticket(&child).unwrap();

    let automation = Automation {
        code: "close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[("status", json!("done"))]);

    let out = fire_automations(
        child_id,
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    // Depth-1 cascade: closing the parent triggers the same automation on
    // the parent's parent (which doesn't exist), so no further effects.
    // The direct effect targets the parent.
    assert!(
        out.iter()
            .any(|e| e.target_id == parent_id && e.automation_code == "close-parent"),
        "effect on parent not found; effects = {:?}",
        out
    );
}

#[test]
fn target_parent_empty_when_no_parent() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000020";
    let t = mk_ticket(ticket_id, "task-2", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[]);

    let out = fire_automations(
        ticket_id,
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(out.is_empty(), "no parent → no effects");
}

// ── on = "dependents" target resolution ──────────────────────────────────

#[test]
fn target_dependents_resolves_reverse_deps() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let blocker_id = "aaaaaaaa-0000-0000-0000-000000000030";
    let dep1_id = "aaaaaaaa-0000-0000-0000-000000000031";
    let dep2_id = "aaaaaaaa-0000-0000-0000-000000000032";

    let blocker = mk_ticket(blocker_id, "task-3", "done", branch);
    let mut dep1 = mk_ticket(dep1_id, "task-3.1", "blocked", branch);
    dep1.depends_on = vec![blocker_id.to_string()];
    let mut dep2 = mk_ticket(dep2_id, "task-3.2", "blocked", branch);
    dep2.depends_on = vec![blocker_id.to_string()];

    db.upsert_ticket(&blocker).unwrap();
    db.upsert_ticket(&dep1).unwrap();
    db.upsert_ticket(&dep2).unwrap();

    let automation = Automation {
        code: "unblock-dependents".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Dependents,
            relation: None,
            set_status: "todo".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[]);

    let out = fire_automations(
        blocker_id,
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();

    // Direct effects: both dependents get set_status=todo.
    let direct: Vec<&AutomationEffect> = out
        .iter()
        .filter(|e| e.automation_code == "unblock-dependents")
        .collect();
    let target_ids: Vec<&str> = direct.iter().map(|e| e.target_id.as_str()).collect();
    assert!(target_ids.contains(&dep1_id), "dep1 should be unblocked");
    assert!(target_ids.contains(&dep2_id), "dep2 should be unblocked");
}

// ── on = "relation_sources" target resolution ─────────────────────────────

#[test]
fn target_relation_sources_resolves_via_db() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let container_id = "aaaaaaaa-0000-0000-0000-000000000040";
    let member_id = "aaaaaaaa-0000-0000-0000-000000000041";

    let container = mk_ticket(container_id, "epic-1", "in-progress", branch);
    let mut member = mk_ticket(member_id, "task-4", "done", branch);
    // Insert relation: container -[contains]→ member.
    let mut relations = StdBTreeMap::new();
    relations.insert("contains".to_string(), vec![container_id.to_string()]);
    member.relations = relations;

    db.upsert_ticket(&container).unwrap();
    db.upsert_ticket(&member).unwrap();

    let automation = Automation {
        code: "close-container".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::RelationSources,
            relation: Some("contains".to_string()),
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[]);

    let out = fire_automations(
        member_id,
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();

    let direct: Vec<&AutomationEffect> = out
        .iter()
        .filter(|e| e.automation_code == "close-container")
        .collect();
    assert!(
        direct.iter().any(|e| e.target_id == container_id),
        "container should be targeted; got: {:?}",
        direct
    );
}

// ── chain depth limit ─────────────────────────────────────────────────────

#[test]
fn chain_depth_limit_stops_at_three() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    // Build a linear chain: t0 → t1 → t2 → t3 → t4 (t0 has no parent).
    let ids: Vec<String> = (0..5)
        .map(|i| format!("aaaaaaaa-0000-0000-0000-{:012}", i))
        .collect();

    for (i, id) in ids.iter().enumerate() {
        let slug = format!("task-{i}");
        let mut t = mk_ticket(id, &slug, "done", branch);
        if i > 0 {
            t.parent_id = Some(ids[i - 1].clone());
        }
        db.upsert_ticket(&t).unwrap();
    }

    // Automation: when status→done, set parent status→done.
    let automation = Automation {
        code: "close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    // Fire on t4 (deepest child): should cascade up to t3 (depth 1),
    // t2 (depth 2), t1 (depth 3).  t0 is depth 4 → suppressed.
    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[]);

    let out = fire_automations(
        &ids[4],
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();

    // Collect all targeted IDs.
    let targeted: Vec<&str> = out.iter().map(|e| e.target_id.as_str()).collect();

    // Depths 1-3: ids[3], ids[2], ids[1] should be targeted.
    assert!(
        targeted.contains(&ids[3].as_str()),
        "depth-1 target (ids[3]) missing"
    );
    assert!(
        targeted.contains(&ids[2].as_str()),
        "depth-2 target (ids[2]) missing"
    );
    assert!(
        targeted.contains(&ids[1].as_str()),
        "depth-3 target (ids[1]) missing"
    );

    // Depth 4: ids[0] must NOT be targeted (beyond CHAIN_DEPTH_LIMIT).
    assert!(
        !targeted.contains(&ids[0].as_str()),
        "depth-4 target (ids[0]) should be suppressed by chain limit"
    );

    let depth_by_target: std::collections::BTreeMap<&str, u8> = out
        .iter()
        .map(|e| (e.target_id.as_str(), e.depth))
        .collect();
    assert_eq!(depth_by_target.get(ids[3].as_str()), Some(&0));
    assert_eq!(depth_by_target.get(ids[2].as_str()), Some(&1));
    assert_eq!(depth_by_target.get(ids[1].as_str()), Some(&2));
}

#[test]
fn auto_close_parent_waits_for_all_siblings() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let parent_id = "aaaaaaaa-0000-0000-0000-000000000050";
    let child1_id = "aaaaaaaa-0000-0000-0000-000000000051";
    let child2_id = "aaaaaaaa-0000-0000-0000-000000000052";

    let parent = mk_ticket(parent_id, "task-5", "todo", branch);
    let child1 = mk_ticket_with_parent(child1_id, "task-5.1", "done", parent_id, branch);
    let child2 = mk_ticket_with_parent(child2_id, "task-5.2", "todo", parent_id, branch);

    db.upsert_ticket(&parent).unwrap();
    db.upsert_ticket(&child1).unwrap();
    db.upsert_ticket(&child2).unwrap();

    let automation = Automation {
        code: "auto-close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let fields = fields_of(&[("status", json!("done"))]);

    let out = fire_automations(
        child1_id,
        &fields,
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(
        out.is_empty(),
        "parent must not close until all siblings are done; got {:?}",
        out
    );
}

#[test]
fn disabled_automation_is_skipped() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000060";
    let t = mk_ticket(ticket_id, "task-6", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "auto-close-parent".to_string(),
        enabled: false,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Current,
            relation: None,
            set_status: "archived".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(out.is_empty(), "disabled automation must not fire");
}

#[test]
fn no_automations_returns_empty() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";
    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000099";
    let t = mk_ticket(ticket_id, "task-99", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(out.is_empty());
}

#[test]
fn automations_applied_json_uses_slug_action_and_code() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";
    let parent_id = "aaaaaaaa-0000-0000-0000-000000000070";
    let child_id = "aaaaaaaa-0000-0000-0000-000000000071";

    let parent = mk_ticket(parent_id, "task-parent", "todo", branch);
    let child = mk_ticket_with_parent(child_id, "task-child", "done", parent_id, branch);
    db.upsert_ticket(&parent).unwrap();
    db.upsert_ticket(&child).unwrap();

    let applied = vec![AutomationEffect {
        target_id: parent_id.to_string(),
        action: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
        automation_code: "auto-close-parent".to_string(),
        depth: 0,
    }];

    let json = automations_applied_to_json(&applied, &db, branch);
    assert_eq!(json.len(), 1);
    assert_eq!(json[0]["target"], "task-parent");
    assert_eq!(json[0]["action"], "done");
    assert_eq!(json[0]["code"], "auto-close-parent");
}

#[test]
fn target_current_resolves_to_mutated_ticket() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000080";
    let t = mk_ticket(ticket_id, "task-8", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "archive-self".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Current,
            relation: None,
            set_status: "archived".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();

    assert_eq!(out.len(), 1);
    assert_eq!(out[0].target_id, ticket_id);
    assert_eq!(out[0].automation_code, "archive-self");
}

#[test]
fn relation_sources_without_relation_returns_no_effects() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000081";
    let t = mk_ticket(ticket_id, "task-8.1", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "bad-relation-target".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::RelationSources,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(
        out.is_empty(),
        "unknown relation_sources target must not panic or emit effects"
    );
}

#[test]
fn automation_status_condition_gates_status_becomes_trigger() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000082";
    let t = mk_ticket(ticket_id, "task-8.2", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "only-when-done".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: Some(Condition {
            status: Some("done".to_string()),
            ..Default::default()
        }),
        then: Action::SetStatus {
            on: Target::Current,
            relation: None,
            set_status: "archived".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[automation],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert_eq!(
        out.len(),
        1,
        "status condition should pass for StatusBecame"
    );

    let automation_miss = Automation {
        code: "only-when-done".to_string(),
        enabled: true,
        when: Trigger::FieldBecomesPresent {
            field: "reviewer".to_string(),
            becomes_present: true,
        },
        condition: Some(Condition {
            status: Some("done".to_string()),
            ..Default::default()
        }),
        then: Action::SetStatus {
            on: Target::Current,
            relation: None,
            set_status: "archived".to_string(),
        },
    };
    let present_event = AutomationEvent::FieldBecamePresent {
        field: "reviewer".to_string(),
    };
    let out2 = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &present_event,
        &[automation_miss],
        &db,
        branch,
        0,
        &test_config(),
    )
    .unwrap();
    assert!(
        out2.is_empty(),
        "status condition must fail when event is not StatusBecame"
    );
}

#[test]
fn fire_automations_at_max_depth_returns_empty_without_panic() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ticket_id = "aaaaaaaa-0000-0000-0000-000000000083";
    let t = mk_ticket(ticket_id, "task-8.3", "done", branch);
    db.upsert_ticket(&t).unwrap();

    let automation = Automation {
        code: "close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };
    let out = fire_automations(
        ticket_id,
        &fields_of(&[]),
        &event,
        &[automation],
        &db,
        branch,
        3,
        &test_config(),
    )
    .unwrap();
    assert!(out.is_empty(), "depth >= CHAIN_DEPTH_LIMIT must terminate");
}

#[test]
fn fire_automations_depth_three_chain_always_terminates() {
    let dir = TempDir::new().unwrap();
    let db = open_temp_db(&dir);
    let branch = "main";

    let ids: Vec<String> = (0..6)
        .map(|i| format!("aaaaaaaa-0000-0000-0000-{:012}", 100 + i))
        .collect();

    for (i, id) in ids.iter().enumerate() {
        let mut t = mk_ticket(id, &format!("task-chain-{i}"), "done", branch);
        if i > 0 {
            t.parent_id = Some(ids[i - 1].clone());
        }
        db.upsert_ticket(&t).unwrap();
    }

    let automation = Automation {
        code: "close-parent".to_string(),
        enabled: true,
        when: Trigger::StatusBecomes {
            status_becomes: "done".to_string(),
        },
        condition: None,
        then: Action::SetStatus {
            on: Target::Parent,
            relation: None,
            set_status: "done".to_string(),
        },
    };

    let event = AutomationEvent::StatusBecame {
        new_status: "done".to_string(),
    };

    for start_depth in 0..=3 {
        let out = fire_automations(
            &ids[5],
            &fields_of(&[]),
            &event,
            &[automation.clone()],
            &db,
            branch,
            start_depth,
            &test_config(),
        )
        .unwrap();
        if start_depth >= 3 {
            assert!(
                out.is_empty(),
                "depth {start_depth} must produce no effects"
            );
        }
    }
}

fn fields_of(pairs: &[(&str, JsonValue)]) -> TicketFields {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}
