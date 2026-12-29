import { el, box, title, heading, small, p, card, actions, button, submit, form, input,
  field, select, tabs, item, when, day, time, dateTime, listing } from "./ui.js";
import { knowledge } from "./knowledge.js";
import { daybook } from "./daybook.js";

const pages = new Map([
  ["today", ["Today", today]], ["tasks", ["Tasks", tasks]], ["notes", ["Notes", notes]],
  ["ask", ["Ask Sakina", ask, "Ask"]], ["daybook", ["Daybook", daybook]],
  ["finance", ["Finance", finance]], ["sources", ["Sources", sources]],
  ["knowledge", ["Knowledge graph", knowledge, "Graph"]], ["settings", ["Settings", settings]],
]);

const main = document.querySelector("main");
const nav = document.querySelector("nav");
const scope = document.querySelector("#scope");
const connection = document.querySelector("#connection");
const alert = document.querySelector("#alert");
const notice = document.querySelector("#notice");
const tokenKey = "sakina.session";
let token = "";
if (location.hash.startsWith("#token=")) {
  token = new URLSearchParams(location.hash.slice(1)).get("token");
  history.replaceState(null, "", location.pathname);
  try { sessionStorage.setItem(tokenKey, token); } catch { /* A private tab can use memory. */ }
} else {
  try { token = sessionStorage.getItem(tokenKey); } catch { /* No stored session. */ }
}
try { document.documentElement.classList.toggle("light", sessionStorage.getItem("sakina.light") === "true"); } catch { /* optional */ }

let current;
let generation = 0;
let writing = false;
let stream;
let liveRevision;
let loading = false;
let todayTimer;

function status(target, ...content) {
  target.replaceChildren(...content);
  target.hidden = content.length === 0;
}
function fail(error) {
  status(alert, error.message || "Could not complete this request.");
  alert.scrollIntoView({ block: "nearest" });
}
function invalidate() {
  noteVisits.clear();
  clearTimeout(todayTimer);
  stream?.abort();
  token = "";
  try { sessionStorage.removeItem(tokenKey); } catch { /* memory only */ }
  ++generation;
  current = null;
  nav.hidden = true;
  nav.replaceChildren();
  scope.replaceChildren();
  connection.replaceChildren();
  status(notice);
  status(alert);
  main.replaceChildren(card(title("Open Sakina"),
    p("Open the private link printed by the Sakina server to connect this tab."),
    small("If the server restarted, use its new link. Keep the link private.")));
}
async function api(method, params = {}, revision) {
  const response = await fetch("/api", {
    method: "POST", mode: "same-origin", redirect: "error", cache: "no-store",
    headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
    body: JSON.stringify({ method, params, revision }),
  });
  if (response.status === 401) {
    invalidate();
    throw new Error("This session has expired.");
  }
  const result = await response.json();
  if (!response.ok || result.error) {
    const error = new Error(result.error || "Sakina could not complete the request.");
    error.rejected = true;
    throw error;
  }
  if (typeof result.revision !== "string" || !("data" in result)) throw new Error("Unexpected reply from Sakina.");
  return result;
}
function enabled(config, id) {
  return id === "settings" || config.plugins.some(plugin => plugin.id === id && plugin.enabled);
}
function navigation(config, route) {
  const links = [];
  for (const [id, [label, , short]] of pages) {
    if (!enabled(config, id)) continue;
    links.push(el("a", {
      href: "#" + id, "aria-label": label, "aria-current": route === id ? "page" : null,
    }, short ? [el("span", {class:"long"}, label), el("span", {class:"short"}, short)] : label));
  }
  nav.replaceChildren(...links);
  nav.hidden = false;
  scope.textContent = [config.example && "Example", config.read_only && "Read only"].filter(Boolean).join("  ·  ");
}
function changed(ctx) {
  if (current !== ctx || ctx.stale) return;
  ctx.stale = true;
  status(alert, box("bar", p("This workspace changed. Refresh to review it before saving. Refreshing clears this draft."),
    button("Refresh now", () => load(ctx.route))));
}
function render(ctx) {
  if (ctx !== current) return;
  status(notice);
  main.replaceChildren(pages.get(ctx.route)[1](ctx));
  scheduleToday(ctx);
}

// Time passing doesn't change the workspace revision. A suggested block can
// expire without a server event, so check the plan at the next minute boundary.
function scheduleToday(ctx) {
  clearTimeout(todayTimer);
  if (ctx.route === "today" && !ctx.config.example && !document.hidden && !ctx.stale) {
    todayTimer = setTimeout(refreshToday, 60_100 - Date.now() % 60_000);
  }
}

function todayError(ctx, error) {
  status(alert, box("bar", p(error.message), button("Refresh Today", ctx.refresh)));
  alert.scrollIntoView({ block: "nearest" });
}

async function refreshToday() {
  const ctx = current;
  if (ctx?.route !== "today" || ctx.config.example || document.hidden ||
      loading || ctx.refreshing || ctx.dirty || ctx.stale) return;
  if (writing) return scheduleToday(ctx);
  const previous = ctx.data;
  ctx.refreshing = true;
  try {
    const result = await api("today");
    // Don't replace a newer save, another page, or a stale-write warning.
    if (!ctx.active || writing || ctx.stale || ctx.data !== previous || document.hidden) return;
    if (result.revision !== ctx.revision) return ctx.refresh();
    // Preserve focus and scroll position when only the clock changed.
    const view = data => JSON.stringify(data, (key, value) => key === "now" ? undefined : value);
    if (view(previous) !== view(result.data)) {
      ctx.data = result.data;
      render(ctx);
    }
  } catch (error) {
    if (ctx.active && !writing && ctx.data === previous) todayError(ctx, error);
  } finally {
    ctx.refreshing = false;
    if (ctx.active) scheduleToday(ctx);
  }
}
window.addEventListener("focus", refreshToday);
document.addEventListener("visibilitychange", refreshToday);
function context(route, config, snapshot) {
  const ctx = {
    route, config, state: {}, data: snapshot.data, revision: snapshot.revision,
    get editable() { return !config.read_only; },
    get active() { return ctx === current; },
    redraw() { render(ctx); },
    refresh() { return load(route); },
    error(error) { if (ctx.active) fail(error); },
    async read(method, params) {
      const result = await api(method, params);
      if (!ctx.active) return;
      if (result.revision !== ctx.revision) {
        changed(ctx);
        return;
      }
      return result.data;
    },
    async write(method, params, message, next) {
      if (!ctx.active || !ctx.editable || writing) return;
      if (ctx.stale) {
        ctx.stale = false;
        changed(ctx);
        alert.scrollIntoView({block:"nearest"});
        return;
      }
      status(alert);
      status(notice);
      const priorRevision = liveRevision;
      writing = true;
      main.inert = true;
      main.setAttribute("aria-busy", "true");
      document.body.classList.add("busy");
      try {
        const result = await api(method, params, ctx.revision);
        if (!ctx.active) return;
        ctx.dirty = false;
        if (method === "plugin.set") {
          await load("settings");
        } else {
          ctx.revision = result.revision;
          ctx.data = result.data;
          next?.(result.data);
          render(ctx);
        }
        if (message && current?.route === route) status(notice, message);
      } catch (error) {
        if (ctx.active) {
          if (error.rejected && route === "today") todayError(ctx, error);
          else if (error.rejected) fail(error);
          else {
            ctx.stale = true;
            status(alert, box("bar", p("Couldn’t verify the save. Refresh to check the result before trying again."),
              button("Refresh now", () => load(route))));
          }
        }
      } finally {
        writing = false;
        main.inert = false;
        main.removeAttribute("aria-busy");
        document.body.classList.remove("busy");
        if (liveRevision !== priorRevision) checkRevision();
      }
    },
  };
  return ctx;
}

async function load(requested) {
  clearTimeout(todayTimer);
  const id = ++generation;
  const priorRevision = liveRevision;
  loading = true;
  current = null;
  status(alert);
  status(notice);
  main.replaceChildren(small("Opening…"));
  try {
    let response = await api("settings");
    if (id !== generation) return;
    const config = response.data;
    const route = pages.has(requested) && enabled(config, requested)
      ? requested : [...pages.keys()].find(key => enabled(config, key));
    if (location.hash !== "#" + route) history.replaceState(null, "", "#" + route);
    navigation(config, route);
    if (!["settings", "ask"].includes(route) && !(route === "knowledge" && !config.graph)) {
      response = await api(route);
    }
    if (id !== generation) return;
    current = context(route, config, response);
    document.title = pages.get(route)[0] + " · Sakina";
    render(current);
    window.scrollTo(0, 0);
    main.focus({preventScroll: true});
  } catch (error) {
    if (id !== generation) return;
    current = null;
    main.replaceChildren(card(title("Workspace unavailable"),
      p(error.message), button("Retry", () => load(requested))));
  } finally {
    if (id === generation) {
      loading = false;
      if (liveRevision !== priorRevision) checkRevision();
    }
  }
}

function checkRevision() {
  const ctx = current;
  if (!ctx || loading || writing || !liveRevision || ctx.revision === liveRevision) return;
  // A notice can arrive after a newer write response. Check the server's
  // current revision before replacing the page or marking a draft stale.
  const event = liveRevision;
  const seen = ctx.revision;
  api("settings").then(({data, revision}) => {
    if (!ctx.active || loading || writing || event !== liveRevision ||
        seen !== ctx.revision || revision === ctx.revision) return;
    // A revoked page must close even with unsaved input.
    if (!enabled(data, ctx.route) || (ctx.route === "knowledge" && !data.graph) ||
        data.read_only !== ctx.config.read_only ||
        (!ctx.dirty && !ctx.stale && !ctx.state.closed)) return load(ctx.route);
    navigation(data, ctx.route);
    if (!ctx.state.closed) changed(ctx);
  }).catch(error => ctx.error(error));
}

async function subscribe() {
  const controller = new AbortController();
  stream = controller;
  while (token && !controller.signal.aborted) {
    try {
      const response = await fetch("/events", { cache: "no-store", mode: "same-origin", redirect: "error",
        headers: { Authorization: "Bearer " + token, Accept: "text/event-stream" }, signal: controller.signal });
      if (response.status === 401) return invalidate();
      if (!response.ok || !response.body) throw new Error();
      const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
      let buffer = "";
      connection.replaceChildren();
      while (true) {
        const {value, done} = await reader.read();
        if (done) break;
        const lines = (buffer + value).split("\n");
        buffer = lines.pop();
        for (const line of lines) {
          if (!line.startsWith("data:")) continue;
          const { revision } = JSON.parse(line.slice(5));
          if (typeof revision === "string") {
            liveRevision = revision;
            checkRevision();
          }
        }
      }
    } catch { /* Reconnect below. A write is never retried. */ }
    if (!controller.signal.aborted) {
      connection.textContent = "Updates paused · reconnecting";
      await new Promise(resolve => setTimeout(resolve, 2500));
    }
  }
}

document.querySelector(".skip").addEventListener("click", event => {
  event.preventDefault();
  main.focus();
});
main.addEventListener("input", event => {
  if (current && event.target.type !== "search") current.dirty = true;
});
// Keep private filenames out of URLs and persisted browser history.
const noteVisits = new Map();
window.addEventListener("popstate", () => {
  if (current?.route === "notes" && location.hash === "#notes") {
    current.redraw();
    main.focus();
  }
});
window.addEventListener("hashchange", () => {
  // Opening another private link in this tab only changes the fragment.
  // Reinitialize before allowing requests against the new session.
  if (location.hash.startsWith("#token=")) location.reload();
  else if (token) load(location.hash.slice(1));
});
if (!token) invalidate();
else load(location.hash.slice(1)).then(() => { if (token) subscribe(); });

function settings(ctx) {
  const { config } = ctx;
  const light = document.documentElement.classList.contains("light");
  const names = new Map(config.plugins.map(plugin => [plugin.id, plugin.title]));
  return box("stack", title("Settings"),
    card(heading("Appearance"), actions(button(light ? "Use dark theme" : "Use light theme", () => {
      document.documentElement.classList.toggle("light", !light);
      try { sessionStorage.setItem("sakina.light", String(!light)); } catch { /* optional */ }
      ctx.redraw();
    }), button("Reload local data", ctx.refresh)),
    config.zone && small("Time zone  ·  " + config.zone)),
    card(heading("Plugins"),
      small(config.manage_plugins && ctx.editable ? "Enabled plugins appear in navigation. Turning one off keeps its records."
        : "This session can view plugin settings. Changes require permission from the server."),
      box("list", config.plugins.map(plugin => {
        const missing = plugin.requires.filter(id => !enabled(config, id));
        const dependencies = missing.length ? missing : plugin.requires;
        return box("bar", box("compact grow",
          el("h3", {}, plugin.title), p(plugin.description),
          dependencies.length > 0 && small((missing.length ? "Enable first" : "Uses") + "  ·  " +
            dependencies.map(id => names.get(id) || id).join(", ")),
          small(plugin.enabled ? "Enabled" : plugin.installed ? "Waiting for dependencies" : "Disabled")),
        ctx.editable && config.manage_plugins && button(plugin.installed ? "Disable" : "Enable",
          () => ctx.write("plugin.set", { id: plugin.id, enabled: !plugin.installed }, "Plugin settings updated."),
          { "aria-label": (plugin.installed ? "Disable " : "Enable ") + plugin.title }));
      }))));
}

function passage(hit) {
  return box("compact", small(hit.path + (hit.line ? "  ·  Line " + hit.line : "")), p(hit.text, "prose"));
}
function headline(story) {
  return box("compact", story.publisher && small(story.publisher),
    el("h3", {}, story.title), story.description && p(story.description));
}

function today(ctx) {
  const { plan, tasks, covered, now, zone, events, news, prep = [], brief_ready } = ctx.data;
  const due = new Set(plan.due.map(task => task.id));
  const open = tasks.filter(task => !task.done)
    .sort((a, b) => Number(due.has(b.id)) - Number(due.has(a.id)) ||
      (a.due ?? Infinity) - (b.due ?? Infinity));
  const range = step => time(step.start, zone) + " – " + time(step.end, zone);
  function choose(choice, step) {
    const params = {choice};
    if (step) params.id = step.task.id;
    if (choice === "accept" || choice === "dismiss") params.start = step.start;
    return ctx.write("today.plan", params, choice === "prepare" ? "Brief ready." : "Day plan updated.");
  }
  const step = plan.step;
  const next = plan.next;
  const date = new Intl.DateTimeFormat("en-US", { timeZone: zone });
  const localDay = date.format(now);
  const remaining = events.filter(event => {
    if (event.end != null && event.end <= now) return false;
    if (event.start < now && !event.all_day) return event.end > now;
    return date.format(event.start) === localDay;
  }).sort((a, b) => a.start - b.start);
  const upcoming = next && remaining.find(event => event.busy && !event.all_day &&
    event.start === next.start && event.title === next.title && event.source === next.source);
  function calendarRow(event) {
    const stamp = event.all_day ? "All day" : event.start < now ? "Now · until " + time(event.end, zone)
      : time(event.start, zone);
    const row = box("compact", p(event === upcoming ? "Next · " + stamp : stamp, "accent"),
      p(event.title), event.source && small(event.source));
    if (event !== upcoming) return row;
    if (ctx.editable && (prep.length || ctx.data.prep_hidden)) {
      const hidden = ctx.data.prep_hidden;
      if (!hidden) row.append(box("list", prep.map(passage)));
      row.append(button(hidden ? "Open meeting prep" : "Dismiss prep", () =>
        ctx.write("today.plan", {choice: hidden ? "show-prep" : "hide-prep", start: next.start},
          hidden ? "Meeting prep restored." : "Meeting prep dismissed.")));
    } else if (!ctx.editable && prep.length && !ctx.data.prep_hidden) {
      const hidden = ctx.state.hiddenPrep === next.start;
      if (!hidden) row.append(box("list", prep.map(passage)));
      row.append(button(hidden ? "Open meeting prep" : "Dismiss prep", () => {
        ctx.state.hiddenPrep = hidden ? null : next.start;
        ctx.redraw();
      }));
    }
    return row;
  }
  const agenda = card(heading("Today’s calendar"), listing(remaining, calendarRow,
    covered ? "No more events today." : "No upcoming events in the saved calendar.", "list", 5),
    !covered && open.length > 0 && small("Time suggestions need a calendar saved today. Device calendars stay in the native app."));
  const showPlan = step || plan.accepted.length > 0 || (ctx.data.has_dismissed && ctx.editable);
  const planCard = showPlan && card(heading("Day plan"),
    plan.accepted.map(saved => box("compact", p(saved.task.title), small(range(saved)),
      ctx.editable && button("Remove from plan", () => choose("remove", saved)))),
    step && [p(step.task.title), p(range(step), "accent"), small(step.reason),
      ctx.editable && actions(button("Add to plan", () => choose("accept", step)),
        button("Dismiss", () => choose("dismiss", step)))],
    ctx.data.has_dismissed && ctx.editable && button("Restore dismissed", () => choose("restore")));
  const openCard = card(heading("Open tasks"), open.slice(0, 5).map(task =>
    box("compact", p(task.title), task.due != null && small(due.has(task.id)
      ? (task.all_day ? "Due today" : "Due today · " + time(task.due, zone))
      : "Due " + (task.all_day ? day : dateTime)(task.due, zone)))),
    el("a", { class: "button", href: "#tasks" }, ctx.editable ? "View or add tasks" : "View tasks"),
    ctx.editable && !ctx.config.example && !brief_ready && button("Prepare brief", () => choose("prepare")));
  return box("stack",
    ctx.config.example && p("EXAMPLE DAY   /   Changes stay in this example", "example"),
    box("intro", small(when(now, zone, { weekday: "long", month: "long", day: "numeric" })),
      title("Your day"), small((brief_ready ? "Morning brief" : "Today") + "   ·   " + open.length +
        (open.length === 1 ? " open task" : " open tasks") + "   /   " + plan.due.length + " due today"),
      box("landscape")),
    box("split", agenda, box("stack", planCard, openCard)),
    news.length > 0 && card(box("bar", heading("Saved headlines"),
      el("a", { href: "#sources" }, "View sources")), box("list", news.map(headline))));
}

function tasks(ctx) {
  const rows = ctx.data;
  const capture = ctx.editable && card(form(data => {
    const title = data.get("title").trim();
    if (title) ctx.write("tasks.add", {title}, "Task added.", () => { ctx.state.task = ""; });
  }, input("title", "Task title or add “due YYYY-MM-DD”", { required: true, maxlength: 300,
    value: ctx.state.task, input: e => { ctx.state.task = e.target.value; } }), submit("Add task")));
  if (ctx.state.task) ctx.dirty = true;
  return box("stack", title("Tasks"), capture,
    card(heading("Tasks  ·  " + rows.length), listing(rows, task => box("line",
      ctx.editable && button(task.done ? "Reopen" : "Done", () =>
        ctx.write("tasks.set", {id: task.id, done: !task.done}, task.done ? "Task reopened." : "Task completed.")),
      box("compact grow", p(task.title, task.done ? "done" : ""), task.due != null &&
        small("Due " + (task.all_day ? day : dateTime)(task.due, ctx.config.zone)))),
    "No tasks in this workspace.")));
}

function notes(ctx) {
  const path = noteVisits.get(history.state?.visit);
  const note = ctx.data.find(row => row.path === path);
  if (note) {
    return box("stack", title("Notes"), actions(button("Back to notes", () => history.back())), card(small(note.path), p(note.body, "prose")));
  }
  const list = box("compact");
  const paths = ctx.data.map(n => n.path.toLowerCase());
  let timer, seq = 0;
  function show(matching, query) {
    list.replaceChildren(listing(matching, n => button(n.path, () => {
      const visit = crypto.randomUUID();
      noteVisits.set(visit, n.path);
      history.pushState({ visit }, "");
      ctx.redraw();
      main.focus();
    }), query ? "No matching notes." : "No notes in this workspace.", "compact"));
  }
  function filter(query) {
    ctx.state.query = query;
    clearTimeout(timer);
    const request = ++seq;
    const term = query.trim().toLowerCase();
    if (!term) return show(ctx.data, "");
    const matching = ctx.data.filter((_, i) => paths[i].includes(term));
    for (const [i, note] of ctx.data.entries()) {
      if (!paths[i].includes(term) && note.body.toLowerCase().includes(term)) matching.push(note);
    }
    show(matching, term);
    if (term.length < 3 || !enabled(ctx.config, "ask")) return;
    timer = setTimeout(async () => {
      if (!ctx.active || !list.isConnected) return;
      try {
        const rows = await ctx.read("ask", { query: term, meaning: true });
        if (!rows || request !== seq) return;
        for (const row of rows) {
          const note = ctx.data.find(n => n.path === row.path);
          if (note && !matching.includes(note)) matching.push(note);
        }
        show(matching, term);
      } catch (error) {
        if (request === seq && list.isConnected) ctx.error(error);
      }
    }, 180);
  }
  filter(ctx.state.query || "");
  return box("stack", title("Notes"),
    ctx.editable && (ctx.state.capture ??= card(form(data => ctx.write("notes.create", {
      title: data.get("title").trim(), body: data.get("body"),
    }, "Note saved.", () => { delete ctx.state.capture; }), input("title", "Note title", { required: true }),
    el("textarea", { "aria-label": "Note body", name: "body", placeholder: "Write a note", rows: 4 }),
    submit("Save note")))),
    ctx.data.length > 0 && input("query", "Find a note", { type: "search", value: ctx.state.query, input: e => filter(e.target.value) }),
    list);
}

function ask(ctx) {
  let seq = 0, timer;
  const results = box("stack");
  results.setAttribute("aria-live", "polite");
  async function search(query, request) {
    if (!query || !ctx.active) return;
    try {
      const rows = await ctx.read("ask", { query, meaning: true });
      if (!rows || request !== seq) return;
      results.replaceChildren(card(heading("Matching notes  ·  " + rows.length),
        listing(rows, passage, "No matching passages.")));
    } catch (error) {
      if (request === seq) ctx.error(error);
    }
  }
  const query = input("query", "What do you want to find?", { type: "search", required: true, input() {
    clearTimeout(timer);
    results.replaceChildren();
    const text = query.value.trim();
    ctx.dirty = Boolean(text);
    const request = ++seq;
    timer = setTimeout(() => search(text, request), 300);
  }});
  return box("stack", title("Ask Sakina"), small("Search passages in your local notes. This search uses no external model."),
    card(form(() => {
      clearTimeout(timer);
      search(query.value.trim(), ++seq);
    }, query, submit("Search"))), results);
}

// Exact decimal USD values from Rust. Never round or total through binary floats.
function dollars(value) {
  const match = /^(-?)(\d+)(?:\.(\d+))?$/.exec(String(value));
  if (!match) return "Unknown";
  const [, sign, whole, fraction = ""] = match;
  return sign + "$" + BigInt(whole).toLocaleString("en-US") + "." + fraction.padEnd(2, "0");
}
function table(columns, rows, formatter) {
  if (!rows.length) return small("No records here.");
  const cell = (tag, value, i) => el(tag, {
    class: i === columns.length - 1 ? "money" : ["Date", "Acquired"].includes(columns[i]) ? "date" : null,
    scope: tag === "th" ? "col" : null,
  }, value ?? "—");
  const body = el("tbody");
  const more = button("Show more", append);
  let start = 0;
  function append() {
    const chunk = rows.slice(start, start + 60);
    body.append(...chunk.map(row => el("tr", {}, formatter(row).map((value, i) => cell("td", value, i)))));
    start += chunk.length;
    more.hidden = start >= rows.length;
  }
  append();
  return box("compact", box("table", el("table", {},
    el("thead", {}, el("tr", {}, columns.map((column, i) => cell("th", column, i)))), body)), more);
}
function finance(ctx) {
  const f = ctx.data;
  const { months = [], categories = [], net_worth = [], latest_accounts = [] } = f;
  const active = ctx.state.tab || "summary";
  const nav = tabs("Finance views", [["summary", "Overview"], ["spending", "Transactions"],
    ["accounts", "Balances"], ["portfolio", "Portfolio"]], active, tab => {
    ctx.state.tab = tab;
    ctx.redraw();
  });
  const summary = card(heading("Spending"),
    table(["Month", "Income", "Expenses"], [...months].reverse(), row =>
      [row.date, dollars(row.income), dollars(row.expense)]));
  const accounts = card(heading("Latest balances"),
    table(["Date", "Account", "Class", "Balance"], latest_accounts, row =>
      [row.date, row.account, row.account_class, dollars(row.balance)]));
  const history = card(heading("Net worth"), net_worth.length > 0 && [
    p(dollars(net_worth.at(-1).net), "clock"), small("As of " + net_worth.at(-1).date)],
    table(["Date", "Assets", "Liabilities", "Net"], [...net_worth].reverse(), row =>
      [row.date, dollars(row.assets), dollars(row.liabilities), dollars(row.net)]));
  let view;
  if (active === "spending") {
    const entries = box("compact");
    const search = input("search", "Find a transaction", { type: "search", input: filter });
    const category = select("category", [["", "All categories"],
      ...new Set(f.transactions.map(t => t.category).filter(Boolean))], "", "Category");
    category.addEventListener("change", filter);
    function filter() {
      const query = search.value.toLowerCase().trim();
      const rows = f.transactions.filter(t => (!category.value || t.category === category.value) &&
        [t.description, t.category, t.date, t.account].some(text => text?.toLowerCase().includes(query)));
      entries.replaceChildren(table(["Date", "Description", "Category", "Account", "Amount"], rows, row =>
        [row.date, row.description, row.category, row.account, dollars(row.amount)]));
    }
    filter();
    view = card(heading("Transactions"), box("split", search, category), entries);
  } else if (active === "accounts") {
    view = box("stack", history, accounts, card(heading("All balances"),
      table(["Date", "Account", "Balance"], f.balances, row => [row.date, row.account, dollars(row.balance)])));
  } else if (active === "portfolio") {
    const byDate = rows => [...rows].sort((a, b) => b.date.localeCompare(a.date));
    view = box("stack", card(heading("Holdings by date"),
      table(["Date", "Symbol", "Holding", "Account", "Shares", "Value"], byDate(f.positions),
        row => [row.date, row.symbol, row.name, row.account, row.quantity, dollars(row.value)])),
      card(heading("Lots by date"), table(["Date", "Acquired", "Symbol", "Account", "Shares", "Cost"], byDate(f.lots),
        row => [row.date, row.acquired, row.symbol, row.account, row.quantity, dollars(row.basis)])));
  } else {
    view = box("split", box("stack", summary, card(heading("Categories"),
      table(["Category", "Spending"], categories, row => [row.name, dollars(row.value)]))),
      box("stack", history, accounts));
  }
  return box("stack", title(ctx.config.example ? "Example finances" : "Finance"), nav, view);
}

function sources(ctx) {
  const { events, assignments, cards, news, quotes, zone } = ctx.data;
  const stamp = (ms, allDay) => ms == null ? "" : (allDay ? day : dateTime)(ms, zone);
  const agenda = card(heading("Calendar"), listing(events, event =>
    box("compact", p(event.title), small([stamp(event.start, event.all_day), event.source].filter(Boolean).join("  ·  "))),
  "No saved events."));
  const work = (label, rows) => card(heading(label), listing(rows, row =>
    box("compact", p(row.title), small([row.course, stamp(row.due, row.all_day)].filter(Boolean).join("  ·  "))),
  "Nothing saved here."));
  return box("stack", title("Sources"), small("Saved information in this workspace. These records don’t refresh from their providers."),
    box("split", box("stack", agenda, work("Assignments", assignments), work("Trello", cards)),
      box("stack", card(heading("Reading"), listing(quotes, q => box("compact", p(q.text, "prose"),
        small([q.attribution, q.work].filter(Boolean).join("  ·  "))), "No saved quotes.")),
      card(heading("News"), listing(news, headline,
        "No saved headlines.")))));
}
