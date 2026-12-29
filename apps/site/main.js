'use strict';
const $ = (id) => document.getElementById(id), all = (q, el = document) => [...el.querySelectorAll(q)], root = document.documentElement;
const clamp = (x, a, b) => Math.min(b, Math.max(a, x)), still = matchMedia('(prefers-reduced-motion: reduce)');
const REPO = 'https://github.com/BrydenIsNotSmart/mako';
const calm = (h) => (h < 0 ? 0 : 1 - 0.5 * Math.max(0, Math.cos(((h - 65) * Math.PI) / 180)));
const tint = (el, h) => { if (h >= 0) el.style.setProperty('--hue', h); el.style.setProperty('--calm', calm(h)); };

/* ---------- The player ---------- */
const CHANNELS = [
  { id: 'sintel', n: 1, name: 'Open Cinema', tile: 'OPEN<br>CINEMA', ink: '#ffffff', hue: 55, title: 'Sintel', meta: '2010 · 15 min · Fantasy', text: 'A lonely young woman searches for the dragon she raised.' },
  { id: 'spring', n: 3, name: 'Wildwood', tile: 'WILD<br>WOOD', ink: '#8fe3a8', hue: 200, title: 'Spring', meta: '2019 · 8 min · Fantasy', text: 'A shepherd girl and her dog face ancient spirits to bring spring to the mountains.' },
  { id: 'llama', n: 6, name: 'Llama TV', tile: 'LLAMA<br>TV', ink: '#ffb36b', hue: 246, title: 'Caminandes', meta: 'S1 E2 · Gran Dillama · Comedy', text: 'Koro the llama only wants to get to the other side of the fence.' },
  { id: 'bunny', n: 7, name: 'Burrow', tile: 'BURROW', ink: '#ff9fc0', hue: 145, title: 'Big Buck Bunny', meta: '2008 · 10 min · Comedy', text: 'A gentle rabbit teaches three bullying rodents a lesson.' },
  { id: 'cosmos', n: 10, name: 'Harbor One', tile: 'HARBOR<br>ONE', ink: '#7ce0d3', hue: 318, title: 'Cosmos Laundromat', meta: '2015 · 12 min · Comedy', text: 'A gloomy sheep meets a salesman who offers him the gift of a lifetime.' },
];
// Every clip is LENGTH seconds and loops. A channel keeps the last KEPT of them, and the bar has a little room after "live".
const LENGTH = 24, KEPT = 20, BAR = 26;
const video = $('video'), screen_ = $('screen'), scrub = $('scrub');
const type = video.canPlayType('video/webm; codecs="av01.0.08M.08, opus"') ? 'webm' : 'mp4';
let at = 1, mode = 'live', before = 'live', focus = 1, behind = 0, paused = false, inView = true, hover = null, held = false, picked = null, tick = 0, loading = 0, keep;

const now = () => CHANNELS[mode === 'home' ? focus : at];
const spot = () => (Number.isFinite(video.currentTime) ? video.currentTime : 0);
const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
function run() {
  if (paused || !inView || mode === 'home') { video.pause(); return; }
  video.play().catch((e) => { if (e.name === 'NotAllowedError') { paused = true; draw(); } });
}
function load(from = 4) {
  const c = CHANNELS[at];
  $('still').src = `media/${c.id}.webp`; $('still').classList.remove('off');
  const url = `media/${c.id}.${type}`, mine = ++loading, start = () => video.addEventListener('loadedmetadata', async () => {
    if (mine !== loading) return;
    if (video.src.startsWith('blob:') || (video.seekable.length && video.seekable.end(0) > LENGTH - 2)) { video.currentTime = from; return; }
    // This web host cannot send a part of a file, and then a browser cannot jump. With the whole clip at hand it can.
    try { const whole = await (await fetch(url)).blob(); if (mine === loading) { start(); video.src = keep = URL.createObjectURL(whole); run(); } } catch { /* It plays, only without jumping. */ }
  }, { once: true });
  if (keep) keep = void URL.revokeObjectURL(keep);
  start(); video.src = url; run();
}
video.addEventListener('playing', () => $('still').classList.add('off'));
video.addEventListener('seeked', () => { if (paused) $('still').classList.add('off'); });

function tune(i) {
  at = (i + CHANNELS.length) % CHANNELS.length; mode = 'live'; behind = 0; paused = false;
  const z = $('zap'); z.textContent = CHANNELS[at].n; z.classList.remove('on'); void z.offsetWidth; z.classList.add('on');
  load(); draw(true);
}
function seek(by) {
  if (mode === 'home') return;
  if (mode === 'movie') { video.currentTime = clamp(spot() + by, 0, LENGTH - 0.2); return draw(); }
  const to = clamp(behind - by, 0, KEPT), move = behind - to;
  behind = to; video.currentTime = (((spot() + move) % LENGTH) + LENGTH) % LENGTH; draw();
}
function sound(on, volume = video.volume) { video.muted = !on; video.volume = clamp(volume, 0.1, 1); draw(); }
function aim(i) { focus = clamp(i, 0, CHANNELS.length - 1); draw(true); }
function home() { if (mode === 'home') return; before = mode; mode = 'home'; focus = at; run(); draw(true); }
function watch(i) { at = i; mode = 'movie'; behind = 0; paused = false; load(0); draw(true); }
const DO = {
  pause() { if (mode === 'home') return watch(focus); paused = !paused; run(); draw(); },
  back: () => seek(-10), live() { if (mode === 'movie') return tune(at); if (mode === 'home') return; if (paused) { paused = false; run(); } seek(KEPT); },
  mute: () => sound(video.muted), louder: () => sound(true, video.muted ? 0.6 : video.volume + 0.15), quieter: () => (video.volume <= 0.12 ? sound(false) : sound(!video.muted, video.volume - 0.15)),
  up: () => tune(at + 1), down: () => tune(at - 1), home,
  leave() { if (mode === 'home') { mode = before; run(); draw(true); } else if (mode === 'movie') home(); else DO.home(); },
  'pad-up': () => mode === 'live' && tune(at + 1), 'pad-down': () => mode === 'live' && tune(at - 1),
  'pad-left': () => (mode === 'home' ? aim(focus - 1) : seek(-5)), 'pad-right': () => (mode === 'home' ? aim(focus + 1) : seek(5)), ok: () => DO.pause(),
};
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-do]'); if (!b) return;
  if (b.closest('.phone')) navigator.vibrate?.(8);
  DO[b.dataset.do]();
});
// The number keys change the channel, like on a remote.
addEventListener('keydown', (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || e.target.matches('input') || scrollY > innerHeight * 1.6) return;
  const i = CHANNELS.findIndex((c) => String(c.n) === e.key); if (i >= 0) tune(i);
});

$('posters').innerHTML = CHANNELS.map((c, i) => `<button type="button" data-i="${i}" aria-label="Play ${c.title}"><img src="media/${c.id}-poster.webp" alt="" loading="lazy"></button>`).join('');
$('posters').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) watch(+b.dataset.i); });
$('posters').addEventListener('focusin', (e) => { const i = +e.target.dataset.i; if (i !== focus) aim(i); });

/** Where on the bar something is, 0 to 1, and back. */
const share = () => (mode === 'movie' ? spot() / LENGTH : (KEPT - behind) / BAR);
const text = (f) => { if (mode === 'movie') return clock(f * LENGTH); const b = Math.round(KEPT - f * BAR); return b <= 0 ? 'Live' : `${b} s ago`; };
const limit = (f) => clamp(f, 0, mode === 'movie' ? 1 : KEPT / BAR);
function draw(changed) {
  const c = now(), live = mode === 'live', f = held && hover !== null ? hover : share();
  $('fill').style.width = $('p-fill').style.width = `${f * 100}%`; $('thumb').style.left = `${f * 100}%`;
  $('kept').style.width = $('livemark').style.left = `${(KEPT / BAR) * 100}%`; $('kept').hidden = $('livemark').hidden = !live;
  const b = Math.round(behind), atLive = live && b < 1;
  $('state').classList.toggle('live', atLive); $('state').lastElementChild.textContent = live ? (atLive ? 'Live' : `${clock(b)} behind live`) : `${clock(spot())} / ${clock(LENGTH)}`; $('state').firstElementChild.hidden = !live;
  $('golive').hidden = atLive; $('golive').textContent = live ? 'Go to live' : 'Back to TV';
  scrub.setAttribute('aria-valuemax', live ? KEPT : LENGTH); scrub.setAttribute('aria-valuenow', Math.round(live ? KEPT - behind : spot())); scrub.setAttribute('aria-valuetext', live ? (atLive ? 'Live' : `${b} seconds behind live`) : clock(spot()));
  const stopped = paused || mode === 'home';
  all('[data-pp]').forEach((u) => { u.setAttribute('href', stopped ? '#i-play' : '#i-pause'); u.closest('button').setAttribute('aria-label', stopped ? 'Play' : 'Pause'); });
  all('[data-vol]').forEach((u) => { u.setAttribute('href', video.muted ? '#i-mute' : '#i-volume'); u.closest('button').setAttribute('aria-label', video.muted ? 'Sound on' : 'Sound off'); });
  if (!changed) return;
  for (const t of [$('tile'), $('p-tile')]) { t.innerHTML = c.tile; t.style.color = c.ink; }
  $('tile').hidden = $('p-tile').hidden = !live;
  const line = live ? `${c.n} ${c.name}` : c.meta;
  $('o-ch').textContent = $('p-sub').textContent = line; $('o-title').textContent = $('p-title').textContent = c.title;
  $('shot').style.backgroundImage = `url(media/${c.id}-strip.webp)`;
  screen_.classList.toggle('on-home', mode === 'home'); $('home').inert = mode !== 'home'; $('osd').inert = mode === 'home';
  $('backdrop').src = `media/${c.id}.webp`; $('h-title').textContent = c.title; $('h-meta').textContent = c.meta; $('h-text').textContent = c.text;
  all('button', $('posters')).forEach((p, i) => p.classList.toggle('on', i === focus));
  tint($('top'), c.hue); if (picked === null && scrollY < stage.offsetHeight - innerHeight / 2) tint(root, c.hue);
  if (tick) $('say').textContent = mode === 'home' ? `Home. ${c.title}` : `${live ? `Channel ${line}. ` : ''}${c.title}`;
}

/* The bar: dragging shows the picture where you would land, and letting go plays from there. */
function point(e) {
  const r = scrub.getBoundingClientRect(); hover = limit((e.clientX - r.left) / r.width);
  const tip = $('tip'), t = mode === 'movie' ? hover * LENGTH : spot() + behind - (KEPT - hover * BAR), n = Math.floor(((t % LENGTH) + LENGTH) % LENGTH);
  tip.hidden = false; $('tip-t').textContent = text(hover);
  const w = $('shot').offsetWidth; $('shot').style.backgroundPositionX = `${-n * w}px`;
  tip.style.left = `${clamp(hover * r.width, w / 2 + 4, r.width - w / 2 - 4)}px`; if (held) draw();
}
const land = () => { if (mode === 'movie') seek(hover * LENGTH - spot()); else seek(behind - (KEPT - hover * BAR)); };
const letGo = (go) => { if (held && go && hover !== null) { held = false; land(); } held = false; hover = null; scrub.classList.remove('held'); $('tip').hidden = true; draw(); };
scrub.addEventListener('pointerdown', (e) => { if (e.button) return; held = true; scrub.setPointerCapture(e.pointerId); scrub.classList.add('held'); point(e); });
scrub.addEventListener('pointermove', point);
scrub.addEventListener('pointerup', () => letGo(true)); scrub.addEventListener('pointercancel', () => letGo(false)); scrub.addEventListener('pointerleave', () => { if (!held) letGo(false); });
scrub.addEventListener('keydown', (e) => {
  const k = { ArrowLeft: () => seek(-2), ArrowRight: () => seek(2), Home: () => seek(-LENGTH), End: () => seek(LENGTH), ArrowUp: DO.up, ArrowDown: DO.down, ' ': DO.pause }[e.key];
  if (k) { e.preventDefault(); k(); }
});
setInterval(() => { tick++; if (mode === 'live' && paused) behind = Math.min(KEPT, behind + 0.25); if (inView && mode !== 'home') draw(); }, 250);
new IntersectionObserver(([e]) => { inView = e.isIntersecting; run(); }).observe($('sticky'));
// Further down, every part of the page has a colour of its own, until somebody picks one.
const parts = new IntersectionObserver((l) => l.forEach((e) => { if (e.isIntersecting && picked === null) tint(root, e.target === $('top') ? now().hue : Number(e.target.dataset.hue)); }), { rootMargin: '-50% 0px -50% 0px' });
all('.stage, [data-hue]').forEach((e) => parts.observe(e));

/* ---------- From the whole window to a TV ---------- */
const nav = $('nav'), hero = $('hero'), says = $('says'), phone = $('phone'), stand = $('stand'), stage = $('top');
let goal = null, flat = false;
function measure() {
  const W = $('sticky').clientWidth, H = $('sticky').clientHeight, pad = parseFloat(getComputedStyle(nav).paddingLeft);
  flat = innerHeight < 560;
  if (flat) { goal = { W, H, x: 0, y: 0, w: W, h: H, pad }; return; }
  if (W >= 900) {
    const ph = Math.min(H - 120, 640), pw = Math.max(ph * 0.47, 290), gap = clamp(W * 0.04, 30, 64);
    says.style.width = ''; const sh = says.offsetHeight + 30;
    const h = Math.min(((W - 2 * pad - pw - gap) * 9) / 16, H - 74 - sh - 60, 620), w = (h * 16) / 9, x = (W - w - gap - pw) / 2, top = 74 + Math.max(0, (H - 74 - sh - h - 60) / 2);
    says.style.left = `${x}px`; says.style.top = `${top}px`;
    goal = { W, H, x, y: top + sh, w, h, pad };
    Object.assign(phone.style, { left: `${x + w + gap}px`, top: `${74 + (H - 74 - ph) / 2 - 8}px`, width: `${pw}px`, height: `${ph}px` });
  } else {
    says.style.left = `${pad}px`; says.style.top = '76px'; says.style.width = `${W - 2 * pad}px`;
    const y = 76 + says.offsetHeight + 24, w = Math.min(W - 2 * pad, 620, ((H - y - 330) * 16) / 9), h = (w * 9) / 16, x = (W - w) / 2, py = y + h + 40, pw = Math.min(W - 2 * pad, 360);
    goal = { W, H, x, y, w, h, pad };
    Object.assign(phone.style, { left: `${(W - pw) / 2}px`, top: `${py}px`, width: `${pw}px`, height: `${Math.min(H - py - 20, 330)}px` });
  }
}
function morph() {
  const g = goal, p = flat ? 0 : clamp(scrollY / (innerHeight * 0.95), 0, 1), e = p * p * (3 - 2 * p), mix = (a, b) => a + (b - a) * e;
  const x = mix(0, g.x), y = mix(0, g.y), w = mix(g.W, g.w), h = mix(g.H, g.h), first = clamp(1 - p * 2.6, 0, 1), second = clamp((p - 0.55) / 0.4, 0, 1);
  Object.assign(screen_.style, { transform: `translate(${x}px, ${y}px)`, width: `${w}px`, height: `${h}px`, borderRadius: `${e * 10}px`, boxShadow: `0 0 0 ${e * 8}px #06080c, 0 ${e * 40}px ${e * 90}px oklch(.5 .1 var(--hue) / ${e * 0.28})` });
  screen_.style.setProperty('--edge', `${g.pad * (1 - e)}px`); screen_.style.setProperty('--hero', first);
  Object.assign(hero.style, { opacity: first, transform: `translateY(${-p * 90}px)`, pointerEvents: first > 0.4 ? '' : 'none' });
  for (const el of [says, phone]) Object.assign(el.style, { opacity: second, pointerEvents: second > 0.6 ? '' : 'none' });
  phone.style.transform = still.matches ? '' : `translateY(${(1 - second) * 70}px)`;
  Object.assign(stand.style, { left: `${x + w / 2 - w * 0.14}px`, top: `${y + h + 7}px`, width: `${w * 0.28}px`, opacity: second });
  nav.classList.toggle('solid', scrollY > Math.max(40, stage.offsetHeight - innerHeight - 20));
}
let asked = false; const later = () => { if (!asked) { asked = true; requestAnimationFrame(() => { asked = false; morph(); }); } };
addEventListener('scroll', later, { passive: true });
new ResizeObserver(() => { measure(); morph(); }).observe($('sticky')); document.fonts?.ready.then(() => { measure(); morph(); });
// Somebody who gets there with the Tab key sees what they are on.
phone.addEventListener('focusin', () => { if (scrollY < innerHeight * 0.9) scrollTo({ top: innerHeight, behavior: 'instant' }); });
hero.addEventListener('focusin', () => { if (scrollY > innerHeight * 0.3) scrollTo({ top: 0, behavior: 'instant' }); });

/* ---------- The guide ---------- */
const GUIDE = [
  ['Movies, shows', [
    [2, 'Pictures while you scrub', 'Move along the bar and see where you would land, on the web, phones and TVs. The pictures are ready before you ask for them.', 'pictures-while-scrubbing'],
    [2, 'Collections', 'Films that belong together gather by themselves, in story order. The parts you’re missing are there too, one tap away from a request.', 'collections'],
    [2, 'Trailers and extras', 'Featurettes, deleted scenes and trailers next to a film get a row of their own on its page.', 'trailers-and-extras'],
    [2, 'Subtitles', 'Find them in your language from inside the player, move them earlier or later, and make them as large as you like.', 'subtitles-from-the-internet']]],
  ['Live TV', [
    [3, 'Bring your own channels', 'An M3U playlist, an Xtream login or an HDHomeRun tuner. Guides named in a playlist are found by themselves.', 'live-tv'],
    [3, 'Antenna signal', 'See how well each channel comes in, weakest first, and measure again after you move the antenna. If the picture breaks up, you know whether it’s the signal.', 'live-tv'],
    [2, 'On right now', 'Movies, shows, news and kids’ programs that are on at this moment, with their artwork and how long they still take.', 'live-tv']]],
  ['Recording', [
    [2, 'Record the series', 'New episodes only or repeats too, on one channel or any. Episodes you already have are left out.', 'recording'],
    [3, 'Straight into your library', 'Recordings land in your TV or movie library with the right names, and join the seasons that are already there.', 'recording'],
    [3, 'Late to the show', 'Press Record halfway through, and the part you missed is included, as long as the channel was already open.', 'recording']]],
  ['Music', [
    [3, 'Lyrics that keep up', 'They move along with the song, from a file next to it, the song itself or LRCLIB.', 'music'],
    [2, 'Original first', 'FLAC stays FLAC wherever the device can play it. Choose something smaller when you want to save data.', 'music'],
    [3, 'Mixes from your own shelf', 'Made on your server from what you have and what you play. When the queue ends, music like it can go on.', 'music']]],
  ['Everyone', [
    [2, 'Playlists', 'Movies and episodes in any order, played one after the other or shuffled. Keep a list to yourself or share it with the family.', 'playlists-and-shuffle'],
    [3, 'Downloads for the road', 'Take the original or a smaller copy. The Android app plays it without a connection and tells the server later how far you got.', 'downloads'],
    [3, 'Limits for kids', 'Set an age for each person, and what they may record, download or request.', 'for-the-owner']]],
  ['The owner', [
    [2, 'Stream details', 'Open any stream to see what the server sends, why it’s converted, and every wait or dropped frame so far.', 'stream-details-in-the-player'],
    [3, 'Away from home', 'Off until you turn it on. Mako then opens one port and gets a real certificate, or uses the tunnel you already have.', 'away-from-home'],
    [3, 'Notifications', 'A message on Discord, on your phone through ntfy or to a web hook when something is new, recorded or in trouble.', 'notifications']]],
];
const epg = $('epg'), begin = new Date(); begin.setMinutes(begin.getMinutes() < 30 ? 0 : 30, 0, 0);
const hour = (d) => d.toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });
epg.innerHTML = '<span class="ch"></span>' + Array.from({ length: 8 }, (_, i) => `<span class="t">${i ? hour(new Date(+begin + i * 18e5)) : ''}</span>`).join('')
  + GUIDE.map(([name, shows], r) => `<span class="ch">${name}</span>` + shows.map(([span, title], i) => `<button type="button" data-r="${r}" data-i="${i}" style="grid-column:span ${span}" tabindex="-1" aria-pressed="false"><span>${title}</span></button>`).join('')).join('') + '<i class="nowline" id="line" aria-hidden="true"><b></b></i>';
function choose(r, i, go) {
  const [name, shows] = GUIDE[r], [, title, words, link] = shows[i];
  $('k-row').textContent = name; $('k-title').textContent = title; $('k-text').textContent = words; $('k-more').href = `${REPO}#${link}`; $('k-more').setAttribute('aria-label', `Read more about ${title}`);
  all('button', epg).forEach((b) => { const on = +b.dataset.r === r && +b.dataset.i === i; b.setAttribute('aria-pressed', on); b.tabIndex = on ? 0 : -1; if (on && go) b.focus(); });
}
epg.addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) choose(+b.dataset.r, +b.dataset.i); });
epg.addEventListener('keydown', (e) => {
  const d = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }[e.key], b = e.target.closest('button'); if (!d || !b) return;
  e.preventDefault(); const r = clamp(+b.dataset.r + d[0], 0, GUIDE.length - 1);
  if (d[1]) return choose(r, clamp(+b.dataset.i + d[1], 0, GUIDE[r][1].length - 1), true);
  // Up and down go to what is on at the same time.
  let t = 0; for (let k = 0; k < +b.dataset.i; k++) t += GUIDE[+b.dataset.r][1][k][0]; let i = 0, u = 0; while (u + GUIDE[r][1][i][0] <= t) u += GUIDE[r][1][i++][0]; choose(r, i, true);
});
choose(1, 0);
function line() { const f = clamp((Date.now() - begin) / 18e5, 0, 8); $('line').style.left = `calc(var(--side) + (100% - var(--side)) * ${f / 8})`; $('line').firstElementChild.textContent = hour(new Date()); }
line(); setInterval(line, 20000);

/* ---------- Make it yours ---------- */
const HUES = [['Red', 25, '#ef5350'], ['Orange', 55, '#f0842f'], ['Gold', 80, '#e0b02e'], ['Lime', 130, '#58b95a'], ['Green', 162, '#1fbf9c'], ['Teal', 195, '#27b6d8'], ['Blue', 246, '#3f86f2'], ['Violet', 282, '#a06cf0'], ['Purple', 318, '#c26be6'], ['Pink', 345, '#ec5fa3'], ['Gray', -1, '#98a3b8']];
const CORNERS = [['Square', 0.15, 2], ['Soft', 0.6, 9], ['Round', 1, 999], ['Extra round', 1.7, 999]], FACES = [['shark', 195], ['octopus', 318], ['whale', 246], ['fox', 40], ['cat', 80], ['robot', 220], ['rocket', 25], ['popcorn', 345]];
const press = (box, b) => all('button', box).forEach((x) => x.setAttribute('aria-pressed', x === b));
const fill = (box, html, pick, on) => { box.innerHTML = html; if (on >= 0) press(box, box.children[on]); box.addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) { press(box, b); pick([...box.children].indexOf(b)); } }); };
fill($('hues'), HUES.map(([n, h]) => `<button type="button" aria-label="${n}" title="${n}" aria-pressed="false" style="--h:${h};--k:${h < 0 ? 0.1 : 1}"></button>`).join(''), (i) => { picked = HUES[i][1]; tint(root, picked); root.style.setProperty('--logo', HUES[i][2]); splash(28, 2.2); }, -1);
fill($('corners'), CORNERS.map(([n]) => `<button type="button">${n}</button>`).join(''), (i) => { root.style.setProperty('--by', CORNERS[i][1]); root.style.setProperty('--pill', `${CORNERS[i][2]}px`); }, 2);
fill($('faces'), FACES.map(([n, h]) => `<button type="button" aria-label="${n[0].toUpperCase() + n.slice(1)}" style="--h:${h}"><svg><use href="#f-${n}"/></svg></button>`).join(''), (i) => all('[data-face]').forEach((u) => u.setAttribute('href', `#f-${FACES[i][0]}`)), 0);

/* The water in the logo: a row of springs. The fin swims to the pointer and makes waves. */
const pool = $('pool'), N = 48, X0 = 9, X1 = 56, up = new Float32Array(N), speed = new Float32Array(N);
let wet = false, want = 0, finX = 0, finV = 0, side = 1, turn = 1, time = 0;
const column = (x) => clamp(Math.round(((x - X0) / (X1 - X0)) * (N - 1)), 0, N - 1);
function splash(x, power) { const c = column(x); for (let i = -7; i <= 7; i++) if (speed[c + i] !== undefined) speed[c + i] -= power * (1 + Math.cos((i * Math.PI) / 8)) * 0.14; }
const place = (e) => { const r = pool.querySelector('svg').getBoundingClientRect(); return 9.3 + ((e.clientX - r.left) / r.width) * 46; };
pool.addEventListener('pointermove', (e) => { want = clamp(place(e) - 24, -7, 8); splash(place(e), clamp(Math.abs(e.movementX) / 30, 0, 0.5)); });
pool.addEventListener('pointerdown', (e) => splash(place(e), 3.4)); pool.addEventListener('pointerleave', () => { want = 0; });
function wave() {
  time += 0.016;
  finV = (finV + (want - finX) * 0.006) * 0.93; finX += finV; if (Math.abs(finV) > 0.03) side = Math.sign(finV); turn += (side - turn) * 0.12;
  if (Math.abs(finV) > 0.02) splash(24 + finX + side * 6, Math.abs(finV) * 0.9);
  for (let i = 0; i < N; i++) speed[i] = (speed[i] - up[i] * 0.018) * 0.975;
  for (let k = 0; k < 3; k++) for (let i = 0; i < N; i++) speed[i] += ((up[Math.max(0, i - 1)] + up[Math.min(N - 1, i + 1)]) / 2 - up[i]) * 0.12;
  let d = '';
  for (let i = 0; i < N; i++) { up[i] = clamp(up[i] + speed[i], -7, 7); const x = X0 + ((X1 - X0) * i) / (N - 1); d += `${i ? 'L' : 'M'}${x.toFixed(2)} ${(42.6 + up[i] + Math.sin(x * 0.38 + time * 1.7) * 0.95).toFixed(2)}`; }
  $('wave').setAttribute('d', `${d}V56H${X0}z`);
  $('fin').setAttribute('transform', `translate(${(24 + finX).toFixed(2)} ${(Math.sin(time * 1.4) * 0.5).toFixed(2)}) scale(${turn.toFixed(3)} 1) translate(-24 0) rotate(${clamp(Math.abs(finV) * 14, 0, 9).toFixed(2)} 24 46)`);
  if (wet && !still.matches) requestAnimationFrame(wave);
}
wave(); new IntersectionObserver(([e]) => { const was = wet; wet = e.isIntersecting; if (wet && !was) wave(); }).observe(pool);

/* ---------- Get it ---------- */
const media = $('media');
/** Safe to paste into a shell whatever the folder is called. */
const quote = (s) => (/^[\w@%+=:,./~-]+$/.test(s) ? s : `'${s.replace(/'/g, `'\\''`)}'`);
const command = () => { $('cmd').textContent = quote(media.value.trim() || '/path/to/your/media'); };
media.addEventListener('input', command); media.addEventListener('focus', () => { if (media.value === media.defaultValue) media.select(); }); command();
let undo; $('copy').addEventListener('click', async () => {
  const b = $('copy'), code = document.querySelector('.code code'); let ok = true;
  try { await navigator.clipboard.writeText(code.textContent); } catch { ok = false; getSelection().selectAllChildren(code); }
  b.querySelector('use').setAttribute('href', ok ? '#i-check' : '#i-copy'); b.querySelector('span').textContent = ok ? 'Copied' : 'Selected';
  clearTimeout(undo); undo = setTimeout(() => { b.querySelector('use').setAttribute('href', '#i-copy'); b.querySelector('span').textContent = 'Copy'; }, 2000);
});
const ua = navigator.userAgent, os = /android/i.test(ua) ? 'android' : /iphone|ipad/i.test(ua) ? '' : /windows/i.test(ua) ? 'windows' : /mac os/i.test(ua) && !navigator.maxTouchPoints ? 'mac' : /linux/i.test(ua) ? 'linux' : '';
const mine = os && document.querySelector(`[data-os=${os}]`); if (mine) { mine.classList.add('mine'); $('apps').prepend(mine); }
// The links in the page are those of the version it was made for. GitHub knows whether there is a newer one.
const fresh = new IntersectionObserver(async ([e]) => {
  if (!e.isIntersecting) return; fresh.disconnect();
  try {
    const r = await fetch('https://api.github.com/repos/BrydenIsNotSmart/mako/releases/latest'); if (!r.ok) return;
    const v = await r.json(), found = (end) => v.assets.find((a) => a.name.endsWith(end))?.browser_download_url;
    all('[data-file]').forEach((a) => { a.href = found(a.dataset.file) ?? v.html_url; });
    $('ver').firstChild.textContent = `Version ${v.tag_name.replace(/^v/, '')}, ${new Date(v.published_at).toLocaleDateString('en-US', { month: 'long', day: 'numeric', year: 'numeric' })}. `;
    if (found('_lg.ipk') && found('_samsung.wgt')) { $('tv-files').hidden = false; $('tv-note').innerHTML = `Models from 2022. <a href="${REPO}#samsung-lg-and-other-tvs">Here’s how</a>`; }
  } catch { /* The links in the page still work. */ }
}, { rootMargin: '900px' }); fresh.observe($('get'));
$('again').addEventListener('click', () => scrollTo({ top: 0 }));

paused = still.matches; draw(true); load();
