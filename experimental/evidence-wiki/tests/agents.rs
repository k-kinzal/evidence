#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use evidence_wiki::agents::{Scheduler, last_log, records, run};
use evidence_wiki::config::AgentConfig;

fn agent(name: &str, script: &str) -> AgentConfig {
    AgentConfig {
        name: name.into(),
        run: vec!["sh".into(), "-c".into(), script.into()],
        interval: Some("1h".parse().unwrap()),
        timeout: Some("30s".parse().unwrap()),
        at_start: false,
        env: BTreeMap::new(),
        enabled: true,
    }
}

#[test]
fn timeout_logs_record_the_duration_and_prune_only_the_oldest_logs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let logs = root.join(".evidence/wiki/logs/slow");
    std::fs::create_dir_all(&logs).unwrap();
    for second in 0..20 {
        std::fs::write(
            logs.join(format!("20000101T0000{second:02}Z.log")),
            "prior run\n",
        )
        .unwrap();
    }
    std::fs::write(logs.join("README.txt"), "keep this file\n").unwrap();
    let mut config = agent("slow", "exec sleep 20");
    config.timeout = Some("1s".parse().unwrap());
    let record = run(root, &config, "manual", &BTreeMap::new()).unwrap();
    assert!(!record.ok);
    assert_eq!(record.exit, None);
    assert!(record.finished.unwrap() >= record.started);
    let log = last_log(root, "slow", 10_000).unwrap();
    assert!(log.contains("# killed after 1s\n"), "{log}");
    assert!(log.ends_with(" (timeout)\n"), "{log}");
    assert_eq!(records(root)["slow"], record);
    assert!(!logs.join("20000101T000000Z.log").exists());
    assert_eq!(
        std::fs::read_to_string(logs.join("20000101T000001Z.log")).unwrap(),
        "prior run\n"
    );
    assert!(root.join(record.log).is_file());
    assert_eq!(
        std::fs::read_to_string(logs.join("README.txt")).unwrap(),
        "keep this file\n"
    );
    assert_eq!(
        std::fs::read_dir(logs)
            .unwrap()
            .filter(|entry| {
                entry
                    .as_ref()
                    .unwrap()
                    .path()
                    .extension()
                    .is_some_and(|ext| ext == "log")
            })
            .count(),
        20
    );
}

#[test]
fn scheduler_serializes_startup_and_manual_runs_and_drops_removed_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut first = agent(
        "startup",
        "printf 'first\n' >> runs; while ! test -f ready; do sleep 0.02; done",
    );
    first.at_start = true;
    let mut second = agent("manual", "printf 'second\n' >> runs");
    second.enabled = false;
    let mut removed = agent("removed", "printf 'removed\n' >> runs");
    removed.enabled = false;
    let scheduler = Scheduler::new(
        root,
        vec![first.clone(), second.clone(), removed.clone()],
        BTreeMap::new(),
    );
    let _background = scheduler.spawn();

    let until = |condition: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !condition() {
            assert!(Instant::now() < deadline, "{:?}", scheduler.status());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let output = root.join("runs");
    until(&|| std::fs::read_to_string(&output).is_ok_and(|s| s == "first\n"));
    scheduler.request("startup").unwrap();
    scheduler.request("manual").unwrap();
    scheduler.request("manual").unwrap();
    scheduler.request("removed").unwrap();
    let status = scheduler.status();
    assert!(status[0].running.is_some());
    assert!(status[0].next.is_some());
    assert!(!status[0].queued);
    assert!(status[1].queued && status[2].queued);
    assert!(status[1].running.is_none() && status[1].next.is_none());

    scheduler.set_agents(vec![first.clone(), second.clone()]);
    assert_eq!(scheduler.status().len(), 2);
    assert_eq!(
        scheduler.request("removed").unwrap_err().to_string(),
        "no agent `removed`"
    );
    scheduler.set_agents(vec![first, second, removed]);
    let status = scheduler.status();
    assert!(status[1].queued);
    assert!(!status[2].queued);
    assert!(status[2].last.is_none());
    std::fs::write(root.join("ready"), []).unwrap();
    until(&|| {
        scheduler.status().get(1).is_some_and(|s| {
            !s.queued && s.running.is_none() && s.last.as_ref().is_some_and(|r| r.ok)
        })
    });
    let records = records(root);
    assert_eq!(records.len(), 2);
    assert_eq!(records["startup"].reason, "start");
    assert_eq!(records["manual"].reason, "manual");
    assert!(records["startup"].finished.unwrap() <= records["manual"].started);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "first\nsecond\n");
}

#[test]
fn startup_respects_recent_runs_and_deduplicates_already_queued_agents() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut overdue = agent("overdue", "printf 'overdue\n' >> runs");
    overdue.at_start = true;
    assert!(run(root, &overdue, "manual", &BTreeMap::new()).unwrap().ok);

    let mut recent = agent("recent", "printf 'recent\n' >> runs");
    recent.at_start = true;
    let prior = run(root, &recent, "manual", &BTreeMap::new()).unwrap();
    assert!(prior.ok);
    let mut history = records(root);
    let overdue_run = history.get_mut("overdue").unwrap();
    overdue_run.started = "2000-01-01T00:00:00Z".parse().unwrap();
    overdue_run.finished = Some("2000-01-01T00:00:01Z".parse().unwrap());
    let old_start = overdue_run.started;
    std::fs::write(
        root.join(".evidence/wiki/agents.json"),
        serde_json::to_vec(&history).unwrap(),
    )
    .unwrap();
    let mut queued = agent("queued", "printf 'queued\n' >> runs");
    queued.at_start = true;
    queued.interval = None;
    let mut unscheduled = agent("unscheduled", "printf 'unscheduled\n' >> runs");
    unscheduled.interval = None;

    let output = root.join("runs");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "overdue\nrecent\n"
    );
    std::fs::remove_file(&output).unwrap();
    let scheduler = Scheduler::new(
        root,
        vec![unscheduled, recent, queued, overdue],
        BTreeMap::new(),
    );
    scheduler.request("queued").unwrap();
    let _background = scheduler.spawn();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let status = scheduler.status();
        let latest = status[3].last.as_ref().unwrap();
        if latest.finished.is_some() && latest.started > old_start && status[3].running.is_none() {
            assert_eq!(latest.reason, "start");
            assert!(latest.ok);
            break;
        }
        assert!(Instant::now() < deadline, "{status:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let saved = records(root);
    assert_eq!(saved["recent"], prior);
    assert!(!saved.contains_key("unscheduled"));
    assert_eq!(saved["queued"].reason, "manual");
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "queued\noverdue\n"
    );
}
