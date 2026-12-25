import { box, title, heading, small, p, card, actions, button, submit, form, input,
  field, select, tabs, item, listing } from "./ui.js";

const canLink = n => n?.id && !/^(history|review|conflicts)\//i.test(n.path);
const isPerson = n => n.person || n.owner;
const humanName = n => n.name || n.location;
const byName = (a, b) => Number(b.owner) - Number(a.owner) || a.name.localeCompare(b.name);

function navigate(ctx, changes) {
  Object.assign(ctx.state, changes);
  ctx.redraw();
}

function openNote(ctx, note) {
  if (!note?.id) return ctx.error(new Error("Resolve duplicate names or identifiers before opening this note."));
  navigate(ctx, { id: note.id, section: isPerson(note) ? "people" : "notes", tab: "connections", filter: "" });
  if (matchMedia("(max-width:759px)").matches) {
    document.querySelector(".profile")?.scrollIntoView({ block: "start" });
  }
}

function chooseNote(ctx, notes, choose, linking = false) {
  const { state } = ctx;
  const what = linking ? "Choose a note" : state.section === "people" ? "People" : "All notes";
  const label = heading(what);
  const results = box("compact");
  const search = input("find", "Find by name or file", { type: "search", value: state.filter || "" });
  const names = notes.map(n => [n.name, n.path, ...n.aliases].map(v => v.toLocaleLowerCase()));
  function update() {
    const query = search.value.trim().toLocaleLowerCase();
    state.filter = search.value;
    const matching = query ? notes.filter((_, i) => names[i].some(v => v.includes(query))) : notes;
    label.textContent = what + "  ·  " + matching.length;
    results.replaceChildren(listing(matching, note => item(humanName(note),
      (note.owner ? "Me  ·  " : "") + note.location, () => choose(note), note.id === state.id),
    "No matching notes.", "picker"));
  }
  search.addEventListener("input", update);
  update();
  return card(label, search, results);
}

function excerpt(note) {
  const lines = note.body.trim().split(/\r?\n/);
  if (lines[0] === "# " + note.name) lines.shift();
  const first = lines.join("\n").trim().split(/\n\s*\n/)[0].replaceAll("\n", " ");
  if (!first || first.startsWith("#")) return null;
  return p(first.length > 300 ? first.slice(0, 300) + "…" : first);
}

function details(ctx, info) {
  const { state } = ctx;
  const { note, related, timeline } = info;
  const tab = state.tab || "connections";
  const nav = tabs("Note views", [["connections","Connections"],["mentions","Mentions"],
    ["timeline","Timeline"],["body","Full note"]], tab, next => navigate(ctx, {tab: next}));
  let body;
  if (tab === "body") body = p(note.body, "prose");
  else if (tab === "timeline") {
    body = [small("Dated notes. A mention alone doesn’t confirm attendance."),
      listing(timeline, n => item(n.date + "  ·  " + humanName(n), n.location, () => openNote(ctx, n)),
        "No dated notes to show.", "compact")];
  } else if (tab === "mentions") {
    const mentions = ctx.data.mentions.filter(m => m.from === note.id || m.to === note.id);
    body = [small("A mention is a link in the text. It doesn’t establish a relationship."),
      listing(mentions, m => {
        const incoming = m.to === note.id;
        const source = state.notes.get(m.from);
        const other = state.notes.get(incoming ? m.from : m.to);
        return item((incoming ? "Mentioned in" : "Mentions") + "  ·  " + humanName(other),
          source.location + "  ·  Line " + m.line, () => openNote(ctx, other));
      }, "No mentions to show.", "compact")];
  } else {
    body = [listing(related, link => {
      const target = state.notes.get(link.to);
      return item(link.relation + "  ·  " + humanName(target), link.source_label + (link.line ? "  ·  Line " + link.line : ""), () => openNote(ctx, target));
    }, "No connections in this note yet.", "compact"),
    canLink(note) && ctx.editable && button("Add connection", () => navigate(ctx, {edit: "link", filter: ""}))];
  }
  return [heading(humanName(note)), small(note.location),
    note.aliases.length > 0 && small("Also known as " + note.aliases.join(", ")),
    tab !== "body" && excerpt(note), nav, body];
}

function notebook(ctx) {
  const { state, data } = ctx;
  if (!data.notes.length) {
    return card(heading("Start with yourself"), small("Create Me.md or write your first Markdown note in this folder and refresh."),
      ctx.editable && button("Create my note", () => navigate(ctx, {edit:"init"})));
  }
  const visible = state.section === "people" ? data.notes.filter(isPerson) : [...data.notes];
  visible.sort(byName);
  const list = chooseNote(ctx, visible, n => openNote(ctx, n));
  const note = state.notes.get(state.id);
  const profile = card(small(note ? "Opening note…" : "Choose a note."));
  profile.classList.add("profile");
  function show(info) {
    profile.replaceChildren(...details(ctx, info).flat(Infinity).filter(Boolean));
  }
  if (note && state.info?.note.id === note.id) show(state.info);
  else if (note) {
    ctx.read("knowledge.show", {id: note.id}).then(info => {
      if (!info || !profile.isConnected) return;
      state.info = info;
      show(info);
    }).catch(error => {
      if (profile.isConnected) profile.replaceChildren(p(error.message, "warning"));
    });
  }
  return box("notebook", list, profile);
}

async function preview(ctx, change) {
  const { state } = ctx;
  if (state.pending || !ctx.editable) return;
  state.pending = true;
  ctx.dirty = true;
  try {
    const result = await ctx.read("knowledge.preview", {change});
    if (!result || !state.pending) return;
    navigate(ctx, {draft: {change, ...result}});
    window.scrollTo(0,0);
  } catch (error) { ctx.error(error); }
  finally { state.pending = false; }
}

function confirm(ctx) {
  const {change, summary, digest} = ctx.state.draft;
  const later = change.Review?.choice === "Later";
  return card(heading("Review changes"), p(summary, "prose"),
    actions(button("Save changes", () => {
      const original = ctx.state.notes.get(ctx.state.id)?.path;
      ctx.write("knowledge.apply", {change, digest}, later ? "Still in Review." : "Saved to this folder.", data => {
        const path = change.AddPerson ? "People/" + change.AddPerson.name + ".md" : original;
        const note = data.notes.find(n => n.path === path);
        ctx.state = { id: note?.id, section: change.Review ? "review" : note && !isPerson(note) ? "notes" : "people" };
      });
    }), button("Cancel", () => {
      ctx.dirty = Boolean(ctx.state.edit);
      navigate(ctx, {draft: null});
    })));
}

function editor(ctx) {
  const { state, data } = ctx;
  const cancel = button("Cancel", () => {
    ctx.dirty = false;
    navigate(ctx, {edit: null, filter: "", pending: false, name: "", relation: ""});
  });
  if (state.edit === "init" || state.edit === "add") {
    const init = state.edit === "init";
    return card(heading(init ? "Create my note" : "Add a person"),
      small(init ? "Your name will be the heading in Me.md." : "Sakina will create one Markdown note in People."),
      form(values => {
        const name = values.get("name").trim();
        state.name = name;
        preview(ctx, init ? {Init:{name, sample:false}} : {AddPerson:{name}});
      }, input("name", init ? "Your name" : "Person’s name", {required:true, value:state.name}),
      actions(submit("Preview"), cancel)));
  }
  const relation = select("relation", [["","Choose a connection"], ...data.relations], state.relation || "", "Connection");
  relation.addEventListener("change", () => { state.relation = relation.value; });
  if (state.edit === "correct") {
    const question = data.suggestions.find(q => q.id === state.question);
    return card(heading("Correct this connection"), p(question.question),
      form(values => preview(ctx, {Review:{id:question.id, choice:{Edit:values.get("relation")}}}),
        field("Connection", relation), actions(submit("Preview"), cancel)));
  }
  const from = state.notes.get(state.id);
  const possible = data.notes.filter(n => canLink(n) && n.id !== from.id).sort(byName);
  return box("stack", card(heading("Add a connection from " + humanName(from)),
    small("Choose a connection and then a destination to see the proposed line."),
    field("Connection", relation), actions(cancel)),
    chooseNote(ctx, possible, n => {
      if (relation.reportValidity()) preview(ctx, {Link:{from:from.id, relation:relation.value, to:n.id}});
    }, true));
}

function review(ctx) {
  const {state, data} = ctx;
  const q = data.suggestions.find(q => q.id === state.question) || data.suggestions[0];
  if (!q) return card(heading("Suggestions"), p("Nothing waiting for review."));
  const from = state.notes.get(q.from);
  const to = state.notes.get(q.to);
  const decide = choice => preview(ctx, {Review:{id:q.id, choice}});
  const evidence = [...new Set(q.evidence_ids || [q.from, q.to])].map(id => state.notes.get(id)).filter(Boolean);
  return card(small("Suggestions stay out of connections until you confirm them."), heading(q.question),
    p(from.name + "  ·  " + q.relation + "  ·  " + to.name), small(from.location + "  →  " + to.location),
    small("Why this came up"), p(q.evidence, "prose"),
    ctx.editable && actions(button("Yes", () => decide("Yes")),
      button("Edit", () => navigate(ctx, {edit:"correct", question:q.id, relation:""})),
      button("No", () => decide("No")), button("Later", () => decide("Later"))),
    small("Notes cited in this suggestion"),
    evidence.map(n => item(humanName(n), n.location, () => openNote(ctx,n))),
    data.suggestions.filter(other => q !== other).map(other => item(other.question, "Open suggestion",
      () => navigate(ctx, {question:other.id}))));
}

export function knowledge(ctx) {
  const { state, config, data } = ctx;
  const name = title("Personal Knowledge Graph");
  if (!config.graph) return box("stack", name, card(heading("No graph folder connected"),
    p("Start the Sakina server with a separate graph folder using --vault, or try --example for a fictional family."),
    small("Your Notes folder stays separate. Anyone with access to a synced folder may see its notes and decisions.")));
  const header = box("bar", box("grow compact graph-title", name,
    small(config.example ? "Fictional example  ·  Changes stay in this example" : "Markdown notes  ·  Separate from Notes and Ask Sakina")),
    actions(!state.draft && !state.edit && button("Refresh", ctx.refresh),
      button("Close", () => { ctx.state = {closed:true}; ctx.dirty = false; ctx.redraw(); })));
  if (state.closed) return box("stack", name, card(heading("Graph closed"), button("Open graph", ctx.refresh)));
  if (!state.notes) {
    state.notes = new Map(data.notes.filter(n => n.id).map(n => [n.id, n]));
    const initial = state.notes.get(state.id) || data.notes.find(n => n.owner) || data.notes.find(isPerson) || state.notes.values().next().value;
    state.id = initial?.id;
    state.section ??= !initial || isPerson(initial) ? "people" : "notes";
  }
  if (state.draft) return box("stack", header, confirm(ctx));
  if (state.edit) return box("stack", header, editor(ctx));
  const nav = actions(button("People", () => {
    const note = state.notes.get(state.id);
    const first = data.notes.find(n => n.owner) || data.notes.find(isPerson);
    navigate(ctx, {section:"people", id: note && isPerson(note) ? note.id : first?.id, filter:""});
  }), button("All notes", () => navigate(ctx, {section:"notes", filter:""})),
  button("Review  ·  " + data.suggestions.length, () => navigate(ctx, {section:"review"})),
  data.issues.length > 0 && button("Check  ·  " + data.issues.length, () => navigate(ctx, {section:"issues"})),
  ctx.editable && button("Add person", () => navigate(ctx, {edit:"add"})));
  nav.classList.add("graph-nav");
  if (state.section === "issues") return box("stack", header, nav,
    card(heading("Check these notes"), small("Edit the files in your Markdown editor, then refresh."),
      listing(data.issues, issue => box("compact", p(issue.message), small(issue.path + "  ·  Line " + issue.line)), "No issues.")));
  return box("stack", header, nav, state.section === "review" ? review(ctx) : notebook(ctx));
}
