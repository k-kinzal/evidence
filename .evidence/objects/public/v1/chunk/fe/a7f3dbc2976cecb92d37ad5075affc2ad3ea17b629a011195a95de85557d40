//! File fixtures shared by the public Core regressions and correspondence cases.
use std::fs;

use evidence::format::EVID_SCHEMA_URL;
use evidence::{PinOptions, Project, SyncOptions, UpdateOptions, UpdateReport};

pub(super) struct Repo(pub(super) tempfile::TempDir);

impl Repo {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Project::init(dir.path()).unwrap();
        Self(dir)
    }

    pub(super) fn open(&self) -> Project {
        Project::open(self.0.path()).unwrap()
    }

    pub(super) fn write(&self, name: &str, text: &str) {
        fs::write(self.0.path().join(name), text).unwrap();
    }

    pub(super) fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.path().join(name)).unwrap()
    }

    pub(super) fn define(&self, name: &str, id: &str, body: &str) {
        self.write(
            &format!("{name}.evid"),
            &format!("\"$schema\" = \"{EVID_SCHEMA_URL}\"\nid = \"{id}\"\n{body}\n"),
        );
    }

    pub(super) fn update(&self) -> UpdateReport {
        self.run(&UpdateOptions::default())
    }

    pub(super) fn run(&self, options: &UpdateOptions) -> UpdateReport {
        self.open()
            .update_with_sync(
                options,
                &SyncOptions {
                    offline: true,
                    ..SyncOptions::default()
                },
            )
            .unwrap()
    }

    pub(super) fn pin(&self, id: &str) {
        let report = self
            .open()
            .pin_with_sync(
                &PinOptions {
                    targets: vec![id.to_owned()],
                    ..PinOptions::default()
                },
                true,
            )
            .unwrap();
        assert!(report.recorded, "{report:?}");
    }
}
