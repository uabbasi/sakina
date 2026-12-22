//! Minimal in-memory provider exercising the same reader and editor as the app.
use sakina_graph::{Change, Files, Graph, MarkdownStore, Result};
use std::sync::{Arc, Mutex};

#[derive(Debug, Default)]
struct Memory {
    identity: u8,
    files: Mutex<Files>,
}
impl MarkdownStore for Memory {
    fn identity(&self) -> Vec<u8> {
        vec![self.identity]
    }
    fn load(&self) -> Result<Files> {
        Ok(self.files.lock().unwrap().clone())
    }
    fn commit(&self, base: &Files, next: &Files) -> Result<()> {
        let mut files = self.files.lock().unwrap();
        if &*files != base {
            return Err("Conflict".into());
        }
        *files = next.clone();
        Ok(())
    }
}

#[test]
fn different_stores_can_rebuild_the_same_notes_but_never_share_approval() {
    let a = Arc::new(Memory::default());
    let b = Arc::new(Memory {
        identity: 1,
        ..Default::default()
    });
    let graph = Graph::from_store(a.clone()).unwrap();
    let init = Change::Init {
        name: "".into(),
        sample: true,
    };
    let digest = graph.preview(&init).unwrap().digest;
    assert!(
        Graph::from_store(b.clone())
            .unwrap()
            .apply(&init, &digest)
            .is_err()
    );
    let fresh = graph.apply(&init, &digest).unwrap();
    assert_eq!(fresh.connections, Graph::example().connections);
    assert_eq!(Graph::from_store(a.clone()).unwrap().notes, fresh.notes);
    assert!(graph.apply(&init, &digest).is_err());
    assert!(b.load().unwrap().is_empty());
}
#[test]
fn incomplete_saves_must_never_report_success() {
    #[derive(Debug)]
    struct Partial;
    impl MarkdownStore for Partial {
        fn identity(&self) -> Vec<u8> {
            b"test".to_vec()
        }
        fn load(&self) -> Result<Files> {
            Ok(Files::new())
        }
        fn commit(&self, _: &Files, _: &Files) -> Result<()> {
            Ok(())
        }
    }
    let graph = Graph::from_store(Arc::new(Partial)).unwrap();
    let change = Change::Init {
        name: "Alex".into(),
        sample: false,
    };
    assert!(
        graph
            .apply(&change, &graph.preview(&change).unwrap().digest)
            .is_err()
    );
}

#[test]
fn no_path_traversal_from_provider() {
    let memory = Memory::default();
    memory
        .files
        .lock()
        .unwrap()
        .insert("../People/Sam.md".into(), "# Sam".into());
    assert!(Graph::from_store(Arc::new(memory)).is_err());
}

#[test]
fn mismatched_directory_case_is_detected_before_staging() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("people")).unwrap();
    let g = Graph::open(dir.path()).unwrap();
    let change = Change::AddPerson {
        name: "Jane".into(),
    };
    let preview = g.preview(&change).unwrap();
    let result = g.apply(&change, &preview.digest);
    assert!(result.is_err());
    assert!(!dir.path().join("Sakina Recovery/Plan.json").exists());
    assert!(!dir.path().join("People/Jane.md").exists());
}
