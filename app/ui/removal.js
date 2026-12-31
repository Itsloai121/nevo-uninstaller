'use strict';
/* A removal: uninstalling, searching, choosing the leftovers, and the result. The steps are run by the program itself. */

const removal = (() => {
  const page = h('section', { class: 'page', 'aria-label': 'Removal' });
  let state = { stage: 'none' }, drawn = '', live = {}, ticked = new Set();
  const STEPS = { uninstalling: 0, still: 0, failed: 0, searching: 1, leftovers: 1, deleting: 1, done: 2 };
  const names = () => state.name ?? state.programs?.map(p => p.name).join(', ') ?? 'the program';
  const act = what => attempt(() => call('removal', typeof what === 'string' ? { do: what } : what));

  when('removal', next => {
    const before = state.stage;
    state = next;
    if (state.stage === 'none') { drawn = ''; if (before !== 'none') { programs.load(); if (current() === 'removal') goTo('programs', true); } return; }
    if (state.stage !== drawn || state.stage === 'uninstalling') { if (state.stage !== drawn) draw(); else people(); }
    if (live.now) live.now.textContent = state.now || ' ';
    if (live.bar) live.bar.style.transform = `scaleX(${state.of ? state.done / state.of : 0})`;
    if (before === 'none' || (before !== state.stage && current() === 'programs')) goTo('removal');
  });

  function draw() {
    drawn = state.stage;
    live = {};
    const steps = h('ol', { class: 'steps' }, ['Uninstall', 'Leftovers', 'Done'].slice(state.forced ? 1 : 0).map((text, i) => h('li', { 'aria-current': i + (state.forced ? 1 : 0) === STEPS[drawn] ? 'step' : null }, text)));
    page.replaceChildren(h('div', { class: 'mid' }, steps, DRAW[drawn]()));
    ($('[data-first]', page) ?? page).focus?.();
  }

  const WORDS = { waiting: 'Waiting', running: 'Its uninstaller is open', gone: 'Uninstalled', stayed: 'Still installed' };
  function people() {
    if (!live.people) return;
    live.people.replaceChildren(...(state.programs ?? []).map(p => h('li', {}, glyph({ gone: ICONS.check, stayed: ICONS.warn, running: ICONS.play }[p.is] ?? ICONS.more), h('span', {}, own(p.name), h('span', { class: 'quiet' }, `: ${WORDS[p.is]}`)))));
  }

  const DRAW = {
    uninstalling() {
      const one = state.programs?.length === 1;
      const w = working(one || !state.programs ? 'Its own uninstaller is open' : 'Uninstalling', state.now, () => act('stop'), 'Stop waiting');
      live.now = w.now;
      live.people = h('ul', { class: 'will' });
      w.now.after(h('p', { class: 'quiet' }, 'Finish it in its own window. NEVO goes on by itself.'), live.people);
      people();
      return w;
    },
    searching() {
      const w = working('Looking for leftovers', state.now, () => act('stop'));
      live.now = w.now;
      return w;
    },
    deleting() {
      live.bar = h('i');
      const w = working('Moving the leftovers into a backup', state.now, null);
      live.now = w.now;
      w.now.before(h('div', { class: 'bar', role: 'progressbar', 'aria-label': 'Deleting' }, live.bar));
      return w;
    },
    still() {
      const one = state.programs.length === 1, ids = state.programs.map(p => p.id);
      return h('div', { class: 'result', role: 'status' }, h('div', { class: 'badge' }, glyph(ICONS.pin)), h('h1', {}, one ? h('span', {}, own(names()), ' is still installed') : 'These programs are still installed'),
        h('ul', { class: 'stayed will' }, state.programs.map(p => h('li', {}, own(p.name), h('span', { class: 'quiet' }, `: ${p.why}`)))),
        h('p', { class: 'quiet' }, 'NEVO stopped here. Nothing was looked for and nothing was deleted.'),
        h('div', { class: 'footbar' }, button('Force remove instead', async () => { await act('close'); attempt(() => call('force', { ids })); }), first(button('Back to programs', () => act('close'), 'go'))));
    },
    failed() {
      return h('div', { class: 'result', role: 'status' }, h('div', { class: 'badge' }, glyph(ICONS.warn)), h('h1', {}, 'That didn\'t work'), h('p', { class: 'quiet' }, state.why),
        h('p', { class: 'quiet' }, 'What was already removed is safe in Undo.'), h('div', { class: 'footbar' }, first(button('Back to programs', () => act('close'), 'go'))));
    },
    leftovers, done,
  };
  const first = el => { el.dataset.first = ''; return el; };

  // ---------- choosing what goes ----------

  const GROUPS = [['Files and folders', ['folder', 'file']], ['Shortcuts', ['shortcut']], ['Registry entries', ['key', 'value']]];

  function leftovers() {
    const items = state.items.filter(i => !settings.keep.some(k => k.toLowerCase() === i.shown.toLowerCase()));
    const stayed = (state.programs ?? []).filter(p => p.is === 'stayed');
    const partly = stayed.length > 0 && h('p', { class: 'quiet' }, `Still installed: ${stayed.map(p => p.name).join(', ')}`);
    if (!items.length) {
      return h('div', { class: 'result', role: 'status' }, h('div', { class: 'badge' }, glyph(ICONS.check)), h('h1', {}, 'No leftovers'), h('p', { class: 'quiet' }, state.forced ? `NEVO found nothing that belongs to ${names()}.` : `${names()} took everything along.`), partly, leftAlone(),
        h('div', { class: 'footbar' }, first(button('Back to programs', () => act('close'), 'go'))));
    }
    ticked = new Set(items.filter(i => i.sure).map(i => i.index));
    const sure = ticked.size, boxes = new Map();
    const go = first(button('', null, 'go')), sum = h('p', { class: 'quiet', role: 'status' });
    const mark = () => {
      for (const [index, box] of boxes) box.setAttribute('aria-checked', ticked.has(index));
      go.replaceChildren(ticked.size ? `Delete ${many(ticked.size, 'leftover')}` : 'Delete');
      go.disabled = !ticked.size;
      const bytes = items.filter(i => ticked.has(i.index)).reduce((s, i) => s + i.bytes, 0);
      sum.textContent = `${ticked.size} of ${items.length} ticked${bytes ? `, ${size(bytes)}` : ''}`;
    };
    const flip = i => { ticked.delete(i.index) || ticked.add(i.index); mark(); };
    const line = i => {
      const box = h('button', { type: 'button', class: 'tick', role: 'checkbox', 'aria-label': i.shown, onclick: e => { e.stopPropagation(); flip(i); } });
      boxes.set(i.index, box);
      const more = h('button', { type: 'button', class: 'more', 'aria-label': `More about ${i.shown}`, onclick: () => options(i, below(more)) }, glyph(ICONS.more));
      const several = (state.programs?.filter(p => p.is === 'gone').length ?? 0) > 1;
      return h('div', { class: 'item', 'data-item': i.shown, oncontextmenu: e => { e.preventDefault(); options(i, { x: e.clientX, y: e.clientY }); } }, box,
        h('div', { class: 'text', onclick: () => { if (!String(getSelection())) flip(i); } }, h('span', { class: 'path' }, own(i.shown)), h('span', { class: 'why' }, i.reason, several && ` (${i.program})`), i.note && h('span', { class: 'note' }, glyph(ICONS.warn), i.note)),
        h('span', { class: 'end number' }, i.bytes ? size(i.bytes) : ''), more);
    };
    const options = (i, at) => menu(at, [
      { text: i.kind === 'key' || i.kind === 'value' ? 'Show in the registry' : 'Show it in its folder', icon: ICONS.folder, act: () => attempt(() => call('open', { what: 'item', scan: state.scan, item: i.index })) },
      { text: 'Always keep this', icon: ICONS.pin, act: async () => { await set('keep', [...settings.keep, i.shown]); draw(); say('NEVO won\'t list this again.', { text: 'Undo', act: async () => { await set('keep', settings.keep.filter(k => k !== i.shown)); draw(); } }); } },
    ]);
    const body = h('div', { class: 'scroll' }, GROUPS.map(([title, kinds]) => {
      const here = items.filter(i => kinds.includes(i.kind)).sort((a, b) => b.sure - a.sure || a.shown.localeCompare(b.shown));
      return here.length > 0 && [h('div', { class: 'group' }, h('h3', {}, title), h('span', { class: 'quiet small' }, String(here.length))), here.map(line)];
    }), leftAlone());
    const remove = async () => {
      const chosen = [...ticked], days = settings.backupDays;
      const ok = await ask({ title: `Delete ${many(chosen.length, 'leftover')}?`, body: h('p', {}, `They go into a backup first. You can bring them back in Undo${days ? ` for ${days} days` : ''}.`), buttons: [{ text: 'Delete', main: true }] });
      if (ok) act({ do: 'delete', items: chosen });
    };
    go.addEventListener('click', remove);
    const view = [h('div', { class: 'head' }, h('div', {}, h('h1', {}, `${many(items.length, 'leftover')} of `, own(names())), h('p', { class: 'quiet' }, sure === items.length ? 'All of them surely belong to it.' : `${sure || 'None'} surely ${sure === 1 ? 'belongs' : 'belong'} to it. Look at the others before you tick them.`), partly),
      h('div', { class: 'tools' }, button('Tick all', () => { items.forEach(i => ticked.add(i.index)); mark(); }, 'plain'), button('Tick sure ones', () => { ticked = new Set(items.filter(i => i.sure).map(i => i.index)); mark(); }, 'plain'), button('Tick none', () => { ticked.clear(); mark(); }, 'plain'))),
      body, h('div', { class: 'footbar' }, sum, button('Keep everything', () => act('close')), go)];
    mark();
    return view;
  }

  const leftAlone = () => state.blocked?.length > 0 && h('details', {}, h('summary', {}, `${many(state.blocked.length, 'thing')} with a similar name ${state.blocked.length === 1 ? 'stays' : 'stay'}`),
    h('ul', { class: 'stayed' }, state.blocked.map(b => h('li', {}, own(b.shown), h('br'), h('span', { class: 'quiet small' }, b.why)))));

  // ---------- the end ----------

  function done() {
    const { removed = [], stayed = [], needsAdmin = [], freed = 0 } = state, all = !stayed.length && !needsAdmin.length;
    const days = settings.backupDays;
    return h('div', { class: 'scroll' }, h('div', { class: 'result', role: 'status' }, h('div', { class: 'badge' }, glyph(all ? ICONS.check : ICONS.warn)),
      h('h1', {}, removed.length ? (all ? h('span', {}, own(names()), ' is gone') : 'Nearly everything is gone') : 'Nothing was deleted'),
      removed.length > 0 && h('p', {}, `${many(removed.length, 'leftover')} deleted, ${size(freed)}.`),
      removed.length > 0 && h('p', { class: 'quiet' }, `You can bring them back in Undo${days ? ` for ${days} days. After that the space is free` : ''}.`),
      stayed.length > 0 && h('div', { class: 'stayed' }, h('h3', {}, `${many(stayed.length, 'thing')} stayed`), h('ul', {}, stayed.map(s => h('li', {}, own(s.shown), h('br'), h('span', { class: 'quiet' }, s.why))))),
      needsAdmin.length > 0 && h('div', { class: 'stayed' }, h('h3', {}, `${many(needsAdmin.length, 'thing')} ${needsAdmin.length === 1 ? 'belongs' : 'belong'} to everyone on this PC`), h('ul', {}, needsAdmin.map(n => h('li', {}, own(state.items.find(i => i.index === n)?.shown ?? ''))))),
      h('div', { class: 'footbar' }, removed.length > 0 && button('Open Undo', async () => { await act('close'); goTo('undo'); }, 'plain'),
        stayed.length > 0 && button('Try again', () => act('again')), needsAdmin.length > 0 && button('Delete them as administrator', () => act('as-admin')),
        first(button('Back to programs', () => act('close'), 'go')))));
  }

  return { page, get active() { return state.stage !== 'none'; }, get stage() { return state.stage; } };
})();
