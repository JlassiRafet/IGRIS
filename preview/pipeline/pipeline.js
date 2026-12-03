// One task through IGRIS. The tasks are examples; the order of the steps, the four decision questions,
// the risk rules and the limits (2 review rounds, 2 fix rounds) are the real ones from
// crates/igris-core (decide.rs, orchestrate.rs) and examples/igris.example.toml.
//
// Time is virtual: everything (waits, the flying dots, fades, the glints) runs on one clock that the page advances
// (live, once per frame) or that a script advances to an exact moment (?at=MS, or ?rec and window.__igris.advance).
(() => {
const $ = id => document.getElementById(id);
const params = new URLSearchParams(location.search);
const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches;
const at = params.has('at') ? Number(params.get('at')) : null; // seek mode: run to this moment, then stop
const rec = params.has('rec'); // recording mode: a script advances the clock frame by frame
if (at !== null || rec) document.documentElement.classList.add('still');

const mix = (a, b, k) => Math.round(a + (b - a) * k);
const rgb = c => `rgb(${c})`;
// The colours of the terminal app (tui/style.rs), taken from the character art: lavender armour (GLOW), the violet glow of
// the eyes (VIOLET, ACC), the crimson cape (red). The wordmark runs GLOW to ACC with the sheen on top.
const GLOW = [0xee, 0xe5, 0xff], ACC = [0x6a, 0x3d, 0xf0], SHEEN = [0xfa, 0xf7, 0xff], VIOLET = [0xb0, 0x8c, 0xff];
const HEX = { done: '#eee5ff', work: '#b08cff', red: '#ff3038', idle: '#3a3550' };

// Wordmark: decoded from the same half-block rows the terminal app uses (wordmark.rs).
const ROWS = ['▀█▀ █▀▀ █▀█ ▀█▀ █▀▀', '▄█▄ █▄█ █▀▄ ▄█▄ ▄▄█'];
const wm = $('wm'), letters = [];
for (let r = 0; r < 4; r++) for (let c = 0; c < 19; c++) {
  const px = document.createElement('i');
  if ((r % 2 ? '▄█' : '▀█').includes(ROWS[r >> 1][c])) {
    const base = GLOW.map((g, k) => mix(g, ACC[k], (c / 18 + r / 3) / 2));
    px.style.background = rgb(base); letters.push({ px, c, base });
  }
  wm.append(px);
}
const plume = document.createElement('b');
plume.textContent = 'ʅ'; plume.setAttribute('aria-hidden', 'true');
wm.append(plume);
// The sheen of wordmark.rs: a band four columns wide sweeps over the letters in 3.5 s, then rests for 1 s.
function paintWordmark(t) {
  const centre = ((t / 100) % 45) * 27 / 35 - 4;
  for (const l of letters) {
    const k = 0.85 * Math.max(0, 1 - Math.abs(l.c - centre) / 4);
    l.px.style.background = rgb(l.base.map((b, i) => mix(b, SHEEN[i], k)));
  }
}

// The step chip: the call-to-action button of the app. A glint of one bright letter and its glow passes over
// the label and rests, as the "Use Claude Code" button does (widgets.rs, glint).
const chip = $('chip');
let chipText = '', chipLetters = [];
function setChip(label) {
  const s = ' ' + label + ' ';
  if (s === chipText) return;
  chipText = s; chipLetters = [...s].map(ch => Object.assign(document.createElement('span'), { textContent: ch }));
  chip.replaceChildren(...chipLetters);
}
function paintChip(t) {
  const at = ((t / 100) % (chipText.length + 4 + 14)) - 2;
  chipLetters.forEach((e, i) => {
    const k = reduce ? 0 : Math.max(0, 1 - Math.abs(i - at) / 2.2);
    e.style.background = rgb(k < 0.5 ? VIOLET.map((b, j) => mix(b, GLOW[j], k * 2)) : GLOW.map((g, j) => mix(g, SHEEN[j], (k - 0.5) * 2)));
  });
}

// The clock. sleep() and fly() both wait on it, so a run is the same whether it is watched or recorded.
const clock = { t: 0, timers: [], flights: [] };
const pace = Number(params.get('pace')) || 1; // ?pace=1.6 slows the waits and the flights (a recording needs time to read)
const sleep = ms => new Promise(resolve => clock.timers.push({ at: clock.t + ms * pace, resolve }));
const fades = new Map(), fills = new Map(); // box -> {cur, to}: --k of a frame; bar cover -> {cur, to}: percent filled
const cursor = document.querySelector('.cur');
function tick(dt) {
  clock.t += dt;
  clock.flights.forEach(f => f.update(clock.t));
  clock.flights = clock.flights.filter(f => !f.done);
  const due = clock.timers.filter(x => x.at <= clock.t).sort((a, b) => a.at - b.at);
  clock.timers = clock.timers.filter(x => x.at > clock.t);
  due.forEach(x => x.resolve());
  render(dt);
}
function ease(map, dt, ms, apply) {
  const a = 1 - Math.exp(-dt / ms);
  map.forEach((s, el) => {
    if (s.cur === s.to) return;
    s.cur = Math.abs(s.to - s.cur) < 0.003 ? s.to : s.cur + (s.to - s.cur) * a;
    apply(el, s.cur);
  });
}
function render(dt) {
  ease(fades, dt, 110, (el, v) => el.style.setProperty('--k', v.toFixed(3)));
  ease(fills, dt, 170, (el, v) => { el.style.width = (100 - v).toFixed(2) + '%'; });
  if (!reduce) { paintWordmark(clock.t); paintChip(clock.t); }
  if (at === null) cursor.style.opacity = Math.floor(clock.t / 500) % 2 ? 0 : 1;
}

const C = { you: '#ff6b70', hermes: '#9be8d8', igris: HEX.work, claude: '#e3875c', reviewer: '#9fb4c4', shell: '#d8d4ea' };
// A pane's dot: the task statuses of orchestrate.rs (Running, Done, Failed) or idle.
const ST = { idle: [HEX.idle, 'idle'], working: [HEX.work, 'Running'], done: [HEX.done, 'Done'], failed: [HEX.red, 'Failed'] };
const NS = 'http://www.w3.org/2000/svg';

// A short tail of pixels runs along a wire: the task moving from one part to the next.
const TAIL = [[5, '#faf7ff', 1], [4, '#eee5ff', 0.8], [3, '#b08cff', 0.6], [2, '#6a3df0', 0.4]];
function fly(id) {
  const p = $(id), L = p.getTotalLength(), dur = Math.max(450, L * 4.2) * pace, g = $('dots');
  const cs = TAIL.map(([s, col, o]) => {
    const c = document.createElementNS(NS, 'rect');
    c.setAttribute('width', s); c.setAttribute('height', s); c.setAttribute('fill', col); c.setAttribute('opacity', o);
    g.appendChild(c); return [c, s];
  });
  return new Promise(resolve => {
    const t0 = clock.t;
    const f = { done: false, update(now) {
      const t = now - t0;
      cs.forEach(([c, s], i) => {
        const d = Math.max(0, Math.min(L, t / dur * L - i * 8)), pt = p.getPointAtLength(d);
        c.setAttribute('x', Math.round(pt.x - s / 2)); c.setAttribute('y', Math.round(pt.y - s / 2));
      });
      if (t >= dur) { cs.forEach(([c]) => c.remove()); f.done = true; resolve(); }
    } };
    clock.flights.push(f); f.update(t0);
  });
}
const level = (id, to) => { const el = $(id), s = fades.get(el) || { cur: 0, to: 0 }; s.to = to; fades.set(el, s); };
const on = (id, v) => level(id, v ? 1 : 0);
const bar = (id, pct, snap) => { const el = $(id), s = fills.get(el) || { cur: 0, to: 0 }; s.to = pct; if (snap) { s.cur = pct; el.style.width = (100 - pct) + '%'; } fills.set(el, s); };
const cap = (label, text) => { setChip(label); $('cap').textContent = text; };
const state = s => { $('sI').textContent = '[' + s + ']'; };

let lines = [], t0 = 0;
function log(who, msg, tag) {
  const s = Math.round((clock.t - t0) / 1000);
  lines.push({ t: `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`, who, msg, tag: tag || '' });
  lines = lines.slice(-5);
  $('log').innerHTML = lines.map((l, i) =>
    `<div style="opacity:${(0.45 + 0.55 * (i + 1) / lines.length).toFixed(2)}"><span class="d"></span><b style="color:${C[l.who]}">${l.who}</b><span class="ell"></span><span class="d ell" style="text-align:right"></span></div>`).join('');
  [...$('log').children].forEach((d, i) => {
    const s2 = d.querySelectorAll('span'); s2[0].textContent = lines[i].t; s2[1].textContent = lines[i].msg; s2[2].textContent = lines[i].tag;
  });
}

// The decision: the four questions the rules answer (decide.rs), each with a confidence (rules: 1.00).
function setRow(i, v, flag) {
  const r = $('v' + i); r.textContent = v; r.classList.toggle('flag', !!flag);
  bar('b' + i, 100); $('p' + i).textContent = '1.00';
}
const resetRows = () => { for (let i = 0; i < 4; i++) { $('v' + i).textContent = '…'; $('v' + i).classList.remove('flag'); bar('b' + i, 0, true); $('p' + i).textContent = '—'; } };

const panes = ['idle', 'idle', 'idle'];
function pane(i, st, pct, act) {
  panes[i] = st; const [c, w] = ST[st];
  bar('pb' + i, pct, pct === 0); $('pp' + i).textContent = pct + '%'; if (act) $('pa' + i).textContent = act;
  $('pd' + i).style.background = c; $('ps' + i).textContent = w; $('ps' + i).style.color = st === 'idle' ? '' : c;
  $('pn' + i).classList.toggle('done', st === 'done'); $('pn' + i).classList.toggle('fail', st === 'failed');
  level('pn' + i, st === 'working' || st === 'failed' ? 1 : st === 'done' ? 0.55 : 0);
  const roll = panes.includes('failed') ? 'failed' : panes.includes('working') ? 'working' : panes.includes('done') ? 'done' : 'idle';
  on('bHrd', roll === 'working');
  $('sR').textContent = '[3 panes · ' + ST[roll][1].toLowerCase() + ']';
  $('sC').textContent = '[' + (panes[1] === 'working' ? 'reviewing' : ST[panes[1]][1].toLowerCase()) + ']';
}

// Example tasks. tier is small for short fix, rename, typo or bump tasks. Risk is high when the task has
// a risky word (migration, deploy, secret, auth, delete, drop) or touches a risky path.
const TASKS = [
  { msg: 'fix the failing cart test', tier: 'small', files: ['src/cart.ts'], tests: 57,
    acts: ['reading the test log', 'editing src/cart.ts', 'running the cart test'] },
  { msg: 'add rate limiting to the api', tier: 'mid', files: ['src/api/limiter.ts', 'src/api/routes.ts', 'test/limiter.test.ts'], tests: 84,
    changes: 'no test for the 429 case', acts: ['reading src/api/', 'writing limiter.ts', 'wiring routes.ts'] },
  { msg: 'add a users table migration', tier: 'mid', risky: 'risky word: migration', files: ['db/migrations/014_users.sql'], tests: 61,
    acts: ['reading db/schema', 'writing 014_users.sql', 'dry run on a copy'] },
  { msg: 'bump axios to 1.7', tier: 'small', files: ['package.json', 'package-lock.json'], tests: 112,
    fail: '3 snapshot tests changed', acts: ['reading package.json', 'bumping axios', 'updating the lockfile'] }
];
let done = 0;

async function runTask(T, last) {
  t0 = clock.t; lines = []; $('log').innerHTML = ''; resetRows();
  for (let i = 0; i < 3; i++) pane(i, 'idle', 0, 'waiting');
  ['bYou', 'bHer', 'bDec', 'bRep'].forEach(id => on(id, 0));
  $('repMsg').textContent = 'nothing to report yet'; $('youMsg').textContent = '» …'; $('hTask').textContent = '» waiting';
  const high = !!T.risky, run = `igris run --task "${T.msg}"`;
  $('cmd').textContent = 'igris run'; state('idle');
  const files = T.files.length + (T.files.length > 1 ? ' files' : ' file');

  on('bYou', 1); $('youMsg').textContent = '» ' + T.msg;
  cap('Ask', 'You describe the task in plain words, in chat or at the terminal.'); log('you', `"${T.msg}"`, 'chat');
  await sleep(700); await fly('pYou'); on('bYou', 0);
  on('bHer', 1); $('hTask').textContent = '» ' + run; await sleep(500);
  $('cmd').textContent = run; log('hermes', run, '');

  cap('Decide', 'IGRIS answers four questions: which agent builds, how big the task is, how risky it is, and whether you must approve it.');
  await fly('pDec'); on('bHer', 0); on('bDec', 1); state('deciding');
  const out = [['claude'], [T.tier], [high ? 'high' : 'low', high], [high ? 'yes' : 'no', high]];
  for (let i = 0; i < 4; i++) { setRow(i, ...out[i]); await sleep(450); }
  log('igris', `agent=claude tier=${T.tier} risk=${high ? 'high' : 'low'} needs_approval=${high ? 'yes' : 'no'}`, 'rules 1.00');
  if (high) {
    state('needs approval'); cap('Approve', `Risky (${T.risky}): IGRIS stops with exit 3 and nothing runs. Hermes asks you.`);
    log('igris', `exit 3 · needs approval (${T.risky})`, 'exit 3'); await sleep(900);
    on('bDec', 0); on('bHer', 1); log('hermes', 'asks you to approve', ''); on('bYou', 1);
    $('youMsg').textContent = '» approve? y/n'; await fly('pYouB'); await sleep(1200);
    $('youMsg').textContent = '» y'; log('you', 'y', 'approved'); await fly('pYou'); on('bYou', 0);
    $('hTask').textContent = '» ' + run + ' --approved'; $('cmd').textContent = run + ' --approved';
    log('hermes', 'igris run --approved', ''); await sleep(400);
    await fly('pDec'); on('bHer', 0); on('bDec', 1);
  }
  await sleep(300); on('bDec', 0);

  state('running');
  cap('Build', 'IGRIS starts the builder in a Herdr pane, in its own git worktree.');
  await fly('pBld'); pane(0, 'working', 5, 'starting'); log('igris', 'build: claude, own worktree', '');
  for (let k = 0; k < 3; k++) { await sleep(750); pane(0, 'working', (k + 1) * 28, T.acts[k]); }
  await sleep(500); pane(0, 'done', 100, files + ' changed'); log('claude', `${files} changed`, T.files[0]);

  cap('Review', 'A different agent reviews the diff, read-only. It approves, or asks for changes (at most 2 rounds).');
  await fly('pRev'); pane(1, 'working', 25, 'reading the diff'); log('reviewer', 'reading the diff', 'read-only');
  await sleep(800); pane(1, 'working', 65, 'checking the change'); await sleep(700);
  if (T.changes) {
    pane(1, 'done', 100, 'changes asked'); log('reviewer', `changes requested: ${T.changes}`, 'review round 1 of 2');
    cap('Fix', 'The reviewer asked for changes. The builder fixes them and the reviewer looks again (round 1 of 2).');
    await sleep(600); await fly('pFix'); pane(0, 'working', 80, 'adding the test');
    await sleep(900); pane(0, 'done', 100, 'test added'); log('claude', 'added the missing test', 'review fix');
    await fly('pRev'); pane(1, 'working', 50, 'reading the diff again'); await sleep(700);
  }
  pane(1, 'done', 100, 'approved'); log('reviewer', 'approved', '');

  cap('Check', 'IGRIS runs your check command. Exit 0 is a pass, whatever an agent says.');
  await fly('pChk'); pane(2, 'working', 10, 'npm test'); log('shell', 'npm test', 'your checks.command');
  await sleep(700); pane(2, 'working', 55, 'running ' + T.tests + ' tests'); await sleep(800);
  if (T.fail) {
    pane(2, 'failed', 100, 'exit 1'); log('shell', `exit 1 · ${T.fail}`, 'fix round 1 of 2');
    cap('Fix', 'The checks failed (exit 1). The builder fixes it and the checks run again (fix round 1 of 2).');
    await sleep(600); await fly('pFixS'); pane(0, 'working', 60, 'updating snapshots');
    await sleep(1000); pane(0, 'done', 100, 'snapshots updated'); log('claude', 'updated the snapshots', 'fix round 1');
    await sleep(300); await fly('pChk'); pane(2, 'working', 40, 'npm test'); log('shell', 'npm test', ''); await sleep(900);
  }
  pane(2, 'done', 100, T.tests + ' passed'); log('shell', `exit 0 · ${T.tests} passed`, 'exit 0');

  state('done'); cap('Report', 'IGRIS reports the verdict and Hermes tells you. Nothing merges until you say so.');
  await sleep(400); await fly('pRep'); on('bRep', 1);
  const reviews = T.changes ? 1 : 0, fixes = T.fail ? 1 : 0;
  $('repMsg').textContent = `approved · ${reviews} review ${reviews === 1 ? 'round' : 'rounds'} · ${fixes} fix ${fixes === 1 ? 'round' : 'rounds'} · ${files} · ${T.tests} tests passed · ready to merge`;
  log('igris', 'done: approved, ready to merge', 'exit 0'); log('hermes', 'tells you', ''); await sleep(1500);
  cap('Merge', 'You say merge. Hermes runs igris merge: fast-forward only, into main.');
  on('bYou', 1); $('youMsg').textContent = '» merge it'; log('you', 'merge it', ''); await sleep(700);
  log('hermes', 'igris merge', ''); await sleep(500);
  log('igris', 'merged into main (fast-forward only)', ''); $('repMsg').textContent = `merged into main · ${files} · ${T.tests} tests passed`;
  done++; $('hDone').textContent = done; on('bYou', 0);
  if (last) return;
  await sleep(3200);
}

// Fit: the pipeline is drawn at 800 x 850 and scaled to the page, never below 0.72 (it scrolls then).
const wrap = $('wrap'), scroll = $('scroll'), stage = $('stage');
function fit() {
  const s = Math.max(0.72, Math.min(1, wrap.clientWidth / 800));
  stage.style.transform = 'scale(' + s + ')'; scroll.style.height = Math.ceil(850 * s) + 'px';
}
new ResizeObserver(fit).observe(wrap); fit();

// ?task=0..3 picks the task for a still frame or a recording.
const pick = params.has('task') && TASKS[Number(params.get('task'))] ? Number(params.get('task')) : 1;
const flush = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };

(async () => {
  if (rec) {
    // A script calls advance(ms) once per video frame; the page never moves on its own.
    let end = null;
    runTask(TASKS[pick], true).then(() => { end = Math.round(clock.t); });
    render(0);
    window.__igris = { advance: async ms => { tick(ms); await flush(); return { t: clock.t, end }; } };
    return;
  }
  if (at !== null || reduce) {
    // Run the chosen task on the virtual clock: to `at` ms (the GIF frames), or to its end (reduced motion).
    let finished = false;
    runTask(TASKS[pick], true).then(() => { finished = true; document.body.dataset.end = String(Math.round(clock.t)); });
    while (!finished && (at === null || clock.t < at)) { tick(20); await flush(); }
    return;
  }
  // Live: one real frame advances the clock by the time that passed (never more than 100 ms).
  const order = TASKS.map((_, i) => i).sort(() => Math.random() - 0.5);
  (async () => { for (;;) for (const i of order) await runTask(TASKS[i]); })();
  let last;
  const frame = now => { tick(Math.min(100, now - (last ?? now))); last = now; requestAnimationFrame(frame); };
  requestAnimationFrame(frame);
})();
})();
