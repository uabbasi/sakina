import { el, box, title, small, p, button, actions, time, day, when } from "./ui.js";

// A single decision and, when relevant, one source. Swipes only navigate.
// No new content is fetched for the guide; Today owns permissions and planning.
export function guide(ctx, open, choose, openNote) {
  const { plan, now, zone, prep, prep_hidden } = ctx.data;
  const { step, next } = plan;
  const state = ctx.state;
  const clock = ms => time(ms, zone);
  const range = block => clock(block.start) + " – " + clock(block.end);
  const saved = plan.accepted.filter(s => s.end > now).sort((a,b) => a.start - b.start)[0];
  const hit = next && !prep_hidden && prep?.[0];
  const deck = el("section", { class:"guide", "aria-label":"Guide", tabindex:0 });
  const cards = [];
  const today = text => el("a", { href:"#today" }, text);
  function move(index) {
    const card = cards[index];
    if (!card) return;
    deck.scrollTo({top:card.offsetTop});
    card.focus({preventScroll:true});
  }
  function story(scene, headline, description, controls, why, footer) {
    const card = el("article", {class:"guide-card " + scene, tabindex:-1},
      box("bar guide-bar", el("strong", {}, "Sakina", small(ctx.config.example ? "Sample guide" : "Guide")),
        today("End guide")),
      box("guide-copy", title(headline), description && p(description),
        controls, why && el("details", {}, el("summary", {}, "Why this?"), p(why))),
      box("bar guide-foot", footer));
    cards.push(card);
    deck.append(card);
  }
  const primary = (label, run) => button(label, run, {class:"guide-primary"});
  const date = when(now, zone, { weekday:"short", month:"short", day:"numeric" });
  const more = hit && [small("1 of 2"), button("Swipe up for prep ↑", () => move(1))];
  function focusTask(task, idea) {
    state.short = {task, idea, source:hit?.title};
    ctx.redraw();
  }
  async function startSmall(event) {
    const control = event.currentTarget;
    const query = step.task.title.match(/^\p{L}{4,}\b/u)?.[0];
    let idea;
    // Offer an example only from this event's prep note. The local search
    // must return a single, unchecked line starting with the same word.
    if (hit && query && ctx.config.plugins.some(plugin => plugin.id === "ask" && plugin.enabled)) {
      control.disabled = true;
      control.textContent = "Checking notes…";
      try {
        const rows = await ctx.read("ask", {query});
        if (!rows || !control.isConnected) return;
        const text = rows.find(row => row.path === hit.path)?.text;
        const item = text?.match(/^[-*+] \[ \] (.{1,120})$/u)?.[1];
        if (item?.toLowerCase().startsWith(query.toLowerCase() + " ")) idea = item;
      } catch (error) {
        ctx.error(error);
        return;
      } finally {
        control.disabled = false;
        control.textContent = "Only 5 min";
      }
    }
    focusTask(step.task, idea);
  }
  if (state.short) {
    const {idea, source, task} = state.short;
    story("quiet-sky", idea || task.title, idea
      ? "One open item from “" + source + "”. Start here and leave the rest for later."
      : "Give it five minutes away from the screen. You can stop there.",
      actions(button(step ? "Back to suggestion" : "Choose another task", () => { delete state.short; ctx.redraw(); })),
      null, small("No time reserved. The task stays on your list."));
  } else if (saved) {
    story("quiet-sky", saved.task.title, range(saved) + " · On your plan",
      ctx.editable && actions(button("Remove time block", () => choose("remove", saved))),
      null, small("That’s it for now."));
  } else {
    if (step) {
      const boundary = step.boundary;
      const lead = boundary ? boundary.title + " at " + clock(boundary.start) + "\n" : "";
      story("planning", step.task.title, lead + "Open time · " + range(step),
        ctx.editable ? actions(
          primary("Reserve 15 min", () => choose("accept", step)),
          button("Only 5 min", startSmall)) : small("Read-only workspace"),
        step.reason + " Task from " + step.task.source + ".", more || small(date));
    }
    if (hit) {
      story("preparing", next.title + " at " + clock(next.start), hit.text,
        box("compact", small(hit.label), ctx.data.prep_warning && p(ctx.data.prep_warning),
          ctx.data.prep_warning && prep[1] && box("compact", small(prep[1].label), p(prep[1].text)),
          actions(primary("Open note", () => openNote(hit.path)),
            ctx.data.prep_warning && prep[1] && button("Open second note", () => openNote(prep[1].path)))),
        "This passage matches the next event on your saved calendar.",
        step ? [button("↓ Back to plan", () => move(0)), small("2 of 2")] : small(date));
    }
    if (!cards.length) {
      // Without a verified slot, let the user choose. A task is not evidence of free time.
      if (next) {
        story("preparing", next.title, "Next on your saved calendar · " + clock(next.start),
          actions(today("View today’s schedule")), null, small(date));
      } else if (open.length) {
        const choices = open.slice(0, 3).map(task => button([
          box("compact", task.title, task.due != null && small("Due " + day(task.due, zone))),
          el("span", {"aria-hidden":"true"}, "→")
        ], () => focusTask(task), { class:"guide-task" }));
        const viewTasks = button("View tasks", () => {
          location.hash = "tasks";
          history.replaceState({fromGuide:true}, "");
        });
        story("planning", "What’s worth five minutes?", "Pick one open task. Your calendar stays unchanged.",
          box("compact", choices), null, [small(date), viewTasks]);
      } else {
        story("quiet-sky", "All quiet for now.", "No new suggestions. You can come back when you need a hand.",
          null, null, small(date));
      }
    }
  }
  deck.addEventListener("keydown", e => {
    if (e.key === "Escape") location.hash = "today";
    if (cards.length === 2 && ["ArrowUp","ArrowDown"].includes(e.key)) {
      e.preventDefault();
      move(e.key === "ArrowUp" ? 0 : 1);
    }
  });
  if (cards.length === 2) {
    // Return from the note (or a clock refresh) to the matching card.
    if (history.state?.prep) requestAnimationFrame(() => {
      if (deck.isConnected) deck.scrollTo({top:cards[1].offsetTop, behavior:"instant"});
    });
    deck.addEventListener("scroll", () => {
      if (!deck.isConnected || location.hash !== "#guide") return;
      const prep = deck.scrollTop > cards[1].offsetTop / 2;
      if (!!history.state?.prep !== prep) history.replaceState({prep}, "");
    });
  }
  return deck;
}
