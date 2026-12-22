use sakina_graph::{Graph, Note, Result, Suggestion};
use serde_json::{Value, json};

// A note can contain literal terminal escape sequences. Display its text
// without letting an escape change the terminal or hide a review prompt.
pub fn terminal(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' if chars.peek() == Some(&'\n') => (),
            '\t' | '\n' => out.push(ch),
            '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => out.extend(ch.escape_unicode()),
            _ if ch.is_control() => out.extend(ch.escape_unicode()),
            _ => out.push(ch),
        }
    }
    out
}

pub fn person<'a>(graph: &'a Graph, query: &str) -> Result<&'a Note> {
    let n = graph.lookup(query)?;
    if !n.person && !n.owner {
        return Err("Choose a person from sakina people.".into());
    }
    Ok(n)
}

pub fn summary(n: &Note) -> Value {
    json!({"id":n.id,"path":n.path,"name":n.name,"person":n.person,"owner":n.owner,
        "aliases":n.aliases,"tags":n.tags,"date":n.date})
}

pub fn label(n: &Note) -> String {
    format!("{}  ·  {}  ·  {}", n.name, n.path, n.id)
}

pub fn proposal(g: &Graph, s: &Suggestion) -> Result<Value> {
    let mut row = json!(s);
    row["subject"] = summary(g.lookup(&s.from)?);
    row["target"] = summary(g.lookup(&s.to)?);
    row["source"] = summary(g.lookup(&s.id)?);
    row["references"] = json!(
        g.evidence(&s.id)
            .into_iter()
            .map(summary)
            .collect::<Vec<_>>()
    );
    Ok(row)
}

#[cfg(test)]
mod tests {
    #[test]
    fn human_output_neutralizes_terminal_controls_and_preserves_newlines() {
        let text = super::terminal("ملاحظة\r\n\x1b[2J\u{202e}plain");
        assert!(text.starts_with("ملاحظة\n"));
        assert!(!text.contains(['\x1b', '\u{202e}']));
        assert!(text.ends_with("plain"));
    }
}
