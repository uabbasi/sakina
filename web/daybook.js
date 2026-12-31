import { el, box, title, heading, small, p, card, actions, button, submit, form, input,
  field, select, tabs, time, dateTime, listing } from "./ui.js";

const hour = 3_600_000;
const poundsPerKg = 2.2046226218487757;
export function duration(ms) {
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

export function week(data) {
  const local = new Intl.DateTimeFormat("sv-SE", {timeZone:data.zone, year:"numeric", month:"2-digit", day:"2-digit"});
  const monday = new Date(data.day);
  monday.setUTCDate(monday.getUTCDate() - (monday.getUTCDay()+6)%7);
  const marks = new Map((data.fasts || []).map(f => [local.format(f.start), f.end == null ? "active" : "done"]));
  return box("db-week", ["Mon","Tue","Wed","Thu","Fri","Sat","Sun"].map((label, i) => {
    const date = new Date(+monday + i*24*hour).toISOString().slice(0,10);
    const mood = data.week?.[date] ?? data.entries.find(e => e.date === date)?.mood;
    const level = data.levels[data.moods.indexOf(mood)];
    const summary = [date, mood, marks.get(date)].filter(Boolean).join(" · ");
    return el("div", {class: (date === data.day ? "current " : "") + (marks.get(date) || ""),
      role:"img", "aria-label":summary, title:summary}, label,
      el("span", {class:"level-"+(level || 0)}));
  }));
}

function fasting(ctx) {
  const { fasts, now, zone, plan_minutes } = ctx.data;
  const active = fasts.find(fast => fast.end == null);
  const plans = [[13, "13:11"], [16, "16:8"], [18, "18:6"], [20, "20:4"], [23, "OMAD"], [24, "24h"]];
  const hours = input("hours", "Target hours", {type:"number", min:0.5, max:168, step:"any", required:true,
    value:active?.target_hours ?? ctx.state.hours ?? plan_minutes/60});
  const plan = el("summary");
  const timer = box("stack");
  function update() {
    const target = Number(hours.value);
    if (!hours.validity.valid || !target) return;
    const elapsed = active ? now - active.start + (ctx.config.example ? 0 : performance.now()-ctx.state.at) : 0;
    const remaining = target*hour - elapsed;
    const phases = [[0,"Food energy"],[4,"Stored glucose"],[12,"Fat switch"],[18,"Fat burning"],[24,"Extended"]];
    const phase = phases.filter(([at]) => elapsed >= at*hour).at(-1) ?? phases[0];
    const name = plans.find(([v]) => v === target)?.[1] || duration(target*hour);
    plan.textContent = "Your plan · " + name;
    timer.replaceChildren(box("db-clock", duration(active ? elapsed : target*hour),
      small(!active ? "planned" : duration(Math.abs(remaining)) + (remaining > 0 ? " to go" : " past goal"))),
      box("db-phases", phases.map(([at,label],i) => {
        if (at >= target && at*hour > elapsed) return null;
        const end = Math.min(phases[i+1]?.[0] ?? 168, target);
        const current = active && at === phase[0];
        return box(current ? "current" : at < phase[0] ? "done" : "",
          el("strong", {}, at + (at >= end ? "h+" : "–" + Number(end.toFixed(2)) + "h")), label);
      })), heading(!active ? "Not fasting" : remaining <= 0 ? "Goal reached" : phase[1]),
      small(active ? "Fasting times are estimates." : "Start when your last meal is done."));
  }
  update();
  if (active && !ctx.config.example) {
    const id = setInterval(() => {
      if (!timer.isConnected) return clearInterval(id);
      update();
    }, 60_000);
  }
  const controls = box("db-controls");
  function stop() {
    controls.replaceChildren(p(now-active.start+ (ctx.config.example ? 0 : performance.now()-ctx.state.at) < 10*hour
      ? "Fasts under 10 hours are discarded. End this fast?" : "End this fast and save it to history?"),
      actions(button("End now", () => ctx.write("daybook.stop", {}, "Fast ended.")), button("Keep fasting", initial)));
  }
  function initial() { controls.replaceChildren(active ? button("End fast",stop) : submit("Start fast")); }
  if (ctx.editable) initial();
  hours.addEventListener("input", () => {
    if (hours.validity.valid) ctx.state.hours = Number(hours.value);
    update();
  });
  const planBox = el("details", {}, plan, box("actions presets", plans.map(([value,label]) => button(label, () => {
    hours.value = value;
    hours.dispatchEvent(new Event("input",{bubbles:true}));
    planBox.open = false;
  }))), field("Target hours",hours));
  const weight = ctx.data.weights[0];
  const unit = ctx.state.unit || "kg";
  return form(() => {
    if (!active && ctx.editable) ctx.write("daybook.start", {hours:Number(hours.value)}, "Fast started.");
  }, active || !ctx.editable ? small(plan.textContent) : planBox, timer,
  box("db-calendar", small("THIS WEEK"), week(ctx.data)),
  box("db-times", box("compact",small("STARTED"),active ? time(active.start,zone) : "—"),
    box("compact",small("GOAL"),active ? time(active.start+active.target_hours*hour,zone) : "—"),
    button([small("WEIGHT"), weight ? (weight.kg * (unit === "kg" ? 1 : poundsPerKg)).toFixed(1)+" "+unit : "Log"],
      () => {ctx.state.tab="weight"; ctx.redraw();})),controls);
}

function weight(ctx) {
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
    listing(weights, w => box("bar", small(dateTime(w.at, zone)),
      el("strong", {}, (w.kg * (unit === "kg" ? 1 : poundsPerKg)).toFixed(1) + " " + unit)), "No weights recorded yet."));
}

export function checkIn(ctx) {
  const { moods, activities } = ctx.data;
  if (!ctx.editable || !moods.length) return null;
  return card(heading("How are you feeling?"), draft(ctx, "daybook.entry", save => {
    const choice = (label, name, value) => el("label", {class: "choice"},
      el("input", { name, value, type: name === "mood" ? "radio" : "checkbox", required: name === "mood" }), label);
    return form(data => save({
      mood: data.get("mood"), activities: data.getAll("activity"), note: data.get("note"),
    }, "Check-in saved."),
    el("fieldset", {}, el("legend", {}, "Mood"), box("db-faces",moods.map((name,i) => ({name,level:ctx.data.levels[i]}))
      .sort((a,b)=>b.level-a.level).map(({name,level}) => {
        const label = choice(name,"mood",name);
        label.className = "level-"+level;
        return label;
      }))),
    activities.length > 0 && el("fieldset", {}, el("legend", {}, "Activities"),
      actions(activities.map(label => choice(label, "activity", label)))),
    el("textarea", {name: "note", "aria-label":"Check-in note", placeholder:"Add a note (optional)", rows: 3}),
    submit("Save check-in"));
  }));
}

export function entries({entries, zone}, recent = false) {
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
  const pick = id => {state.tab = id; ctx.redraw();};
  const nav = tabs("Daybook views", [["today","Timer"],["entries","Mood"],["fasts","Log"],["trends","Trends"]],
    tab === "weight" ? "fasts" : tab === "goals" ? "entries" : tab, pick);
  const log = tabs("Log", [["fasts","Fasts"],["weight","Weight"]],tab,pick);
  let view;
  if (tab === "entries") view = [checkIn(ctx),button("Goals",()=>pick("goals")),entries(data)];
  else if (tab === "fasts") view = [log, card(heading("Fast history"),
    listing(data.fasts, f => box("compact",
      p((f.end == null ? "In progress" : duration(f.end - f.start)) + "  ·  Target " + f.target_hours + "h"),
      small(dateTime(f.start, data.zone) + (f.end == null ? "" : " – " + dateTime(f.end, data.zone)))), "No fasts yet."))];
  else if (tab === "weight") view = [log,weight(ctx)];
  else if (tab === "goals") view = [button("Back to Mood",()=>pick("entries")),goals(ctx)];
  else if (tab === "trends") view = trends(data);
  else view = box("split", card(fasting(ctx)),box("stack",checkIn(ctx),entries(data,true)));
  return box("daybook",box("db-scroll stack",box("db-banner", title("Daybook")),view),nav);
}
