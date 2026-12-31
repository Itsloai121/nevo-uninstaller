'use strict';
/* What starts with Windows. */

const startup = (() => {
  let all = [], loaded = false;
  const list = new List({ label: 'Starts with Windows', draw: row, onpick: showCard, onmenu: openMenu });
  const heading = h('p', { class: 'quiet', role: 'status' }, 'Looking');
  const side = card('Chosen startup program');
  const place = h('div', { class: 'mid' }, h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'Starts with Windows'), heading), h('div', { class: 'tools' }, button('Refresh', () => load(), 'plain', ICONS.refresh))), ghosts());
  const page = h('section', { class: 'page split', 'aria-label': 'Starts with Windows' }, place, side);
  const title = e => e.description || e.name;

  function row(e) {
    const flip = e.canSwitch && h('button', { type: 'button', role: 'switch', class: 'flip', 'aria-checked': String(e.on), 'aria-label': `${e.name} starts with Windows`, onclick: () => turn(e) }, h('span', { class: 'knob' }));
    return h('div', {}, icon(e.id, e.name), h('span', { class: 'text' }, h('span', { class: 'name', title: e.name }, own(e.name), e.missing && h('span', { class: 'tag bad' }, 'File is gone')),
      h('span', { class: 'under' }, [e.publisher || 'Maker unknown', e.running ? 'running' : 'not running', e.who === 'everyone' && 'for everyone', !e.canSwitch && 'starts only once'].filter(Boolean).join(', '))), flip);
  }
  async function load() {
    const found = await attempt(() => call('startup'));
    if (!found) { if (!loaded) place.lastChild.replaceWith(nothing(ICONS.warn, 'The list didn\'t open', 'NEVO couldn\'t read what starts with Windows.', button('Try again', load))); return; }
    all = found;
    list.fill(all);
    if (place.lastChild !== list.el) place.lastChild.replaceWith(list.el);
    loaded = true;
    list.show(all.map(e => e.id), () => nothing(ICONS.start, 'Nothing starts with Windows', 'Programs that want to start by themselves show up here.'));
    page.classList.toggle('alone', !all.length);
    const on = all.filter(e => e.on).length;
    heading.textContent = all.length ? `${on} of ${many(all.length, 'program')} switched on` : 'No programs';
    showCard(list.things());
  }
  function showCard(things) {
    const e = things[0];
    if (!e) { side.show(nothing(ICONS.start, 'Pick a program', 'Switch off what you don\'t need right after signing in. Nothing is deleted, and you can switch it on again.')); return; }
    const more = button('More', () => openMenu(e, below(more)), '', ICONS.more);
    side.show([icon(e.id, e.name, true), h('h2', { title: e.name }, own(e.name)), h('p', { class: 'quiet' }, e.publisher || 'Maker unknown'),
      e.missing && will([[ICONS.warn, 'Its program file is gone, so this entry does nothing. You can remove it']]),
      facts([['What', e.description], ['Now', e.running ? 'Running' : 'Not running'], ['Starts for', e.who === 'you' ? 'You' : 'Everyone on this PC'], ['Set in', { registry: 'The registry', once: 'The registry, only once', folder: 'The Startup folder' }[e.source]], ['Command', e.command]])],
    [e.canSwitch && button(e.on ? 'Switch off' : 'Switch on', () => turn(e), 'go wide'), more]);
  }
  async function turn(e) {
    const next = !e.on;
    if (await attempt(async () => { await call('startup-switch', { id: e.id, on: next }); return true; })) say(next ? `${title(e)} starts with Windows again.` : `${title(e)} no longer starts with Windows.`);
    await load();
  }
  function openMenu(e, at) {
    menu(at, [
      e.canSwitch && { text: e.on ? 'Switch off' : 'Switch on', icon: ICONS.start, act: () => turn(e) },
      !e.missing && !e.running && { text: 'Run now', icon: ICONS.play, act: async () => { await attempt(() => call('startup-run', { id: e.id })); setTimeout(load, 700); } },
      e.running && { text: 'Stop it', icon: ICONS.stop, act: () => stop(e) },
      { text: 'Remove', icon: ICONS.bin, act: () => remove(e) },
      '-',
      !e.missing && { text: 'Open its folder', icon: ICONS.folder, act: () => attempt(() => call('open', { what: 'start-folder', start: e.id })) },
      { text: 'Search the web for it', icon: ICONS.search, act: () => attempt(() => call('open', { what: 'search', text: `${e.name} ${e.publisher}` })) },
    ]);
  }
  async function stop(e) {
    const ok = await ask({ title: `Stop ${title(e)}?`, body: h('p', {}, 'The program closes at once. Anything you haven\'t saved in it is lost.'), buttons: [{ text: 'Stop it', main: true }] });
    if (!ok) return;
    await attempt(() => call('startup-stop', { id: e.id }));
    setTimeout(load, 400);
  }
  async function remove(e) {
    const ok = await ask({ title: `Remove ${title(e)} from this list?`, body: h('p', {}, 'It no longer starts with Windows. The program itself stays. You can bring the entry back in Undo.'), buttons: [{ text: 'Remove', main: true }] });
    if (!ok) return;
    const done = await attempt(async () => { await call('startup-remove', { id: e.id }); return true; });
    await load();
    if (done) say(`${title(e)} is off the list.`, { text: 'Open Undo', act: () => goTo('undo') });
  }
  return { page, icon: ICONS.start, title: 'Starts with Windows', enter: load, focus: () => ($('[role=option][tabindex="0"]', list.el) ?? $('button', place)).focus(), refresh: load };
})();
