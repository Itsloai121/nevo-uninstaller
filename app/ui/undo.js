'use strict';
/* Removals that can be brought back. */

const undo = (() => {
  let all = [], loaded = false;
  const KIND = { leftovers: 'Leftovers', startup: 'Startup entry', entry: 'Line in the list of programs' };
  const list = new List({ label: 'Removals', draw: row, onpick: showCard, onopen: things => things.length && bring(things[0]) });
  const heading = h('p', { class: 'quiet', role: 'status' }, '');
  const side = card('Chosen removal');
  const place = h('div', { class: 'mid' }, h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'Undo a removal'), heading)), ghosts());
  const page = h('section', { class: 'page split', 'aria-label': 'Undo a removal' }, place, side);

  const amount = b => [b.files && many(b.files, 'file or folder', 'files and folders'), b.registry && many(b.registry, 'registry entry', 'registry entries')].filter(Boolean).join(', ');
  function row(b) {
    return h('div', {}, icon(b.id, b.name), h('span', { class: 'text' }, h('span', { class: 'name', title: b.name }, own(b.name)), h('span', { class: 'under' }, `${dayOf(b.created)}, ${clock(b.created)}, ${KIND[b.kind] ?? 'Removal'}`)), h('span', { class: 'end number' }, b.bytes ? size(b.bytes) : ''));
  }
  async function load() {
    const found = await attempt(() => call('backups'));
    if (!found) { if (!loaded) place.lastChild.replaceWith(nothing(ICONS.warn, 'The list didn\'t open', 'NEVO couldn\'t read its backups.', button('Try again', load))); return; }
    all = found;
    list.fill(all);
    if (place.lastChild !== list.el) place.lastChild.replaceWith(list.el);
    loaded = true;
    list.show(all.map(b => b.id), () => nothing(ICONS.undo, 'Nothing to bring back', 'When you delete leftovers with NEVO, they wait here in case you need them again.'));
    const bytes = all.reduce((s, b) => s + b.bytes, 0);
    page.classList.toggle('alone', !all.length);
    heading.textContent = all.length ? `${many(all.length, 'backup')}, ${size(bytes)}. ${settings.backupDays ? `Each is deleted after ${settings.backupDays} days.` : 'They stay until you delete them.'}` : '';
    showCard(list.things());
  }
  function showCard(things) {
    const b = things[0];
    if (!b) { side.show(nothing(ICONS.undo, 'Pick a removal', 'You will see what is in it before you bring it back.')); return; }
    const until = settings.backupDays && b.created + settings.backupDays * 86400;
    side.show([icon(b.id, b.name, true), h('h2', { title: b.name }, own(b.name)), h('p', { class: 'quiet' }, amount(b)),
      facts([['Removed', `${dayOf(b.created)}, ${clock(b.created)}`], ['Kept until', until && dayOf(until)], ['Size', b.bytes ? size(b.bytes) : '']]),
      h('ul', { class: 'stayed' }, b.things.map(t => h('li', { class: 'small' }, own(t))))],
    [button('Bring back', () => bring(b), 'go wide'), button('Delete this backup', () => remove(b), 'plain')]);
  }
  async function bring(b) {
    side.show(working('Bringing it back', '', null));
    const done = await attempt(() => call('restore', { id: b.id }));
    await load();
    if (!done) return;
    if (!done.stayed.length) { say(`${b.name} is back where it was.`); return; }
    await ask({ title: `${done.back} back, ${done.stayed.length} not`, body: h('ul', { class: 'stayed' }, done.stayed.map(s => h('li', {}, own(s.shown), h('br'), h('span', { class: 'quiet' }, s.why)))), buttons: [{ text: 'OK', main: true }] });
  }
  async function remove(b) {
    const ok = await ask({ title: `Delete the backup of ${b.name}?`, body: h('p', {}, 'Its files are gone for good after this. It can\'t be undone.'), buttons: [{ text: 'Delete backup', main: true }] });
    if (!ok) return;
    if (await attempt(async () => { await call('delete-backup', { id: b.id }); return true; })) say('The backup is deleted.');
    load();
  }
  return { page, icon: ICONS.undo, title: 'Undo a removal', enter: load, focus: () => ($('[role=option][tabindex="0"]', list.el) ?? page).focus?.(), refresh: load };
})();
