'use strict';
// The window of the program. The same page is shown in the program's own window and in a browser (phone, headless).
// The program calls crb.event(...) when something changes; nothing here asks again and again.
const $ = (s, el = document) => el.querySelector(s), $$ = (s, el = document) => [...el.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => `&#${c.charCodeAt(0)};`);
const root = document.documentElement;

let UPD = {}, ME = 0;         // ME: the number of this page, for a browser
let S = null;                 // what the bot is doing, sent by the program
let C = { settings: [] };     // the list of all settings
let J = null;                 // jobs.json
let V = {};                   // values of the settings that are shown now
let OWN = [];                 // settings the shown account has for itself
let WORDS = {};
let LOG = [];
const U = { page: 'home', job: null, account: null, tab: 'battles', filter: 'all', find: '', look: '', lists: {}, checks: null, found: null, step: 0 };

// ------------------------------------------------------------------ talking to the program
function ask(path, body = {}) {
  if (window.demo) return window.demo(path, body);
  return fetch('api/' + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })
    .then(async r => { if (!r.ok) throw Error(await r.text()); return r.json(); });
}
window.crb = {
  event(kind, d) {
    if (!S) return;
    if (kind === 'state') { const was = S.phase; Object.assign(S, d); if (d.accounts || was !== S.phase) nav(); live(d); }
    else if (kind === 'log') { LOG.push(d); if (LOG.length > 3000) LOG.splice(0, 500); if (U.page === 'activity' && U.tab === 'log') addLog(d); }
    else if (kind === 'you') { ME = d; tell(); }
    else if (kind === 'frame') { S.frame = d; frame(); }
    else if (kind === 'values') { if ((d.account || null) === U.account) { take(d); if (U.page === 'jobs' || U.page === 'home') show(); } }
    else if (kind === 'look') { S.prefs = d; look(); }
  },
};
const fail = e => toast(e.message || String(e));

// ------------------------------------------------------------------ words and numbers
const t = (s, ...a) => (WORDS[s] || s || '').replace(/\{(\d)\}/g, (_, i) => a[i] ?? '');
const T = (s, ...a) => esc(t(s, ...a));
const lang = () => S?.prefs.language || 'en';
const n = v => v == null ? '–' : Number(v).toLocaleString(lang());
const short = v => v == null ? '–' : Math.abs(v) < 100000 ? n(v) : new Intl.NumberFormat(lang(), { notation: 'compact', maximumFractionDigits: 1 }).format(v);
const now = () => Date.now() / 1000 + (S?.skew || 0);
function span(sec) {
  sec = Math.max(0, Math.round(sec));
  const h = Math.floor(sec / 3600), m = Math.floor(sec % 3600 / 60);
  return h ? m ? t('{0} h {1} min', h, m) : t('{0} h', h) : m ? t('{0} min', m) : t('{0} s', sec);
}
const clock = sec => [sec / 3600, sec % 3600 / 60, sec % 60].map(v => String(Math.floor(v)).padStart(2, '0')).join(':');
const ago = at => { const s = now() - at; return s < 60 ? t('just now') : t('{0} ago', span(s)); };
const soon = at => { const s = at - now(); return s < 45 ? t('next round') : t('in {0}', span(s + 30)); };
const setting = k => C.settings.find(s => s.key === k) || { key: k, kind: 'text', title: k };
const adv = () => !!S.prefs.advanced;

// ------------------------------------------------------------------ settings
const val = k => { const v = V[k]; return v === undefined || v === null ? setting(k).default : v; };
function met(dep, on) {
  if (!dep) return true;
  if (typeof dep === 'string') return dep === on || !!val(dep);
  if (dep.any) return dep.any.some(d => met(d, on));
  if (dep.all) return dep.all.every(d => met(d, on));
  return dep.key === on ? true : val(dep.key) === dep.is;
}
const help = k => k in J.help ? J.help[k] : setting(k).help || '';
const take = r => { V = { ...r.values, ...steps }; OWN = r.own; };
async function save(values) {
  const before = { ...V };
  Object.assign(V, values);
  try { const r = await ask('set', { values, account: U.account }); if (r) take(r); toast(S.phase === 'stopped' ? t('Saved') : t('Saved. Counts from the next round')); }
  catch (e) { V = before; fail(e); }
  show();
}

let toastTimer;
function toast(s) { const e = $('#toast'); e.textContent = s; e.classList.add('show'); clearTimeout(toastTimer); toastTimer = setTimeout(() => e.classList.remove('show'), 2200); }

function row(k, on) {
  const s = setting(k), id = 'o-' + k.replace('@', ''), h = k[0] === '@' ? '' : help(k), own = OWN.includes(k);
  const c = control(k, id), wide = c.wide ? ' wide' : '', sws = s.kind === 'bool' ? ' sws' : '';
  if (k[0] !== '@' && !met(s.depends_on, on)) return '';
  const title = k === '@plan' ? 'Attack plan' : k === '@army' ? 'Army to use' : s.title;
  return `<div class="opt${wide}${sws}"><div><label for="${id}">${T(title)}</label>${h ? `<p>${T(h)}</p>` : ''}${own ? `<div class="own">${T('Only for this account')} <button class="link" data-do="unown" data-k="${k}">${T('Use the main setting')}</button></div>` : ''}</div><div class="ctl">${c.html}</div></div>`;
}

const SLOT = [0, 1, 2, 3, 4, 5, 6, 7, 8];
function control(k, id) {
  if (k === '@plan') return { wide: true, html: plans(id) };
  if (k === '@army') { const key = val('LOOTMAX_ENABLED') ? 'LOOTMAX_ARMY_SLOT' : 'SELECTED_ARMY_SLOT'; return { html: select(key, id, SLOT.map(i => [i, i === 8 ? t('The trained army') : t('Saved army {0}', i + 1)])) }; }
  const s = setting(k), v = val(k);
  if (s.kind === 'bool') return { html: `<input type="checkbox" role="switch" class="sw" id="${id}" data-k="${k}" ${v ? 'checked' : ''}>` };
  if (/_PICK|_LEVELS|^SUPER_TROOPS|^DONATE_TROOPS/.test(k) || k === 'CG_PICK') return { html: `<button class="btn" id="${id}" data-do="pick" data-k="${k}">${esc(picked(k))}</button>` };
  if (/HOUR$/.test(k)) return { html: select(k, id, [...Array(24).keys()].map(h => [h, String(h).padStart(2, '0') + ':00'])) };
  if (/CSV.*SCRIPT/.test(k)) return { html: select(k, id, [['', t('Standard script')], ...(S.scripts || []).map(x => [x, x])]) };
  if (k === 'START_PROFILE') return { html: select(k, id, [['', t('The first one')], ...S.accounts.map(a => [a.name, a.name])]) };
  if (s.kind === 'choice') return { html: select(k, id, s.choices.map(([a, b]) => [a, t(b)])) };
  if (s.kind === 'int' || s.kind === 'float') return { html: `<span class="step${s.max < 100000 ? ' short' : ''}"><button data-do="less" data-k="${k}" tabindex="-1" aria-hidden="true">−</button><input id="${id}" data-k="${k}" data-num inputmode="decimal" value="${esc(/_PORT$/.test(k) ? v : n(v))}"><button data-do="more" data-k="${k}" tabindex="-1" aria-hidden="true">+</button></span>` };
  const secret = /TOKEN|PASSWORD|WEBHOOK/.test(k);
  return { wide: String(v || '').length > 28 || k === 'AUTO_UPGRADE_ONLY', html: `<input class="field" id="${id}" data-k="${k}" ${secret ? 'type="password" autocomplete="off"' : ''} spellcheck="false" value="${esc(v)}">` };
}
const select = (k, id, list) => `<select id="${id}" data-k="${k}">${list.map(([a, b]) => `<option value="${esc(JSON.stringify(a))}" ${a === (val(k) ?? '') ? 'selected' : ''}>${esc(b)}</option>`).join('')}</select>`;

const PLAN = [['lootmax', '50% Loot Maxxing', 'troop_edragon'], ['edragon', 'Electro Dragons', 'troop_edragon'], ['dragon', 'Dragons', 'troop_dragon'], ['valkyrie', 'Valkyries', 'troop_valkyrie'], ['sminion', 'Super Minions', 'troop_super_minion'],
  ['sbarb', 'Super Barbarians', 'troop_super_barbarian'], ['barch', 'Barbarians and Archers', 'troop_archer'], ['thrower', 'Throwers', 'troop_thrower'], ['csv', 'My own script', '']];
const plan = () => val('LOOTMAX_ENABLED') ? 'lootmax' : val('SELECTED_ATTACK_STRATEGY');
function plans(id) {
  const cur = plan(), needs = (J.needs[cur] || []).map(x => t(x));
  return `<div class="plans" id="${id}" role="radiogroup" aria-label="${T('Attack plan')}">${PLAN.map(([k, name, pic]) => `<button class="plan" role="radio" aria-checked="${k === cur}" data-do="plan" data-v="${k}">${pic ? `<img src="pic/templates/tabs/${pic}.png" alt="">` : icon('book')}${T(name)}</button>`).join('')}</div>
  <div class="needs"><b>${T('What it needs')}</b><ul>${needs.map(x => `<li>${esc(x)}</li>`).join('')}</ul></div>`;
}

const names = k => String(val(k) || '').split(',').map(x => x.trim()).filter(Boolean);
const nice = x => x.replace(/^(troop|spell|siege|hero)_/, '').replace(/_/g, ' ').replace(/^\w/, c => c.toUpperCase());
function picked(k) {
  const v = names(k);
  if (!v.length) return k === 'RAID_MEDALS_PICK' || k === 'SUPER_TROOPS' || k === 'DONATE_TROOPS' ? t('Choose…') : t('Everything');
  if (k === 'WALL_LEVELS') return t('Level {0}', v.join(', '));
  const shown = v.slice(0, 2).map(x => nice(x.split(':')[0]));
  return shown.join(', ') + (v.length > 2 ? ' + ' + (v.length - 2) : '');
}

// ------------------------------------------------------------------ jobs
const on = j => !j.master || !!val(j.master);
const focus = () => (J.focus.slice(1).find(f => val(Object.keys(f[3])[0])) || J.focus[0])[0];
const PLAYS = { all: null, farm: ['fight', 'time'], builder: ['builderbase', 'collect', 'time'], donate: ['donate', 'time'], games: ['attack', 'early', 'clangames', 'time'] };
const plays = j => { const f = PLAYS[focus()]; return !f || f.includes(j.id) || f.includes(j.group) && !(focus() === 'farm' && ['builderbase', 'war'].includes(j.id)); };
const changed = k => k[0] !== '@' && JSON.stringify(val(k)) !== JSON.stringify(setting(k).default ?? val(k));
// one line that says what the job will do, so nobody has to open it to know
const SAY = {
  attack: () => { const g = val('ATTACK_MIN_GOLD'), e = val('ATTACK_MIN_ELIXIR'), d = val('ATTACK_MIN_DARK'), p = t(PLAN.find(x => x[0] === plan())?.[1] || '');
    return p + '. ' + (val('XP_FARMING') || !(g || e || d) ? t('Takes any base.') : t('From {0}.', [g && `${short(g)} ${t('gold')}`, e && `${short(e)} ${t('elixir')}`, d && `${short(d)} ${t('dark elixir')}`].filter(Boolean).join(', '))); },
  early: () => [val('END_BATTLE_STARS') && t('{0} stars', val('END_BATTLE_STARS')), val('END_BATTLE_DAMAGE') && val('END_BATTLE_DAMAGE') + ' %', val('END_BATTLE_NO_CHANGE_SECONDS') && t('{0} s without a change', val('END_BATTLE_NO_CHANGE_SECONDS'))].filter(Boolean).join(', ') || t('Choose when to leave.'),
  builderbase: () => val('BB_ROTATE') ? t('Takes turns with the home village.') : t('{0} battles every {1}.', val('BB_ATTACKS_PER_VISIT'), span(val('BB_INTERVAL_MINUTES') * 60)),
  buildings: () => picked('UPGRADE_PICK_BUILDINGS') + (val('AUTO_UPGRADE_KEEP_BUILDERS') ? '. ' + t('Keeps {0} builders free.', val('AUTO_UPGRADE_KEEP_BUILDERS')) : ''),
  walls: () => t('From {0} % full.', val('WALL_MIN_FILL')) + (names('WALL_LEVELS').length ? ' ' + picked('WALL_LEVELS') : ''),
  lab: () => picked('UPGRADE_PICK_LAB'), pets: () => picked('UPGRADE_PICK_PETS'), equipment: () => picked('UPGRADE_PICK_EQUIPMENT'), supertroops: () => picked('SUPER_TROOPS'),
  ranked: () => t('Up to {0} a day.', val('RANKED_MAX_PER_DAY')), war: () => t('Up to {0} attacks a war.', val('WAR_MAX_ATTACKS')), medals: () => picked('RAID_MEDALS_PICK'), clangames: () => names('CG_PICK').length ? picked('CG_PICK') : t('Every challenge it can do.'),
  hours: () => `${String(val('SCHED_START_HOUR')).padStart(2, '0')}:00 – ${String(val('SCHED_END_HOUR')).padStart(2, '0')}:00`,
  breaks: () => t('Every {0} to {1} min, for {2} to {3} min.', val('SCHED_BREAK_EVERY_MIN'), val('SCHED_BREAK_EVERY_MAX'), val('SCHED_BREAK_LENGTH_MIN'), val('SCHED_BREAK_LENGTH_MAX')),
  stop: () => [val('END_AFTER_HOURS') && t('after {0} h', val('END_AFTER_HOURS')), val('END_AFTER_ATTACKS') && t('after {0} attacks', val('END_AFTER_ATTACKS')), val('END_AFTER_GOLD') && t('at {0} gold', short(val('END_AFTER_GOLD')))].filter(Boolean).join(', ') || t('Choose a goal.'),
};
const say = j => on(j) && SAY[j.id] ? SAY[j.id]() : t(j.about);

function jobRow(j) {
  const o = on(j);
  return `<div class="job ${o ? 'on' : 'off'} ${U.job === j.id ? 'sel' : ''} ${plays(j) ? '' : 'away'}"><button class="open" data-do="job" data-v="${j.id}" aria-label="${T(j.title)}"></button><span class="ic">${icon(j.icon)}</span><div><b>${T(j.title)}</b><p>${esc(say(j))}</p></div>${j.master ? `<input type="checkbox" role="switch" class="sw" data-k="${j.master}" aria-label="${T(j.title)}" ${o ? 'checked' : ''}>` : ''}</div>`;
}
function detail(j) {
  const rows = ks => ks.map(k => row(k, j.master)).join('');
  // in the simple view an option that was changed stays in sight: nothing works in secret
  const hidden = j.more.flatMap(m => m[1]), kept = adv() ? [] : hidden.filter(k => changed(k) && met(setting(k).depends_on, j.master));
  const more = adv() ? j.more.map(([h, ks]) => { const r = rows(ks); return r ? `<h3>${T(h)}</h3>${r}` : ''; }).join('') : (kept.length ? `<h3>${T('Changed in Advanced')}</h3>${rows(kept)}` : '') + (hidden.length > kept.length ? `<div class="moreline"><button class="link" data-do="advanced">${T('Show {0} more options', hidden.length - kept.length)}</button></div>` : '');
  return `<section class="panel detail" aria-label="${T(j.title)}"><header><button class="btn quiet back" data-do="job" data-v="" aria-label="${T('Back')}">${icon('back')}</button><div class="grow"><h2>${T(j.title)}</h2><p class="soft">${T(j.about)}</p>${j.spends ? `<span class="tag">${T(j.spends)}</span>` : ''}</div>${j.master ? `<input type="checkbox" role="switch" class="sw" data-k="${j.master}" aria-label="${T(j.title)}" ${on(j) ? 'checked' : ''}>` : ''}</header><div class="opts">${rows(j.simple)}${more}</div></section>`;
}
const room = () => innerWidth / (S?.prefs?.scale || 1), wide = () => room() > 1020;
const fit = () => { const c = document.documentElement.classList, w = wide(); c.toggle('mid', !w); c.toggle('small', room() <= 760); return w; };
const pages = {};
pages.jobs = () => {
  const f = focus(), q = U.find.trim().toLowerCase();
  if (U.job === null && wide()) U.job = 'attack';
  const match = j => !q || [j.title, j.about, ...[j.master, ...j.simple, ...j.more.flatMap(m => m[1])].filter(k => k && k[0] !== '@').map(k => setting(k).title)].some(x => (x + ' ' + t(x)).toLowerCase().includes(q));
  const cur = J.jobs.find(j => j.id === U.job);
  return `<div class="head"><div><h1>${T('Jobs')}</h1></div>${S.accounts.length ? `<select id="account" aria-label="${T('Settings for')}"><option value="">${T('All accounts')}</option>${S.accounts.map(a => `<option ${a.name === U.account ? 'selected' : ''} value="${esc(a.name)}">${esc(a.name)}</option>`).join('')}</select>` : ''}
    ${adv() ? `<input class="field" id="find" style="max-width:14rem" type="search" placeholder="${T('Search')}" aria-label="${T('Search')}" value="${esc(U.find)}">` : ''}</div>
  <div class="focus" role="radiogroup" aria-label="${T('What to play')}">${J.focus.map(([k, name, about]) => `<button class="chip" role="radio" aria-checked="${k === f}" data-do="focus" data-v="${k}" title="${T(about)}">${T(name)}</button>`).join('')}</div>
  ${f === 'all' ? '' : `<p class="note">${icon('warn')}<span>${T(J.focus.find(x => x[0] === f)[2])} ${T('The faded jobs wait until you choose Everything again.')}</span></p>`}
  <div class="jobs ${cur ? 'one' : ''}"><div class="joblist">${J.groups.map(([g, name]) => { const l = J.jobs.filter(j => j.group === g && match(j)); return l.length ? `<section><h2>${T(name)}</h2><div class="panel">${l.map(jobRow).join('')}</div></section>` : ''; }).join('') || `<p class="empty">${T('Nothing found.')}</p>`}</div>${cur ? detail(cur) : ''}</div>`;
};

// ------------------------------------------------------------------ home
const PHASE = {
  stopped: ['Ready when you are', 'Press Start. The bot opens the game if it has to.'], starting: ['Starting', 'Getting the emulator and the game ready.'], running: ['', ''], paused: ['Paused', 'The bot leaves the game alone until you continue.'],
  resting: ['Resting', ''], stopping: ['Stopping', 'Finishing the last move.'], problem: ['The bot needs you', ''],
};
const active = () => S.phase !== 'stopped' && S.phase !== 'problem';
const head = () => S.phase === 'running' ? t(S.doing.text || 'Working', ...(S.doing.args || [])) : t(PHASE[S.phase][0]);
function sub() {
  if (S.phase === 'problem') return t(S.problem.text, ...(S.problem.args || []));
  if (S.phase === 'resting') return S.until ? t('Plays again at {0}.', new Date(S.until * 1000).toLocaleTimeString(lang(), { hour: '2-digit', minute: '2-digit' })) : t(S.doing.text || '');
  if (S.phase === 'running') return S.account ? t('Account: {0}', S.account) : '';
  return t(PHASE[S.phase][1]);
}
const elapsed = () => { const s = S.stats; return Math.max(0, (s.paused_since || now()) - s.started - s.paused_total); };
const gain = (res, v) => { const h = Math.max(elapsed() / 3600, 1 / 60); const name = T({ gold: 'Gold', elixir: 'Elixir', dark: 'Dark elixir' }[res]); return `<div><dt aria-label="${name}">${RES[res]}</dt><dd class="num">${v >= 1e7 && root.classList.contains('small') ? short(v) : n(v)}</dd><small class="num">${v ? T('{0} an hour', short(Math.round(v / h))) : name}</small></div>`; };
const stars = k => `<span class="stars" role="img" aria-label="${T('{0} stars', k)}">${[1, 2, 3].map(i => RES.star.replace('<svg', `<svg class="${i <= k ? 'got' : ''}"`)).join('')}</span>`;
const loot = l => `<span class="loot num">${['gold', 'elixir', 'dark'].map((r, i) => `<span>${RES[r]}${short(l[i])}</span>`).join('')}</span>`;
const battle = b => `<li>${stars(b.stars)}<div>${loot(b.won)}<span class="soft small">${esc([b.townhall ? t('Town Hall {0}', b.townhall) : '', b.kind === 'ranked' ? t('Ranked battle') : b.kind === 'war' ? t('War attack') : '', b.account].filter(Boolean).join(' · '))}</span></div><span class="end small">${esc(ago(b.at))}</span></li>`;
function buttons() {
  const b = (d, i, s, c = '') => `<button class="btn big ${c}" data-do="${d}">${icon(i)}${T(s)}</button>`;
  if (!active()) return b('start', 'play', 'Start', 'main');
  if (S.phase === 'stopping') return b('stop', 'stop', 'Stop').replace('<button', '<button disabled');
  return (S.phase === 'paused' ? b('resume', 'play', 'Continue', 'main') : b('pause', 'pause', 'Pause')) + b('stop', 'stop', 'Stop');
}
const nextJobs = () => J.jobs.filter(j => j.master && on(j) && plays(j) && S.next[j.id] !== undefined).map(j => [j.title, S.next[j.id]]).concat((S.builders || []).map(b => [b.name, b.at, true])).sort((a, b) => a[1] - b[1]);
// The attacks on a line of time, and behind the yellow line what comes next. The same as in the window.
function night(most, ahead) {
  const at = now(), won = (b, i) => Math.max(0, +b.won[i] || 0), all = S.battles.filter(b => at - b.at >= 0 && at - b.at < most * 60);
  const past = all.length ? Math.min(most * 60, Math.max(2700, Math.max(...all.map(b => at - b.at)) + 300)) : 7200, from = at - past, total = past * (1 + ahead);
  const x = s => ((s - from) / total * 100).toFixed(2), put = s => `inset-inline-start:${x(s)}%`, top = Math.max(3e5, ...all.map(b => won(b, 0) + won(b, 1)));
  const clock = s => new Date(s * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
  const step = [1800, 3600, 7200, 10800, 21600].find(s => total / s <= (root.classList.contains('small') ? 4 : 7)) || 43200, off = -new Date().getTimezoneOffset() * 60;
  let hours = ''; for (let s = Math.ceil((from + off) / step) * step - off; s < from + total * .97; s += step) if (s > from + total * .03) hours += `<span class="hour" style="${put(s)}">${clock(s)}</span>`;
  const soonest = ahead > .1 ? nextJobs().filter(n => n[1] < from + total * .995).slice(0, root.classList.contains('small') ? 2 : 3) : [];
  if (!all.length && !soonest.length) return `<p class="empty">${T('No battles yet. Every attack shows here with its stars and loot.')}</p>`;
  return `<div class="night" style="--w:${(12600 / total).toFixed(2)}%">${hours}${all.map(b => `<div class="bar1 ${b.stars ? '' : 'none'}" style="${put(b.at)}" role="img" title="${esc(`${clock(b.at)}  ${b.stars}/3  ${n(won(b, 0))}  ${n(won(b, 1))}`)}" aria-label="${esc(`${clock(b.at)}, ${t('{0} stars', b.stars)}`)}">${b.stars === 3 ? RES.star : ''}<i style="height:${won(b, 1) / top * 100}%"></i><i style="height:${won(b, 0) / top * 100}%"></i></div>`).join('')}
    <div class="now" style="${put(at)}">${ahead > .1 ? `<b class="num">${clock(at)}</b>` : ''}</div>${soonest.map(([name, s, done], i) => { const p = Math.max(s, at + total * .02); return `<div class="soon" style="${put(p)};height:${[76, 50, 25][i]}%;max-width:${100 - x(p)}%"><b>${T(name)}</b><span>${esc(done ? t('ready {0}', soon(s)) : soon(s))}</span></div>`; }).join('')}</div>`;
}
const scene = () => {
  const d = S.doing?.text || '', s = S.phase !== 'running' ? 'rest' : /Searching/.test(d) ? 'search' : /Attacking|Fighting|Raiding|battle|to attack/.test(d) ? 'attack' : /pgrad|Forge/.test(d) ? 'build' : 'rest';
  return `background-image:url(pic/assets/scenes/${s}-${root.dataset.theme === 'light' ? 'day' : 'night'}.jpg)`;
};
const long = () => head().length > 17 ? 'long' : '';
pages.home = () => {
  const a = active();
  return `<section class="hero" id="hero" style="${scene()}"><div class="say"><h1 id="headline" class="${long()}">${esc(head())}</h1><p><span id="subline">${esc(sub() || t({ paused: 'Paused', resting: 'Resting' }[S.phase] || (a ? 'Running' : '')))}</span>${a ? ` &nbsp; <span id="clock" class="num">${clock(elapsed())}</span>` : ''}</p>
    <div class="row1">${buttons()}${a ? `<button class="btn big" data-do="live" aria-pressed="${!!U.live}" aria-label="${T('What the bot sees')}">${icon('screen')}</button>` : ''}</div></div>
    ${a && U.live && S.frame ? `<div class="live"><img id="live" alt="${T('What the bot sees')}" src="live.jpg?${S.frame}"></div>` : ''}</section>
  <div>${notices()}</div>
  <div class="band"><dl class="gains" id="gains">${gains()}</dl><div id="night">${night(126, .57)}</div></div>`;
};
const gains = () => gain('gold', S.stats.gold) + gain('elixir', S.stats.elixir) + gain('dark', S.stats.dark);
const battles = k => S.battles.length ? `<ul class="list">${S.battles.slice(0, k).map(battle).join('')}</ul>` : `<p class="empty">${T('No battles yet. Every attack shows here with its stars and loot.')}</p>`;
const facts = () => { const s = S.stats, th = Object.entries(s.townhalls || {}).filter(([k]) => +k).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${t('Town Hall {0}', k)}: ${v}`).join(', ');
  return [['Stars per attack', [0, 1, 2, 3].map(i => `${i}★ ${s.stars[i]}`).join('   ')], ['Town Halls attacked', th], ['Walls upgraded', n(s.walls)], ['Troops donated', n(s.troops_donated)], ['Spells donated', n(s.spells_donated)], ['Requests answered', n(s.requests_answered)], ['Builder Base battles', n(s.builder?.attacks)], ['Clan Games', S.clangames ? [S.clangames.challenge || S.clangames.state, S.clangames.points ? t('{0} points', n(S.clangames.points)) : ''].filter(Boolean).join(', ') : '']].filter(x => x[1] && x[1] !== '0'); };
function notices() {
  let h = '';
  if (S.phase === 'problem') h += `<div class="note bad">${icon('warn')}<div><b>${T(S.problem.text, ...(S.problem.args || []))}</b>${S.problem.help ? `<p>${T(S.problem.help)}</p>` : ''}</div><button class="btn" data-do="go" data-v="settings">${T('Check the emulator')}</button></div>`;
  if (S.question) h += `<div class="note">${icon('phone')}<div><b>${T(S.question.text, ...S.question.args)}</b></div><button class="btn main" data-do="answer" data-v="1">${T('Continue')}</button><button class="btn quiet" data-do="answer" data-v="">${T('Go on without')}</button></div>`;
  if (S.update?.version && !S.update.hidden) h += `<div class="note good">${icon('gift')}<div><b>${T('Version {0} is ready', S.update.version)}</b>${S.update.progress != null ? `<div class="bar"><i style="width:${S.update.progress}%"></i></div>` : `<p>${S.update.error ? T('The update was not installed. Your version stays as it is.') + ' ' + esc(S.update.error) : T('Your settings and accounts stay as they are.')}</p>`}</div>${S.update.progress == null ? `<button class="btn" data-do="update">${T('Update now')}</button><button class="btn quiet" data-do="later">${T('Later')}</button>` : ''}</div>`;
  return h;
}
// only what changed is drawn again
function live(d) {
  if (U.page === 'home') {
    if (d.phase || d.problem || d.update || 'question' in d || 'community' in d || !$('#gains')) return show();
    if (d.doing || d.account !== undefined) { $('#headline').textContent = head(); $('#headline').className = long(); $('#subline').textContent = sub() || t('Running'); $('#hero').style = scene(); }
    if (d.stats) $('#gains').innerHTML = gains();
    if (d.battles || d.next || d.builders) $('#night').innerHTML = night(126, .57);
  } else if (U.page === 'activity' && U.tab === 'battles' && d.battles || U.page === 'accounts' && (d.accounts || d.account !== undefined) || U.page === 'settings' && (d.update || d.phase || 'site' in d)) show();
}
function frame() { if (U.page !== 'home' || document.hidden) return; const i = $('#live'); if (i) i.src = 'live.jpg?' + S.frame; else if (active() && U.live) show(); }
// one tick a second, and only while the clock can be seen
let ticking;
function tick() {
  clearInterval(ticking);
  if (document.hidden || !S || !active() || S.phase === 'paused') return;
  let k = 0;
  ticking = setInterval(() => { const c = $('#clock'); if (c) c.textContent = clock(elapsed()); if (++k % 30 === 0 && U.page === 'home' && $('#night')) $('#night').innerHTML = night(126, .57); }, 1000);
}
document.addEventListener('visibilitychange', () => { if (S) { tell(); if (!document.hidden) show(); tick(); } });
const tell = () => ask('visible', { id: ME, on: !document.hidden, live: U.page === 'home' && !!U.live }).catch(() => {});

// ------------------------------------------------------------------ accounts
pages.accounts = () => `<div class="head"><div><h1>${T('Accounts')}</h1><p class="soft">${T('Play several villages one after another.')}</p></div></div>
  <section class="panel opts">${J.accounts.map(k => k !== 'START_PROFILE' || adv() ? row(k) : '').join('').replace('class="opt', 'style="border:0" class="opt')}</section>
  <section class="panel"><header style="padding-bottom:.8rem"><h2>${T('Your accounts')}</h2>${S.accounts.length ? `<button class="btn quiet bad" data-do="forget">${T('Forget all')}</button>` : ''}</header>${S.accounts.length ? S.accounts.map((a, i) => `<div class="acc"><input type="checkbox" role="switch" class="sw" data-do="play" data-v="${i}" aria-label="${T('Play this account')}" ${a.enabled ? 'checked' : ''}><div><b>${esc(a.name)}</b>${a.name === S.account && active() ? ` <span class="playing">${T('Playing')}</span>` : ''}<p class="soft small">${a.own ? T('{0} settings of its own', a.own) : T('Uses the main settings')}</p></div>
    <div class="row1"><button class="btn quiet" data-do="up" data-v="${i}" aria-label="${T('Move up')}" ${i ? '' : 'disabled'}>${icon('up')}</button><button class="btn quiet" data-do="down" data-v="${i}" aria-label="${T('Move down')}" ${i < S.accounts.length - 1 ? '' : 'disabled'}>${icon('down')}</button><button class="btn" data-do="ownset" data-v="${esc(a.name)}">${T('Its settings')}</button><button class="btn quiet" data-do="rename" data-v="${esc(a.name)}">${T('Rename')}</button></div></div>`).join('') : `<p class="empty">${T('Switch this on, set how many accounts you have and press Start. The bot learns them from the Supercell ID list in the game.')}</p>`}</section>
  <section class="panel opts"><h3>${T('More bots at once')}</h3>${row('SMART_FARM_INSTANCES')}${row('SMART_FARM_HEADLESS')}</section>`;

// ------------------------------------------------------------------ activity
const IMPORTANT = /error|fail|stuck|recover|crash|lost|not found|problem|warn/i, GOOD = /Result:|Loot good|started|Upgraded|collected|Donated|bought|Claimed/i;
const seen = l => (U.filter === 'all' || U.filter === 'attacks' && /\[(BATTLE|ATTACK|SEARCH|DEPLOY|CARD)/.test(l) || U.filter === 'problems' && IMPORTANT.test(l) || U.filter === 'important' && (IMPORTANT.test(l) || GOOD.test(l))) && (!U.look || l.toLowerCase().includes(U.look.toLowerCase()));
const line = l => { const m = /^(\d\d:\d\d:\d\d) (.*)$/s.exec(l); return `<div class="${IMPORTANT.test(l) ? 'bad' : GOOD.test(l) ? 'good' : ''}">${m ? `<span class="tm">${m[1]}</span> ${esc(m[2])}` : esc(l)}</div>`; };
function addLog(l) { const b = $('#log'); if (!b || !seen(l)) return; const end = b.scrollHeight - b.scrollTop - b.clientHeight < 40; b.insertAdjacentHTML('beforeend', line(l)); if (b.childElementCount > 1500) b.firstElementChild.remove(); if (end) b.scrollTop = b.scrollHeight; }
pages.activity = () => `<div class="head"><div><h1>${T('History')}</h1></div><div class="focus">${[['battles', 'Battles'], ['log', 'Log']].map(([k, s]) => `<button class="chip" aria-pressed="${U.tab === k}" data-do="tab" data-v="${k}">${T(s)}</button>`).join('')}</div></div>
  ${U.tab === 'battles' ? `<div>${S.battles.length ? night(720, .012) : ''}${battles(200)}${S.stats.attacks ? `<h2 style="padding-top:1.4rem">${T('This session')}</h2><ul class="list">${facts().map(([k, v]) => `<li><span>${T(k)}</span><b class="end num" style="color:var(--ink);white-space:normal">${esc(v)}</b></li>`).join('')}</ul>` : ''}</div>` : `<div class="row1"><select id="filter" aria-label="${T('Show')}">${[['all', 'Everything'], ['important', 'Important only'], ['attacks', 'Attacks'], ['problems', 'Problems only']].map(([k, s]) => `<option value="${k}" ${k === U.filter ? 'selected' : ''}>${T(s)}</option>`).join('')}</select><input class="field" style="flex:1 1 12rem;width:auto" id="look" type="search" placeholder="${T('Search the log…')}" aria-label="${T('Search the log…')}" value="${esc(U.look)}"><button class="btn" data-do="copylog">${icon('copy')}${T('Copy')}</button></div>
  <section><div class="log" id="log" tabindex="0" aria-label="${T('Log')}">${LOG.filter(seen).slice(-1500).map(line).join('') || `<span class="soft">${T('Nothing here yet.')}</span>`}</div></section>`}`;

// ------------------------------------------------------------------ settings
const LANGS = () => S.languages || [['en', 'English']];
const pref = (k, title, h, ctl, sw) => `<div class="opt${sw ? ' sws' : ''}"><div><label for="p-${k}">${T(title)}</label>${h ? `<p>${T(h)}</p>` : ''}</div><div class="ctl">${ctl}</div></div>`;
const psel = (k, list) => `<select id="p-${k}" data-p="${k}">${list.map(([a, b]) => `<option value="${a}" ${String(S.prefs[k] ?? '') === String(a) ? 'selected' : ''}>${esc(b)}</option>`).join('')}</select>`;
const psw = k => `<input type="checkbox" role="switch" class="sw" id="p-${k}" data-p="${k}" ${S.prefs[k] ? 'checked' : ''}>`;
const checkList = () => `<ul class="list checks">${(U.checks || S.checks || []).map(c => `<li class="${c.ok === true ? 'good' : c.ok === false ? 'bad' : ''}">${icon(c.ok === true ? 'check' : c.ok === false ? 'cross' : 'dots')}<div><b>${T(c.name)}</b>${c.text ? `<p class="soft small">${T(c.text, ...(c.args || []))}</p>` : ''}</div>${c.fix && c.ok === false ? `<button class="btn end" data-do="fix" data-v="${c.fix}">${T('Fix it')}</button>` : ''}</li>`).join('')}</ul>`;
const emulatorPanel = () => `<div class="opts">${row('EMULATOR_SELECTION').replace('class="opt', 'style="border:0" class="opt')}${adv() || val('EMULATOR_SELECTION') === 'other' ? row('EMULATOR_IP') + row('EMULATOR_PORT') : ''}</div>
  ${U.found ? `<ul class="list">${U.found.map(d => `<li>${icon('screen', 'soft')}<div><b>${esc(d.name)}</b><p class="soft small">${esc(d.address)}</p></div><button class="btn end" data-do="use" data-v="${esc(JSON.stringify(d))}">${T('Use this one')}</button></li>`).join('') || `<li class="soft">${T('No running emulator was found. Start yours and try again.')}</li>`}</ul>` : ''}
  <div class="moreline row1"><button class="btn" data-do="check">${T('Check everything')}</button><button class="btn" data-do="find">${T('Find running emulators')}</button></div>${U.checks || S.checks?.length ? checkList() : ''}`;
// the website: null while there is none
const siteSwitch = (id, title, help) => `<div class="opt sws"><div><label for="site-${id}">${T(title)}</label><p>${T(help)}</p></div><div class="ctl"><input type="checkbox" role="switch" class="sw" id="site-${id}" data-site="${id}" ${S.site[id] ? 'checked' : ''}></div></div>`;
const sitePanel = () => {
  const s = S.site; if (!s) return '';
  const on = s.state === 'on' || s.state === 'silent', page = `<button class="btn ${s.state === 'waiting' ? 'main' : ''}" data-do="open" data-v="site">${T('Open the website')}</button>`;
  const line = (title, text, button) => `<div class="opt" style="border:0"><div><b>${title}</b><p>${text}</p></div><div class="ctl">${button}</div></div>`;
  return `<section class="panel"><header><h2>${T('Control it from anywhere')}</h2></header><div class="opts">${s.note ? `<p style="color:var(--bad)">${T(s.note)}</p>` : ''}${
    s.state === 'waiting' ? `<div class="opt wide" style="border:0"><div><p>${T('Sign in on the website and type this code there. It is good for 15 minutes. Enter it only in your own account: whoever has the code can control this bot.')}</p></div><b style="font-size:2.4rem;letter-spacing:.2rem;user-select:text" dir="ltr">${esc(s.code)}</b><div class="row1">${page}<button class="btn quiet" data-do="site" data-v="leave">${T('Cancel')}</button></div></div>`
    : s.state === 'on' ? line(T('Connected to the website'), s.account ? T('Account: {0}', s.account) : '', page)
    : s.state === 'silent' ? line(T('The website does not answer'), T('The bot goes on and tries it again by itself.'), page)
    : line(T('On any phone or computer, wherever you are'), T('See on the website what the bot is doing, and start, pause or stop it there. You need a free account.'), `<button class="btn main" data-do="site" data-v="connect">${T('Connect to the website')}</button>`)}${
    on ? siteSwitch('control', 'Control from the website', 'Off: the bot can only be watched there.') + (s.control ? siteSwitch('spend', 'Also jobs that spend something', 'Upgrades, war attacks and the like can then be switched on from the website too. Switching off always works.') : '') + `<div class="moreline"><button class="btn quiet" data-do="site" data-v="leave">${T('Disconnect')}</button></div>` : ''}</div></section>`;
};
pages.settings = () => `<div class="head"><div><h1>${T('Settings')}</h1></div></div>
  <div class="cols"><section class="panel"><header><h2>${T('Game')}</h2></header>${emulatorPanel()}</section>
  <section class="panel"><header><h2>${T('Look and language')}</h2></header><div class="opts">
   ${pref('advanced', 'Advanced', 'Shows every option. Without it you see what most people need.', psw('advanced'), 1).replace('class="opt', 'style="border:0" class="opt')}
   ${pref('language', 'Language', 'The game itself must stay in English: the bot reads its buttons.', psel('language', LANGS()))}
   ${pref('theme', 'Colours', '', psel('theme', [['auto', t('Like the system')], ['light', t('Light')], ['dark', t('Dark')], ['contrast', t('High contrast')]]))}
   ${pref('scale', 'Text size', '', psel('scale', [[.9, '90 %'], [1, '100 %'], [1.15, '115 %'], [1.3, '130 %'], [1.5, '150 %']]))}
   ${adv() ? pref('saver', 'Save power', 'Looks at the screen a little less often while nothing is urgent.', psw('saver'), 1) : ''}</div></section>
  ${sitePanel()}
  <section class="panel"><header><h2>${T('Phone and messages')}</h2></header><div class="opts">${J.phone.map(([h, ks]) => `<h3>${T(h)}</h3>${ks.map(k => row(k)).join('')}`).join('')}${S.web ? `<div class="moreline small">${/127\.0\.0\.1|localhost/.test(S.web) ? '' : T('Open on your phone:')} <b style="user-select:text">${esc(S.web)}</b></div>` : ''}</div></section>
  <section class="panel"><header><h2>${T('Say it in your own words')}</h2></header><div class="opts"><div class="opt wide" style="border:0"><div><p>${T('For example: at least 5k dark, stop after 3 hours, only play at night. You see the changes before they are made.')}</p></div><div class="row1"><input class="field" id="goal" style="flex:1 1 16rem;width:auto" aria-label="${T('Your goal')}"><button class="btn" data-do="goal">${icon('wand')}${T('Show the changes')}</button></div></div></div></section>
  <section class="panel"><header><h2>${T('About')}</h2></header><div class="opts">
   <div class="opt" style="border:0"><div><b>Clash Rekt Bot ${esc(S.version)}</b><p>${esc(S.update?.version ? t('Version {0} is ready', S.update.version) : S.update?.checked ? t('You have the newest version.') : '')}</p></div><div class="ctl"><button class="btn" data-do="${S.update?.version ? 'update' : 'lookup'}">${S.update?.version ? T('Update now') : T('Look for updates')}</button></div></div>
   <div class="opt sws"><div><label for="daily">${T('Look for updates every day')}</label><p>${T('A new version is only installed when you say so.')}</p></div><div class="ctl"><input type="checkbox" role="switch" class="sw" id="daily" ${UPD.daily ? 'checked' : ''}></div></div>
   ${adv() ? `<div class="opt sws"><div><label for="community">${T('Share community statistics')}</label><p>${T('The number of attacks, the loot and whether the bot is running, with a random ID. No names and no pictures.')}</p></div><div class="ctl"><input type="checkbox" role="switch" class="sw" id="community" ${S.community ? 'checked' : ''}></div></div>` : ''}
   <div class="moreline row1">${S.site ? `<button class="btn" data-do="report">${T('Report a problem')}</button>` : ''}<button class="btn" data-do="open" data-v="help">${icon('book')}${T('Help')}</button><button class="btn" data-do="open" data-v="discord">${T('Discord')}</button><button class="btn" data-do="open" data-v="github">GitHub</button>${adv() ? `${UPD.undo ? `<button class="btn" data-do="undo">${T('Back to version {0}', UPD.undo)}</button>` : ''}<button class="btn" data-do="open" data-v="replay">${T('Session replay')}</button><button class="btn" data-do="forgetzoom">${T('Measure the scenery again')}</button><button class="btn" data-do="recovery" ${active() ? '' : 'disabled'}>${T('Run recovery')}</button>` : ''}</div></div></section></div>`;

// ------------------------------------------------------------------ first start
pages.welcome = () => {
  const step = [
    () => `<h1>${T('Welcome')}</h1><p class="soft">${T('Three short steps and the bot can play for you.')}</p>${pref('language', 'Language', 'The game itself must stay in English: the bot reads its buttons.', psel('language', LANGS())).replace('class="opt', 'style="border:0;padding-inline:0" class="opt')}`,
    () => `<h1>${T('Your emulator')}</h1><p class="soft">${T('Open it with Clash of Clans inside, then let the bot look at it.')}</p>${emulatorPanel()}`,
    () => `<h1>${T('What should it do?')}</h1><p class="soft">${T('You can change all of this later under Jobs. Nothing is spent unless you switch it on.')}</p><div class="panel" style="box-shadow:none;border-color:var(--line)">${['attack', 'collect', 'events', 'donate', 'builderbase', 'breaks'].map(id => jobRow(J.jobs.find(j => j.id === id))).join('')}</div>`,
  ];
  return `${U.step ? '' : `<div class="art" style="${scene()}"></div>`}<section class="welcome"><div class="pad"><div class="steps">${step.map((_, i) => `<i class="${i <= U.step ? 'on' : ''}"></i>`).join('')}</div>${step[U.step]()}<div class="row1" style="justify-content:flex-end">${U.step ? `<button class="btn quiet" data-do="step" data-v="-1">${T('Back')}</button>` : ''}<button class="btn main" data-do="step" data-v="1">${T(U.step === 2 ? 'Done' : 'Next')}</button></div></div></section>`;
};

// ------------------------------------------------------------------ frame of the page
const NAV = [['home', 'home', 'Village'], ['jobs', 'list', 'Jobs'], ['accounts', 'people', 'Accounts'], ['activity', 'pulse', 'History'], ['settings', 'gear', 'Settings']];
function nav() {
  $('#help').innerHTML = `<span><b>${T('The bot is free.')}</b> <i>${T('If it helps you, you can help it too.')}</i></span><button class="coffee" data-do="open" data-v="coffee">${icon('cup')}${T('Buy me a coffee')}</button><button class="ways" data-do="open" data-v="support">${T('Other ways to help')}</button>`;
  $('#nav').hidden = U.page === 'welcome'; root.classList.toggle('first', U.page === 'welcome');
  $('#nav').innerHTML = `<div class="brand"><img src="logo.svg" alt="Clash Rekt Bot"></div>${NAV.map(([k, i, s]) => `<button class="nav" data-do="go" data-v="${k}" ${U.page === k ? 'aria-current="page"' : ''}>${icon(i)}<span>${T(s)}</span>${k === 'home' && S.phase === 'problem' || k === 'settings' && S.update?.version ? '<i class="dot"></i>' : ''}</button>`).join('')}<div class="grow"></div>
  <div class="navend">${U.page !== 'home' ? `<button class="btn" data-do="${active() ? 'stop' : 'start'}">${icon(active() ? 'stop' : 'play')}${T(active() ? 'Stop' : 'Start')}</button>` : ''}</div>`;
}
function show() {
  if (!S || !J) return;
  const p = $('#page'), top = p.scrollTop, f = document.activeElement, key = f && p.contains(f) ? f.id : '', at = key && f.selectionStart;
  p.innerHTML = `<div class="in still ${U.page === 'home' ? 'home' : ''}">${pages[U.page]()}</div>`;
  p.scrollTop = top;
  if (key) { const e = document.getElementById(key); if (e) { e.focus({ preventScroll: true }); if (typeof at === 'number') try { e.setSelectionRange(at, at); } catch { } } }
  const log = $('#log'); if (log) log.scrollTop = log.scrollHeight;
}
function go(page) {
  flush(); U.page = page;
  if (page !== 'jobs') { U.job = null; if (U.account) scope(null).then(show); } // the other pages are about the main settings
  nav(); show(); $('#page').scrollTop = 0; tell(); tick();
}
function look() {
  const p = S.prefs, theme = p.theme && p.theme !== 'auto' ? p.theme : matchMedia('(prefers-color-scheme:dark)').matches ? 'dark' : 'light';
  root.dataset.theme = theme; root.style.setProperty('--scale', p.scale || 1); fit();
  root.lang = lang(); root.dir = /^(ar|fa|he|ur)/.test(lang()) ? 'rtl' : 'ltr';
  nav(); show();
}
matchMedia('(prefers-color-scheme:dark)').addEventListener('change', () => S && look());
async function setPref(k, v) {
  S.prefs[k] = v;
  try { await ask('prefs', { [k]: v }); if (k === 'language') WORDS = v === 'en' ? {} : await ask('words', { language: v }); } catch (e) { fail(e); }
  look();
}

// ------------------------------------------------------------------ windows
let closing = null;
function dialog(html, ready) {
  const back = document.activeElement;
  $('#layer').innerHTML = `<div class="dialog" role="dialog" aria-modal="true">${html}</div>`;
  closing = () => { $('#layer').innerHTML = ''; closing = null; back?.focus?.(); };
  ready?.($('.dialog')); ($('.dialog [autofocus]') || $('.dialog button'))?.focus();
}
const sure = (title, text, yes, act) => { dialog(`<header><h2>${T(title)}</h2><p class="soft">${T(text)}</p></header><footer><span class="grow"></span><button class="btn" data-do="close">${T('Cancel')}</button><button class="btn main" id="yes">${T(yes)}</button></footer>`, d => { $('#yes', d).onclick = () => { closing(); act(); }; }); };
// a report to the team: what was written stays until it is sent
let R = null;
const shrunk = async file => { const b = await createImageBitmap(file), by = Math.min(1, 1280 / Math.max(b.width, b.height)), c = document.createElement('canvas'); c.width = b.width * by; c.height = b.height * by; c.getContext('2d').drawImage(b, 0, 0, c.width, c.height); return c.toDataURL('image/jpeg', .8).split(',')[1]; };
function report() {
  R ||= { kind: 'bug', title: '', text: '', contact: '', log: true, shots: [] };
  const field = (k, name, hint) => `<label class="ask"><b>${T(name)}</b>${k === 'text' ? `<textarea class="field" data-r="text" rows="6" placeholder="${T(hint)}">${esc(R.text)}</textarea>` : `<input class="field" data-r="${k}" value="${esc(R[k])}"${k === 'title' ? ' autofocus' : ''} placeholder="${hint ? T(hint) : ''}">`}</label>`;
  dialog(`<header><h2>${T('Tell us')}</h2></header><div class="body report"><div class="focus" role="radiogroup">${[['bug', 'A problem'], ['idea', 'An idea'], ['question', 'A question']].map(([k, name]) => `<button class="chip" role="radio" data-kind="${k}">${T(name)}</button>`).join('')}</div>
   ${field('title', 'In a few words')}${field('text', 'What happened?', 'What did you do, what did you expect, and what came instead?')}${field('contact', 'How can we reach you? You can leave this empty.', 'Your name on Discord or GitHub')}
   <label class="ask"><b><input type="checkbox" id="rl"> ${T('Send the log')}</b><span class="soft">${T('It shows what the bot did. Account names, keys and folders with your name are taken out.')}</span></label><button class="btn quiet" id="rr">${T('Read it first')}</button><pre id="rt" hidden tabindex="0"></pre>
   <div class="ask"><b>${T('Pictures')}</b><span class="soft">${T('Only the ticked ones are sent, four at most. They can show your village and clan name.')}</span></div><div class="picks shots"></div><label class="btn">${T('Add a picture')}<input type="file" id="rf" accept="image/*" multiple class="away"></label>
   <p class="soft">${T('The team of the bot reads it. Log and pictures are deleted two weeks after it is solved.')}</p></div><p class="note bad" id="rn2" role="alert" hidden></p><footer><span class="grow"></span><button class="btn" data-do="close">${T('Cancel')}</button><button class="btn main" id="rs">${T('Send')}</button></footer>`, d => {
    const bad = x => { const e = $('#rn2', d); e.hidden = !x; e.textContent = x ? t(x) : ''; }, kind = () => { $$('[data-kind]', d).forEach(b => b.setAttribute('aria-checked', b.dataset.kind === R.kind)); $('#rl', d).checked = R.log; };
    const ticked = () => R.shots.filter(s => s.on), draw = () => { let own = 0; $('.shots', d).innerHTML = R.shots.map(s => `<button class="pick" aria-pressed="${!!s.on}" data-id="${esc(s.id)}"><img src="${esc(s.pic)}" alt=""><span>${s.name === 'now' ? T('The game now') : s.name ? esc(s.name.replaceAll('_', ' ')) : `${T('Picture')} ${++own}`}</span></button>`).join(''); };
    kind(); draw();
    ask('report', { do: 'look' }).then(r => { R.shots = r.pictures; draw(); }, () => { });
    d.oninput = e => { if (e.target.dataset.r) R[e.target.dataset.r] = e.target.value; };
    $('#rl', d).onchange = e => { R.log = e.target.checked; };
    $('#rr', d).onclick = async () => { try { const p = $('#rt', d); p.textContent = (await ask('report', { do: 'log' })).text; p.hidden = false; p.scrollTop = p.scrollHeight; } catch (e) { bad(e.message); } };
    $('#rf', d).onchange = async e => { bad(''); for (const f of [...e.target.files].slice(0, 8)) try { const s = await ask('report', { do: 'add', data: await shrunk(f) }); s.on = ticked().length < 4; R.shots.push(s); draw(); } catch { bad('This picture cannot be read. Use PNG or JPEG.'); } e.target.value = ''; };
    d.onclick = e => { const k = e.target.closest('[data-kind]'), p = e.target.closest('.shots .pick'); if (k) { R.kind = k.dataset.kind; R.log = R.kind === 'bug'; kind(); } if (p) { const s = R.shots.find(s => s.id === p.dataset.id); s.on = !s.on && ticked().length < 4; draw(); $(`.pick[data-id="${CSS.escape(s.id)}"]`, d)?.focus(); } };
    $('#rs', d).onclick = async e => { const b = e.currentTarget; bad(''); b.disabled = true; b.textContent = t('Sending…'); try { const r = await ask('report', { do: 'send', ...R, shots: undefined, pictures: ticked().map(s => s.id) }); R = null; closing?.(); toast(t('Thank you. Your report has the number {0}.', r.number)); } catch (x) { bad(x.message); b.disabled = false; b.textContent = t('Send'); } };
  });
}
async function pick(k) {
  const l = U.lists[k] ||= await ask('list', { key: k }), counts = k === 'DONATE_TROOPS', most = k === 'SUPER_TROOPS' ? 2 : 0;
  const now_ = new Map(names(k).map(x => { const [a, b] = x.split(':').map(y => y.trim()); return [a, b || '1']; }));
  const known = new Set(l.groups.flatMap(g => g[1].map(x => x.name)));
  const other = [...now_.keys()].filter(x => !known.has(x));
  const tile = x => { const o = now_.has(x.name); return `<button class="pick" aria-pressed="${o}" data-n="${esc(x.name)}">${x.pic ? `<img src="pic/${esc(x.pic)}" alt="" loading="lazy">` : ''}<span>${T(x.title || x.name)}${counts && o ? ` <b class="num">× ${esc(now_.get(x.name) === 'max' ? t('all') : now_.get(x.name))}</b>` : ''}</span></button>`; };
  dialog(`<header><h2>${T(setting(k).title)}</h2><p class="soft">${T(counts ? 'Click again for more of it.' : most ? 'Choose up to two.' : k === 'RAID_MEDALS_PICK' ? 'Nothing ticked means nothing is bought.' : 'Nothing ticked means everything.')}</p>${known.size > 24 ? `<input class="field" type="search" id="pf" autofocus placeholder="${T('Search')}" aria-label="${T('Search')}">` : ''}</header><div class="body"></div>
   ${l.free ? `<div style="padding:0 1.4rem .9rem"><input class="field" id="po" placeholder="${T('Other names, separated by commas')}" aria-label="${T('Other names, separated by commas')}" value="${esc(other.join(', '))}"></div>` : ''}<footer><button class="btn quiet" id="pc">${T('Clear')}</button><span class="grow"></span><button class="btn" data-do="close">${T('Cancel')}</button><button class="btn main" id="ps">${T('Save')}</button></footer>`, d => {
    const draw = () => { const q = ($('#pf', d)?.value || '').toLowerCase().replace(/[^\p{L}\d]/gu, ''), fits = x => !q || (x.name + t(x.title || x.name)).toLowerCase().replace(/[^\p{L}\d]/gu, '').includes(q); $('.body', d).innerHTML = l.groups.map(([h, xs]) => { const ys = xs.filter(fits); return ys.length ? `${h ? `<h3>${T(h)}</h3>` : ''}<div class="picks">${ys.map(tile).join('')}</div>` : ''; }).join('') || `<p class="empty">${T('Nothing found.')}</p>`; };
    draw(); if ($('#pf', d)) $('#pf', d).oninput = draw;
    $('.body', d).onclick = e => { const b = e.target.closest('.pick'); if (!b) return; const x = b.dataset.n, o = now_.get(x), top = $('.body', d).scrollTop;
      if (counts) { const nx = { undefined: '1', 1: '2', 2: '3', 3: '5', 5: '10', 10: 'max' }[o]; nx ? now_.set(x, nx) : now_.delete(x); } else if (o) now_.delete(x); else { if (most && now_.size >= most) now_.delete(now_.keys().next().value); now_.set(x, '1'); }
      draw(); $('.body', d).scrollTop = top; $(`.pick[data-n="${CSS.escape(x)}"]`, d)?.focus(); };
    $('#pc', d).onclick = () => { now_.clear(); if ($('#po', d)) $('#po', d).value = ''; draw(); };
    $('#ps', d).onclick = () => { const order = l.groups.flatMap(g => g[1].map(x => x.name)).filter(x => now_.has(x)), free = l.free ? $('#po', d).value.split(',').map(x => x.trim()).filter(Boolean) : other.filter(x => now_.has(x)); closing(); save({ [k]: [...order.map(x => counts ? `${x}:${now_.get(x)}` : x), ...free].join(', ') }); };
  });
}

// ------------------------------------------------------------------ what the buttons do
const run = path => ask(path).catch(fail);
// a browser gives the clipboard only to pages with https and to this computer; the old way works everywhere
async function copy(s) {
  try { return await navigator.clipboard.writeText(s); } catch { }
  const a = document.createElement('textarea'); a.value = s; document.body.append(a); a.select();
  const ok = document.execCommand('copy'); a.remove(); if (!ok) throw Error('The browser did not allow it. Mark the lines and press Ctrl+C.');
}
const DO = {
  live: () => { U.live = !U.live; tell(); show(); },
  go: v => go(v), start: () => { S.phase = 'starting'; nav(); show(); ask('start').catch(e => { S.phase = 'stopped'; nav(); show(); fail(e); }); }, stop: () => run('stop'), pause: () => run('pause'), resume: () => run('resume'), recovery: () => run('recovery'),
  close: () => closing?.(), advanced: () => setPref('advanced', true), tab: v => { U.tab = v; show(); },
  job: v => { U.job = v || (wide() ? null : ''); if (v === '') U.job = ''; show(); if (!wide()) $('#page').scrollTop = 0; },
  focus: v => save(Object.assign(Object.fromEntries(J.focus_keys.map(k => [k, false])), J.focus.find(f => f[0] === v)[3])),
  plan: v => save(v === 'lootmax' ? { LOOTMAX_ENABLED: true } : { LOOTMAX_ENABLED: false, SELECTED_ATTACK_STRATEGY: v }),
  pick: (v, e) => pick(e.dataset.k).catch(fail),
  less: (v, e) => stepBy(e.dataset.k, -1), more: (v, e) => stepBy(e.dataset.k, 1),
  unown: async (v, e) => { try { const r = await ask('unown', { key: e.dataset.k, account: U.account }); take(r); show(); } catch (x) { fail(x); } },
  ownset: async v => { await scope(v); go('jobs'); },
  play: (v, e) => { S.accounts[v].enabled = e.checked; order(); }, up: v => swap(+v, +v - 1), down: v => swap(+v, +v + 1),
  rename: v => dialog(`<header><h2>${T('Rename')}</h2><input class="field" id="rn" autofocus value="${esc(v)}" aria-label="${T('Name')}"></header><footer><span class="grow"></span><button class="btn" data-do="close">${T('Cancel')}</button><button class="btn main" id="yes">${T('Save')}</button></footer>`, d => { $('#yes', d).onclick = () => { const to = $('#rn', d).value.trim(); closing(); ask('rename', { from: v, to }).then(r => { S.accounts = r; show(); }).catch(fail); }; }),
  forget: () => sure('Forget all accounts?', 'Their own settings are deleted too. The bot learns the accounts again at the next start. Nothing changes in the game.', 'Forget all', () => ask('forget').then(r => { S.accounts = r; U.account = null; show(); }).catch(fail)),
  report: () => report(),
  copylog: () => copy(LOG.filter(seen).join('\n')).then(() => toast(t('Copied')), fail),
  open: v => ask('open', { what: v }).then(r => r?.url && window.open(r.url, '_blank', 'noopener')).catch(fail),
  check: async () => { U.checks = [{ name: 'Looking…', ok: null }]; show(); try { U.checks = await ask('check'); } catch (e) { U.checks = null; fail(e); } show(); },
  find: async () => { toast(t('Looking…')); try { U.found = await ask('find'); } catch (e) { fail(e); } show(); },
  use: async v => { const d = JSON.parse(v); U.found = null; await save({ EMULATOR_SELECTION: d.kind || 'other', EMULATOR_IP: d.host, EMULATOR_PORT: String(d.port) }); DO.check(); },
  fix: v => ask('fix', { what: v }).then(r => r?.url ? window.open(r.url, '_blank', 'noopener') : DO.check()).catch(fail),
  answer: v => ask('answer', { yes: !!v }).catch(fail),
  undo: () => sure('Back to the version before?', 'Your settings and accounts stay as they are. The program closes and opens again.', 'Go back', () => ask('undo').catch(fail)),
  update: () => ask('update').catch(fail), later: () => { S.update.hidden = true; show(); },
  lookup: async () => { try { S.update = await ask('lookup'); if (!S.update.version) toast(t('You have the newest version.')); nav(); show(); } catch (e) { fail(e); } },
  site: v => site(v), community: v => share(!!v), forgetzoom: () => ask('forgetzoom').then(() => toast(t('Done')), fail),
  goal: async () => { try { const r = await ask('goal', { text: $('#goal').value }); if (!r.changes.length) return toast(t('That was not understood. Try simpler words.'));
    dialog(`<header><h2>${T('These settings would change')}</h2></header><div class="body"><ul class="list">${r.changes.map(c => `<li><b>${T(setting(c.key).title)}</b><span class="end">${esc(typeof c.value === 'boolean' ? t(c.value ? 'On' : 'Off') : typeof c.value === 'number' ? n(c.value) : c.value)}</span></li>`).join('')}</ul>${r.unknown?.length ? `<p class="soft">${T('Not understood: {0}', r.unknown.join(', '))}</p>` : ''}</div><footer><span class="grow"></span><button class="btn" data-do="close">${T('Cancel')}</button><button class="btn main" id="yes">${T('Change them')}</button></footer>`, d => { $('#yes', d).onclick = () => { closing(); save(Object.fromEntries(r.changes.map(c => [c.key, c.value]))); }; }); } catch (e) { fail(e); } },
  step: v => { U.step += +v; if (U.step > 2) { setPref('welcomed', true); go('home'); } else show(); },
};
const site = async (what, on) => { try { S.site = await ask('site', { do: what, on }); } catch (e) { fail(e); } show(); };
const share = async v => { try { await ask('community', { on: v }); S.community = v; } catch (e) { fail(e); } show(); };
const order = () => ask('order', { accounts: S.accounts.map(a => [a.name, a.enabled]) }).then(() => show()).catch(fail);
const swap = (a, b) => { const l = S.accounts; [l[a], l[b]] = [l[b], l[a]]; order(); };
async function scope(name) { flush(); if (!name) U.account = null; try { const r = await ask('values', { account: name || null }); U.account = name || null; take(r); } catch (e) { fail(e); } }
const clamp = (s, v) => Math.min(s.max ?? 1e12, Math.max(s.min ?? 0, s.kind === 'float' ? v : Math.round(v)));
// a click changes the number at once, the setting is saved when the clicking stops
let stepTimer, steps = {};
function flush() { clearTimeout(stepTimer); const s = steps; steps = {}; if (Object.keys(s).length) save(s); }
function stepBy(k, dir) { const s = setting(k), v = clamp(s, (Math.round(val(k) / (s.step || 1)) + dir) * (s.step || 1)); V[k] = steps[k] = v; const i = $(`input[data-k="${k}"]`); if (i) i.value = /_PORT$/.test(k) ? v : n(v); clearTimeout(stepTimer); stepTimer = setTimeout(flush, 600); }
// "800k", "1.2m", "1 200 000" and "1,200,000" are all fine
function number(text) {
  const m = /^([\d.,\s'’\u00a0\u202f]+)\s*([kmb]?)/i.exec(text.trim()); if (!m) return null;
  let d = m[1].replace(/[\s'’\u00a0\u202f]/g, '');
  d = m[2] || !/[.,]\d{3}(?!\d)/.test(d) ? d.replace(',', '.') : d.replace(/[.,]/g, '');
  const v = parseFloat(d); return isNaN(v) ? null : v * ({ k: 1e3, m: 1e6, b: 1e9 }[m[2].toLowerCase()] || 1);
}
document.addEventListener('click', e => { if (e.target.id === 'layer') return closing?.(); const b = e.target.closest('[data-do]'); if (b && !b.disabled && b.dataset.do in DO && b.type !== 'checkbox') DO[b.dataset.do](b.dataset.v, b); });
document.addEventListener('change', e => {
  const x = e.target, k = x.dataset.k;
  if (x.dataset.do) return DO[x.dataset.do](x.dataset.v, x);
  if (x.dataset.p) { const v = x.type === 'checkbox' ? x.checked : x.dataset.p === 'scale' ? +x.value : x.value; return setPref(x.dataset.p, v); }
  if (x.id === 'account') return scope(x.value).then(show);
  if (x.id === 'filter') { U.filter = x.value; return show(); }
  if (x.id === 'daily') { UPD.daily = x.checked; return ask('daily', { on: x.checked }).catch(fail); }
  if (x.id === 'community') return share(x.checked);
  if (x.dataset.site) return site(x.dataset.site, x.checked);
  if (!k) return;
  if (x.type === 'checkbox') return save({ [k]: x.checked });
  if (x.tagName === 'SELECT') return save({ [k]: JSON.parse(x.value) });
  if ('num' in x.dataset) { const v = number(x.value); return v === null ? show() : save({ [k]: clamp(setting(k), v) }); }
  save({ [k]: x.value.trim() });
});
document.addEventListener('input', e => { if (e.target.id === 'find') { U.find = e.target.value; show(); } if (e.target.id === 'look') { U.look = e.target.value; show(); } });
document.addEventListener('keydown', e => {
  if (e.key === 'Escape') { if (closing) closing(); else if (U.page === 'jobs' && !wide() && U.job) DO.job(''); }
  else if (e.key === 'Enter' && e.target.id === 'rn') $('#yes').click();
  else if (e.key === 'Enter' && e.target.id === 'goal') DO.goal();
  else if ('num' in (e.target.dataset || {}) && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) { e.preventDefault(); stepBy(e.target.dataset.k, e.key === 'ArrowUp' ? 1 : -1); }
  else if (e.key === 'F5') { e.preventDefault(); if (!active()) DO.start(); }
  else if (e.key === 'F6') { if (active()) DO[S.phase === 'paused' ? 'resume' : 'pause'](); }
  else if (e.key === 'F7') { if (active()) DO.stop(); }
  else if (e.ctrlKey && /^[1-5]$/.test(e.key)) { e.preventDefault(); go(NAV[e.key - 1][0]); }
  else if (e.ctrlKey && /^[+=-]$/.test(e.key)) { e.preventDefault(); const l = [.9, 1, 1.15, 1.3, 1.5], i = l.indexOf(S.prefs.scale || 1) + (e.key === '-' ? -1 : 1); if (l[i]) setPref('scale', l[i]); }
  if (closing && e.key === 'Tab') { const f = $$('button,input,select,textarea', $('.dialog')).filter(x => !x.disabled), i = f.indexOf(document.activeElement); if (e.shiftKey ? i <= 0 : i === f.length - 1) { e.preventDefault(); f[e.shiftKey ? f.length - 1 : 0].focus(); } }
});
let was = innerWidth > 1020; addEventListener('resize', () => { if (was !== fit()) { was = wide(); if (U.page === 'jobs') show(); } });

// ------------------------------------------------------------------ start
async function begin() {
  const r = await ask('hello');
  UPD = r.updates || {}; S = r.state; S.skew = r.now - Date.now() / 1000; C = r.catalogue; J = r.jobs; V = r.values; OWN = r.own || []; LOG = r.log || []; WORDS = r.words || {};
  // a computer that cannot show the window: the first steps are here
  if (!S.prefs.welcomed && /^(127\.0\.0\.1|localhost)$/.test(location.hostname) && !window.demo || r.welcome) U.page = 'welcome';
  look(); tell(); tick();
  // refused for good (readyState 2): the page asks for the password again
  if (!window.demo) { const es = new EventSource('events'); es.onmessage = m => { const [k, d] = JSON.parse(m.data); crb.event(k, d); }; let lost = false; es.onerror = () => { lost = true; if (es.readyState === 2) setTimeout(() => location.reload(), 4000); }; es.onopen = () => { if (lost) location.reload(); }; }
}
begin().catch(e => { $('#page').innerHTML = `<div class="in"><p class="note bad">${esc(e.message)}</p></div>`; });
