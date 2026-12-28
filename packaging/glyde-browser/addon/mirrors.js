"use strict";
// Mirrors: every tab of this window at a glance. Pictures are taken here and never leave the browser.
const $ = s => document.querySelector(s);
let tabs = [], sel = 0, me = null, cards = [];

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
  me = await browser.tabs.getCurrent();
  tabs = (await browser.tabs.query({ currentWindow: true })).filter(t => t.id !== me.id);
  const last = tabs.slice().sort((a, b) => b.lastAccessed - a.lastAccessed)[0];
  sel = Math.max(0, tabs.indexOf(last));
  draw("");
  for (const t of tabs) {
    if (t.discarded || !/^(https?|file):/.test(t.url)) continue;
    browser.tabs.captureTab(t.id, { format: "jpeg", quality: 70, scale: 0.35 }).then(src => {
      const c = cards.find(c => c.tab === t);
      if (c) c.shot.replaceWith(Object.assign(el("img", { class: "shot", alt: "" }), { src }));
    }, () => {});
  }
}

function draw(q) {
  q = q.trim().toLowerCase();
  const grid = $("#grid");
  grid.replaceChildren();
  cards = [];
  for (const t of tabs) {
    if (q && !(t.title || "").toLowerCase().includes(q) && !t.url.toLowerCase().includes(q)) continue;
    const shot = el("div", { class: "shot blank", textContent: (host(t.url)[0] || "·").toUpperCase() });
    const icon = el("img", { alt: "" });
    if (t.favIconUrl && /^data:image\//.test(t.favIconUrl)) icon.src = t.favIconUrl; else icon.hidden = true;
    const card = el("button", { class: "m" + (t.lastAccessed === Math.max(...tabs.map(x => x.lastAccessed)) ? " active" : ""),
      onclick: () => go(t) },
      shot, el("div", { class: "cap" }, icon, el("span", { class: "t", textContent: t.title || t.url })),
      el("span", { class: "x btn", textContent: "✕", title: "Close tab", onclick: e => { e.stopPropagation(); close(t); } }));
    grid.append(card);
    cards.push({ tab: t, card, shot });
  }
  sel = Math.min(sel, Math.max(0, cards.length - 1));
  mark();
}
function mark() { cards.forEach((c, i) => c.card.classList.toggle("sel", i === sel)); cards[sel]?.card.scrollIntoView({ block: "nearest" }); }
async function go(t) { await browser.tabs.update(t.id, { active: true }); browser.tabs.remove(me.id); }
async function close(t) {
  await browser.tabs.remove(t.id);
  tabs = tabs.filter(x => x !== t);
  draw($("#q").value);
}
function cols() {
  if (cards.length < 2) return 1;
  const top = cards[0].card.offsetTop;
  const i = cards.findIndex(c => c.card.offsetTop !== top);
  return i < 0 ? cards.length : i;
}

document.addEventListener("keydown", e => {
  const n = cards.length;
  if (e.key === "Escape") {
    e.preventDefault();
    const back = tabs.slice().sort((a, b) => b.lastAccessed - a.lastAccessed)[0];
    back ? go(back) : browser.tabs.remove(me.id);
    return;
  }
  if (!n) return;
  const move = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: cols(), ArrowUp: -cols() }[e.key];
  if (move) { e.preventDefault(); sel = Math.min(n - 1, Math.max(0, sel + move)); mark(); }
  else if (e.key === "Enter") { e.preventDefault(); go(cards[sel].tab); }
  else if (e.key === "Delete") { e.preventDefault(); close(cards[sel].tab); }
});
$("#q").addEventListener("input", e => { sel = 0; draw(e.target.value); });
load();
