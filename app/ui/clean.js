'use strict';
/* Junk files, and the traces that browsers, Windows and Office keep. */

const clean = (() => {
  const TABS = { junk: 'Junk files', browser: 'Browsers', windows: 'Windows', office: 'Office' };
  let tab = 'junk', found = null, except = new Set(), traces = null, ticked = new Set(), busy = false;
  const body = h('div', { class: 'mid' }), tabs = h('div', {});
  const page = h('section', { class: 'page', 'aria-label': 'Clean up' }, h('div', { class: 'mid' }, h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'Clean up'), h('p', { class: 'quiet' }, 'Old files and traces that nobody needs any more')), tabs), body));
  body.style.flex = '1';

  function draw() {
    tabs.replaceChildren(choice('What to clean', Object.entries(TABS), tab, value => { tab = value; ticked = new Set(); draw(); tabs.querySelector('[aria-checked=true]').focus(); if (value !== 'junk') look(); }));
    if (tab === 'junk') body.replaceChildren(...[found ? results() : start()].flat()); else drawTraces();
  }

  // ---------- junk ----------

  function start() {
    return h('div', { class: 'scroll' },
      h('div', { class: 'panel' }, h('div', { class: 'setting' }, h('div', {}, h('h3', {}, 'Temporary files, crash reports and error reports'), h('p', { class: 'quiet' }, 'NEVO shows you everything it finds before you delete it.')), button('Search', search, 'go'))),
      h('div', { class: 'panel' }, h('h3', {}, 'Options'),
        toggle('Leave files from the last 24 hours alone', settings.junkLeaveRecent, on => set('junkLeaveRecent', on), 'A program may still need them'),
        toggle('Move junk to the Recycle Bin', settings.junkToBin, on => set('junkToBin', on), 'Off means it is deleted for good')),
      h('div', { class: 'panel' }, h('h3', {}, 'More places to search'), h('p', { class: 'quiet' }, 'In these folders NEVO only looks for files with the names below. * stands for any letters.'),
        chips({ name: 'junkFolders', label: 'Folders or drives', hint: 'D:\\Downloads', pick: () => call('pick-folder'), check: folder => attempt(() => call('folder-problem', { folder })) }),
        chips({ name: 'junkPatterns', label: 'Names that are junk', hint: '*.bak' }), chips({ name: 'junkSkip', label: 'Names to always leave alone', hint: 'important*' })));
  }
  let live = null;
  async function search() {
    live = working('Looking for junk', '', () => call('cancel', { do: 'junk' }));
    body.replaceChildren(live);
    $('button', live).focus();
    found = await attempt(() => call('junk')) ?? null;
    except = new Set();
    live = null;
    if (tab === 'junk') draw();
  }
  when('progress', p => { if (!live) return; if (p.do === 'junk') live.now.textContent = p.now; if (p.do === 'junk-delete') { live.now.textContent = `${p.done} of ${p.of}`; live.bar.style.transform = `scaleX(${p.of ? p.done / p.of : 0})`; } });

  function results() {
    if (!found.files) return nothing(ICONS.check, 'No junk found', settings.junkLeaveRecent ? 'Files from the last 24 hours aren\'t counted. You can change that in the options.' : 'There is nothing to clean here.', button('Back to the options', back));
    const go = button('', remove, 'go'), sum = h('p', { class: 'quiet', role: 'status' }), boxes = new Map(), heads = new Map();
    const groups = Map.groupBy(found.shown.map((j, i) => ({ ...j, i })), j => j.group);
    const mark = () => {
      boxes.forEach((box, i) => box.setAttribute('aria-checked', !except.has(i)));
      heads.forEach((box, name) => box.setAttribute('aria-checked', groups.get(name).every(j => !except.has(j.i))));
      const files = found.files - except.size, bytes = found.bytes - [...except].reduce((s, i) => s + found.shown[i].bytes, 0);
      go.replaceChildren(`Delete ${many(files, 'file')}`);
      go.disabled = !files;
      sum.textContent = `${files.toLocaleString('en')} of ${many(found.files, 'file')} ticked, ${size(bytes)}`;
    };
    const flip = i => { except.delete(i) || except.add(i); mark(); };
    const view = [h('div', { class: 'scroll' }, [...groups].map(([name, files]) => {
      const head = h('button', { type: 'button', class: 'tick', role: 'checkbox', 'aria-label': `All of ${name}`, onclick: () => { const all = files.every(j => !except.has(j.i)); files.forEach(j => all ? except.add(j.i) : except.delete(j.i)); mark(); } });
      heads.set(name, head);
      return [h('div', { class: 'group' }, head, h('h3', {}, name), h('span', { class: 'quiet small' }, `${files.length.toLocaleString('en')}, ${size(files.reduce((s, j) => s + j.bytes, 0))}`)),
        files.map(j => {
          const box = h('button', { type: 'button', class: 'tick', role: 'checkbox', 'aria-label': j.path, onclick: () => flip(j.i) });
          boxes.set(j.i, box);
          return h('div', { class: 'item', 'data-item': j.path }, box, h('div', { class: 'text', onclick: () => { if (!String(getSelection())) flip(j.i); } }, h('span', { class: 'path' }, own(j.path))), h('span', { class: 'end number' }, size(j.bytes)));
        })];
    }), found.files > found.shown.length && h('p', { class: 'quiet group' }, `And ${many(found.files - found.shown.length, 'smaller file')}`)),
    h('div', { class: 'footbar' }, sum, button('Back', back), go)];
    mark();
    return view;
  }
  function back() { found = null; draw(); }

  async function remove() {
    const files = found.files - except.size;
    const ok = await ask({ title: `Delete ${many(files, 'file')}?`, body: h('p', {}, settings.junkToBin ? 'They go to the Recycle Bin, so you can still take them back.' : 'They are deleted for good. This can\'t be undone.'), buttons: [{ text: 'Delete', main: true }] });
    if (!ok) return;
    live = working('Deleting junk', '', () => call('cancel', { do: 'junk-delete' }));
    live.bar = h('i');
    live.now.before(h('div', { class: 'bar' }, live.bar));
    body.replaceChildren(live);
    const done = await attempt(() => call('junk-delete', { scan: found.scan, except: [...except], toBin: settings.junkToBin }));
    live = null;
    found = null;
    if (!done) { draw(); return; }
    body.replaceChildren(h('div', { class: 'result', role: 'status' }, h('div', { class: 'badge' }, glyph(ICONS.check)), h('h1', {}, `${many(done.files, 'file')} deleted`), h('p', {}, settings.junkToBin ? `${size(done.bytes)} moved to the Recycle Bin. Empty it to free the space.` : `${size(done.bytes)} is free again.`),
      done.stayed > 0 && h('p', { class: 'quiet' }, `${many(done.stayed, 'file')} stayed, because a program is using ${done.stayed === 1 ? 'it' : 'them'} or ${done.stayed === 1 ? 'it belongs' : 'they belong'} to everyone on this PC.`), h('div', { class: 'footbar' }, button('Done', draw, 'go'))));
    $('.go', body).focus();
  }

  // ---------- traces ----------

  async function look() {
    traces = null;
    drawTraces();
    traces = await attempt(() => call('traces')) ?? [];
    if (tab !== 'junk') drawTraces();
  }
  function drawTraces() {
    if (!traces) { body.replaceChildren(ghosts()); return; }
    const here = traces.filter(t => t.area === tab);
    const EMPTY = { browser: 'No browser that NEVO knows is installed, or they keep no history.', windows: 'Windows keeps no traces right now.', office: 'Office isn\'t installed, or its lists of recent files are empty.' };
    if (!here.length) { body.replaceChildren(nothing(ICONS.check, 'Nothing to clean', EMPTY[tab])); return; }
    const go = button('', sweep, 'go'), boxes = new Map();
    const mark = () => { boxes.forEach((box, id) => box.setAttribute('aria-checked', ticked.has(id))); go.replaceChildren(ticked.size ? `Clean ${many(ticked.size, 'thing')}` : 'Clean'); go.disabled = !ticked.size; };
    const flip = t => { ticked.delete(t.id) || ticked.add(t.id); mark(); };
    body.replaceChildren(h('div', { class: 'scroll' }, [...Map.groupBy(here, t => t.group)].map(([group, list]) => h('div', { class: 'panel' }, h('h3', {}, group),
      list[0].open && h('p', { class: 'note small' }, `${group} is open. Close it before you clean it.`),
      list.map(t => {
        const box = h('button', { type: 'button', class: 'tick', role: 'checkbox', 'aria-label': `${group}: ${t.title}`, onclick: () => flip(t) });
        boxes.set(t.id, box);
        return h('div', { class: 'item', 'data-item': t.id }, box, h('div', { class: 'text', onclick: () => flip(t) }, h('span', { class: 'path' }, t.title), h('span', { class: 'why' }, t.note)), h('span', { class: 'end number' }, t.bytes ? size(t.bytes) : t.count ? many(t.count, 'entry', 'entries') : ''));
      })))), h('div', { class: 'footbar' }, h('p', { class: 'quiet' }, 'Cleaning traces can\'t be undone.'), go));
    mark();
  }
  async function sweep() {
    const chosen = traces.filter(t => ticked.has(t.id)), open = [...new Set(chosen.filter(t => t.open).map(t => t.group))];
    if (open.length) {
      const again = await ask({ title: `Close ${open.join(' and ')} first`, body: h('p', {}, `${open.join(' and ')} ${open.length === 1 ? 'is' : 'are'} open. Close it, also in the corner next to the clock, then try again. Nothing was cleaned.`), buttons: [{ text: 'Try again', main: true }] });
      if (again) { const keep = ticked; await look(); ticked = new Set([...keep].filter(id => traces.some(t => t.id === id))); drawTraces(); if (ticked.size) sweep(); }
      return;
    }
    const ok = await ask({ title: `Clean ${many(chosen.length, 'thing')}?`, body: [h('ul', { class: 'will' }, chosen.map(t => h('li', {}, glyph(ICONS.check), `${t.group}: ${t.title}`))), h('p', { class: 'quiet', style: null }, h('br'), 'This can\'t be undone.')], buttons: [{ text: 'Clean', main: true }] });
    if (!ok) return;
    body.replaceChildren(working('Cleaning', '', null));
    const done = await attempt(() => call('clean', { ids: chosen.map(t => t.id) }));
    ticked = new Set();
    await look();
    if (!done) return;
    const failed = done.filter(d => !d.ok);
    say(failed.length ? `${done.length - failed.length} of ${done.length} cleaned. ${failed.map(f => `${f.id.replace('/', ', ')}: ${f.why}`).join(' ')}` : `${many(done.length, 'thing')} cleaned.`);
  }
  return { page, icon: ICONS.clean, title: 'Clean up', enter: () => { if (!live) draw(); if (tab !== 'junk') look(); }, focus: () => $('button[aria-checked=true]', tabs)?.focus() };
})();
