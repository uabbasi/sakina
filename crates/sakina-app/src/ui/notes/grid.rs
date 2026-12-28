//! One bounded, editable table. The actual note stays Markdown, including undo and recovery.
use super::*;
use pulldown_cmark::{Alignment, Event, Tag};
use std::ops::Range;

const LIMIT: usize = 400;
pub(super) struct Grid {
    range: Range<usize>,
    rows: Vec<Vec<TextEdit>>,
    align: Vec<Alignment>,
    selected: (usize, usize),
    previous: String,
    nl: &'static str,
}

fn fields(line: &str) -> Vec<TextEdit> {
    let line = line.trim();
    let line = line.strip_prefix('|').unwrap_or(line);
    let mut cells = vec![];
    let mut start = 0;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if ch == '|' && !escaped {
            cells.push(TextEdit::new(line[start..i].trim()));
            start = i + 1;
        }
        escaped = ch == '\\' && !escaped;
    }
    if start < line.len() {
        cells.push(TextEdit::new(line[start..].trim()));
    }
    cells
}

impl Grid {
    fn parse(text: &str, line: usize) -> Option<Self> {
        let start = text
            .split_inclusive('\n')
            .take(line)
            .map(str::len)
            .sum::<usize>();
        let (mut range, align) = markdown::parser(text)
            .into_offset_iter()
            .find_map(|(e, r)| match e {
                Event::Start(Tag::Table(a)) if r.start == start => Some((r, a)),
                _ => None,
            })?;
        let raw = text[range.clone()].trim_end_matches(['\r', '\n']);
        range.end = start + raw.len();
        if raw.len() > 65536
            || raw.contains("%%")
            || raw.contains("<!--")
            || raw.lines().count() * align.len() > LIMIT
        {
            return None;
        }
        let mut rows = vec![];
        for (i, line) in raw.lines().enumerate() {
            if i == 1 {
                continue;
            }
            let mut cells = fields(line);
            // A Markdown reader may ignore surplus cells. Don't throw their text away.
            if cells.len() > align.len() {
                return None;
            }
            cells.resize_with(align.len(), TextEdit::default);
            rows.push(cells);
        }
        let mut grid = Self {
            range,
            rows,
            align,
            selected: (0, 0),
            previous: String::new(),
            nl: if raw.contains("\r\n") { "\r\n" } else { "\n" },
        };
        grid.previous = grid.serialize();
        Some(grid)
    }
    fn serialize(&self) -> String {
        let mut out = String::new();
        for (i, row) in self.rows.iter().enumerate() {
            if i > 0 {
                out.push_str(self.nl);
            }
            out.push('|');
            for cell in row {
                out.push(' ');
                let mut escaped = false;
                for c in cell.text.chars() {
                    if c == '|' && !escaped {
                        out.push('\\');
                    }
                    out.push(if matches!(c, '\r' | '\n') { ' ' } else { c });
                    escaped = c == '\\' && !escaped;
                }
                out.push_str(" |");
            }
            if i == 0 {
                out.push_str(self.nl);
                out.push('|');
                for a in &self.align {
                    out.push_str(match a {
                        Alignment::Left => " :--- |",
                        Alignment::Right => " ---: |",
                        Alignment::Center => " :---: |",
                        Alignment::None => " --- |",
                    });
                }
            }
        }
        out
    }

    fn change(&mut self, id: &str) -> Outcome {
        let (y, x) = self.selected;
        let (h, w) = (self.rows.len(), self.align.len());
        if (id == "row" && (h + 1) * w > LIMIT) || (id == "column" && h * (w + 1) > LIMIT) {
            return Err("Use Markdown for larger tables.".into());
        }
        match id {
            "row" => {
                self.rows
                    .insert(y + 1, (0..w).map(|_| TextEdit::default()).collect());
                self.selected.0 += 1;
            }
            "column" => {
                for row in &mut self.rows {
                    row.insert(x + 1, TextEdit::default());
                }
                self.align.insert(x + 1, Alignment::None);
                self.selected.1 += 1;
            }
            "remove-row" if y > 0 => {
                self.rows.remove(y);
                self.selected.0 -= 1;
            }
            "remove-column" if w > 1 => {
                for row in &mut self.rows {
                    row.remove(x);
                }
                self.align.remove(x);
                self.selected.1 = x.min(w - 2);
            }
            "up" | "down" => {
                let to = if id == "up" {
                    y.saturating_sub(1)
                } else {
                    y + 1
                };
                if y > 0 && to > 0 && to < h {
                    self.rows.swap(y, to);
                    self.selected.0 = to;
                }
            }
            "left" | "right" => {
                let to = if id == "left" {
                    x.saturating_sub(1)
                } else {
                    x + 1
                };
                if to < w {
                    for row in &mut self.rows {
                        row.swap(x, to);
                    }
                    self.align.swap(x, to);
                    self.selected.1 = to;
                }
            }
            "align" => {
                self.align[x] = match self.align[x] {
                    Alignment::None | Alignment::Left => Alignment::Center,
                    Alignment::Center => Alignment::Right,
                    Alignment::Right => Alignment::Left,
                }
            }
            "asc" => self.rows[1..].sort_by_cached_key(|r| r[x].text.to_lowercase()),
            "desc" => {
                self.rows[1..].sort_by_cached_key(|r| std::cmp::Reverse(r[x].text.to_lowercase()))
            }
            _ => return Err("Keep the header and at least one column.".into()),
        }
        Ok(())
    }

    pub(super) fn view(&self, t: Theme, width: f32, height: f32) -> El {
        let (y, x) = self.selected;
        let mut tools = row().w_full().gap(5.).flex_wrap();
        for (id, name) in [
            ("row", "+ Row"),
            ("column", "+ Column"),
            (
                "align",
                match self.align[x] {
                    Alignment::Center => "Align center",
                    Alignment::Right => "Align right",
                    _ => "Align left",
                },
            ),
            ("asc", "Sort A–Z"),
            ("desc", "Sort Z–A"),
            ("up", "Row ↑"),
            ("down", "Row ↓"),
            ("left", "Column ←"),
            ("right", "Column →"),
            ("remove-row", "Delete row"),
            ("remove-column", "Delete column"),
        ] {
            tools = tools.child(
                t.action(format!("grid-{id}"), name, move |s, tx| {
                    tx.blur();
                    let grid = s.notebook.grid.as_mut().ok_or("Table closed.")?;
                    grid.change(id)?;
                    let (y, x) = grid.selected;
                    tx.scroll_into_view(format!("cell-{y}-{x}"));
                    Ok(())
                })
                .min_h(44.),
            );
        }
        let w = ((width - 80.) / self.align.len() as f32).clamp(128., 340.);
        let mut rows = col().w(w * self.align.len() as f32);
        for (i, row_data) in self.rows.iter().enumerate() {
            let mut line = row();
            for (j, cell) in row_data.iter().enumerate() {
                line = line.child(
                    text_input(cell, TextStyle::new(15., if i == 0 { 640. } else { 440. }))
                        .single_line()
                        .key(format!("cell-{i}-{j}"))
                        .label(format!("Row {}, column {}", i + 1, j + 1))
                        .w(w)
                        .h(48.)
                        .py(13.)
                        .px(9.)
                        .color(t.ink)
                        .fill(if i == 0 { t.tint } else { t.card })
                        .border(
                            1.,
                            if (i, j) == self.selected {
                                t.accent
                            } else {
                                t.line
                            },
                        )
                        .on_edit_opt(move |s: &mut State| {
                            s.notebook.grid.as_mut()?.rows.get_mut(i)?.get_mut(j)
                        })
                        .on_focus_change(move |s: &mut State, focused, _| {
                            if focused
                                && let Some(g) = s.notebook.grid.as_mut()
                                && i < g.rows.len()
                                && j < g.align.len()
                            {
                                g.selected = (i, j);
                            }
                        }),
                );
            }
            rows = rows.child(line);
        }
        col()
            .gap(10.)
            .w_full()
            .child(
                row()
                    .center_y()
                    .w_full()
                    .child(
                        labelled(
                            format!("Row {}  ·  Column {}", y + 1, x + 1),
                            16.,
                            600.,
                            t.ink,
                        )
                        .grow(1.),
                    )
                    .child(
                        t.action("grid-done", "Done", |s, tx| {
                            tx.blur();
                            sync(s);
                            s.notebook.grid = None;
                            Ok(())
                        })
                        .min_h(44.),
                    ),
            )
            .child(tools)
            .child(
                col()
                    .max_h((height - 248.).max(110.))
                    .w_full()
                    .scroll(ScrollSpec::default())
                    .child(
                        row()
                            .w_full()
                            .scroll_x()
                            .pb(12.)
                            .child(rows)
                            .scroll_bar_styled(t.scrollbar().horizontal()),
                    )
                    .scroll_bar_styled(t.scrollbar()),
            )
    }
}

pub(in crate::ui) fn open(s: &mut State, line: usize) -> Outcome {
    if s.page != Page::Notes {
        return Err("Open this table in Notes.".into());
    }
    let text = if s.notebook.editing() {
        &s.body.text
    } else {
        &s.visible_notes()
            .nth(s.selected.ok_or("Select a note.")?)
            .ok_or("Read-only note.")?
            .body
    };
    let grid = Grid::parse(text, line).ok_or("Use Markdown to edit this large or nested table.")?;
    if !s.notebook.editing() {
        edit(s)?;
    }
    s.notebook.grid = Some(grid);
    Ok(())
}

pub(super) fn sync(s: &mut State) {
    let Some(g) = s.notebook.grid.as_mut() else {
        return;
    };
    let next = g.serialize();
    if g.previous != next {
        s.body.undo_group(|body| {
            body.set_selection(g.range.start, g.range.end);
            body.insert(&next);
        });
        g.range.end = g.range.start + next.len();
        g.previous = next;
    }
}

#[test]
fn grid_keeps_markdown_escapes_alignment_and_line_endings() {
    let text =
        "Title\r\n\r\nName | Note\r\n:-- | --:\r\nB | [[Wiki\\|Label]]\r\nA | **Yes**\r\n\r\nEnd";
    let mut grid = Grid::parse(text, 2).unwrap();
    assert_eq!(&text[grid.range.end..], "\r\n\r\nEnd");
    grid.change("asc").unwrap();
    grid.change("column").unwrap();
    grid.rows[1][1] = TextEdit::new("A|B");
    assert!(
        grid.serialize()
            .contains("| A | A\\|B | **Yes** |\r\n| B |  | [[Wiki\\|Label]] |")
    );
    grid.change("remove-column").unwrap();
    assert!(grid.serialize().contains("| :--- | ---: |"));
    assert!(Grid::parse("x|y\n--|--\na|b|hidden", 0).is_none());
}
