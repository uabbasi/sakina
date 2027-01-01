import { el, box, title, heading, small, p, card, actions, button, submit, form, input,
  field, select, tabs, item, when, day, time, dateTime, listing } from "./ui.js";
import { knowledge } from "./knowledge.js";
import { guide } from "./guide.js";
import { daybook, checkIn, entries, week, duration } from "./daybook.js";

const pages = new Map([
  ["home", ["Home", home]],
  ["notes", ["Notes", notes]], ["today", ["Today", today]], ["tasks", ["Tasks", tasks]],
  ["ask", ["Chat", ask]], ["daybook", ["Daybook", daybook]],
  ["finance", ["Finance", finance]], ["sources", ["Sources", sources]],
  ["knowledge", ["Knowledge graph", knowledge, "Graph"]], ["settings", ["Settings", settings]],
]);

const main = document.querySelector("main");
const nav = document.querySelector("nav");
const scope = document.querySelector("#scope");
const connection = document.querySelector("#connection");
const quickNote = document.querySelector("#quick-note");
// Keep a capture across in-app navigation only, never in disk-backed browser storage.
let noteDraft;
const alert = document.querySelector("#alert");
const notice = document.querySelector("#notice");
const tokenKey = "sakina.session";
let token = "";
if (location.hash.startsWith("#token=")) {
  const launch = new URLSearchParams(location.hash.slice(1));
  token = launch.get("token");
  history.replaceState(null, "", launch.get("view") === "guide" ? "#guide" : location.pathname);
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
  noteDraft = null;
  quickNote.hidden = true;
  noteVisits.clear();
  askVisits.clear();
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
  if (id === "home") return config.owner;
  return id === "settings" || config.plugins.some(plugin => plugin.id === id && plugin.enabled);
}
const headings = {Calm:"Notes", Pace:"Tasks", Folio:"Learning", Rhythm:"Health", Compass:"Money"};
const sidebar = matchMedia("(min-width: 760px)");
sidebar.addEventListener("change", () => {
  if (current) navigation(current.config, current.route);
});
function switchMode(ctx, mode) {
  if (!ctx?.config.manage_plugins || loading || writing) return;
  if (ctx.config.mode === mode && ctx.route === "home") return;
  if (ctx.dirty && ctx.route !== "ask") {
    return fail(new Error("Finish your changes before switching modes."));
  }
  if (ctx.config.mode === mode) location.hash = "home";
  else ctx.write("mode.set", {mode});
}
function navigation(config, route) {
  document.documentElement.dataset.mode=config.mode;
  const canWriteNotes = !config.read_only && enabled(config, "notes");
  quickNote.hidden = !canWriteNotes || (route === "home" && config.mode !== "Calm");
  if (!canWriteNotes) noteDraft = null;
  quickNote.textContent = noteDraft ? "Resume note" : "New note";
  const links = [];
  const primary = {Pace:"tasks", Folio:"tasks", Rhythm:"daybook", Compass:"finance"}[config.mode] || "notes";
  const grouped = config.manage_plugins && sidebar.matches;
  nav.classList.toggle("modes", grouped);
  if (grouped) {
    const children = {
      Calm: {home:"Today", notes:"All notes"},
      Pace: {home:"Focus", tasks:"All tasks", today:"Day plan"},
      Folio: {home:"Study & practice", tasks:"All tasks", today:"Day plan"},
      Rhythm: {home:"Check in", daybook:"Daybook"},
      Compass: {home:"Monthly plan", finance:"Ledger"},
    };
    for (const [mode, name] of Object.entries(headings)) {
      const active = config.mode === mode;
      links.push(button(name, () => switchMode(current, mode), {"aria-pressed":String(active)}));
      if (!active) continue;
      for (const [id, label] of Object.entries(children[mode])) {
        if (enabled(config, id)) links.push(el("a", {
          class:"child", href:"#"+id, "aria-current":route === id ? "page" : null,
        }, label));
      }
    }
  }
  const order = ["home",primary,"today","notes","tasks"];
  const rank = id => order.includes(id) ? order.indexOf(id) : order.length;
  for (const [id, [label, , short]] of [...pages].sort(([a],[b])=>rank(a)-rank(b))) {
    if (!enabled(config, id)) continue;
    if (grouped && ["home","notes","tasks","today","daybook","finance"].includes(id)) continue;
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
  status(alert, box("bar", p(ctx.route === "notes" && noteDraft ? "The workspace changed. Refresh to review it. Your note stays in this tab." : "This workspace changed. Refresh to review it before saving. Refreshing clears this draft."),
    button("Refresh now", ctx.refresh)));
}
function render(ctx) {
  if (ctx !== current) return;
  status(notice);
  quickNote.hidden = (ctx.route==="home" && ctx.data.mode!=="Calm") || !ctx.editable || !enabled(ctx.config, "notes") || Boolean(ctx.state.composing);
  main.replaceChildren(pages.get(ctx.route)[1](ctx));
  scheduleToday(ctx);
}

// Time passing doesn't change the workspace revision. A suggested block can
// expire without a server event, so check the plan at the next minute boundary.
function scheduleToday(ctx) {
  clearTimeout(todayTimer);
  if (ctx.route === "home" && ctx.data.daybook?.active && !ctx.config.example) {
    const started=performance.now();
    const elapsed=ctx.data.now-ctx.data.daybook.active.start;
    function tickFast() {
      if (!ctx.active) return;
      const ms=elapsed + performance.now()-started;
      main.querySelector(".clock").textContent=duration(ms);
      main.querySelector("progress").value=ms;
      todayTimer=setTimeout(tickFast,60000-ms%60000);
    }
    tickFast();
  }
  if (ctx.route === "home" && ctx.data.focus && !ctx.config.example) {
    const end = ctx.data.focus.Work ?? ctx.data.focus.Break;
    const started = performance.now();
    function tick() {
      if (!ctx.active) return;
      const left = end - ctx.data.now - (performance.now() - started);
      const clock = main.querySelector(".clock");
      if (clock) clock.textContent = left > 0 ? Math.ceil(left/60000)+" min left" : "Session complete";
      if (left > 0) todayTimer = setTimeout(tick, (left % 60000 || 60000) + 50);
      else if (end > ctx.data.now && !ctx.dirty && !ctx.stale) ctx.refresh();
    }
    tick();
  }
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
    refresh() { return load(ctx.guide ? "guide" : route); },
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
      if (route === "home" && ctx.dirty && ["focus.set","tasks.set"].includes(method)) return fail(new Error("Finish adding your task or clear the form first."));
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
        if (route === "home" || method === "mode.set") {
          if (route !== "home") history.pushState(null, "", "#home");
          await load("home");
        } else if (method === "plugin.set") {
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
              button("Refresh now", ctx.refresh)));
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
    const inGuide = requested === "guide" && enabled(config, "today");
    if (inGuide) requested = "today";
    const route = pages.has(requested) && enabled(config, requested)
      ? requested : [...pages.keys()].find(key => enabled(config, key));
    const hash = inGuide ? "#guide" : "#" + route;
    if (location.hash !== hash) history.replaceState(null, "", hash);
    navigation(config, route);
    if (!["settings", "ask"].includes(route) && !(route === "knowledge" && !config.graph)) {
      response = await api(route);
    }
    if (id !== generation) return;
    current = context(route, config, response);
    current.guide = inGuide;
    document.title = (inGuide ? "Guide" : pages.get(route)[0]) + " · Sakina";
    render(current);
    window.scrollTo(0, 0);
    (main.querySelector(".guide") || main).focus({preventScroll: true});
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
    if (!enabled(data, ctx.route) || (ctx.route === "home" && !enabled(data,ctx.data.plugin)) || (ctx.route === "knowledge" && !data.graph) ||
        data.read_only !== ctx.config.read_only ||
        (!ctx.dirty && !ctx.stale && !ctx.state.closed)) return ctx.refresh();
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
  if (!current || event.target.type === "search" || event.target.name === "mode") return;
  current.dirty = current.route !== "home" || [...main.querySelectorAll("form input,form textarea")].some(
    el => ["checkbox","radio"].includes(el.type) ? el.checked : el.value.trim());
});
quickNote.addEventListener("click", async () => {
  if (!current || loading || writing || quickNote.hidden) return;
  if (current.route !== "notes" && current.dirty) {
    fail(new Error("Finish your changes on this page before opening Notes."));
    return;
  }
  if (current.route !== "notes") {
    history.pushState(null, "", "#notes");
    await load("notes");
  }
  if (current?.route === "notes" && !quickNote.hidden) startNote(current);
});
window.addEventListener("beforeunload", event => {
  if (noteDraft) event.preventDefault();
});
// Keep private filenames out of URLs and persisted browser history.
const noteVisits = new Map();
const askVisits = new Map();
window.addEventListener("popstate", () => {
  if (current?.route === "notes" && location.hash === "#notes") {
    current.state.composing = false;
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


function home(ctx) {
  const data = ctx.data;
  const picker = select("mode", Object.entries(headings), data.mode, "Change mode");
  picker.addEventListener("change", () => {
    const mode = picker.value;
    picker.value = data.mode;
    switchMode(ctx, mode);
  });
  const head = box("bar", title(headings[data.mode]), ctx.config.manage_plugins && picker);
  let content;
  if (data.unavailable) content = card(p(data.unavailable));
  else if (data.mode === "Pace" || data.mode === "Folio") content = work(ctx);
  else if (data.mode === "Rhythm") {
    const journal = {...ctx, data:data.daybook};
    const fast = data.daybook.active;
    content = [card(box("bar",heading("This week"),el("a",{href:"#daybook"},fast?"View timer":"Fasting timer")),week(journal.data)),
      checkIn(journal),fast && card(heading("Fasting timer"),p(duration(data.now-fast.start),"clock"),
        el("progress",{max:fast.target_hours*3600000,value:data.now-fast.start,"aria-label":"Fasting time"}),
        small("Target · "+duration(fast.target_hours*3600000))),entries(journal.data, true)];
  } else if (data.mode === "Compass") {
    content = spendingHome(ctx);
  } else {
    function recent(path) {
      return item(path.split("/").at(-1).replace(/\.md$/i,""),null,()=>{
        const visit=crypto.randomUUID();
        noteVisits.set(visit,path);
        history.pushState({visit,fromHome:true},"","#notes");
        load("notes");
      });
    }
    const body = data.daily?.body || "";
    const preview = body.split("\n").map(line => line.trim())
      .findLast(line => line && !/^#{1,6}\s/.test(line) && line !== "---");
    content = [card(heading("Today’s note"), small(day(data.now,data.zone)),
      preview && p(preview.length > 480 ? "…" + preview.slice(-480) : preview, "prose"),
      ctx.editable && actions(button(noteDraft ? "Resume note" : data.daily ? "Continue writing" : "Start writing", async () => {
        history.pushState(null,"","#notes");
        await load("notes");
        if (current?.route === "notes") startNote(current,current.data.find(n=>n.path==="Day "+current.config.day+".md"),true);
      }))),data.recent.length>0 && card(heading("Recent notes"),data.recent.map(recent)),
      data.previous && !data.recent.includes(data.previous.path) && card(heading("Look back"),recent(data.previous.path))];
  }
  return box("stack",head,content,box("actions home-shortcut",el("a",{href:"#settings"},"Privacy and recovery")));
}

function spendingHome(ctx) {
  const {finance, categories} = ctx.data;
  const m = finance.spending;
  const month = new Date(m.month+"-01").toLocaleDateString("en-US",{month:"long",year:"numeric",timeZone:"UTC"});
  const over = m.left?.startsWith("-");
  const edit = ctx.state.budget;
  function budget(show) {
    if (show && ctx.dirty) return fail(new Error("Save your expense or clear the fields first."));
    ctx.dirty = false;
    ctx.state.budget = show;
    ctx.redraw();
    if (show) main.querySelector("[name=limit]").focus();
  }
  const save = amount=>ctx.write("finance.budget",{amount},"Budget updated.");
  const scale = categories.reduce((max,c)=>Math.max(max,Math.abs(Number(c.value))),0.01);
  return [
    card(box("bar",heading(month),ctx.editable && !edit && button(m.budget?"Edit budget":"Set budget",()=>budget(true),{id:"budget-edit"})),
      m.budget ? [
        p(dollars(m.left.replace(/^-/,""))+(over?" over budget":" left"),"clock"),
        el("progress",{max:m.budget,value:Math.max(0,Math.min(Number(m.expense)+Number(m.reserved||0),Number(m.budget))),"aria-label":"Monthly budget used"}),
        p(dollars(m.expense)+" spent of "+dollars(m.budget)),
        Number(m.reserved)>0 && small(dollars(m.reserved)+" reserved for bills, already deducted."),
        small(m.days_left===1?"Last day of the month":m.days_left+" days left, including today")
      ] : [p(dollars(m.expense)+" spent","clock"),small("Set a budget to track how much you have left each month.")],
      m.income!=="0" && small("Income "+dollars(m.income)),
      edit && form(values=>save(values.get("limit")),
        field("Monthly spending limit in USD",input("limit","Monthly budget",{required:true,inputmode:"decimal",pattern:".*[0-9].*",value:m.budget})),
        actions(submit("Save budget"),button("Cancel",()=>budget(false)),m.budget && button("Remove limit",()=>save("off"))))),
    categories.length>0 && card(heading("Where it went"),categories.map(c=>{
      const detail = box("compact");
      const toggle = button([box("bar",c.name || "Uncategorized",el("strong",{},dollars(c.value))),
        el("progress",{"aria-hidden":true,value:Math.abs(Number(c.value)),max:scale})],()=>{
          const open = toggle.getAttribute("aria-expanded")==="false";
          toggle.setAttribute("aria-expanded",String(open));
          detail.replaceChildren(...(open?[table(["Date","Description","Amount"],
            finance.transactions.filter(v=>v.category===c.name),v=>[v.date,v.description,dollars(v.amount)])]:[]));
        },{class:"category-row","aria-expanded":"false"});
      return [toggle,detail];
    })),
    ctx.editable && !edit && card(heading("Record an expense"), form(values =>
      ctx.write("finance.expense", Object.fromEntries(values), "Expense recorded."),
      input("category","Category",{required:true,maxlength:80}),input("amount","Amount in USD",{required:true,inputmode:"decimal"}),submit("Add expense"))),
    el("a",{href:"#finance"},"All months and transactions")];
}

function schoolDays(today, rows, selected, pick, adding) {
  return box("due-strip",Array.from({length:7}, (_,i) => {
    const date = new Date(today+"T00:00:00Z");
    date.setUTCDate(date.getUTCDate()+i);
    const iso = date.toISOString().slice(0,10);
    const count = rows.filter(t=>t.deadline===iso).length;
    const name = date.toLocaleDateString("en-US",{weekday:"short",timeZone:"UTC"});
    return button([name,el("strong",{},date.getUTCDate()),count>0?"•":"\u00a0"],()=>pick(iso),{
      "data-day":iso,"aria-pressed":String(selected===iso),
      "aria-label":(adding?"Set due date to ":"Show study tasks for ")+iso+" · "+count+" due"});
  }));
}

function work(ctx) {
  const {tasks,mode,focus,focus_task,paused_ms,now,zone,assignments=[],day:today}=ctx.data;
  const school=mode==="Folio";
  const paused=paused_ms>0;
  const active=(focus || paused) && tasks.find(t=>t.id===focus_task && !t.done);
  const end=focus?.Work ?? focus?.Break;
  const timer=(action,id)=>ctx.write("focus.set",{action,id});
  const completed=end<=now;
  const rows=tasks.filter(task=>!task.done && task!==active);
  const done=task=>button("Done",()=>ctx.write("tasks.set",{id:task.id,done:true},"Completed."),{"aria-label":"Complete "+task.title});
  const date = new Intl.DateTimeFormat("sv-SE",{timeZone:zone});
  for(const a of assignments) rows.push({...a,deadline:date.format(a.due),imported:true});
  rows.sort((a,b)=>(a.deadline||"9999").localeCompare(b.deadline||"9999"));
  const selected = ctx.state.day;
  const links=el("a",{href:"#tasks",class:"home-shortcut"},"All tasks");
  const taskInput=input("title",school?"Study task":"Task",{required:true,pattern:".*\\S.*",maxlength:school?210:300});
  if (school && ctx.editable && (ctx.state.adding || (!rows.length && !paused && !focus))) {
    const due = input("due","Due date",{type:"date",value:selected});
    const strip = schoolDays(today,rows,selected,iso=>{
      due.value = due.value===iso ? "" : iso;
      due.dispatchEvent(new Event("input",{bubbles:true}));
    },true);
    due.addEventListener("input",()=>[...strip.children].forEach(b=>b.setAttribute("aria-pressed",String(b.dataset.day===due.value))));
    return [card(heading("What do you want to study?"),form(values=>{
      const course=values.get("course").trim();
      if(course.includes(" · "))return ctx.error(new Error("Remove the middle dot from the subject or class name."));
      const title=(course?course+" · ":"")+values.get("title").trim()+(due.value?" due "+due.value:"");
      ctx.write("school.add",{title},"Study task added.");
    },taskInput,input("course","Subject or class (optional)",{maxlength:50}),small("Due date (optional)"),strip,due,
    actions(submit("Add study task"),(rows.length>0 || paused || focus) && button("Cancel",()=>{ctx.state.adding=false;ctx.dirty=false;ctx.redraw();})))),links];
  }
  const groups = new Map();
  const isoAfter=n=>new Date(Date.parse(today)+86400000*n).toISOString().slice(0,10);
  const formatted=iso=>new Date(iso).toLocaleDateString("en-US",{month:"short",day:"numeric",timeZone:"UTC"});
  for (const task of rows) {
    const d=task.deadline;
    if (selected && d!==selected) continue;
    const label=!d?(school?"No due date":"Inbox"):d<today?"Overdue":d===today?"Today":d===isoAfter(1)?"Tomorrow":school?formatted(d):"Upcoming";
    if(!groups.has(label))groups.set(label,[]);
    groups.get(label).push(task);
  }
  function renderTask(task) {
    if(task.imported) return item(task.title,task.course+" · Canvas · "+dateTime(task.due,zone),()=>location.hash="sources");
    let label = task.title.replace(/^School · /,"").replace(/ due \d{4}-\d\d-\d\d$/,"");
    const parts=school?label.split(" · "):[];
    const course=parts.length>1?parts.shift():"";
    if(course)label=parts.join(" · ");
    const meta=[course,task.deadline && "Due "+formatted(task.deadline)].filter(Boolean).join(" · ");
    return box("bar",box("compact",p(label),meta && small(meta),task.next_step && small(task.next_step)),ctx.editable && actions(
      !focus && !paused && button("Focus 25 min",()=>timer("start",task.id)),done(task)));
  }
  const pick=iso=>{ctx.state.day=iso===selected?null:iso;ctx.redraw();};
  return [
    school && card(heading(formatted(today)+" – "+formatted(isoAfter(6))),
      schoolDays(today,rows,selected,pick,false),
      small(rows.filter(t=>t.deadline>=today && t.deadline<isoAfter(7)).length+" due in the next 7 days · "+rows.filter(t=>t.deadline<today).length+" overdue"),
      actions(ctx.editable && button("Add study task",()=>{ctx.state.adding=true;ctx.redraw();},{id:"new-assignment"}),selected && button("All dates",()=>pick(selected)))),
    paused && card(heading(active?.title || "Focus"),
      active?.next_step && small(active.next_step),
      p("Paused · "+Math.ceil(paused_ms/60000)+" min left","clock"),
      ctx.editable && actions(button("Resume",()=>timer("resume")),button("End session",()=>timer("stop")))),
    focus && card(heading(active?.title || (focus.Work?"Focus":"Break")),
      active?.next_step && small(active.next_step),
      p(completed?"Session complete":Math.ceil((end-now)/60000)+" min left","clock"),
      !completed && small("Until "+time(end,zone)),
      ctx.editable && actions(active && done(active), !completed && focus.Work && button("Pause",()=>timer("pause")),completed && focus.Work && button("Break 5 min",()=>timer("break")),
        button("End session",()=>timer("stop")))),
    groups.size>0 && card([...groups].map(([name,items])=>[heading(name),listing(items,renderTask,"")])),
    selected && !groups.size && p("Nothing due on this day."),
    !school && ctx.editable && card(heading("What needs doing?"),form(values=>ctx.write("tasks.add",{title:values.get("title").trim()},"Task added."),
      taskInput,small("For a deadline, end with “due "+today+"”."),submit("Add task"))),
    !school && ctx.editable && !focus && !paused && !rows.length && button("Focus 25 min",()=>timer("start")),
    links];
}

function versions(ctx,note) {
  if (!ctx.config.owner) return null;
  const list=box("compact");
  return box("stack",actions(button("Version history",async()=>{
    try {
      const rows=await ctx.read("notes.history",{path:note.path});
      if(!rows) return;
      list.replaceChildren(rows.length ? box("stack",rows.map((row,i)=>
        el("details",{},el("summary",{},"Version "+(i+1)+" · "+dateTime(row.when,ctx.config.zone)),
          p(row.body,"prose"),ctx.editable && !noteDraft && button("Recover as new note",()=>{
            noteDraft={original:"",body:row.body,title:""};
            startNote(ctx);
          })))):small("No earlier versions saved here."));
    } catch (error) {ctx.error(error);}
  })),list);
}

function settings(ctx) {
  const { config } = ctx;
  const light = document.documentElement.classList.contains("light");
  const names = new Map(config.plugins.map(plugin => [plugin.id, plugin.title]));
  return box("stack", title("Settings"),card(heading("Privacy and recovery"),p(config.read_only?"Read-only session.":"Changes save in the host workspace."),small(config.owner?"Up to 10 earlier Markdown edits stay in the workspace. Open a note and choose Version history to recover a copy. Use the native app for encrypted backups.":"This session is limited to the plugins below. Private version history is unavailable.")),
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
  return box("compact", small(hit.label || hit.path + (hit.line ? "  ·  Line " + hit.line : "")), p(hit.text, "prose"));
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
    if (step) Object.assign(params, {id: step.task.id, start: step.start});
    const message = choice === "prepare" ? "Brief ready." : "Day plan updated.";
    return ctx.write("today.plan", params, ctx.guide ? null : message);
  }
  if (ctx.guide) return guide(ctx, open, choose, path => {
    const visit = crypto.randomUUID();
    noteVisits.set(visit, path);
    history.pushState({visit, fromGuide:true}, "", "#notes");
    load("notes");
  });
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
      box("bar", title("Your day"), el("a", {class:"button", href:"#guide"}, "Open guide")), small((brief_ready ? "Morning brief" : "Today") + "   ·   " + open.length +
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
  return box("stack", history.state?.fromGuide && actions(button("Back to guide", () => history.back())),
    title("Tasks"), capture,
    card(heading("Tasks  ·  " + rows.length), listing(rows, task => box("line",
      ctx.editable && button(task.done ? "Reopen" : "Done", () =>
        ctx.write("tasks.set", {id: task.id, done: !task.done}, task.done ? "Task reopened." : "Task completed.")),
      box("compact grow", p(task.title, task.done ? "done" : ""), task.due != null &&
        small("Due " + (task.all_day ? day : dateTime)(task.due, ctx.config.zone)))),
    "No tasks in this workspace.")));
}

function startNote(ctx, note, daily = false) {
  if (!ctx.active || !ctx.editable || writing) return;
  if (!noteDraft) {
    const body = note?.body || "";
    noteDraft = {
      daily, path: note?.path, original: body, title: daily ? "Day " + ctx.config.day : "",
      body: daily && body && !body.endsWith("\n") ? body + "\n" : body,
    };
  }
  ctx.state.composing = true;
  quickNote.textContent = "Resume note";
  ctx.redraw();
  const field = main.querySelector("textarea[name=body]");
  field.focus();
  field.setSelectionRange(field.value.length, field.value.length);
}

function capture(ctx) {
  const draft = noteDraft;
  const conflict = draft.path && ctx.data.find(n => n.path === draft.path)?.body !== draft.original;
  const body = el("textarea", {
    "aria-label": "Note body", name: "body", placeholder: draft.daily ? "Start writing…" : "Write a note…", rows: 12,
    input: e => { draft.body = e.target.value; },
    keydown(event) {
      if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.isComposing) {
        event.preventDefault();
        event.target.form.requestSubmit();
      }
    },
  }, draft.body);
  const name = !draft.daily && !draft.path && input("title", "Note title", {
    placeholder: "Title (optional)", value: draft.title, input: e => { draft.title = e.target.value; },
  });
  function finish() {
    noteDraft = null;
    quickNote.textContent = "New note";
    ctx.state.composing = false;
    ctx.dirty = false;
  }
  const save = () => {
    if (conflict || body.value.trim() === "" && (draft.daily || !draft.title.trim())) {
      body.focus();
      return fail(new Error("Write something before saving."));
    }
    let text = body.value;
    if (draft.original.includes("\r\n") && !draft.original.replaceAll("\r\n", "").includes("\n")) {
      text = text.replaceAll("\n", "\r\n");
    }
    const params = draft.path ? { path: draft.path, body: text } : { title: draft.title.trim(), body: text };
    ctx.write(draft.path ? "notes.edit" : "notes.create", params, "Note saved.", () => {
      finish();
      if (!draft.path) {
        ctx.state.query = "";
        ctx.state.rediscover = false;
        if (history.state?.visit) history.pushState(null, "", "#notes");
      }
    });
  };
  const close = button("Cancel", () => {
    if ((draft.body !== draft.original || draft.title) && !confirm("Discard your unsaved changes?")) return;
    finish();
    ctx.redraw();
  });
  return box("stack", title(draft.daily ? "Today’s note" : draft.path?.replace(/\.md$/i, "") || "New note"),
    form(save, name, draft.daily && small(draft.title), !draft.daily && !draft.path && small("Without a title, the first line names the file."),
      conflict && p("The original changed. Your draft is still here. Save it as a separate note to keep both.", "warning"),
      body, actions(conflict ? button("Keep as new note", () => {
        draft.daily = false;
        draft.path = null;
        draft.title = "";
        ctx.redraw();
      }) : submit("Save note"), close)));
}

function notes(ctx) {
  if (noteDraft) ctx.dirty = true;
  if (ctx.state.composing && noteDraft) return capture(ctx);
  const path = noteVisits.get(history.state?.visit);
  const note = ctx.data.find(row => row.path === path);
  if (note) {
    const back = history.state?.fromHome?"Back to Home":history.state?.fromGuide ? "Back to guide" : history.state?.fromAsk ? "Back to answer" : "Back to notes";
    const name = note.path.replace(/\.md$/i, "");
    const lines = note.body.split(/\r?\n/);
    if (lines[0] === "# " + name || lines[0] === name) lines.shift();
    return box("stack", box("bar", button(back, () => history.back()),
      ctx.editable && !noteDraft && button("Edit note", () => startNote(ctx, note))),
      title(name), p(lines.join("\n").trimStart(), "prose"),versions(ctx,note));

  }
  const today = ctx.data.find(n => n.path === "Day " + ctx.config.day + ".md");
  const list = box("compact");
  const paths = ctx.data.map(n => n.path.toLowerCase());
  let timer, seq = 0;
  function show(matching, query) {
    list.replaceChildren(listing(matching, n => button([
      n.path.replace(/\.md$/i, ""),
      small([n.modified > 0 && day(n.modified, ctx.config.zone),
        n.body.slice(0, 480).replace(/^---\r?\n[\s\S]*?\n---\r?\n/, "")
          .replace(/^# .+\r?\n/, "").trim().split("\n")[0].slice(0, 100)].filter(Boolean).join(" · ")),
    ], () => {
      const visit = crypto.randomUUID();
      noteVisits.set(visit, n.path);
      history.pushState({ visit }, "");
      ctx.redraw();
      main.focus();
    }, { class: "item", "aria-label": n.path }), query ? "No matching notes." : ctx.state.rediscover ? "Notes appear here after six months without edits." : "No notes in this workspace.", "compact"));
  }
  function filter(query) {
    ctx.state.query = query;
    clearTimeout(timer);
    const request = ++seq;
    const term = query.trim().toLowerCase();
    if (!term && ctx.state.rediscover) {
      const cutoff = new Date();
      const today = cutoff.getDate();
      cutoff.setDate(1);
      cutoff.setMonth(cutoff.getMonth() - 6);
      cutoff.setDate(Math.min(today, new Date(cutoff.getFullYear(), cutoff.getMonth() + 1, 0).getDate()));
      const older = ctx.data.filter(n => n.modified > 0 && n.modified <= cutoff && n.body.trim());
      const offset = older.length ? Math.floor(Date.now() / 86_400_000) % older.length : 0;
      return show(older.slice(offset).concat(older.slice(0, offset)).slice(0, 5), "");
    }
    if (!term) return show(today ? [today, ...ctx.data.filter(n => n !== today)] : ctx.data, "");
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
    ctx.editable && !noteDraft && box("bar", heading("Today’s note"),
      button(today ? "Add a line" : "Start writing", () => startNote(ctx, today, true))),
    ctx.data.length > 0 && input("query", "Find a note", { type: "search", value: ctx.state.query, input: e => filter(e.target.value) }),
    ctx.data.length > 0 && box("bar", small(ctx.state.rediscover ? "Six months or older" : "Recent notes"),
      button(ctx.state.rediscover ? "Back to recent" : "Rediscover", () => {
        ctx.state.query = "";
        ctx.state.rediscover = !ctx.state.rediscover;
        ctx.redraw();
      })),
    list);
}

function ask(ctx) {
  let seq = 0, timer;
  const results = box("stack");
  results.setAttribute("aria-live", "polite");
  const field = input("query", "Ask about notes or your day", { type:"search", required:true,
    input() { schedule(field.value.trim(), 300); } });
  function open(path) {
    const visit = crypto.randomUUID();
    askVisits.set(visit, field.value);
    noteVisits.set(visit, path);
    history.replaceState({ question:visit }, "");
    history.pushState({ visit, fromAsk:true }, "", "#notes");
    load("notes");
  }
  function schedule(query, delay) {
    clearTimeout(timer);
    results.replaceChildren();
    ctx.dirty = Boolean(query);
    const request = ++seq;
    if (query) timer = setTimeout(async () => {
      if (!ctx.active) return;
      try {
        const answer = await ctx.read("ask", { query, grounded:true });
        if (!answer || request !== seq) return;
        const kinds = new Set(answer.sources.map(s => s.kind));
        results.replaceChildren(card(heading(answer.summary), small(answer.scope),
          answer.sources.map((source, i) => box("compact",
            small("[" + (i + 1) + "] " + source.label), p(source.text, "prose"),
            source.path && actions(button("Open note", () => open(source.path),
              {"aria-label":"Open " + source.path})))),
          actions(kinds.has("calendar") && el("a", {href:"#today"}, "Open Today"),
            kinds.has("task") && el("a", {href:"#tasks"}, "Open tasks"))));
      } catch (error) {
        if (request === seq) ctx.error(error);
      }
    }, delay);
  }
  field.value = askVisits.get(history.state?.question) || "";
  if (field.value) schedule(field.value, 0);
  return box("stack", title("Chat"), small("Answers use this workspace. Nothing is sent to a model."),
    card(form(() => schedule(field.value.trim(), 0), field, submit("Ask")),
      enabled(ctx.config, "today") && actions(...["What’s next today?", "What should I prepare for tomorrow?"]
        .map(q => button(q, () => { field.value = q; schedule(q, 0); })))), results);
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
