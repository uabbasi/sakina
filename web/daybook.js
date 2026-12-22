import { el, box, title, heading, small, p, card, actions, button, submit, form, input,
  field, select, tabs, dateTime, listing } from "./ui.js";

const hour = 3_600_000;
const poundsPerKg = 2.2046226218487757;
function duration(ms) {
  const minutes = Math.max(0, Math.floor(ms / 60_000));
  return Math.floor(minutes / 60) + "h " + String(minutes % 60).padStart(2, "0") + "m";
}

// A check-in in progress must survive switching tabs or saving a weight.
function draft(ctx, method, factory) {
  const forms = ctx.state.forms ??= new Map();
  if (!forms.has(method)) {
    const node = factory((params, message) => ctx.write(method, params, message, () => forms.delete(method)));
    node.addEventListener("input", () => { node.dataset.edited = "true"; });
    forms.set(method, node);
  }
  const node = forms.get(method);
  if (node.dataset.edited) ctx.dirty = true;
  return node;
}

function fasting(ctx) {
  const { fasts, now, zone } = ctx.data;
  const active = fasts.find(fast => fast.end == null);
  if (!active) {
    if (!ctx.editable) return card(heading("Fasting"), small("No fast in progress."));
    const create = draft(ctx, "daybook.start", save => {
      const hours = input("hours", "Target hours", {type: "number", min: 0.5, max: 168,
        step: "any", required: true, value: 16});
      const plans = [[13, "13:11"], [16, "16:8"], [18, "18:6"], [20, "20:4"], [23, "OMAD"], [24, "24h"]];
      return form(data => save({hours: Number(data.get("hours"))}, "Fast started."),
        box("actions presets", plans.map(([value, label]) => button(label, () => {
          hours.value = value;
          hours.dispatchEvent(new Event("input", {bubbles: true}));
        }))), field("Target hours", hours), submit("Start fast"));
    });
    return card(heading("Fasting"), create);
  }
  const clock = p("", "clock");
  const controls = box("compact");
  const elapsed = () => now - active.start + (ctx.config.example ? 0 : performance.now() - ctx.state.at);
  function tick() { clock.textContent = duration(elapsed()); }
  tick();
  if (!ctx.config.example) {
    const timer = setInterval(() => {
      if (!clock.isConnected) return clearInterval(timer);
      tick();
    }, 15_000);
  }
  function stop() {
    controls.replaceChildren(p(elapsed() < 10 * hour ? "Fasts under 10 hours are discarded. End this fast?"
      : "End this fast and save it to history?"),
    actions(button("End now", () => ctx.write("daybook.stop", {}, "Fast ended.")), button("Keep fasting", initial)));
  }
  function initial() { controls.replaceChildren(button("End fast", stop)); }
  if (ctx.editable) initial();
  return card(heading("Fasting"), clock, small("Started " + dateTime(active.start, zone)),
    small("Target  ·  " + active.target_hours + " hours  ·  " + dateTime(active.start + active.target_hours * hour, zone)),
    ctx.editable && controls);
}

function weight(ctx, recent) {
  const { weights, zone } = ctx.data;
  const unit = ctx.state.unit || "kg";
  const edit = ctx.editable && draft(ctx, "daybook.weight", save => {
    const value = input("weight", "Today’s weight in " + unit, {
      type: "number", required: true, step: "any", min: 0, inputmode: "decimal",
    });
    return form(data => {
      const amount = Number(data.get("weight"));
      save({kg: unit === "kg" ? amount : amount / poundsPerKg}, "Weight saved.");
    }, value, submit("Save weight"));
  });
  const setUnit = button("Use " + (unit === "kg" ? "lb" : "kg"), () => {
    ctx.state.unit = unit === "kg" ? "lb" : "kg";
    ctx.state.forms?.delete("daybook.weight");
    ctx.redraw();
  });
  return card(box("bar", heading("Weight"), setUnit), edit,
    listing(recent ? weights.slice(0,5) : weights, w => box("bar", small(dateTime(w.at, zone)),
      el("strong", {}, (w.kg * (unit === "kg" ? 1 : poundsPerKg)).toFixed(1) + " " + unit)), "No weights recorded yet."));
}

function checkIn(ctx) {
  const { moods, activities } = ctx.data;
  if (!ctx.editable || !moods.length) return null;
  return card(heading("Check-in"), draft(ctx, "daybook.entry", save => {
    const choice = (label, name, value) => el("label", {class: "choice"},
      el("input", { name, value, type: name === "mood" ? "radio" : "checkbox", required: name === "mood" }), label);
    return form(data => save({
      mood: data.get("mood"), activities: data.getAll("activity"), note: data.get("note"),
    }, "Check-in saved."),
    el("fieldset", {}, el("legend", {}, "Mood"), actions(moods.map(mood => choice(mood, "mood", mood)))),
    activities.length > 0 && el("fieldset", {}, el("legend", {}, "Activities"),
      actions(activities.map(label => choice(label, "activity", label)))),
    el("textarea", {name: "note", "aria-label":"Check-in note", placeholder:"Add a note (optional)", rows: 3}),
    submit("Save check-in"));
  }));
}

function entries({entries, zone}, recent = false) {
  return card(heading(recent ? "Recent check-ins" : "Check-ins"),
    listing(recent ? entries.slice(0, 3) : entries, entry => box("compact",
      box("bar", el("strong", {}, entry.mood), small(dateTime(entry.at, zone) || entry.date)),
      entry.activities.length > 0 && small(entry.activities.join("  ·  ")), entry.note && p(entry.note, "prose")),
    "No check-ins recorded yet."));
}
function goals(ctx) {
  const { goals, activities } = ctx.data;
  const editor = ctx.editable && activities.length > 0 && card(heading("New goal"),
    draft(ctx, "daybook.goal", save => {
      const repeat = select("repeat", [["daily","Daily"], ["weekly","Weekly"], ["monthly","Monthly"]], "daily");
      const times = input("times", "Times", {type:"number", value:1, min:1, step:1, required:true});
      const timesField = field("Times per period", times);
      timesField.hidden = true;
      repeat.addEventListener("change", () => {
        timesField.hidden = repeat.value === "daily";
        times.max = repeat.value === "weekly" ? 6 : repeat.value === "monthly" ? 31 : 1;
        times.value = 1;
      });
      return form(data => save({
        title: data.get("title").trim() || undefined, activity: data.get("activity"),
        repeat: data.get("repeat"), times: Number(data.get("times")),
      }, "Goal saved."), field("Activity", select("activity", activities)),
      input("title", "Goal name (optional)"), field("Repeat", repeat), timesField, submit("Save goal"));
    }));
  return box("stack", editor, card(heading("Goals"), listing(goals, goal => box("compact",
    el("strong", {}, goal.title), small([goal.activity, goal.times + " × " + goal.repeat,
      goal.start_date, goal.end_date, goal.archived && "Archived"].filter(Boolean).join("  ·  "))),
  "No goals saved yet.")));
}
function trends({fasts, weights, entries, zone, day}) {
  // Compare local civil days, including daylight-saving transitions.
  const clock = new Intl.DateTimeFormat("sv-SE", {timeZone: zone, year:"numeric", month:"2-digit", day:"2-digit"});
  const first = new Date(Date.parse(day) - 29 * 86_400_000).toISOString().slice(0, 10);
  const recent = at => {
    const date = clock.format(at);
    return date >= first && date <= day;
  };
  const completed = fasts.filter(f => f.end != null && recent(f.start));
  const reached = completed.filter(f => f.end - f.start >= f.target_hours * hour);
  const days = new Set(entries.map(e => e.date || clock.format(e.at)).filter(date => date >= first && date <= day));
  return card(heading("Last 30 days"), small(first + " – " + day),
    p(completed.length + " completed fasts  ·  " + reached.length + " targets reached"),
    p(days.size + " days with check-ins"), p(weights.filter(w => recent(w.at)).length + " weight readings"));
}
export function daybook(ctx) {
  const {state, data} = ctx;
  if (state.snapshot !== data) {
    state.snapshot = data;
    state.at = performance.now();
  }
  const tab = state.tab || "today";
  const nav = tabs("Daybook views", [["today","Today"],["entries","Check-ins"],["fasts","Fasts"],
    ["weight","Weight"],["goals","Goals"],["trends","Trends"]], tab, tab => {
    state.tab = tab;
    ctx.redraw();
  });
  let view;
  if (tab === "entries") view = [checkIn(ctx), entries(data)];
  else if (tab === "fasts") view = [fasting(ctx), card(heading("Fast history"),
    listing(data.fasts.filter(f => f.end != null), f => box("compact",
      p(duration(f.end - f.start) + "  ·  Target " + f.target_hours + "h"),
      small(dateTime(f.start, data.zone) + " – " + dateTime(f.end, data.zone))), "No completed fasts."))];
  else if (tab === "weight") view = weight(ctx, false);
  else if (tab === "goals") view = goals(ctx);
  else if (tab === "trends") view = trends(data);
  else view = [fasting(ctx), weight(ctx, true), checkIn(ctx), entries(data,true), trends(data)];
  return box("stack", title("Daybook"), nav, view);
}
