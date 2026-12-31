'use strict';
/* Hunter mode: what to do with the window that was caught. */

const hunter = (() => {
  async function start() { await attempt(() => call('hunt')); }

  when('caught', async found => {
    const p = found.program, name = p?.name ?? found.name, on = found.starts.filter(s => s.on && s.canSwitch);
    let act = null;
    const dialogDone = choice => { act = choice; document.querySelector('dialog[open]')?.close(); };
    const line = (text, icon, run) => button(text, () => dialogDone(run), 'wide', icon);
    if (found.picture) pictures.set(`caught:${found.exe}`, found.picture);
    await ask({
      title: name,
      body: [h('div', { class: 'setting' }, icon(`caught:${found.exe}`, name, true), h('div', {}, h('p', {}, p ? 'This window belongs to an installed program.' : found.windows ? 'This window belongs to Windows itself, so it can\'t be removed.' : 'This window\'s program isn\'t in Windows\' list.'), h('p', { class: 'quiet small' }, own(found.title || found.exe)))),
        h('div', { class: 'field' },
          p && line('Uninstall', ICONS.bin, () => programs.confirm([p])),
          !p && !found.windows && line('Force remove', ICONS.warn, () => attempt(() => call('force', { name: found.name, folder: found.folder }))),
          !found.windows && line('Stop it now', ICONS.stop, () => stop(found, name)),
          on.length > 0 && line('Don\'t start it with Windows', ICONS.start, () => off(on, name)),
          p?.location && line('Open its folder', ICONS.folder, () => attempt(() => call('open', { what: 'folder', program: p.id }))),
          line('Search the web for it', ICONS.search, () => attempt(() => call('open', { what: 'search', text: `${name} ${found.publisher ?? ''}` }))))],
      buttons: [{ text: 'Hunt again', main: true }],
    }).then(again => { if (again) act = start; });
    act?.();
  });

  async function stop(found, name) {
    const ok = await ask({ title: `Stop ${name}?`, body: h('p', {}, 'The program closes at once. Anything you haven\'t saved in it is lost.'), buttons: [{ text: 'Stop it', main: true }] });
    if (ok && await attempt(async () => { await call('stop', { pid: found.pid, exe: found.exe }); return true; })) say(`${name} is stopped.`);
  }
  async function off(starts, name) {
    for (const s of starts) if (await attempt(async () => { await call('startup-switch', { id: s.id, on: false }); return true; }) === undefined) return;
    say(`${name} no longer starts with Windows.`, { text: 'Show', act: () => goTo('startup') });
  }
  when('setting', ({ name, value }) => { settings[name] = value; });
  return { start };
})();
