//! Optional, deliberately small keyboard maps. Normal Rune editing (IME,
//! clipboard, selection, undo history) stays in charge of text entry.
use super::*;
use rune::{Key, KeyEvent};

#[derive(Default, Clone, Copy, Eq, PartialEq)]
enum Mode {
    #[default]
    Plain,
    Normal,
    Insert,
    Emacs,
}

#[derive(Default)]
pub(super) struct Keys {
    mode: Mode,
    pending: Option<char>,
    register: String,
}

fn vertical(e: &mut TextEdit, down: bool) {
    let here = format::line(&e.text, e.focus);
    let target = if down {
        if here.end == e.text.len() {
            return;
        }
        here.end + 1
    } else {
        if here.start == 0 {
            return;
        }
        here.start - 1
    };
    let next = format::line(&e.text, target);
    let column = e.text[here.start..e.focus].chars().count();
    let offset = e.text[next.clone()]
        .char_indices()
        .nth(column)
        .map_or(next.len(), |(i, _)| i);
    e.set_caret(next.start + offset);
}

fn word(e: &mut TextEdit, right: bool) {
    let mut at = e.focus;
    if right {
        let rest = &e.text[at..];
        at += rest.find(char::is_whitespace).unwrap_or(rest.len());
        at = e.text.len() - e.text[at..].trim_start().len();
    } else {
        at = e.text[..at]
            .trim_end()
            .rfind(char::is_whitespace)
            .map_or(0, |i| i + e.text[i..].chars().next().unwrap().len_utf8());
    }
    e.set_caret(at);
}

impl Keys {
    pub(super) fn name(&self) -> &'static str {
        match self.mode {
            Mode::Plain => "",
            Mode::Normal => "vi · normal    ",
            Mode::Insert => "vi · insert    ",
            Mode::Emacs => "Emacs    ",
        }
    }

    fn emacs(&mut self, e: &mut TextEdit, c: char) -> bool {
        let line = format::line(&e.text, e.focus);
        match c {
            'a' => e.set_caret(line.start),
            'e' => e.set_caret(line.end),
            'n' | 'p' => vertical(e, c == 'n'),
            'b' | 'f' => {
                e.key(
                    &KeyEvent::from(if c == 'b' { Key::Left } else { Key::Right }),
                    None,
                );
            }
            'd' | 'h' => {
                e.key(
                    &KeyEvent::from(if c == 'd' {
                        Key::Delete
                    } else {
                        Key::Backspace
                    }),
                    None,
                );
            }
            'k' => {
                let end = if e.focus < line.end {
                    line.end
                } else {
                    (line.end + 1).min(e.text.len())
                };
                if end > e.focus {
                    self.register = e.text[e.focus..end].into();
                    format::replace(e, e.focus..end, "");
                }
            }
            'y' => e.insert(&self.register),
            'g' => e.set_caret(e.focus),
            '/' | '_' => e.undo(),
            _ => return false,
        }
        true
    }

    fn vi(&mut self, e: &mut TextEdit, c: char) {
        let line = format::line(&e.text, e.focus);
        match (self.pending.take(), c) {
            (Some('g'), 'g') => e.set_caret(0),
            (Some(first), 'd' | 'y') if c == first => {
                let end = (line.end + 1).min(e.text.len());
                self.register = e.text[line.start..line.end].to_owned();
                if c == 'd' {
                    let start = if line.end == e.text.len() {
                        line.start.saturating_sub(1)
                    } else {
                        line.start
                    };
                    format::replace(e, start..end, "");
                    e.set_caret(line.start.min(e.text.len()));
                }
            }
            (_, 'd' | 'y' | 'g') => self.pending = Some(c),
            (_, 'p') if !self.register.is_empty() => {
                e.set_caret(line.end);
                e.insert(&format!("\n{}", self.register));
                e.set_caret(line.end + 1);
            }
            (_, 'u') => e.undo(),
            (_, '0') => e.set_caret(line.start),
            (_, '$') => e.set_caret(line.end),
            (_, 'G') => e.set_caret(e.text.len()),
            (_, 'j' | 'k') => vertical(e, c == 'j'),
            (_, 'b' | 'w') => word(e, c == 'w'),
            (_, 'h') if e.focus > line.start => {
                e.key(&KeyEvent::from(Key::Left), None);
            }
            (_, 'x' | 'l') if e.focus < line.end => {
                e.key(
                    &KeyEvent::from(if c == 'x' { Key::Delete } else { Key::Right }),
                    None,
                );
            }
            (_, 'i' | 'a' | 'I' | 'A' | 'o' | 'O') => {
                match c {
                    'a' if e.focus < line.end => {
                        e.key(&KeyEvent::from(Key::Right), None);
                    }
                    'A' => e.set_caret(line.end),
                    'I' => e.set_caret(line.start),
                    'o' => {
                        e.set_caret(line.end);
                        e.insert("\n");
                    }
                    'O' => {
                        e.set_caret(line.start);
                        e.insert("\n");
                        e.set_caret(line.start);
                    }
                    _ => {}
                }
                self.mode = Mode::Insert;
            }
            _ => {}
        }
    }

    pub(super) fn handle(&mut self, e: &mut TextEdit, event: &KeyEvent) -> bool {
        let m = event.mods;
        if m.shift && !m.alt && (event.is_command('j') || event.is_command('e')) {
            let next = if event.is_command('j') {
                Mode::Normal
            } else {
                Mode::Emacs
            };
            self.mode = if self.mode == next || next == Mode::Normal && self.mode == Mode::Insert {
                Mode::Plain
            } else {
                next
            };
            self.pending = None;
            self.register.clear();
            return true;
        }
        if self.mode == Mode::Emacs && m.ctrl && !m.alt && !m.logo {
            let c = match &event.key {
                Key::Command(c) => *c,
                Key::Text(s) if s.len() == 1 => s.as_bytes()[0] as char,
                _ => return false,
            };
            return self.emacs(e, c);
        }
        if self.mode == Mode::Insert && event.key == Key::Escape {
            self.mode = Mode::Normal;
            return true;
        }
        if self.mode != Mode::Normal {
            return false;
        }
        if m.ctrl && (event.is_command('r') || event.key == Key::Text("r".into())) {
            e.redo();
            return true;
        }
        if m.ctrl || m.cmd || m.alt {
            return false;
        }
        if let Key::Text(s) = &event.key {
            if s.len() == 1 {
                self.vi(e, s.as_bytes()[0] as char);
            }
            return true;
        }
        self.pending = None;
        match event.key {
            Key::Enter => vertical(e, true),
            Key::Escape => e.set_caret(e.focus),
            Key::Backspace => self.vi(e, 'h'),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vi_commands_are_utf8_safe_and_local_to_one_editor() {
        let mut e = TextEdit::new("¿Qué\nsí\nnext");
        e.set_caret(0);
        let mut keys = Keys::default();
        for c in "ljjdd".chars() {
            keys.vi(&mut e, c);
        }
        assert_eq!(e.text, "¿Qué\nsí");
        keys.vi(&mut e, 'p');
        assert_eq!(e.text, "¿Qué\nsí\nnext");
        for c in "ggwbo".chars() {
            keys.vi(&mut e, c);
        }
        assert!(keys.mode == Mode::Insert);
        assert_eq!(e.text, "¿Qué\n\nsí\nnext");
        assert!(Keys::default().name().is_empty());
    }
}
