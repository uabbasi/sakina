use super::*;
use sakina_graph::Change;
use sakina_planner::{Event, Task};
use uuid::Uuid;

pub(super) fn blank() -> Value {
    json!({"version":1,"journal":sakina_daybook::Journal::fresh(),"finance":sakina_finance::Finance::default(),
       "choices":sakina_planner::Choices::default(),"events":[],"covered_day":null,"light":false,"vault":null,
       "sources":{},"rhythm":sakina_android_transfer::RhythmSettings::default()})
}
pub(super) fn now() -> i64 {
    chrono::DateTime::parse_from_rfc3339("2026-11-23T16:35:00-08:00")
        .unwrap()
        .timestamp_millis()
}
impl Service {
    /// A disposable workspace with the same planning exercise as the native app.
    pub fn example(read_only: bool) -> Result<Self> {
        let mut tmp = tempfile::Builder::new();
        tmp.prefix("sakina-example-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tmp.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let temp = tmp.tempdir().map_err(io)?;
        let root = temp.path().join("Workspace");
        let graph = temp.path().join("Graph");
        std::fs::create_dir(&root).map_err(io)?;
        std::fs::create_dir(&graph).map_err(io)?;
        let g = Graph::open(&graph)?;
        let init = Change::Init {
            name: "Alex Rivera".into(),
            sample: true,
        };
        g.apply(&init, &g.preview(&init)?.digest)?;
        let mut s = Self::open(&root, Some(&graph), read_only)?;
        s.sample = Some(temp);
        let vault = s.folder.child("Notes", true).map_err(io)?;
        let tasks = ["Pack for the meteor shower", "Send Jamie the photos"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| {
                Task::new(
                    Uuid::from_u128(0x9ac27267_4c8d_439d_a982_cf3927350780 + i as u128).to_string(),
                    title,
                )
            })
            .collect::<Vec<_>>();
        vault
            .replace(
                TASKS,
                None,
                sakina_planner::tasks_markdown(&tasks)
                    .map_err(|e| e.to_string())?
                    .as_bytes(),
            )
            .map_err(io)?;
        vault.create_note("Coast train","Coast train · Platform 4. Meet Jamie by the clock.\n\n- [x] Train tickets\n- [ ] Fill the thermos\n- [ ] Pack a blanket").map_err(io)?;
        let mut data = blank();
        data["finance"] = json!(sakina_finance::example());
        data["covered_day"] = json!("2026-11-23");
        let start = now() + 25 * 60000;
        data["events"] = json!([Event {
            id: "train".into(),
            title: "Coast train".into(),
            source: "Example calendar".into(),
            start,
            end: Some(start + 3600000),
            busy: true,
            all_day: false
        }]);
        data["sources"] = json!({"quotes":[{"text":"A good map starts with a walk.","attribution":"Workshop notebook"}],
            "news":[{"title":"How to find a dark sky near the coast","description":"Give your eyes time to adjust before looking for meteors.","url":"https://example.org/sky"}],
            "cards":[{"id":"route","title":"Choose a walking route","due":start,"all_day":false}],
            "assignments":[{"id":1,"course_id":1,"course":"Astronomy","title":"Bring the telescope","due":start+86400000,"all_day":false,"url":"https://example.org/"}]});
        s.folder
            .replace(FILE, None, data.to_string().as_bytes())
            .map_err(io)?;
        Ok(s)
    }
}
