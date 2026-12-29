'use strict';
/* The features you can try. Uses $, all, clamp, tint, still and CHANNELS from main.js. */
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
/** Calls `go(true)` when something comes into view and `go(false)` when it leaves. */
const seen = (el, go) => new IntersectionObserver(([e]) => go(e.isIntersecting), { rootMargin: '80px' }).observe(el);
const person = (face, hue) => `<span class="av" style="--h:${hue}"><svg><use href="#f-${face}"/></svg></span>`;

/* ---------- Away from home: carry the phone out of the house ---------- */
{
  const scene = $('scene'), phone = $('carry'), film = $('trip'), wire = $('wire').firstElementChild, [ready, seenBar] = phone.querySelectorAll('.ahead i');
  const SAYS = { home: 'On the home Wi-Fi, the phone gets the original file if it can play it.', between: 'No network for a moment. The phone plays what it has already loaded.', away: 'On cellular, the same movie went on without a stop. You decide how much data it may use.' };
  const NAMES = { home: 'Home Wi-Fi', between: 'Changing networks', away: 'Cellular' };
  let at = 0, net = 'home', out = false, reserve = 0.3, timer, run = 0, last = 0, near = false;
  const wide = () => scene.clientWidth - phone.offsetWidth - phone.offsetLeft - Math.min(phone.offsetLeft, scene.clientWidth / 26);
  function set(n) { net = n; scene.dataset.net = n; $('net').textContent = NAMES[n]; $('trip-says').textContent = SAYS[n]; phone.setAttribute('aria-valuetext', NAMES[n]); }
  function place() {
    const x = at * wide(), house = scene.querySelector('.house'), roof = house.clientWidth, s = scene.getBoundingClientRect(), box = house.querySelector('.box').getBoundingClientRect(), mast = scene.querySelector('.mast').getBoundingClientRect();
    phone.style.transform = `translateX(${x}px)`; phone.setAttribute('aria-valuenow', Math.round(at * 100));
    const cx = phone.offsetLeft + x + phone.offsetWidth / 2, top = phone.offsetTop + 2, bx = box.left - s.left + box.width / 2, by = box.top - s.top, mx = mast.left - s.left + mast.width / 2, my = mast.top - s.top + mast.height * 0.05;
    const left = cx > roof * 0.94;
    if (left !== out) { out = left; clearTimeout(timer); set('between'); timer = setTimeout(() => { set(out ? 'away' : 'home'); place(); }, 1300); $('go').textContent = out ? 'Come back home' : 'Leave the house'; }
    wire.setAttribute('d', net === 'home' ? `M${bx} ${box.bottom - s.top}L${cx} ${top}` : `M${bx} ${by}Q${(bx + mx) / 2} ${Math.min(by, my) - 46} ${mx} ${my}Q${(mx + cx) / 2} ${my + 6} ${cx} ${top}`);
  }
    /** What is loaded runs ahead of what is played, and shrinks while there is no network. */
  function bar(t) { if (!near) return; const d = Math.min(0.1, (t - last) / 1000 || 0); last = t; reserve = clamp(reserve + d * (net === 'between' ? -0.09 : 0.08), 0.06, 0.3); const p = film.duration ? film.currentTime / film.duration : 0; seenBar.style.transform = `scaleX(${p})`; ready.style.transform = `scaleX(${Math.min(1, p + reserve)})`; requestAnimationFrame(bar); }
  function walk(to) {
    const from = at, begin = performance.now(), mine = ++run; if (still.matches) { at = to; return place(); }
    const step = (t) => { if (mine !== run) return; const k = clamp((t - begin) / 1700, 0, 1); at = from + (to - from) * (k < 0.5 ? 2 * k * k : 1 - (2 - 2 * k) ** 2 / 2); place(); if (k < 1) requestAnimationFrame(step); };
    requestAnimationFrame(step);
  }
  let grip = 0;
  phone.addEventListener('pointerdown', (e) => { if (e.button) return; run++; phone.setPointerCapture(e.pointerId); phone.classList.add('held'); grip = e.clientX - at * wide(); });
  phone.addEventListener('pointermove', (e) => { if (phone.classList.contains('held')) { at = clamp((e.clientX - grip) / wide(), 0, 1); place(); } });
  for (const end of ['pointerup', 'pointercancel']) phone.addEventListener(end, () => phone.classList.remove('held'));
  phone.addEventListener('keydown', (e) => { const to = { ArrowLeft: at - 0.1, ArrowRight: at + 0.1, Home: 0, End: 1 }[e.key]; if (to !== undefined) { e.preventDefault(); run++; at = clamp(to, 0, 1); place(); } });
  $('go').addEventListener('click', () => walk(out ? 0 : 1));
  seen(scene, (on) => { near = on; if (on) { if (!film.src) film.src = `media/sintel.${type}`; if (!still.matches) film.play().catch(() => {}); requestAnimationFrame(bar); } else film.pause(); });
  set('home'); new ResizeObserver(place).observe(scene);
}

/* ---------- Watch together: one film drawn on three screens ---------- */
{
  const film = $('film'), seats = all('.seat button', $('room')), names = ['Sam', 'Robin', 'June'], first = new Image();
  const canvases = seats.map((b) => b.querySelector('canvas')), pens = canvases.map((c) => c.getContext('2d'));
  let playing = !still.matches, near = false, stalled = false, timer;
  const paint = (from) => { const w = from.videoWidth || from.naturalWidth, h = from.videoHeight || from.naturalHeight, cut = Math.min(h, (w * 9) / 16); if (w) pens.forEach((p, i) => p.drawImage(from, 0, (h - cut) / 2, w, cut, 0, 0, canvases[i].width, canvases[i].height)); };
  const loop = () => { if (!near || film.paused) return; if (film.readyState > 1) paint(film); requestAnimationFrame(loop); };
  const say = (line, but) => { clearTimeout(timer); seats.forEach((b, i) => { const n = b.querySelector('.note'); n.textContent = i === but ? '' : line; n.classList.toggle('on', i !== but && !!line); }); timer = line && setTimeout(() => say(''), 2600); };
  const show = () => { seats.forEach((b, i) => { b.classList.toggle('stopped', !playing); b.classList.toggle('stalled', stalled && i === 2); b.setAttribute('aria-label', `${playing ? 'Pause' : 'Play'} on ${names[i]}’s screen`); }); if (near && playing && !stalled) film.play().then(loop).catch(() => {}); else film.pause(); };
  first.onload = () => { if (film.readyState < 2) paint(first); }; first.src = 'media/llama.webp';
  seen($('room'), (on) => { near = on; if (on && !film.src) film.src = `media/llama.${type}`; show(); });
  seats.forEach((b, i) => b.addEventListener('click', () => { if (stalled) return; playing = !playing; show(); say(`${names[i]} ${playing ? 'pressed play' : 'paused'}`, i); }));
  $('stall').addEventListener('click', async () => {
    if (stalled) return; stalled = playing = true; $('stall').disabled = true; show(); say('Waiting for June', 2); clearTimeout(timer);
    await wait(3200); stalled = false; $('stall').disabled = false; say(''); show();
  });
}

/* ---------- One connection: people on the same 90 minutes ---------- */
{
  const river = $('river'), tip = $('r-tip'), shot = tip.firstElementChild, FULL = 90;
  const guests = [['Sam', 'shark', 195, 0], ['Robin', 'fox', 40, 21], ['June', 'octopus', 318, 48], ['Alex', 'whale', 246, 7], ['Kim', 'cat', 80, 34], ['Max', 'robot', 220, 63], ['Lou', 'rocket', 25, 0], ['Noor', 'popcorn', 345, 77], ['Ira', 'fox', 130, 14], ['Bo', 'cat', 282, 56]];
  const pins = []; shot.style.backgroundImage = 'url(media/spring-strip.webp)';
  const words = (m) => (m < 1 ? 'Live' : `${Math.round(m)} min`);
  /** People who are close together stand on each other's shoulders. */
  function place() {
    const w = river.clientWidth - 48, lanes = [];
    for (const p of [...pins].sort((a, b) => b.min - a.min)) {
      const x = 24 + (1 - p.min / FULL) * w; let n = lanes.findIndex((end) => x - end >= 62); if (n < 0) n = lanes.length; lanes[n] = x;
      p.el.style.transform = `translate(${x - 28}px, ${-n * 82}px)`; p.el.style.setProperty('--stem', `${n * 82 + 12}px`); p.el.lastElementChild.textContent = words(p.min); p.el.classList.toggle('live', p.min < 1);
      p.el.setAttribute('aria-valuenow', Math.round(FULL - p.min)); p.el.setAttribute('aria-valuetext', p.min < 1 ? 'Live' : `${Math.round(p.min)} minutes behind live`);
    }
    river.style.setProperty('--lanes', Math.max(2, lanes.length));
  }
  function add([name, face, hue, min]) {
    const el = document.createElement('div'), p = { el, min }; el.className = 'pin'; el.tabIndex = 0; el.innerHTML = `${person(face, hue)}<b></b>`;
    for (const [k, v] of Object.entries({ role: 'slider', 'aria-label': `${name}’s place in the channel`, 'aria-valuemin': 0, 'aria-valuemax': FULL })) el.setAttribute(k, v);
    const move = (e) => {
      const r = river.getBoundingClientRect(); p.min = clamp((1 - (e.clientX - r.left - 24) / (r.width - 48)) * FULL, 0, FULL); if (p.min < 1.5) p.min = 0; place();
      const w = shot.offsetWidth || 200; tip.hidden = false; shot.style.backgroundPositionX = `${-Math.floor(((FULL - p.min) / FULL) * 23) * w}px`; tip.style.left = `${clamp(e.clientX - r.left, w / 2 + 4, r.width - w / 2 - 4)}px`;
    };
    el.addEventListener('pointerdown', (e) => { if (e.button) return; el.setPointerCapture(e.pointerId); el.classList.add('held'); move(e); });
    el.addEventListener('pointermove', (e) => el.classList.contains('held') && move(e));
    for (const end of ['pointerup', 'pointercancel']) el.addEventListener(end, () => { el.classList.remove('held'); tip.hidden = true; });
    el.addEventListener('keydown', (e) => { const by = { ArrowLeft: 5, ArrowRight: -5, Home: FULL, End: -FULL }[e.key]; if (by) { e.preventDefault(); p.min = clamp(p.min + by, 0, FULL); place(); } });
    river.append(el); pins.push(p); place(); $('n-people').textContent = pins.length;
    if (!still.matches) el.firstElementChild.animate([{ scale: 0.6, opacity: 0 }, { scale: 1, opacity: 1 }], { duration: 320, easing: 'cubic-bezier(.23, 1, .32, 1)' });
  }
  guests.slice(0, 4).forEach(add); new ResizeObserver(place).observe(river);
  $('more-people').addEventListener('click', () => {
    if (pins.length < guests.length) add(guests[pins.length]); else while (pins.length > 4) pins.pop().el.remove();
    place(); $('n-people').textContent = pins.length; $('more-people').textContent = pins.length < guests.length ? 'Add somebody' : 'Send some home';
  });
}

/* ---------- Game day. Every team here is made up. ---------- */
{
  const T = { gul: ['Gulls', 'GUL', '#2b6fb8'], fox: ['Foxes', 'FOX', '#c65a22'], pin: ['Pines', 'PIN', '#1f7a4d'], com: ['Comets', 'COM', '#7a4fc4'], ott: ['Otters', 'OTT', '#8a5a34'], lyn: ['Lynx', 'LYN', '#b98a12'], owl: ['Night Owls', 'OWL', '#3a4a8c'], ram: ['Ramblers', 'RAM', '#b3273e'], tid: ['Tides', 'TID', '#12808c'], elk: ['Elks', 'ELK', '#5d7a1f'], sol: ['Solar', 'SOL', '#cf7a10'], whl: ['Whalers', 'WHL', '#2a5fa8'] };
  const G = [
    { a: 'ram', b: 'pin', s: [17, 20], league: 'Football', when: '3rd', left: 512, step: [3, 7], on: 'Harbor One', live: true }, { a: 'com', b: 'lyn', s: [64, 58], league: 'Basketball', when: '3rd', left: 247, step: [2, 3], on: 'Northlight', more: 1, live: true },
    { a: 'ott', b: 'whl', s: [2, 1], league: 'Hockey', when: '2nd', left: 731, step: [1, 1], on: 'Short Stack', live: true }, { a: 'gul', b: 'tid', s: [1, 1], league: 'Soccer', min: 71, step: [1, 1], on: 'Open Cinema', live: true },
    { a: 'fox', b: 'elk', league: 'Football', at: '7:15 PM', on: 'Harbor One' }, { a: 'owl', b: 'sol', league: 'Basketball', at: '8:30 PM', on: 'Night Owl', more: 2 },
  ];
  const list = $('gamelist'), mine = new Set();
  const heart = (on) => `<svg class="${on ? 'full' : ''}"><use href="#i-heart"/></svg>`;
  const clockOf = (g) => (g.live ? `<i></i>${g.min ? `${g.min}’` : `${g.when} ${clock(g.left)}`}` : g.at);
  G.forEach((g, i) => {
    const li = document.createElement('li'); g.el = li; g.i = i; li.style.cssText = `--a:${T[g.a][2]};--b:${T[g.b][2]}`;
    const side = (k, n) => `<button type="button" class="team" data-t="${k}" aria-pressed="false" aria-label="Follow the ${T[k][0]}"><span class="badge" style="--c:${T[k][2]}">${T[k][1]}</span><b>${T[k][0]}</b>${heart(false)}<em>${g.s ? g.s[n] : ''}</em></button>`;
    li.innerHTML = `<p class="g-top"><span>${g.league}</span><span class="g-when">${clockOf(g)}</span></p>${side(g.a, 0)}${side(g.b, 1)}<p class="g-on">${g.on}${g.more ? `<span>+${g.more}</span>` : ''}</p>`; list.append(li);
  });
  list.addEventListener('click', (e) => {
    const b = e.target.closest('.team'); if (!b) return; const k = b.dataset.t; if (mine.has(k)) mine.delete(k); else mine.add(k);
    b.setAttribute('aria-pressed', mine.has(k)); b.querySelector('svg').classList.toggle('full', mine.has(k)); b.setAttribute('aria-label', `${mine.has(k) ? 'Stop following' : 'Follow'} the ${T[k][0]}`);
    const was = new Map(G.map((g) => [g, g.el.getBoundingClientRect()])), own = (g) => (mine.has(g.a) || mine.has(g.b) ? 0 : 1);
    [...G].sort((x, y) => own(x) - own(y) || x.i - y.i).forEach((g) => { g.el.classList.toggle('mine', !own(g)); list.append(g.el); }); b.focus({ preventScroll: true });
    if (!still.matches) G.forEach((g) => { const o = was.get(g), n = g.el.getBoundingClientRect(); if (o.left !== n.left || o.top !== n.top) g.el.animate([{ transform: `translate(${o.left - n.left}px, ${o.top - n.top}px)` }, { transform: 'none' }], { duration: 480, easing: 'cubic-bezier(.23, 1, .32, 1)' }); });
  });
  let on = false; seen(list, (x) => { on = x; });
  setInterval(() => {
    if (!on) return;
    for (const g of G) if (g.live) {
      if (g.min) { if (Math.random() < 0.05) g.min = Math.min(89, g.min + 1); } else g.left = g.left > 1 ? g.left - 1 : 720;
      g.el.querySelector('.g-when').innerHTML = clockOf(g);
      if (Math.random() < (g.league === 'Basketball' ? 0.14 : 0.018)) { const n = Math.random() < 0.5 ? 0 : 1, em = all('em', g.el)[n]; g.s[n] += g.step[Math.random() < 0.6 ? 0 : 1]; em.textContent = g.s[n]; if (!still.matches) em.animate([{ scale: 1.45 }, { scale: 1 }], { duration: 500, easing: 'cubic-bezier(.23, 1, .32, 1)' }); }
    }
  }, 1000);
}

/* ---------- The intro: the same piece of music in three episodes ---------- */
{
  const waves = $('waves'), button = $('listen'), heard = $('heard'), COUNT = 110, INTRO = 26, STEP = 9;
  let stepNow = 0, starts = [], busy = false;
  const loud = () => 0.12 + Math.random() ** 1.7 * 0.75;
  function season() {
    const tune = Array.from({ length: INTRO }, (_, i) => 0.35 + 0.6 * Math.abs(Math.sin(i * 0.9) * Math.cos(i * 0.37))); starts = [30, 52, 40].map((x) => x + Math.floor(Math.random() * 9) - 4);
    waves.innerHTML = starts.map((s, r) => `<div class="ep"><small>Episode ${r + 1}</small><div class="wave" style="--x:${-12 - r * 3}">${Array.from({ length: COUNT }, (_, i) => { const t = i - s, own = t >= 0 && t < INTRO; return `<i class="${own ? 'in' : ''}" style="--v:${(own ? tune[t] : loud()).toFixed(2)};--d:${(i / COUNT).toFixed(2)}s"></i>`; }).join('')}</div></div>`).join('');
  }
  /** Where the needle stands, counted in bars. */
  const needle = () => Math.round(waves.clientWidth * 0.3 / STEP);
  const slide = (by) => all('.wave', waves).forEach((w, r) => w.style.setProperty('--x', needle() - starts[r] - by));
  season();
  button.addEventListener('click', async () => {
    if (busy) return; busy = true;
    if (stepNow === 0) { waves.classList.add('scan'); heard.textContent = 'Listening for what they share'; button.disabled = true; await wait(still.matches ? 0 : 1500); waves.classList.remove('scan'); waves.classList.add('found'); slide(0); heard.textContent = 'Found it, in all three'; button.textContent = 'Skip intro'; button.disabled = false; button.focus({ preventScroll: true }); }
    else if (stepNow === 1) { slide(INTRO); heard.textContent = 'On with the show'; button.textContent = 'Another season'; }
    else { waves.classList.remove('found'); season(); heard.textContent = 'Three episodes, one season'; button.textContent = 'Find the intro'; }
    stepNow = (stepNow + 1) % 3; busy = false;
  });
  addEventListener('resize', () => { if (stepNow === 1) slide(0); else if (stepNow === 2) slide(INTRO); });
}

/* ---------- Requests, in the words the apps use ---------- */
{
  const W = [['charge', 'Charge', 2022], ['sprite', 'Sprite Fright', 2021], ['tears', 'Tears of Steel', 2012], ['wing', 'Wing It!', 2023]], list = $('wishes');
  list.innerHTML = W.map(([id, title, year]) => `<li><div class="art"><img src="media/${id}-poster.webp" width="400" height="600" alt="" loading="lazy"><i class="load"></i></div><b>${title}</b><small>${year}</small><button type="button" class="btn slim" aria-label="Request ${title}">Request</button><p aria-live="polite"></p></li>`).join('');
  list.addEventListener('click', async (e) => {
    const b = e.target.closest('button'); if (!b) return; const li = b.closest('li'), p = li.querySelector('p'), bar = li.querySelector('.load');
    b.hidden = true; li.classList.add('asked'); p.textContent = 'Waiting for approval'; await wait(1300); p.textContent = 'Looking for it'; await wait(1400);
    for (let n = 0; n < 100; n = Math.min(100, n + 3 + Math.random() * 9)) { p.textContent = `Downloading, ${Math.round(n)}%`; bar.style.transform = `scaleX(${n / 100})`; await wait(130); }
    bar.style.transform = 'scaleX(1)'; p.textContent = 'Almost ready'; await wait(900); li.classList.add('here'); p.innerHTML = '<svg><use href="#i-check"/></svg>Ready to watch';
  });
}

/* ---------- Your year. The rules are those of server/src/recap.rs. ---------- */
{
  const DAYS = { 'After dinner': [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.1, 0.1, 0, 0, 0.1, 0.3, 0.5, 0.9, 1, 0.7, 0.2, 0], 'Past midnight': [0.9, 0.7, 0.4, 0.1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0.1, 0.2, 0.4, 0.6, 0.9, 1], 'Before work': [0, 0, 0, 0, 0, 0.5, 0.9, 1, 0.5, 0.1, 0, 0, 0, 0, 0, 0, 0, 0, 0.1, 0.3, 0.4, 0.2, 0, 0] };
  const KINDS = ['Movies', 'Shows', 'Live TV', 'A bit of all'], LINES = { 'Channel surfer': 'Live TV is where you spend most of your time.', 'Night owl': 'Most of your watching happens late at night.', 'Early bird': 'You like to watch in the morning.', 'Film lover': 'Movies make up most of your time.', 'Series devotee': 'TV shows make up most of your time.', 'All-rounder': 'A bit of everything: movies, shows and more.', 'Just getting started': 'Watch a little more and this page fills up.' };
  const box = $('hours'); let day = [...DAYS['After dinner']], kind = 0, drawing = false;
  box.innerHTML = day.map(() => '<i></i>').join('');
  function tell() {
    const sum = day.reduce((a, b) => a + b, 0), part = (h) => h.reduce((a, i) => a + day[i], 0) / (sum || 1);
    const word = sum < 0.05 ? 'Just getting started' : kind === 2 ? 'Channel surfer' : part([22, 23, 0, 1, 2, 3]) > 0.35 ? 'Night owl' : part([5, 6, 7, 8, 9]) > 0.25 ? 'Early bird' : kind === 0 ? 'Film lover' : kind === 1 ? 'Series devotee' : 'All-rounder';
    [...box.children].forEach((b, i) => { b.style.transform = `scaleY(${Math.max(0.03, day[i])})`; });
    if ($('y-word').textContent !== word) { $('y-word').textContent = word; if (!still.matches) $('y-word').animate([{ opacity: 0, translate: '0 10px' }, { opacity: 1, translate: '0 0' }], { duration: 300, easing: 'cubic-bezier(.23, 1, .32, 1)' }); }
    $('y-hours').textContent = `${Math.round(sum * 365 * 0.5).toLocaleString('en-US')} hours of watching`; $('y-line').textContent = LINES[word];
  }
  const chips = (el, names, pick) => { el.innerHTML = names.map((n) => `<button type="button" aria-pressed="false">${n}</button>`).join(''); press(el, el.children[0]); el.addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) { press(el, b); pick([...el.children].indexOf(b)); tell(); } }); };
  chips($('days'), Object.keys(DAYS), (i) => { day = [...Object.values(DAYS)[i]]; }); chips($('kinds'), KINDS, (i) => { kind = i; });
  let last = null;
  const draw = (e) => {
    const r = box.getBoundingClientRect(), i = clamp(Math.floor(((e.clientX - r.left) / r.width) * 24), 0, 23), v = clamp(1 - (e.clientY - r.top) / r.height, 0, 1), from = last ?? { i, v }, n = Math.abs(i - from.i);
    for (let k = 0; k <= n; k++) day[from.i + Math.sign(i - from.i) * k] = n ? from.v + ((v - from.v) * k) / n : v; last = { i, v }; press($('days'), null); tell();
  };
  box.addEventListener('pointerdown', (e) => { if (e.button) return; drawing = true; last = null; box.setPointerCapture(e.pointerId); draw(e); });
  box.addEventListener('pointermove', (e) => drawing && draw(e)); for (const end of ['pointerup', 'pointercancel']) box.addEventListener(end, () => { drawing = false; });
  tell();
}
