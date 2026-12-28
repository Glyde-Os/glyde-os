"use strict";
// Trip log: history grouped into trips. Everything stays in the browser's own history.
const GAP = 45 * 60 * 1000;          // a pause this long ends a trip
const DAYS = 60;
const $ = s => document.querySelector(s);

function part(h) {
  return h < 5 ? "night" : h < 12 ? "morning" : h < 17 ? "afternoon" : h < 22 ? "evening" : "night";
}
function tripName(start) {
  const d = new Date(start), today = new Date();
  const day0 = x => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((day0(today) - day0(d)) / 86400000);
  const p = part(d.getHours());
  if (days === 0) return `Today, ${p}`;
  if (days === 1) return `Yesterday, ${p}`;
  if (days < 7) return d.toLocaleDateString("en-GB", { weekday: "long" }) + " " + p;
  return d.toLocaleDateString("en-GB", { day: "numeric", month: "short" }) + ", " + p;
}
const hm = t => new Date(t).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
function host(u) { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return ""; } }
function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") e.className = v; else if (k.startsWith("on")) e.addEventListener(k.slice(2), v); else e[k] = v;
  }
  for (const k of kids) e.append(k);
  return e;
}

async function load() {
  const items = await browser.history.search({ text: "", startTime: Date.now() - DAYS * 86400000, maxResults: 20000 });
  // One line per page: the address you typed (http://…, no title) and the page it went to count once
  const key = u => u.replace(/^https?:\/\/(www\.)?/, "").replace(/\/$/, "");
  const titled = new Set(items.filter(i => i.title).map(i => key(i.url)));
  const pages = items.filter(i => /^https?:/.test(i.url) && (i.title || !titled.has(key(i.url))))
    .sort((a, b) => a.lastVisitTime - b.lastVisitTime);
  const trips = [];
  let cur = null;
  for (const p of pages) {
    if (!cur || p.lastVisitTime - cur.end > GAP) { cur = { start: p.lastVisitTime, end: p.lastVisitTime, pages: [] }; trips.push(cur); }
    cur.end = p.lastVisitTime;
    cur.pages.push(p);
  }
  return trips.reverse().map(t => {
    t.pages.reverse();
    const hosts = {};
    for (const p of t.pages) { const h = host(p.url); hosts[h] = (hosts[h] || 0) + 1; }
    t.hosts = Object.entries(hosts).sort((a, b) => b[1] - a[1]).slice(0, 3).map(e => e[0]);
    return t;
  });
}

function render(trips, q) {
  const box = $("#trips");
  box.replaceChildren();
  q = q.trim().toLowerCase();
  let shown = 0;
  for (const t of trips) {
    const pages = q ? t.pages.filter(p => (p.title || "").toLowerCase().includes(q) || p.url.toLowerCase().includes(q)) : t.pages;
    if (!pages.length) continue;
    shown++;
    const list = el("ul");
    const draw = n => {
      list.replaceChildren(...pages.slice(0, n).map(p => el("li", {},
        el("a", { href: p.url, onclick: e => { e.preventDefault(); open(p.url, e); } },
          el("span", { class: "when", textContent: hm(p.lastVisitTime) }),
          el("span", { class: "t", textContent: p.title || p.url }),
          el("span", { class: "h", textContent: host(p.url) })))));
    };
    draw(6);
    const card = el("article", { class: "card trip" },
      el("div", { class: "top" },
        el("div", { class: "meta" },
          el("div", { class: "name", textContent: tripName(t.start) }),
          el("div", { textContent: `${hm(t.start)}–${hm(t.end)} · ${t.pages.length} page${t.pages.length > 1 ? "s" : ""}` })),
        el("div", { class: "chips" }, ...t.hosts.map(h => el("span", { class: "chip", textContent: h }))),
        el("button", { class: "go", textContent: "Back on the road", title: "Open this trip's pages again",
          onclick: () => reopen(t) }),
        el("button", { class: "quiet", textContent: "Forget", title: "Remove these pages from your history",
          onclick: () => forget(t, card) })),
      el("div", { class: "line" }), list);
    if (pages.length > 6)
      card.append(el("button", { class: "quiet more", textContent: `Show all ${pages.length}`,
        onclick: e => { draw(pages.length); e.target.remove(); } }));
    box.append(card);
  }
  $("#empty").hidden = shown > 0;
}

async function open(url, e) {
  if (e.ctrlKey || e.metaKey || e.button === 1) browser.tabs.create({ url, active: false });
  else browser.tabs.update({ url });
}
async function reopen(t) {
  const pages = t.pages.slice(0, 12).reverse();
  for (const [i, p] of pages.entries())
    await browser.tabs.create({ url: p.url, active: i === pages.length - 1, discarded: i !== pages.length - 1,
      title: i !== pages.length - 1 ? (p.title || host(p.url)) : undefined });
}
async function forget(t, card) {
  if (!confirm(`Forget ${t.pages.length} page${t.pages.length > 1 ? "s" : ""} from ${tripName(t.start)}?`)) return;
  for (const p of t.pages) await browser.history.deleteUrl({ url: p.url });
  card.remove();
  all = all.filter(x => x !== t);
}

let all = [];
load().then(t => { all = t; render(all, ""); });
$("#q").addEventListener("input", e => render(all, e.target.value));
