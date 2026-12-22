use super::*;
#[test]
#[ignore = "read-only macOS live diagnostics"]
fn live() {
    let r = inspect(&Selection::default()).unwrap();
    println!(
        "{} processes, {} blockers, project index: {}",
        r.processes.len(),
        r.sleep.as_ref().map_or(0, Vec::len),
        r.projects_available
    );
    for p in r.processes {
        if p.origin == Origin::Project
            || p.name.contains("XcodeBuild")
            || p.rates.as_ref().is_some_and(|s| s.cpu > 1.0)
        {
            println!(
                "{} {:?} {} {:?} stop={} {:?} {:?}",
                p.pid,
                p.origin,
                p.name,
                p.ports,
                p.revision.is_some(),
                p.rates,
                p.memory
            )
        }
    }
}

fn process(pid: i32, parent: i32, name: &str) -> Identity {
    Identity {
        pid,
        parent,
        path: Path::new("/bin").join(name),
        start: (100, pid as u64),
    }
}

#[test]
fn sample_handles_missing_counters_resets_and_suspend() {
    let a = Usage::default();
    let b = Usage {
        cpu_ns: 200_000_000,
        energy_nj: 2_000_000,
        wakeups: 500,
        ..a
    };
    let rate = rates(a, b, 2.0).unwrap();
    assert_eq!(rate.cpu, 10.0);
    assert_eq!(rate.power_mw, Some(1.0));
    assert_eq!(rate.wakeups, 250.0);
    assert!(rates(a, a, 1.0).unwrap().power_mw.is_none());
    assert!(rates(b, a, 1.0).is_none());
    assert!(rates(a, b, 8.0).is_none());
}

#[test]
fn matching_a_project_is_only_a_hint_for_detached_runtimes() {
    let path = Some(Path::new("/example"));
    let dirs = BTreeSet::from([PathBuf::from("/example")]);
    let desktops = BTreeSet::from([10]);
    let mut table = Table::from([
        (10, process(10, 1, "ChatGPT")),
        (20, process(20, 10, "codex")),
        (30, process(30, 20, "node")),
    ]);
    let origin = |t: &Table| lineage(t, &t[&30], &desktops, path, &dirs).map(|c| c.0);
    assert_eq!(origin(&table), Some(Origin::Desktop));
    table.insert(20, process(20, 1, "codex"));
    assert_eq!(origin(&table), Some(Origin::Cli));
    table.insert(20, process(20, 1, "Terminal"));
    assert_eq!(origin(&table), None);
    table.remove(&20);
    assert_eq!(origin(&table), None);
    table.insert(30, process(30, 1, "node"));
    assert_eq!(origin(&table), Some(Origin::Project));
    assert!(lineage(&table, &table[&30], &desktops, None, &dirs).is_none());
    table.insert(30, process(30, 30, "node"));
    assert_eq!(origin(&table), None);
}

#[test]
fn cleanup_binds_identity_ancestry_directory_and_ports_and_protects_parents() {
    let parent = process(11, 1, "codex");
    let node = process(12, 11, "node");
    let dir = Some(Path::new("/example"));
    let ports = BTreeSet::from([4173]);
    let chain = [&node, &parent];
    let rev = revision(&chain, Origin::Desktop, dir, &ports, false).unwrap();
    for new in [
        revision(&chain, Origin::Desktop, dir, &BTreeSet::new(), false),
        revision(
            &chain,
            Origin::Desktop,
            Some(Path::new("/other")),
            &ports,
            false,
        ),
        revision(&chain, Origin::Cli, dir, &ports, false),
        revision(
            &[
                &Identity {
                    start: (102, 1),
                    ..node.clone()
                },
                &parent,
            ],
            Origin::Desktop,
            dir,
            &ports,
            false,
        ),
        revision(
            &[
                &node,
                &Identity {
                    start: (99, 0),
                    ..parent.clone()
                },
            ],
            Origin::Desktop,
            dir,
            &ports,
            false,
        ),
    ] {
        assert_ne!(new, Some(rev.clone()));
    }
    assert!(revision(&chain, Origin::Desktop, dir, &ports, true).is_none());
    assert!(revision(&chain, Origin::Desktop, None, &ports, false).is_none());
    assert!(revision(&[&parent], Origin::Cli, dir, &ports, false).is_none());
    assert!(revision(&[&node], Origin::Project, dir, &BTreeSet::new(), false).is_none());
    assert!(revision(&[&node], Origin::Project, dir, &ports, false).is_some());
    assert_eq!(
        stop(&Selection::default(), &rev, false).unwrap_err().code,
        "CONFIRMATION_REQUIRED"
    );
}

#[test]
#[ignore = "macOS integration test, signals only a temporary Node listener"]
fn stop_only_the_isolated_test_child() {
    use std::{
        fs,
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    let dir = super::super::temp_dir("guard-process-test").unwrap();
    let launcher = dir.path().join("codex");
    let test_child = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join("node"))
        .find(|p| p.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    fs::copy(&test_child, &launcher).unwrap();
    let mut parent = Command::new(&launcher)
        .current_dir(dir.path())
        .env_clear()
        .args([
            "-e",
            r#"
            require('child_process').spawn(process.argv[1], ['-e', `
                setTimeout(() => process.exit(), 10000);
                require('net').createServer().listen(0, '127.0.0.1', function () {
                    console.log(process.pid, this.address().port);
                });
            `], {stdio: 'inherit'});
        "#,
        ])
        .arg(&test_child)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let line = BufReader::new(parent.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let (pid, port) = line.split_once(' ').unwrap();
    let pid = pid.parse::<i32>().unwrap();
    let selection = Selection {
        home: Some(dir.path().to_string_lossy().into_owned()),
    };
    let (entries, _) = inventory(&selection).unwrap();
    let item = entries.iter().find(|e| e.id.pid == pid).unwrap();
    assert_eq!(item.id.path, test_child);
    assert_eq!(item.row.ports, BTreeSet::from([port.parse().unwrap()]));
    assert_eq!(item.id.parent, parent.id() as i32);
    let rev = item.row.revision.as_ref().unwrap();
    assert_eq!(
        stop(&selection, &"0".repeat(64), true).unwrap_err().code,
        "ACTIVITY_STALE"
    );
    assert_eq!(macos::identity(pid).as_ref(), Some(&item.id));
    stop(&selection, rev, true).unwrap();
    parent.wait().unwrap();
    assert_ne!(macos::identity(pid).as_ref(), Some(&item.id));
    assert_eq!(
        stop(&selection, rev, true).unwrap_err().code,
        "ACTIVITY_STALE"
    );
}
