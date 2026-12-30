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

/* ---------- Game day. Every team here is made up, and so is its emblem. ---------- */
{
  /** Name, colour, emblem */
  const T = {
    arr: ['Arrows', '#b0233b', '<path fill="#fff" d="M32 4 56 27v13L32 17 8 40V27z"/><path fill="#ffc247" d="M32 25 56 48v13L32 38 8 61V48z"/>'],
    pin: ['Pines', '#175c3b', '<path fill="#fff" d="M32 3 47 21h-7l12 15h-8l13 17H7l13-17h-8l12-15h-7zM28 53h8v8h-8z"/><path fill="#a6dcbb" d="M32 3 47 21h-7l12 15h-8l13 17H36v8h-4z"/>'],
    com: ['Comets', '#4a2b8f', '<path fill="#ffc247" d="M3 5 53 29 29 53z"/><path fill="#4a2b8f" d="M3 5 47 32l-4 5zM3 5 32 47l5-4z"/><circle cx="43" cy="43" r="17" fill="#fff"/><path fill="#4a2b8f" d="m43 31 3.5 8.3 9 .7-6.9 5.8 2.2 8.7-7.8-4.7-7.8 4.7 2.2-8.7-6.9-5.8 9-.7z"/>'],
    sol: ['Solar', '#d2620f', '<path fill="#ffd65c" d="m32 3 4 13h-8zM12 10l12 8-6 6zM52 10l-6 14-6-6zM2 29l14 0-2 8zM62 29l-12 8-2-8z"/><path fill="#fff" d="M14 41a18 18 0 0 1 36 0zM8 45h48v5H8zM16 54h32v5H16z"/>'],
    fox: ['Foxes', '#c04d17', '<path fill="#2a1108" stroke="#2a1108" stroke-width="6" stroke-linejoin="round" d="M8 7 23 17h18L56 7l-2 27-22 24-22-24z"/><path fill="#ff9d52" d="M8 7 23 17h18L56 7l-2 27H10z"/><path fill="#fff" d="m10 34 14-3 8 13 8-13 14 3-22 24z"/><path fill="#2a1108" d="m13 14 6 5-5 7zM51 14l-6 5 5 7zM17 27l10 4-7 2zM47 27l-10 4 7 2zM26 51h12l-6 7z"/>'],
    anc: ['Anchors', '#14294d', '<g fill="none" stroke="#fff" stroke-width="6.5"><circle cx="32" cy="11" r="6.5"/><path d="M32 18v40M19 27h26"/><path d="M9 38c2 13 11 20 23 20s21-7 23-20"/></g><path fill="#ff5a4a" d="M2 45 10 31l10 12zM62 45 54 31 44 43z"/>'],
    gul: ['Gulls', '#1d63ad', '<path fill="#fff" d="M1 27C12 11 27 13 32 30c5-17 20-19 31-3-13-4-23 4-31 24C24 31 14 23 1 27z"/><path fill="#a9d0f5" d="M32 30c5-17 20-19 31-3-13-4-23 4-31 24z"/>'],
    mon: ['Monarchs', '#25272e', '<path fill="#ffc247" d="M9 45 4 17l16 13L32 8l12 22 16-13-5 28zM9 49h46v7H9z"/><path fill="#d99518" d="M32 8l12 22 16-13-5 28H32zM32 49h23v7H32z"/><circle cx="32" cy="37" r="4" fill="#fff"/>'],
    owl: ['Night Owls', '#2c3877', '<path fill="#fff" d="M9 6 22 14h20L55 6l2 25c0 14-10 24-25 29C17 55 7 45 7 31z"/><path fill="#131a40" d="m9 6 13 8 10 11 10-11 13-8 1 13-24 14L8 19z"/><circle cx="21" cy="33" r="8.5" fill="#ffc247"/><circle cx="43" cy="33" r="8.5" fill="#ffc247"/><circle cx="21" cy="33" r="4" fill="#131a40"/><circle cx="43" cy="33" r="4" fill="#131a40"/><path fill="#ffc247" d="M27.5 40h9L32 50z"/>'],
    sta: ['Stags', '#2c5a35', '<g fill="none" stroke="#fff" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"><path d="M27 29C18 25 13 17 13 4M14 13 5 8M17 20 6 21M37 29c9-4 14-12 14-25M50 13l9-5M47 20l11 1"/></g><path fill="#fff" d="m24 33 8-4 8 4 12-3-8 10-5-.5L36 53l-4 8-4-8-3-13.5-5 .5-8-10z"/>'],
    sum: ['Summits', '#7c1e3d', '<path fill="#f3b7a6" d="M2 55 25 11l12 22 6-9 19 31z"/><path fill="#fff" d="m25 11 12 22-6-3-5 6-5-6-7 2zM43 24l9 15-6-2-4 4-6-6z"/>'],
    tid: ['Tides', '#0c6a78', '<g fill="none" stroke-width="7.5" stroke-linecap="round"><path stroke="#fff" d="M5 20c6-8 12-8 18 0s12 8 18 0 12-8 18 0"/><path stroke="#8be3e4" d="M5 34c6-8 12-8 18 0s12 8 18 0 12-8 18 0"/><path stroke="#fff" d="M5 48c6-8 12-8 18 0s12 8 18 0 12-8 18 0"/></g>'],
  };
  const G = [
    { a: 'arr', b: 'pin', s: [17, 20], league: 'Football', when: '3rd', left: 512, step: [3, 7], on: 'Harbor One', live: true }, { a: 'com', b: 'sol', s: [64, 58], league: 'Basketball', when: '3rd', left: 247, step: [2, 3], on: 'Northlight', more: 1, live: true },
    { a: 'fox', b: 'anc', s: [2, 1], league: 'Hockey', when: '2nd', left: 731, step: [1, 1], on: 'Short Stack', live: true }, { a: 'gul', b: 'mon', s: [1, 1], league: 'Soccer', min: 71, step: [1, 1], on: 'Open Cinema', live: true },
    { a: 'owl', b: 'sta', league: 'Football', at: '7:15 PM', on: 'Harbor One' }, { a: 'sum', b: 'tid', league: 'Basketball', at: '8:30 PM', on: 'Night Owl', more: 2 },
  ];
  const list = $('gamelist'), mine = new Set();
  const heart = '<svg><use href="#i-heart"/></svg>';
  const clockOf = (g) => (g.live ? `<i></i>${g.min ? `${g.min}’` : `${g.when} ${clock(g.left)}`}` : g.at);
  G.forEach((g, i) => {
    const li = document.createElement('li'); g.el = li; g.i = i;
    const half = (k) => `<span aria-hidden="true" style="background:${T[k][1]}"><svg viewBox="0 0 64 64">${T[k][2]}</svg></span>`;
    const side = (k, n) => `<button type="button" class="team" data-t="${k}" aria-pressed="false" aria-label="Follow the ${T[k][0]}"><b>${T[k][0]}</b>${heart}<em>${g.s ? g.s[n] : ''}</em></button>`;
    li.innerHTML = `<div class="duel">${half(g.a)}${half(g.b)}<p class="g-when${g.live ? '' : ' next'}">${clockOf(g)}</p></div>${side(g.a, 0)}${side(g.b, 1)}<p class="g-on">${g.league} · ${g.on}${g.more ? ` and ${g.more} more` : ''}</p>`; list.append(li);
  });
  list.addEventListener('click', (e) => {
    const b = e.target.closest('.team'); if (!b) return; const k = b.dataset.t; if (mine.has(k)) mine.delete(k); else mine.add(k);
    b.setAttribute('aria-pressed', mine.has(k)); b.setAttribute('aria-label', `${mine.has(k) ? 'Stop following' : 'Follow'} the ${T[k][0]}`);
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
