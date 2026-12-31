'use strict';
/* Puts the pages together: the side menu, moving between pages, shortcuts, light and dark, and closing. */

const PAGES = { programs, store, startup, clean, undo, settings: settingsPage };
const ORDER = [...Object.keys(PAGES)];
let here = null;
const current = () => here;

function goTo(name, back = null) {
  if (name === 'programs' && removal.active) name = 'removal';
  const page = name === 'removal' ? removal : PAGES[name], tab = name === 'removal' ? 'programs' : name;
  if (here !== name) {
    const before = ORDER.indexOf(here === 'removal' ? 'programs' : here), after = ORDER.indexOf(tab);
    page.page.classList.remove('in', 'back');
    $('#stage').replaceChildren(page.page);
    if (here !== null) {
      void page.page.offsetWidth; // starts the slide again
      page.page.classList.add('in');
      page.page.classList.toggle('back', back ?? after < before);
    }
    here = name;
  }
  for (const b of document.querySelectorAll('#side button[data-page]')) b.dataset.page === tab ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current');
  page.enter?.();
}

for (const [name, page] of Object.entries(PAGES)) {
  if (name === 'settings') $('#side').append(h('button', { type: 'button', class: 'end', onclick: () => hunter.start() }, glyph(ICONS.hunter), 'Hunter mode'));
  $('#side').append(h('button', { type: 'button', 'data-page': name, onclick: () => goTo(name) }, glyph(page.icon), page.title));
}

const windowsDark = matchMedia('(prefers-color-scheme: dark)');
function theme() {
  const dark = settings.theme === 'dark' || (settings.theme === 'system' && windowsDark.matches);
  document.documentElement.toggleAttribute('data-dark', dark);
  return dark;
}
const newTheme = () => { call('theme', { dark: theme() }).catch(() => {}); };
windowsDark.addEventListener('change', newTheme);
new MutationObserver(newTheme).observe(document.documentElement, { attributeFilter: ['data-dark'] });

addEventListener('keydown', e => {
  const key = e.key.toLowerCase(), inDialog = document.querySelector('dialog[open]');
  const page = PAGES[here];
  // The browser inside has its own shortcuts, such as reload and print. They make no sense in an app.
  if (['f5', 'f3', 'f7'].includes(key) || (e.ctrlKey && ['f', 'r', 'p', 's', 'u', 'g', 'j', 'e'].includes(key))) e.preventDefault();
  if (inDialog) return;
  if (e.ctrlKey && key === 'f') { if (page?.search) page.search.input.focus(); else { goTo('programs'); programs.focus(); } }
  if (e.ctrlKey && key === 'e' && here === 'programs') programs.save();
  if (key === 'f5') { if (here === 'programs') programs.load(true); else page?.refresh?.(); }
}, true);
addEventListener('contextmenu', e => { if (!e.target.closest('input')) e.preventDefault(); });
addEventListener('dragover', e => e.preventDefault());
addEventListener('drop', e => e.preventDefault());

when('engine-stopped', () => say('NEVO\'s working part stopped. It starts again by itself.', { text: 'Refresh', act: () => programs.load(true) }));
when('problem', text => say(text));
when('closing', async busy => {
  if (document.querySelector('dialog[open]')) return;
  const leave = await ask({ title: 'NEVO is still working', body: h('p', {}, `It is in the middle of ${busy}. If you close it now, it stops after the step it is in. What was deleted so far stays complete in Undo.`), buttons: [{ text: 'Close anyway', main: true }] });
  if (leave) call('leave');
});

addEventListener('pywebviewready', async () => {
  const hello = await call('hello');
  settings = hello.settings;
  settingsPage.version = hello.version;
  const dark = theme();
  side(); // the first page is there before the window shows
  await new Promise(done => setTimeout(done, 30));
  await call('ready', { dark });
  programs.focus();
  if (hello.damaged) say('Your settings file was damaged. NEVO uses the starting settings.');
  await programs.load();
});
function side() { goTo('programs'); }
