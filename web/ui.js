// All record content, including Markdown and plugin captions, is plain text.
// Callers supply the HTML tag and attribute names. Data never supplies a URL.
export function el(tag, attrs, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(attrs || {})) {
    if (value == null || value === false) continue;
    if (typeof value === "function") node.addEventListener(key, value);
    else node.setAttribute(key, value === true ? "" : String(value));
  }
  for (const child of children.flat(Infinity)) {
    if (child != null && child !== false) node.append(child);
  }
  return node;
}
export const box = (name, ...items) => el("div", { class: name }, ...items);
export const title = text => el("h1", {}, text);
export const heading = text => el("h2", {}, text);
export const small = text => el("small", {}, text);
export const p = (text, name) => el("p", { class: name }, text);
export const card = (...items) => el("section", { class: "card" }, ...items);
export const actions = (...items) => box("actions", ...items);
export const button = (text, click, attrs) => el("button", { type: "button", click, ...attrs }, text);
export const submit = text => el("button", { type: "submit" }, text);
export function form(handler, ...items) {
  return el("form", {
    autocomplete: "off",
    submit(event) {
      event.preventDefault();
      handler(new FormData(event.currentTarget));
    },
  }, items);
}
export function input(name, label, attrs) {
  return el("input", { name, "aria-label": label, placeholder: label, ...attrs });
}
export const field = (label, control) => el("label", {}, small(label), control);
export function select(name, options, current, label) {
  return el("select", { name, "aria-label": label, required: true }, options.map(option => {
    const [value, title] = Array.isArray(option) ? option : [option, option];
    return el("option", { value, selected: value === current }, title);
  }));
}
export function tabs(label, choices, active, pick) {
  return el("div", { role: "group", "aria-label": label, class: "tabs" },
    choices.map(([id, name]) => button(name, () => pick(id), { "aria-pressed": String(active === id) })));
}
export function item(name, caption, click, current = false) {
  return button([name, caption && small(caption)], click, { class: "item", "aria-current": current ? "true" : null });
}
export function when(ms, zone, options) {
  if (ms == null) return "";
  return new Intl.DateTimeFormat("en-US", { timeZone: zone || undefined, ...options }).format(ms);
}
export const time = (ms, zone) => when(ms, zone, { hour: "numeric", minute: "2-digit" });
export const day = (ms, zone) => when(ms, zone, { month: "short", day: "numeric", year: "numeric" });
export const dateTime = (ms, zone) => ms == null ? "" : day(ms, zone) + "  ·  " + time(ms, zone);
export const isoDayFormat = zone => new Intl.DateTimeFormat("sv-SE", {
  timeZone: zone || undefined, year: "numeric", month: "2-digit", day: "2-digit",
});

// Keep a large ledger or graph from mounting thousands of DOM rows at once.
export function listing(rows, render, empty, className = "list", size = 50) {
  if (!rows.length) return small(empty);
  const container = box(className);
  let start = 0;
  function next() {
    const chunk = rows.slice(start, start + size);
    container.append(...chunk.map(render));
    start += chunk.length;
    if (start < rows.length) {
      container.append(button("Show more", event => {
        event.currentTarget.remove();
        next();
      }));
    }
  }
  next();
  return container;
}
