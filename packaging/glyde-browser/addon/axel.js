"use strict";
// AXEL in the sidebar: questions about the page you're on. The page text is read and sent
// to Claude (through Glyde's small helper, os.glyde.axel) only when you ask.
const $ = s => document.querySelector(s);
const CHIPS = [["Summarise", "Summarise this page."],
  ["Key points", "What are the key points of this page?"],
  ["Explain simply", "Explain this page simply, as to a smart friend who is new to the topic."],
  ["In English", "Translate the main content of this page into English."]];
const PAGE_TEXT = "(document.title || '') + '\\n' + location.href + '\\n\\n' + ((document.body && document.body.innerText) || '').slice(0, 24000)";
const talks = new Map();     // tab id -> [[question, answer]], kept only while the browser runs
let busy = false, tabId = null;

function el(tag, cls, text) { const e = document.createElement(tag); e.className = cls; e.textContent = text; return e; }

function render() {
  const log = $("#log"), talk = talks.get(tabId) || [];
  log.replaceChildren();
  if (!talk.length) log.append(el("p", "dim", "Ask about the page you're on."));
  for (const [q, a] of talk) {
    log.append(el("div", "q", q));
    log.append(el("div", a == null ? "a wait" : "a", a == null ? "…" : a));
  }
  log.scrollTop = 1e9;
}

async function ask(q) {
  q = q.trim();
  if (!q || busy) return;
  const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
  if (!tab) return;
  tabId = tab.id;
  const talk = talks.get(tab.id) || [];
  talks.set(tab.id, talk);
  const history = talk.filter(t => t[1]).map(([a, b]) => `Driver: ${a}\nAXEL: ${b}\n\n`).join("");
  talk.push([q, null]);
  busy = true;
  $("#scan").classList.add("on");
  render();
  let page = `${tab.title || ""}\n${tab.url}`;
  try { [page] = await browser.tabs.executeScript(tab.id, { code: PAGE_TEXT }); } catch { /* Glyde's own pages: title and address only */ }
  let answer;
  try {
    const r = await browser.runtime.sendNativeMessage("os.glyde.axel", { q, page: String(page || ""), history });
    answer = r.answer || r.error || "No answer came back.";
  } catch (e) {
    answer = "I can't reach Glyde's AXEL helper. " + (e.message || "");
  }
  talk[talk.length - 1][1] = answer;
  busy = false;
  $("#scan").classList.remove("on");
  render();
}

for (const [label, q] of CHIPS) {
  const b = document.createElement("button");
  b.textContent = label;
  b.addEventListener("click", () => ask(q));
  $("#chips").append(b);
}
$("#q").addEventListener("keydown", e => {
  if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); const q = e.target.value; e.target.value = ""; ask(q); }
});
browser.tabs.onActivated.addListener(({ tabId: id }) => { tabId = id; render(); });
browser.tabs.onRemoved.addListener(id => talks.delete(id));
browser.tabs.query({ active: true, currentWindow: true }).then(([t]) => { tabId = t && t.id; render(); $("#q").focus(); });
