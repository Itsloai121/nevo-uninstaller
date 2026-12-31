'use strict';
/* Building blocks: a list, a search box, a switch, a choice, an empty page. */

/**
 * A list that works with mouse and keyboard. Arrows move, Space ticks, Enter opens, Shift+F10 shows the menu.
 * With `several`, Ctrl and Shift pick more than one.
 */
class List {
  constructor({ label, draw, onpick, onopen, onmenu, several = false }) {
    Object.assign(this, { draw, onpick, onopen, onmenu, several });
    this.rows = new Map();
    this.order = [];
    this.picked = new Set();
    this.at = null;
    this.anchor = null;
    this.el = h('div', { class: 'scroll', role: 'listbox', 'aria-label': label, 'aria-multiselectable': several || null });
    this.el.addEventListener('click', e => this.clicked(e));
    this.el.addEventListener('dblclick', e => { const id = this.idOf(e); if (id && !e.target.closest('button,.hit')) this.onopen?.(this.things()); });
    this.el.addEventListener('contextmenu', e => { e.preventDefault(); this.openMenu(this.idOf(e), { x: e.clientX, y: e.clientY }); });
    this.el.addEventListener('keydown', e => this.key(e));
  }

  /** `items` need an `id`. Rows of items that stay the same are used again. */
  fill(items) {
    this.items = new Map(items.map(i => [i.id, i]));
    this.rows = new Map(items.map(i => {
      const row = this.draw(i);
      row.classList.add('row');
      row.dataset.id = i.id;
      row.setAttribute('role', 'option');
      row.tabIndex = -1;
      return [i.id, row];
    }));
    this.picked = new Set([...this.picked].filter(id => this.items.has(id)));
    if (!this.items.has(this.at)) this.at = null;
  }

  /** Shows these items in this order, or what `empty` gives when there are none. */
  show(ids, empty) {
    this.order = ids;
    this.el.replaceChildren(...(ids.length ? ids.map(id => this.rows.get(id)) : [empty()]));
    const hidden = [...this.picked].filter(id => !ids.includes(id));
    hidden.forEach(id => this.picked.delete(id));
    this.mark();
    if (hidden.length) this.onpick?.(this.things());
  }

  redraw(id) {
    const old = this.rows.get(id);
    if (!old) return;
    const row = this.draw(this.items.get(id));
    old.replaceChildren(...row.childNodes);
  }

  things() { return this.order.filter(id => this.picked.has(id)).map(id => this.items.get(id)); }
  idOf(e) { return e.target.closest?.('[role=option]')?.dataset.id; }

  mark() {
    for (const [id, row] of this.rows) {
      row.setAttribute('aria-selected', this.picked.has(id));
      row.tabIndex = -1;
    }
    const first = this.rows.get(this.order.includes(this.at) ? this.at : this.order[0]);
    if (first) first.tabIndex = 0;
  }

  pick(ids, at = ids.at(-1), focus = true) {
    this.picked = new Set(ids);
    this.at = at ?? null;
    this.mark();
    const row = this.rows.get(at);
    if (focus && row) row.focus({ preventScroll: true });
    row?.scrollIntoView({ block: 'nearest' });
    this.onpick?.(this.things());
  }

  toggle(id) {
    const next = new Set(this.picked);
    next.delete(id) || next.add(id);
    this.anchor = id;
    this.pick([...next], id);
  }
  range(to) {
    const [a, b] = [this.order.indexOf(this.anchor ?? this.at ?? to), this.order.indexOf(to)];
    this.pick(this.order.slice(Math.min(a, b), Math.max(a, b) + 1), to);
  }

  clicked(e) {
    const id = this.idOf(e);
    if (!id || e.target.closest('button')) return;
    if (this.several && (e.ctrlKey || e.target.closest('.hit'))) this.toggle(id);
    else if (this.several && e.shiftKey) this.range(id);
    else { this.anchor = id; this.pick([id]); }
  }

  key(e) {
    if (e.target.closest('button,input') || !this.order.length) return;
    const i = this.order.indexOf(this.idOf(e) ?? this.at), last = this.order.length - 1;
    const page = Math.max(1, Math.floor(this.el.clientHeight / 66) - 1);
    const to = { ArrowDown: i + 1, ArrowUp: i < 0 ? 0 : i - 1, Home: 0, End: last, PageDown: i + page, PageUp: i - page }[e.key];
    if (to !== undefined) {
      const id = this.order[Math.max(0, Math.min(last, to))];
      if (this.several && e.shiftKey) { this.anchor ??= this.at ?? id; this.range(id); }
      else { this.anchor = id; this.pick([id]); }
    } else if (e.key === ' ' && this.several) this.toggle(this.idOf(e));
    else if (e.key === ' ') this.pick([this.idOf(e)]);
    else if (e.key === 'Enter' || e.key === 'Delete') {
      if (!this.picked.size) this.pick([this.idOf(e)]);
      this.onopen?.(this.things());
    } else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
      this.openMenu(this.idOf(e), below(e.target));
    } else return;
    e.preventDefault();
  }

  openMenu(id, at) {
    if (!id || !this.onmenu) return;
    if (!this.picked.has(id)) this.pick([id]);
    this.onmenu(this.items.get(id), at);
  }
}

function searchBox(label, act) {
  const input = h('input', { type: 'text', placeholder: label, 'aria-label': label, spellcheck: 'false', autocomplete: 'off' });
  const clear = h('button', { type: 'button', 'aria-label': 'Empty the search box', onclick: () => { empty(); input.focus(); } }, glyph(ICONS.close));
  const empty = () => { input.value = ''; changed(); };
  const changed = () => { clear.hidden = !input.value; act(input.value); };
  clear.hidden = true;
  input.addEventListener('input', changed);
  input.addEventListener('keydown', e => { if (e.key === 'Escape' && input.value) { empty(); e.stopPropagation(); } });
  return Object.assign(h('div', { class: 'search', role: 'search' }, glyph(ICONS.search), input, clear), { input, empty });
}

/** True when every typed word is somewhere in the text. */
const finds = (typed, text) => plain(typed).split(/\s+/).every(word => text.includes(word));

function toggle(text, on, act, under = '') {
  const el = h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': String(!!on) }, h('span', {}, text, under && h('span', { class: 'quiet small', style: null }, h('br'), under)), h('span', { class: 'knob' }));
  el.addEventListener('click', async () => {
    const next = el.getAttribute('aria-checked') !== 'true';
    el.setAttribute('aria-checked', String(next));
    if (await act(next) === false) el.setAttribute('aria-checked', String(!next));
  });
  return el;
}

function choice(label, options, now, act) {
  const el = h('div', { class: 'choice', role: 'radiogroup', 'aria-label': label });
  const pick = value => {
    for (const b of el.children) { const on = b.value === String(value); b.setAttribute('aria-checked', on); b.tabIndex = on ? 0 : -1; }
    el.value = value;
  };
  for (const [value, text] of options) el.append(h('button', { type: 'button', role: 'radio', value: String(value), onclick: () => { pick(value); act?.(value); } }, text));
  el.addEventListener('keydown', e => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = [...el.children], next = all[(all.findIndex(b => b.getAttribute('aria-checked') === 'true') + step + all.length) % all.length];
    next.click();
    next.focus();
  });
  pick(now);
  return el;
}

const nothing = (icon, title, text, ...more) => h('div', { class: 'empty' }, glyph(icon), h('h2', {}, title), h('p', { class: 'quiet' }, text), more);
const ghosts = () => h('div', { class: 'scroll', 'aria-label': 'Loading', role: 'status' }, Array.from({ length: 8 }, () => h('div', { class: 'ghost' })));
const cup = () => h('div', { class: 'cup', 'aria-hidden': 'true' }, h('b'), h('b'), h('b'), h('i'));
function working(title, text, onstop, stopText = 'Stop') {
  const now = h('p', { class: 'quiet now' }, text);
  return Object.assign(h('div', { class: 'working', role: 'status' }, cup(), h('h2', {}, title), now, onstop && button(stopText, onstop)), { now });
}
const facts = pairs => h('dl', { class: 'facts' }, pairs.filter(([, v]) => v).map(([k, v]) => [h('dt', {}, k), h('dd', {}, typeof v === 'string' ? own(v) : v)]));
const will = lines => h('ul', { class: 'will' }, lines.filter(Boolean).map(([icon, text]) => h('li', {}, glyph(icon), h('span', {}, text))));

/** The glass card on the right. Its content slides in when something else is picked. */
function card(label) {
  const el = h('aside', { class: 'card', 'aria-label': label });
  el.show = (inner, foot = []) => el.replaceChildren(h('div', { class: 'inner' }, inner), h('div', { class: 'foot' }, foot));
  return el;
}

/** A list of short texts that can be added to and taken from, such as patterns. */
function chips({ name, label, hint, pick, check }) {
  const el = h('div', { class: 'field' });
  const draw = () => {
    const input = h('input', { type: 'text', placeholder: hint, 'aria-label': label, spellcheck: 'false' });
    const add = async text => {
      text = (text ?? '').trim();
      if (!text) return;
      const problem = settings[name].some(v => v.toLowerCase() === text.toLowerCase()) ? 'This is already in the list.' : await check?.(text);
      if (problem) { say(problem); return; }
      await set(name, [...settings[name], text]);
      draw();
      $('input', el).focus();
    };
    input.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); add(input.value); } });
    el.replaceChildren(h('span', {}, label),
      h('div', { class: 'chips' }, settings[name].map(v => h('span', { class: 'chip' }, own(v), h('button', { type: 'button', 'aria-label': `Remove ${v}`, onclick: async () => { await set(name, settings[name].filter(x => x !== v)); draw(); } }, glyph(ICONS.close))))),
      h('div', { class: 'pair' }, input, button('Add', () => add(input.value)), pick && button('Choose…', async () => add(await attempt(pick)))));
  };
  draw();
  return el;
}
