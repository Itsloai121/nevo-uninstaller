'use strict';
/* Settings. Everything is saved at once, so there is no Save button. */

const settingsPage = (() => {
  const body = h('div', { class: 'scroll' });
  const page = h('section', { class: 'page', 'aria-label': 'Settings' }, h('div', { class: 'mid' }, h('div', { class: 'head' }, h('div', {}, h('h1', {}, 'Settings'), h('p', { class: 'quiet' }, 'Changes are saved right away'))), body));
  const line = (title, text, control) => h('div', { class: 'setting' }, h('div', {}, h('p', {}, title), text && h('p', { class: 'quiet small' }, text)), control);
  let version = '';

  function draw() {
    const top = body.scrollTop;
    body.replaceChildren(
      h('div', { class: 'panel' }, h('h3', {}, 'Look'), line('Light or dark', '', choice('Light or dark', [['system', 'Like Windows'], ['light', 'Light'], ['dark', 'Dark']], settings.theme, value => { set('theme', value); theme(); }))),
      h('div', { class: 'panel' }, h('h3', {}, 'Uninstalling'),
        line('How deep to search for leftovers', 'You can choose again for each program', choice('How deep to search', [['quick', 'Quick'], ['normal', 'Normal'], ['deep', 'Deep']], settings.depth, value => set('depth', value))),
        toggle('Uninstall without questions from the program', settings.quiet, on => set('quiet', on), 'Only for programs that can do this'),
        toggle('Show system parts and updates', settings.showSystem, async on => { await set('showSystem', on); if (programs.loaded) programs.show(); }, 'Removing them can break other programs'),
        toggle('Make a Windows restore point first', settings.restorePoint, on => set('restorePoint', on), 'Windows asks for administrator rights each time')),
      h('div', { class: 'panel' }, h('h3', {}, 'Undo'), line('Delete backups after', 'Until then you can bring leftovers back', choice('Delete backups after', [[7, '7 days'], [30, '30 days'], [90, '90 days'], [0, 'Never']], settings.backupDays, value => set('backupDays', value)))),
      h('div', { class: 'panel' }, h('h3', {}, 'Always keep'), settings.keep.length
        ? [h('p', { class: 'quiet' }, 'NEVO never lists these as leftovers.'), h('div', { class: 'chips' }, settings.keep.map(k => h('span', { class: 'chip' }, own(k), h('button', { type: 'button', 'aria-label': `Remove ${k}`, onclick: async () => { await set('keep', settings.keep.filter(x => x !== k)); draw(); } }, glyph(ICONS.close)))))]
        : h('p', { class: 'quiet' }, 'Nothing yet. Choose “Always keep this” on a leftover, and it shows up here.')),
      h('p', { class: 'quiet small group' }, `NEVO Uninstaller ${version}`));
    body.scrollTop = top;
  }
  return { page, icon: ICONS.settings, title: 'Settings', enter: draw, focus: () => $('button[aria-checked=true]', body)?.focus(), set version(v) { version = v; } };
})();
