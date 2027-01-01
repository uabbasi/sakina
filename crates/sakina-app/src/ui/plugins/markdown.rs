use super::*;

use sakina_planner::Note;
use uuid::Uuid;

impl State {
    pub(crate) fn markdown_binding(&self) -> Option<(String, String)> {
        let m = markdown(self)?;
        let Integration::Markdown { inbox } = m.integration.as_ref()?;
        Some((m.id.clone(), inbox.clone()))
    }
    pub(crate) fn vault_plugin_enabled(&self) -> bool {
        self.data.vault_plugin.is_some() && self.data.vault_plugin == self.markdown_binding()
    }
    pub(crate) fn inbox_dir(&self) -> &str {
        self.data
            .vault_plugin
            .as_ref()
            .map_or("", |(_, dir)| dir.as_str())
    }
    pub(crate) fn plugin_current(&self) -> bool {
        self.modules.as_ref().is_some_and(|current| {
            sakina_modules::Registry::load(self.storage.clone())
                .is_ok_and(|disk| disk.same_revision(current))
        })
    }
    pub(crate) fn inbox_route(&self) -> Option<Uuid> {
        self.data
            .vault_inbox
            .filter(|_| self.vault_plugin_enabled() && self.vault_ready())
    }

    pub(crate) fn save_inbox(&mut self, id: Uuid, text: String, modified: i64) -> Outcome<String> {
        if self.data.vault.is_none() || self.inbox_route().is_none() {
            return Err("Connect your vault Inbox first.".into());
        }
        let path = self
            .current_notes_folder()?
            .save_inbox(self.inbox_dir(), id, &text)
            .map_err(message)?;
        // Publish to search immediately, without rereading a large vault or changing selection.
        if !self.notes.iter().any(|n| n.path == path) {
            self.change_notes(|notes| {
                notes.push(Note {
                    path: path.clone(),
                    body: text,
                    modified,
                })
            });
        }
        Ok(path)
    }
}

#[cfg(not(target_os = "android"))]
pub(super) fn settings(s: &State, t: Theme, m: &Manifest) -> El {
    let card = t.card().child(t.heading(&m.title));
    let Some(Integration::Markdown { inbox }) = &m.integration else {
        return card;
    };
    if has_draft(s) {
        return card.child(t.small("Finish your draft to change notebooks."));
    }
    if s.inbox_route().is_some() {
        return card.child(t.small(format!("Quick notes and untitled notes go to {inbox}/ as separate Markdown files. Your folder’s sharing and sync apply.")))
            .child(t.button("disable-inbox","Keep folder without quick capture", |s|s.switch_folder(s.data.vault.clone())));
    }
    if s.data.vault_inbox.is_some() {
        return card
            .child(t.small(
                "Select your folder again to restore access. Quick notes stay on this device.",
            ))
            .child(choose_notebook(
                t,
                "connect-vault",
                "Choose folder again",
                true,
            ));
    }
    card.child(t.small(format!("Use an entire Markdown folder as your notebook. Each quick note or untitled note goes to {inbox}/ and may sync with anyone who shares the folder. Existing captures stay on this device.")))
        .child(choose_notebook(t,"connect-vault","Connect vault",true))
}

#[cfg(not(target_os = "android"))]
pub(super) fn changed(s: &mut State, active: bool) {
    if !active {
        s.onboarding.selection = None;
    }
    if s.data.vault_inbox.is_some() && !s.demo {
        s.resume_or_pause_vault(active);
    }
}
