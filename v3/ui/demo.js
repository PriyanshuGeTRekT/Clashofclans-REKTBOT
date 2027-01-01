'use strict';
// Made-up answers, so the page can be opened and looked at without the bot. Not part of the program.
{
  const q = new URLSearchParams(location.search), now = Date.now() / 1000;
  const load = f => fetch(f).then(r => r.json());
  const b = (stars, won, townhall, min) => ({ stars, won, townhall, at: now - min * 60, kind: 'farm' });
  const running = q.get('phase') === 'running';
  const state = {
    version: '3.0.0', phase: q.get('phase') || 'stopped', doing: { text: 'Attacking a base' }, account: null, frame: running && !q.has('art') ? 1 : 0, next: { collect: now + 260, buildings: now + 1100, builderbase: now + 2900, donate: now + 20 }, builders: [],
    stats: running ? { started: now - 7480, paused_total: 0, attacks: 38, gold: 21840300, elixir: 23110850, dark: 201400, stars: [2, 21, 11, 4], townhalls: { 15: 14, 16: 9, 14: 8 }, walls: 11, troops_donated: 24, spells_donated: 3, requests_answered: 6, builder: { attacks: 3 } } : { started: now, paused_total: 0, attacks: 0, gold: 0, elixir: 0, dark: 0, stars: [0, 0, 0, 0], townhalls: {}, walls: 0, builder: { attacks: 0 } },
    battles: running ? [b(2, [812300, 790100, 6120], 16, 2), b(1, [540200, 611900, 3900], 15, 6), b(3, [1204500, 1180300, 9400], 14, 11), b(1, [498000, 520700, 2100], 15, 15), b(0, [120500, 98000, 400], 17, 20), b(2, [903100, 870000, 7300], 16, 24), b(3, [1010400, 955200, 8100], 15, 31), b(1, [455000, 610300, 2900], 15, 37), b(2, [760800, 702100, 5200], 16, 43), b(2, [690300, 812400, 4700], 14, 50), b(3, [1120000, 990500, 8800], 16, 57), b(0, [88000, 140200, 0], 17, 63), b(2, [840200, 793000, 6600], 15, 70), b(1, [520100, 433800, 3100], 16, 77), b(2, [903100, 870000, 7300], 16, 84)] : [],
    problem: { text: 'The emulator does not answer', help: 'Open it, wait until Android has started and press Start again.' }, accounts: q.has('accounts') ? [{ name: 'Main', enabled: true, own: 0 }, { name: 'Second', enabled: true, own: 4 }, { name: 'Mini', enabled: false, own: 0 }] : [],
    scripts: ['PHMOD-DragLoon'], update: q.has('update') ? { version: '3.0.1' } : null, community: false, languages: [['en', 'English'], ['de', 'Deutsch'], ['fa', 'فارسی']],
    prefs: { theme: q.get('theme') || 'auto', advanced: q.has('advanced'), scale: +q.get('scale') || 1, language: q.get('lang') || 'en', tray: true }, checks: [],
  };
  const values = { COLLECT_RESOURCES: true, AUTO_UPGRADE_BUILDINGS: true, DONATE_ENABLED: true, BB_ATTACKS_ENABLED: true, ATTACK_MIN_GOLD: 400000, ATTACK_MIN_ELIXIR: 400000, SCHED_BREAKS_ENABLED: true };
  const log = ['[SEARCH]G:812300 E:790100 D:6120', '[SEARCH]Loot good. Attacking', '[BATTLE] Result: 2 star(s), loot 812300/790100/6120 (edragon)', '[HOME]Home Village confirmed', '[ARMY]Edit Army button not found'].map((l, i) => `12:0${i}:10 ${l}`);
  window.demo = async (path, body) => {
    if (path === 'hello') { const [catalogue, jobs, words] = await Promise.all([load('../crates/core/data/settings.json'), load('jobs.json'), state.prefs.language === 'en' ? {} : load(`lang/${state.prefs.language}.json`)]); return { state, catalogue, jobs, words, values, now, log, welcome: q.has('welcome') }; }
    if (path === 'set') { Object.assign(values, body.values); return { values: { ...values }, own: [] }; }
    if (path === 'values') return { values, own: body.account ? ['ATTACK_MIN_GOLD'] : [] };
    if (path === 'words') return load(`lang/${body.language}.json`);
    if (path === 'check') return [{ name: 'Emulator', ok: true, text: 'MEmu answers.' }, { name: 'Clash of Clans', ok: true, text: 'Installed and open.' }, { name: 'Screen size', ok: false, text: 'It is 1280 x 720. The bot needs 1600 x 900.', fix: 'size' }, { name: 'Game language', ok: true, text: 'English.' }];
    if (path === 'find') return [{ name: 'MEmu', address: '127.0.0.1:21503', host: '127.0.0.1', port: 21503, kind: 'memu' }];
    if (path === 'list') return { free: true, groups: [['Heroes', ['Barbarian King', 'Archer Queen', 'Grand Warden'].map((name, i) => ({ name, pic: 'templates/tabs/hero_' + ['king', 'queen', 'warden'][i] + '.png' }))], ['Defenses', ['Cannon', 'Archer Tower', 'Mortar', 'X-Bow', 'Eagle Artillery'].map(name => ({ name }))]] };
    if (path === 'goal') return { changes: [{ key: 'ATTACK_MIN_DARK', value: 5000 }, { key: 'END_CONDITIONS_ENABLED', value: true }, { key: 'END_AFTER_HOURS', value: 3 }], unknown: [] };
    return {};
  };
  if (q.has('page')) addEventListener('load', () => setTimeout(() => { if (q.has('job')) U.job = q.get('job'); U.page = q.get('page'); nav(); show(); }, 300));
}
