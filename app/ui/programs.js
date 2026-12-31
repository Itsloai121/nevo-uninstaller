'use strict';
/* The list of installed programs, and the card that says what will happen. */

const programs = (() => {
  let all = [], typed = '', loaded = false, folderSizes = new Map();
  const SORTS = { name: ['Name', false], size: ['Size', true], date: ['Date', true], opened: ['Last opened', false] };
  const byName = (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true });
  const ORDER = {
    name: byName,
    size: (a, b) => (a.bytes ?? -1) - (b.bytes ?? -1),
    date: (a, b) => a.installed.localeCompare(b.installed),
    opened: (a, b) => (a.lastOpened ?? Infinity) - (b.lastOpened ?? Infinity),
  };

  const list = new List({ label: 'Programs', several: true, draw: row, onpick: showCard, onopen: things => things.length && confirm(things), onmenu: openMenu });
  const box = searchBox('Search by name or maker', text => { typed = text; show(); });
  const heading = h('p', { class: 'quiet', role: 'status' }, 'Looking for your programs');
  const sorts = h('div', { class: 'sorts', role: 'group', 'aria-label': 'Sort by' });
  const side = card('Chosen program');
  const place = h('div', { class: 'mid' });
  const page = h('section', { class: 'page split', 'aria-label': 'Programs' }, place, side);
  const refreshButton = button('Refresh', () => load(true), 'plain', ICONS.refresh);
  place.append(
    h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'What should go?'), heading),
      h('div', { class: 'tools' }, button('Not in the list?', byHand, 'plain', ICONS.search), button('Save list', save, 'plain', ICONS.save), refreshButton)),
    box, sorts, ghosts());

  function row(p) {
    const tags = [p.broken && h('span', { class: 'tag bad' }, 'Broken'), p.kind === 'system' && h('span', { class: 'tag' }, 'System'), p.kind === 'update' && h('span', { class: 'tag' }, 'Update')];
    return h('div', {}, h('span', { class: 'hit', title: 'Tick' }, h('span', { class: 'tick' })), icon(p.id, p.name),
      h('span', { class: 'text' }, h('span', { class: 'name', title: p.name }, own(p.name), tags), h('span', { class: 'under' }, under(p))),
      h('span', { class: 'end number' }, size(p.bytes)));
  }
  function under(p) {
    const when = settings.sort.by === 'opened' ? (p.lastOpened ? `opened ${ago(p.lastOpened)}` : 'Windows has no note of it being opened') : p.installed && month(p.installed);
    return [p.publisher && own(p.publisher), p.publisher && when && ', ', when || (p.version && !p.publisher && `Version ${p.version}`)];
  }

  function sortButtons() {
    const { by, down } = settings.sort;
    sorts.replaceChildren(h('span', {}, 'Sort by'), ...Object.entries(SORTS).map(([key, [text, startDown]]) => h('button', {
      type: 'button', 'aria-pressed': String(by === key), 'data-sort': key,
      onclick: async () => {
        settings.sort = { by: key, down: by === key ? !down : startDown };
        all.forEach(p => list.redraw(p.id));
        show();
        sorts.querySelector(`[data-sort=${key}]`).focus();
        await set('sort', settings.sort);
      },
    }, text, by === key && ` ${down ? '↓' : '↑'}`, by === key && h('span', { hidden: true }, down ? 'down' : 'up'))));
  }

  const visible = () => all.filter(p => settings.showSystem || p.kind === 'program');

  function show() {
    sortButtons();
    const inList = visible(), turn = settings.sort.down ? -1 : 1, order = ORDER[settings.sort.by];
    const found = inList.filter(p => !typed || finds(typed, p.words));
    // What nobody knows (no size, never opened) goes last, whichever way the list is turned.
    const known = { size: p => p.bytes != null, date: p => p.installed, opened: p => p.lastOpened }[settings.sort.by] ?? (() => true);
    found.sort((a, b) => !!known(b) - !!known(a) || turn * order(a, b) || byName(a, b));
    list.show(found.map(p => p.id), () => typed
      ? nothing(ICONS.search, 'Nothing found', `No program or maker has “${typed.trim()}” in its name.`, button('Show all programs', () => box.empty()), button('Look for it on the disk', byHand, 'plain'))
      : nothing(ICONS.apps, 'No programs here', 'Windows has no installed programs in its list. If you miss one, look for it by name.', button('Look by name', byHand)));
    const total = inList.reduce((sum, p) => sum + (p.bytes ?? 0), 0);
    heading.textContent = typed ? `${found.length.toLocaleString('en')} of ${many(inList.length, 'program')}` : `${many(inList.length, 'program')}${total ? `, ${size(total)}` : ''}`;
  }

  async function load(again = false) {
    refreshButton.disabled = true;
    const found = await attempt(() => call('programs'));
    refreshButton.disabled = false;
    if (!found) {
      if (!loaded) place.lastChild.replaceWith(nothing(ICONS.warn, 'The list didn\'t open', 'NEVO couldn\'t read your programs.', button('Try again', () => load())));
      return;
    }
    all = found.map(p => ({ ...p, bytes: p.bytes ?? folderSizes.get(p.id) ?? null, words: plain(`${p.name} ${p.publisher}`) }));
    list.fill(all);
    if (place.lastChild !== list.el) place.lastChild.replaceWith(list.el);
    loaded = true;
    show();
    showCard(list.things());
    if (again) say('The list is up to date.');
  }
  when('size', ({ id, bytes }) => {
    folderSizes.set(id, bytes);
    const p = all.find(x => x.id === id);
    if (!p) return;
    p.bytes = bytes;
    list.items.get(id).bytes = bytes;
    list.redraw(id);
    later();
  });
  let waiting = 0;
  function later() { clearTimeout(waiting); waiting = setTimeout(() => { if (settings.sort.by !== 'size') show(); else if (document.activeElement !== list.el) show(); if (list.picked.size) showCard(list.things()); }, 400); }

  // ---------- the card ----------

  let shown = '';
  function showCard(things) {
    const key = things.map(p => `${p.id}${p.bytes}`).join();
    if (key === shown && side.children.length) return;
    shown = key;
    if (!things.length) {
      side.show(nothing(ICONS.apps, 'Pick a program', 'Here you will see what NEVO does with it, before anything happens.'));
    } else if (things.length === 1) {
      const p = things[0], more = button('More', () => openMenu(p, below(more)), '', ICONS.more);
      side.show([icon(p.id, p.name, true), h('h2', { title: p.name }, own(p.name)), h('p', { class: 'quiet' }, [p.version && `Version ${p.version}`, size(p.bytes)].filter(Boolean).join(', ')),
        will([p.broken ? [ICONS.warn, 'Its uninstaller is missing, so NEVO removes it without'] : [ICONS.play, 'Runs its own uninstaller'], [ICONS.search, 'Looks for files and settings it leaves behind'], [ICONS.undo, 'Keeps a backup, so you can bring them back'],
          p.allUsers && [ICONS.warn, 'Installed for everyone on this PC, so Windows may ask for your OK']]),
        facts([['Maker', p.publisher], ['Installed', p.installed && day(p.installed)], ['Last opened', p.lastOpened && ago(p.lastOpened)], ['Folder', p.location], ['Note', p.comment], ['Uninstaller', p.command]])],
      [button(p.broken ? 'Force remove' : 'Uninstall', () => confirm([p]), 'go wide'), more]);
    } else {
      const total = things.reduce((sum, p) => sum + (p.bytes ?? 0), 0);
      side.show([h('h2', {}, `${things.length} programs`), h('p', { class: 'quiet' }, total ? size(total) : ''), h('ul', { class: 'will' }, things.map(p => h('li', {}, icon(p.id, p.name), h('span', { style: null }, own(p.name))))),
        will([[ICONS.play, 'Their uninstallers run one after another'], [ICONS.search, 'All leftovers are shown together at the end'], [ICONS.undo, 'Everything goes into one backup']])],
      [button(`Uninstall ${things.length} programs`, () => confirm(things), 'go wide'), button('Pick none', () => list.pick([], list.at), 'plain')]);
    }
  }

  function openMenu(p, at) {
    if (list.picked.size > 1 && list.picked.has(p.id)) {
      const things = list.things();
      menu(at, [{ text: `Uninstall ${things.length} programs`, icon: ICONS.bin, act: () => confirm(things) }, { text: 'Pick none', icon: ICONS.close, act: () => list.pick([], list.at) }]);
      return;
    }
    const open = what => () => attempt(() => call('open', { what, program: p.id }));
    menu(at, [
      !p.broken && { text: 'Uninstall', icon: ICONS.bin, act: () => confirm([p]) },
      { text: 'Force remove', icon: ICONS.warn, act: () => force(p) },
      p.canChange && { text: 'Change or repair', icon: ICONS.repair, act: () => attempt(() => call('change', { id: p.id })) },
      { text: 'Remove from list only', icon: ICONS.list, act: () => dropEntry(p) },
      '-',
      p.location && { text: 'Open its folder', icon: ICONS.folder, act: open('folder') },
      p.website && { text: 'Open its website', icon: ICONS.web, act: open('website') },
      p.help && { text: 'Open its help page', icon: ICONS.help, act: open('help') },
      p.updates && { text: 'Look for updates', icon: ICONS.update, act: open('updates') },
      { text: 'Search the web for it', icon: ICONS.search, act: () => attempt(() => call('open', { what: 'search', text: `${p.name} ${p.publisher}` })) },
      { text: 'Show in the registry', icon: ICONS.registry, act: open('registry') },
      { text: 'Copy its name', icon: ICONS.copy, act: async () => { await attempt(() => call('copy', { text: p.name })); say('The name is copied.'); } },
    ]);
  }

  // ---------- questions before something happens ----------

  const DEPTHS = { quick: 'Its own folder, shortcuts and settings with its exact name.', normal: 'Also its maker\'s folder, services, file types and traces in Windows. Good for most programs.', deep: 'Also a closer look at every place programs use. Takes longer and finds more things that only might belong to it.' };

  async function confirm(things) {
    if (things.length === 1 && things[0].broken) return force(things[0]);
    const system = things.filter(p => p.kind !== 'program');
    const explain = h('p', { class: 'quiet small' }, DEPTHS[settings.depth]);
    const depth = choice('How deep to search', [['quick', 'Quick'], ['normal', 'Normal'], ['deep', 'Deep']], settings.depth, value => { explain.textContent = DEPTHS[value]; });
    let quiet = settings.quiet;
    const canQuiet = things.filter(p => p.hasQuiet).length;
    const ok = await ask({
      title: things.length === 1 ? `Uninstall ${things[0].name}?` : `Uninstall ${things.length} programs?`,
      body: [
        system.length > 0 && h('p', { class: 'tag bad', style: null }, system.length === 1 && things.length === 1 ? 'Careful: this is a part of Windows or of another program' : `Careful: ${many(system.length, 'of them is a part', 'of them are parts')} of Windows or of other programs`),
        h('p', {}, things.length === 1 ? 'Its own uninstaller opens first. After that NEVO looks for what it left behind, and asks before it deletes any of it.' : 'Their uninstallers open one after another. After that NEVO looks for what they left behind, and asks before it deletes any of it.'),
        h('div', { class: 'field' }, h('span', {}, 'How deep to search'), depth, explain),
        canQuiet > 0 && toggle('Without questions from the program', quiet, value => { quiet = value; }, canQuiet < things.length ? `${canQuiet} of ${things.length} programs can do this` : ''),
      ].filter(Boolean),
      buttons: [{ text: 'Uninstall', main: true }],
    });
    if (ok) attempt(() => call('uninstall', { ids: things.map(p => p.id), depth: depth.value, quiet }));
  }

  async function force(p) {
    const ok = await ask({
      title: `Force remove ${p.name}?`,
      body: [h('p', {}, p.broken ? 'Its uninstaller is missing, so NEVO can\'t run it.' : 'This skips its own uninstaller. Try the normal uninstall first, because the program knows best how to leave.'),
        h('p', {}, 'NEVO searches deep for everything that belongs to it, and shows it to you before anything is deleted.')],
      buttons: [{ text: 'Search', main: true }],
    });
    if (ok) attempt(() => call('force', { ids: [p.id] }));
  }

  async function byHand() {
    const name = h('input', { type: 'text', id: 'force-name', autofocus: true, spellcheck: 'false' }), folder = h('input', { type: 'text', id: 'force-folder', spellcheck: 'false' });
    if (typed) name.value = typed.trim();
    const wrong = h('p', { class: 'small', role: 'alert' });
    const ok = await ask({
      title: 'Remove a program that isn\'t in the list',
      body: [h('p', {}, 'NEVO searches deep for everything with this name, and shows it to you before anything is deleted.'),
        h('label', { class: 'field' }, 'Name of the program', name),
        h('div', { class: 'field' }, h('label', { for: 'force-folder' }, 'Its folder, if you know it'), h('div', { class: 'pair' }, folder, button('Choose…', async () => { const f = await attempt(() => call('pick-folder')); if (f) folder.value = f; }))), wrong],
      buttons: [{ text: 'Search', main: true, check: () => {
        const fine = name.value.trim().length >= 3 || folder.value.trim();
        if (!fine) { wrong.textContent = 'Type at least 3 letters of the name, or choose its folder.'; name.focus(); }
        return fine;
      } }],
    });
    if (ok) attempt(() => call('force', { name: name.value, folder: folder.value }));
  }

  async function dropEntry(p) {
    const ok = await ask({ title: `Remove ${p.name} from the list?`, body: h('p', {}, 'Only its line in Windows\' list goes. The program itself stays on your PC. You can bring the line back in Undo.'), buttons: [{ text: 'Remove from list', main: true }] });
    if (!ok || await attempt(() => call('remove-entry', { id: p.id })) === undefined) return;
    await load();
    say(`${p.name} is off the list.`, { text: 'Open Undo', act: () => goTo('undo') });
  }

  async function save() {
    const as = choice('Save as', [['txt', 'Text'], ['csv', 'Excel table'], ['html', 'Web page']], settings.exportAs);
    const ok = await ask({ title: 'Save the list of programs', body: [h('p', {}, typed ? 'Saves the programs that your search found.' : 'Good to have before you set up a PC again.'), as], buttons: [{ text: 'Choose where', main: true }] });
    if (!ok) return;
    settings.exportAs = as.value;
    const file = await attempt(() => call('export', { as: as.value, ids: list.order }));
    if (file) say(`Saved as ${file}`);
  }

  return { page, icon: ICONS.apps, title: 'Programs', load, show, confirm, force, save, focus: () => box.input.focus(), search: box, enter: () => { if (loaded) show(); }, get loaded() { return loaded; } };
})();
