'use strict';
/* Small helpers that every page uses. Names of programs come from strangers, so text is only ever put in as text. */

const $ = (selector, root = document) => root.querySelector(selector);

function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (value === null || value === undefined || value === false) continue;
    if (name.startsWith('on')) el.addEventListener(name.slice(2), value);
    else if (name === 'class') el.className = value;
    else el.setAttribute(name, value === true ? '' : value);
  }
  el.append(...children.flat(9).filter(c => c !== null && c !== undefined && c !== false));
  return el;
}
const glyph = code => h('span', { class: 'glyph', 'aria-hidden': 'true' }, String.fromCharCode(code));
const button = (text, onclick, kind = '', icon = null) => h('button', { class: `button ${kind}`, type: 'button', onclick }, icon && glyph(icon), text);

const ICONS = { apps: 0xE71D, store: 0xE719, start: 0xE7E8, clean: 0xEA99, undo: 0xE7A7, settings: 0xE713, hunter: 0xE81D, search: 0xE721, close: 0xE711, refresh: 0xE72C, save: 0xE74E,
  more: 0xE712, folder: 0xE8B7, web: 0xE774, help: 0xE897, registry: 0xE74C, copy: 0xE8C8, repair: 0xE90F, list: 0xE738, bin: 0xE74D, check: 0xE73E, play: 0xE768, stop: 0xE71A, warn: 0xE7BA, pin: 0xE718, update: 0xE895 };

// ---------- talking to the program ----------

async function call(what, about = {}) {
  const answer = await window.pywebview.api.call(what, about);
  if (answer.error) throw new Error(answer.error);
  return answer.data;
}

const listeners = {};
const when = (event, act) => (listeners[event] ??= []).push(act);
window.nevo = { on(batch) { for (const [event, about] of batch) for (const act of listeners[event] ?? []) act(about); } };

/** Runs something and shows why it failed, if it does. */
async function attempt(act) {
  try { return await act(); } catch (error) { say(error.message || 'That did not work.'); return undefined; }
}

let settings = {};
async function set(name, value) {
  settings[name] = value;
  await attempt(() => call('set', { name, value }));
}

// ---------- words ----------

function size(bytes) {
  if (!bytes) return bytes === 0 ? '0 MB' : '';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (bytes >= 1000 && i < 4) { bytes /= 1024; i++; }
  return `${i < 2 || bytes >= 100 ? Math.round(bytes) : bytes.toFixed(1)} ${units[i]}`;
}
const many = (n, one, more = one + 's') => `${n.toLocaleString('en')} ${n === 1 ? one : more}`;
const day = text => new Date(text).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
const month = text => new Date(text).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
const dayOf = seconds => new Date(seconds * 1000).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
const clock = seconds => new Date(seconds * 1000).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
function ago(seconds) {
  const days = Math.floor((Date.now() / 1000 - seconds) / 86400);
  if (days < 1) return 'today';
  if (days < 2) return 'yesterday';
  if (days < 60) return `${days} days ago`;
  if (days < 700) return `${Math.round(days / 30.4)} months ago`;
  return `${Math.round(days / 365)} years ago`;
}
/** A name keeps its own reading direction, so Arabic and English don't mix each other up. */
const own = text => h('bdi', {}, text);
const plain = text => text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase();

const SHADES = ['#8a4d1c', '#2e6f9e', '#6d5a2c', '#4f4a55', '#a2481c', '#3b5a8f', '#4e6b31', '#7b4397', '#9a3b4a', '#2f6f66'];
const pictures = new Map();
function icon(id, name, large = false) {
  const el = h('span', { class: `icon ${large ? 'large' : ''}`, 'data-picture': id, 'aria-hidden': 'true' }, [...name.trim()][0]?.toUpperCase() ?? '?');
  el.style.background = SHADES[[...name].reduce((sum, c) => (sum * 31 + c.codePointAt(0)) >>> 0, 7) % SHADES.length];
  if (pictures.get(id)) fill(el, pictures.get(id));
  return el;
}
function fill(el, picture) {
  el.classList.add('filled');
  el.replaceChildren(h('img', { src: picture, alt: '', draggable: 'false' }));
}
when('picture', ({ id, picture }) => {
  if (!picture || pictures.get(id) === picture) return;
  pictures.set(id, picture);
  for (const el of document.querySelectorAll(`[data-picture="${CSS.escape(id)}"]`)) fill(el, picture);
});

// ---------- messages, questions, menus ----------

function say(text, action = null) {
  const toast = h('div', { class: 'toast' }, h('span', {}, text));
  const leave = () => { toast.classList.add('out'); setTimeout(() => toast.remove(), 300); };
  if (action) toast.append(h('button', { type: 'button', onclick: () => { leave(); action.act(); } }, action.text));
  while ($('#toasts').children.length > 2) $('#toasts').firstChild.remove();
  $('#toasts').append(toast);
  setTimeout(leave, action ? 9000 : 5500);
}

/** Opens a question. Resolves with the value of the pressed button, or null for Cancel and Esc. */
function ask({ title, body = [], buttons, wide = false }) {
  return new Promise(done => {
    const before = document.activeElement;
    let answer = null;
    const dialog = h('dialog', { 'aria-label': title });
    const pick = value => { answer = value; dialog.close(); };
    const row = buttons.map(b => button(b.text, () => { if (!b.check || b.check()) pick(b.value ?? true); }, b.main ? 'go' : ''));
    dialog.append(h('h2', {}, title), ...[body].flat(), h('div', { class: 'buttons' }, button('Cancel', () => pick(null), 'plain'), row));
    if (wide) dialog.style.width = 'min(640px, calc(100vw - 48px))';
    dialog.addEventListener('close', () => { dialog.remove(); before?.isConnected && before.focus(); done(answer); });
    document.body.append(dialog);
    dialog.showModal();
    ($('[autofocus]', dialog) ?? row.at(-1)).focus();
  });
}

let menuOpen = null;
function menu(at, entries) {
  menuOpen?.();
  const before = document.activeElement;
  const el = h('div', { class: 'menu', role: 'menu', popover: 'manual' });
  const close = (back = true) => {
    if (!menuOpen) return;
    menuOpen = null;
    el.remove();
    removeEventListener('pointerdown', outside, true);
    removeEventListener('blur', close);
    if (back && before?.isConnected) before.focus();
  };
  const outside = e => { if (!el.contains(e.target)) close(false); };
  for (const entry of entries.filter(Boolean)) {
    el.append(entry === '-' ? h('hr') : h('button', { type: 'button', role: 'menuitem', tabindex: '-1', onclick: () => { close(); entry.act(); } }, glyph(entry.icon), entry.text));
  }
  el.addEventListener('keydown', e => {
    const all = [...el.querySelectorAll('button')], i = all.indexOf(document.activeElement);
    const go = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key];
    if (go !== undefined) all[(go + all.length) % all.length].focus();
    else if (e.key === 'Escape' || e.key === 'Tab') close();
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  document.body.append(el);
  el.showPopover();
  const box = el.getBoundingClientRect();
  el.style.left = `${Math.max(8, Math.min(at.x, innerWidth - box.width - 8))}px`;
  el.style.top = `${Math.max(8, Math.min(at.y, innerHeight - box.height - 8))}px`;
  menuOpen = close;
  addEventListener('pointerdown', outside, true);
  addEventListener('blur', close);
  $('button', el)?.focus({ preventScroll: true });
}
const below = el => { const b = el.getBoundingClientRect(); return { x: b.left, y: b.bottom + 6 }; };
