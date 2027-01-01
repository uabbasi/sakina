// Two reasons to revisit another note, computed once per catalog revision.
use super::*;

pub(super) struct Passage {
    i: usize,
    reason: String,
    excerpt: String,
    offset: Option<usize>,
}

pub(in crate::ui) fn reference_offset(s: &State, from: usize, to: usize) -> Option<usize> {
    let note = s.visible_notes().nth(from)?;
    let idx = index(s);
    markdown::note_link_positions(&note.body, &note.path)
        .find(|(target, _)| idx.resolve(target).ok() == Some(to))
        .map(|(_, at)| note.body[..at].rfind('\n').map_or(0, |p| p + 1))
}

fn passages(s: &State, selected: usize) -> Vec<Passage> {
    let idx = index(s);
    let tags = &idx.rows[selected].tags;
    let incoming = idx.backlinks(s, selected);
    let mut candidates = vec![];
    for (i, n) in s.visible_notes().enumerate() {
        if i == selected || !is_note(s, i) {
            continue;
        }
        let direct = incoming.binary_search(&i).is_ok();
        let shared = tags
            .iter()
            .filter(|tag| idx.rows[i].tags.binary_search(tag).is_ok())
            .count();
        if direct || shared >= 2 {
            candidates.push((direct, shared, n.modified, i));
        }
    }
    candidates.sort_unstable_by(|a, b| b.cmp(a));
    candidates
        .into_iter()
        .take(2)
        .map(|(direct, _, _, i)| {
            let note = s.visible_notes().nth(i).unwrap();
            let offset = direct.then(|| reference_offset(s, i, selected)).flatten();
            let reason = if direct {
                "Links to this note".to_owned()
            } else {
                let shared = tags
                    .iter()
                    .filter(|tag| idx.rows[i].tags.binary_search(tag).is_ok())
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>();
                format!("Also tagged {}", shared.join(" and "))
            };
            let excerpt =
                markdown::note_preview(&note.body[offset.unwrap_or(0)..], title(&note.path));
            Passage {
                i,
                reason,
                excerpt,
                offset,
            }
        })
        .collect()
}

pub(super) fn show(mut page: El, s: &State, t: Theme, selected: usize) -> El {
    let idx = index(s);
    let items = idx.connections[selected].get_or_init(|| passages(s, selected));
    for item in items {
        let Passage { i, offset, .. } = *item;
        let path = &s.visible_notes().nth(i).unwrap().path;
        if s.library.saved.revisits.iter().any(|r| {
            r.path.eq_ignore_ascii_case(&idx.rows[selected].path) && r.reply.as_ref() == Some(path)
        }) {
            continue;
        }
        let name = daily_name(s, path).unwrap_or_else(|| title(path).to_owned());
        page = page.child(
            t.card()
                .gap(4.)
                .child(t.small(&item.reason))
                .child(
                    desk::link(t, format!("backlink-{i}"), &name, "", move |s, _| {
                        jump(s, i)?;
                        s.notebook.anchor = offset.filter(|&pos| pos > 0);
                        Ok(())
                    })
                    .px(0.),
                )
                .child(t.body(&item.excerpt).wrap_anywhere()),
        );
    }
    if idx.backlinks(s, selected).len() > 2 {
        page = page.child(t.action("all-links", "All links to this note", |s, tx| {
            network::open(s, tx);
            Ok(())
        }));
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_passages_before_shared_topics_and_no_single_tag_guesses() {
        let root = tempfile::tempdir().unwrap();
        let mut s = State::open(root.path()).unwrap();
        s.write_note("Garden", "Herbs #spring #garden").unwrap();
        s.write_note("Once", "One #spring").unwrap();
        let i = local(&s, "Garden.md").unwrap();
        assert!(passages(&s, i).is_empty());
        s.write_note("Recipe", "Tea #spring #garden").unwrap();
        s.write_note("Plans", "%% [[Garden]] %%\nTry planting [[Garden]] herbs.")
            .unwrap();
        let items = passages(&s, local(&s, "Garden.md").unwrap());
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].i, local(&s, "Plans.md").unwrap());
        assert!(s.notes[items[0].i].body[items[0].offset.unwrap()..].starts_with("Try planting"));
        assert!(items[1].reason.contains("#spring"));
    }
}
