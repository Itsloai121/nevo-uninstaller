'use strict';
/* Apps from the Microsoft Store. */

const store = (() => {
  let all = [], typed = '', loaded = false, withSystem = false;
  const list = new List({ label: 'Store apps', draw: row, onpick: showCard, onopen: things => things.length && remove(things[0]), onmenu: openMenu });
  const box = searchBox('Search by name or maker', text => { typed = text; show(); });
  const heading = h('p', { class: 'quiet', role: 'status' }, 'Looking for your apps');
  const side = card('Chosen app');
  const place = h('div', { class: 'mid' }, h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'Store apps'), heading), h('div', { class: 'tools' }, button('Refresh', () => load(), 'plain', ICONS.refresh))), box, ghosts());
  const page = h('section', { class: 'page split', 'aria-label': 'Store apps' }, place, side);

  function row(a) {
    return h('div', {}, icon(a.id, a.name), h('span', { class: 'text' }, h('span', { class: 'name', title: a.name }, own(a.name), a.system && h('span', { class: 'tag' }, 'Windows')),
      h('span', { class: 'under' }, a.publisher && own(a.publisher), a.publisher && a.installed && ', ', a.installed && month(a.installed * 1000))), h('span', { class: 'end number' }, size(a.bytes)));
  }
  function show() {
    const inList = all.filter(a => withSystem || !a.system), found = inList.filter(a => !typed || finds(typed, a.words));
    list.show(found.map(a => a.id), () => typed ? nothing(ICONS.search, 'Nothing found', `No app or maker has “${typed.trim()}” in its name.`, button('Show all apps', () => box.empty())) : nothing(ICONS.store, 'No Store apps', 'Apps that you get from the Microsoft Store show up here.'));
    heading.textContent = typed ? `${found.length} of ${many(inList.length, 'app')}` : many(inList.length, 'app');
  }
  async function load() {
    const found = await attempt(() => call('store'));
    if (!found) { if (!loaded) place.lastChild.replaceWith(nothing(ICONS.warn, 'The list didn\'t open', 'Windows didn\'t give NEVO the list of apps.', button('Try again', load))); return; }
    const before = new Map(all.map(a => [a.id, a.bytes]));
    all = found.map(a => ({ ...a, bytes: before.get(a.id), words: plain(`${a.name} ${a.publisher}`) }));
    list.fill(all);
    if (place.lastChild !== list.el) place.lastChild.replaceWith(list.el);
    loaded = true;
    show();
    showCard(list.things());
    call('store-pictures').catch(() => {});
  }
  when('progress', p => {
    if (p.do !== 'store-pictures' || !list.items?.has(p.id)) return;
    list.items.get(p.id).bytes = p.bytes;
    if (p.picture) pictures.set(p.id, p.picture);
    list.redraw(p.id);
    if (list.picked.has(p.id)) showCard(list.things());
  });

  function showCard(things) {
    const a = things[0];
    if (!a) {
      side.show([nothing(ICONS.store, 'Pick an app', 'Windows removes Store apps cleanly, so there are no leftovers to look for.')], [toggle('Show Windows\' own apps', withSystem, on => { withSystem = on; show(); }, 'They can\'t be removed')]);
      return;
    }
    const more = button('More', () => openMenu(a, below(more)), '', ICONS.more);
    side.show([icon(a.id, a.name, true), h('h2', { title: a.name }, own(a.name)), h('p', { class: 'quiet' }, [`Version ${a.version}`, size(a.bytes)].filter(Boolean).join(', ')),
      will([a.system ? [ICONS.pin, 'Belongs to Windows, so it can\'t be removed'] : [ICONS.check, 'Windows removes it with its settings'], !a.system && [ICONS.warn, 'This can\'t be undone here. You can get it again from the Store']]),
      facts([['Maker', a.publisher], ['Installed', a.installed && dayOf(a.installed)], ['Folder', a.location]])],
    [!a.system && button('Uninstall', () => remove(a), 'go wide'), more]);
  }
  function openMenu(a, at) {
    const open = what => () => attempt(() => call('open', { what, app: a.id }));
    menu(at, [!a.system && { text: 'Uninstall', icon: ICONS.bin, act: () => remove(a) }, a.location && { text: 'Open its folder', icon: ICONS.folder, act: open('app-folder') }, { text: 'Show in the Store', icon: ICONS.store, act: open('app-store') },
      { text: 'Search the web for it', icon: ICONS.search, act: () => attempt(() => call('open', { what: 'search', text: `${a.name} ${a.publisher}` })) }, { text: 'Copy its name', icon: ICONS.copy, act: async () => { await attempt(() => call('copy', { text: a.name })); say('The name is copied.'); } }]);
  }
  async function remove(a) {
    if (a.system) { say('This app belongs to Windows and can\'t be removed.'); return; }
    const ok = await ask({ title: `Uninstall ${a.name}?`, body: h('p', {}, 'Windows removes the app with its settings. This can\'t be undone here, but you can get the app again from the Store.'), buttons: [{ text: 'Uninstall', main: true }] });
    if (!ok) return;
    const wait = working('Windows is removing it', a.name, null);
    side.show(wait);
    const done = await attempt(async () => { await call('store-remove', { id: a.id }); return true; });
    await load();
    if (done) say(`${a.name} is gone.`);
  }
  return { page, icon: ICONS.store, title: 'Store apps', enter: () => { if (!loaded) load(); }, focus: () => box.input.focus(), refresh: load, search: box };
})();
