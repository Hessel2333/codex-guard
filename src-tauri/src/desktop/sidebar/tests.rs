use super::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

struct Fixture {
    dir: tempfile::TempDir,
    global: Connection,
    threads: Connection,
}
impl Fixture {
    fn new() -> Self {
        let dir = crate::desktop::temp_dir("guard-sidebar-").unwrap();
        let global = Connection::open(dir.path().join(".codex-global-state.sqlite")).unwrap();
        let threads = Connection::open(dir.path().join("state_5.sqlite")).unwrap();
        global.execute_batch("CREATE TABLE settings(scope TEXT,key TEXT,value TEXT, PRIMARY KEY(scope,key)) WITHOUT ROWID;").unwrap();
        threads.execute_batch("CREATE TABLE threads(id TEXT,project_id TEXT,cwd TEXT,recency_at_ms INTEGER,updated_at_ms INTEGER,updated_at INTEGER, archived INTEGER DEFAULT 0, source TEXT DEFAULT 'vscode',thread_source TEXT DEFAULT 'user',agent_nickname TEXT,attached_thread_parent_id TEXT);").unwrap();
        let db = Self {
            dir,
            global,
            threads,
        };
        let mut catalog = json!({});
        for id in ["a", "b", "c", "p", "x", "empty"] {
            catalog[id] = db.project(id);
        }
        db.set("local-projects", catalog);
        db.set(
            "project-order",
            json!(["a", "p", "b", "x", "empty", "unknown", "c"]),
        );
        db.set("pinned-project-ids", json!(["p"]));
        db.set(
            "unified-sidebar-pinned-order-v1",
            json!(["codex:project:p", "chatgpt:conversation:chat"]),
        );
        db.set(
            "flat-project-sidebar-preferences-v1",
            json!({"projectSortMode":"updated_at"}),
        );
        db.set(
            "sidebar-custom-sections-v3",
            json!({"owner":{"sections":[{"itemKeys":["codex:project:x"]}]}}),
        );
        db.set(
            "unified-sidebar-project-order-v1",
            json!([
                "codex:project:a",
                "chatgpt:project:user",
                "codex:project:p",
                "codex:project:b",
                "codex:project:x",
                "codex:project:empty",
                "codex:project:unknown"
            ]),
        );
        db.thread("1", "a", 10);
        db.thread("2", "b/subfolder", 20);
        db.thread("3", "c", 30);
        db.thread("4", "p", 1000);
        db.thread("5", "x", 800);
        db
    }
    fn project(&self, id: &str) -> Value {
        json!({"id":id,"name":id,"rootPaths":[self.dir.path().join(id)]})
    }
    fn set(&self, key: &str, value: Value) {
        let scope = if key.contains("sidebar") {
            "electron-owner-atoms:owner"
        } else {
            "global"
        };
        self.global
            .execute(
                "INSERT OR REPLACE INTO settings VALUES(?1,?2,?3)",
                params![scope, key, value.to_string()],
            )
            .unwrap();
    }
    fn get(&self, key: &str) -> Value {
        let raw: String = self
            .global
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .unwrap();
        serde_json::from_str(&raw).unwrap()
    }
    fn thread(&self, id: &str, name: &str, time: i64) {
        self.threads
            .execute(
                "INSERT INTO threads(id,cwd,recency_at_ms,updated_at_ms) VALUES (?1,?2,?3,?4)",
                params![
                    id,
                    self.dir.path().join(name).to_string_lossy(),
                    time,
                    9000 - time
                ],
            )
            .unwrap();
    }
    fn run(&self, action: Action) -> Result<Status> {
        process(
            &self.dir.path().join(FILE),
            Selection {
                home: Some(self.dir.path().display().to_string()),
            },
            action,
        )
    }
}

#[test]
fn imported_projects_fill_only_local_slots_and_repeated_ticks_are_noops() {
    let db = Fixture::new();
    let pins = db.get("unified-sidebar-pinned-order-v1");
    let old = db.get("project-order");
    assert!(db.run(Action::Inspect).unwrap().pending);
    assert!(!db.dir.path().join(FILE).exists());
    assert_eq!(db.get("project-order"), old);
    let enabled = db.run(Action::Enable).unwrap();
    assert!(enabled.enabled && enabled.can_restore && !enabled.pending);
    assert_eq!(
        db.get("project-order"),
        json!(["c", "p", "b", "x", "a", "unknown", "empty"])
    );
    assert_eq!(
        db.get("unified-sidebar-project-order-v1"),
        json!([
            "codex:project:c",
            "chatgpt:project:user",
            "codex:project:p",
            "codex:project:b",
            "codex:project:x",
            "codex:project:a",
            "codex:project:unknown",
            "codex:project:empty"
        ])
    );
    assert_eq!(db.get("pinned-project-ids"), json!(["p"]));
    assert_eq!(db.get("unified-sidebar-pinned-order-v1"), pins);
    let version = || {
        db.global
            .query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let before = version();
    db.run(Action::Tick).unwrap();
    assert_eq!(version(), before);
    db.thread("new", "b", 99);
    db.run(Action::Tick).unwrap();
    assert_eq!(db.get("project-order")[0], "b");
    db.run(Action::Disable).unwrap();
    db.thread("later", "a", 112);
    db.run(Action::Tick).unwrap();
    assert_eq!(db.get("project-order")[0], "b");
    assert!(!db.run(Action::Restore).unwrap().enabled);
    assert_eq!(db.get("project-order"), old);
}

#[test]
fn archived_child_and_projectless_threads_are_excluded_and_assignments_win() {
    let db = Fixture::new();
    for id in [
        "archived",
        "bot",
        "child",
        "detached",
        "background",
        "unknown",
    ] {
        db.thread(id, "a", 990);
    }
    db.threads
        .execute_batch(
            "UPDATE threads SET archived=1 WHERE id='archived';
        UPDATE threads SET thread_source='subagent' WHERE id='bot';
        UPDATE threads SET attached_thread_parent_id='parent' WHERE id='child';
        UPDATE threads SET source='exec' WHERE id='background';
        UPDATE threads SET project_id='removed' WHERE id='unknown';",
        )
        .unwrap();
    db.set("projectless-thread-ids", json!(["detached"]));
    db.thread("move", "a", 51);
    db.set(
        "thread-project-assignments",
        json!({"move":{"projectKind":"local","projectId":"b"}}),
    );
    let report = db.run(Action::Inspect).unwrap();
    assert_eq!(report.items[0].name, "b");
    assert_eq!(report.items[0].activity, Some(51));
    assert_eq!(report.items[2].activity, Some(10));
    assert_eq!(report.items[3].activity, None);
}
#[test]
fn concurrent_repin_aborts_and_restore_protects_new_arrivals() {
    let db = Fixture::new();
    let plan = Plan::read(db.dir.path(), None).unwrap();
    db.set("pinned-project-ids", json!(["p", "b"]));
    assert!(plan.apply(db.dir.path()).is_err());
    assert_eq!(db.get("project-order")[0], "a");
    db.run(Action::Enable).unwrap();
    let mut projects = db.get("local-projects");
    projects["new"] = db.project("new");
    db.set("local-projects", projects);
    db.thread("added", "new", 88);
    db.run(Action::Tick).unwrap();
    assert_eq!(db.get("project-order")[0], "new");
    assert_eq!(db.get("project-order")[2], "b");
    db.run(Action::Restore).unwrap();
    assert_eq!(
        db.get("project-order"),
        json!(["new", "p", "b", "x", "a", "unknown", "empty", "c"])
    );
    assert_eq!(db.get("pinned-project-ids"), json!(["p", "b"]));
}
#[test]
fn manual_mode_pauses_and_disable_survives_an_incompatible_schema() {
    let db = Fixture::new();
    db.run(Action::Enable).unwrap();
    db.set(
        "flat-project-sidebar-preferences-v1",
        json!({"projectSortMode":"manual"}),
    );
    db.thread("latest", "a", 600);
    let old = db.get("project-order");
    assert!(db.run(Action::Tick).unwrap().manual);
    assert!(db.run(Action::Sort).is_err());
    assert_eq!(db.get("project-order"), old);
    db.set(
        "unified-sidebar-project-order-v1",
        json!(["codex:project:a", "codex:project:a"]),
    );
    assert!(db.run(Action::Tick).is_err());
    assert!(!db.run(Action::Disable).unwrap().enabled);
}
#[test]
fn ambiguous_owners_and_failed_second_update_do_not_partially_write() {
    let db = Fixture::new();
    let old = db.get("project-order");
    db.global.execute_batch("INSERT INTO settings VALUES('electron-owner-atoms:other','unified-sidebar-project-order-v1','[]');").unwrap();
    assert!(db.run(Action::Enable).is_err());
    db.global.execute_batch("DELETE FROM settings WHERE scope='electron-owner-atoms:other';
        CREATE TRIGGER guard_test BEFORE UPDATE ON settings WHEN OLD.key='unified-sidebar-project-order-v1'
        BEGIN SELECT RAISE(ABORT,'fixture conflict'); END;").unwrap();
    assert!(db.run(Action::Enable).is_err());
    assert_eq!(db.get("project-order"), old);
    assert!(!db.run(Action::Inspect).unwrap().enabled);
}
#[test]
fn matching_times_are_stable_and_aliases_resolve() {
    let db = Fixture::new();
    db.set(
        "app-server-project-id-by-legacy-project-id-by-host",
        json!({format!("local:{}",db.dir.path().display()):{"a":"server-a"}}),
    );
    db.thread("alias", "unrelated", 30);
    db.threads
        .execute_batch("UPDATE threads SET project_id='server-a' WHERE id='alias';")
        .unwrap();
    let preview = db.run(Action::Inspect).unwrap();
    assert_eq!(preview.items[0].name, "a");
    assert_eq!(preview.items[1].name, "c");
    assert_eq!(preview.items[0].activity, Some(30));
}
