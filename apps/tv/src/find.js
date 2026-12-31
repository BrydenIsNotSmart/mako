/* Finds the Mako server and opens its TV page. Everything else comes from there, so this rarely changes. Written plainly: it runs as it is, in the browsers of older TVs. */
(function () {
  var PORT = 8470, $ = function (id) { return document.getElementById(id); }, found = [], ran = 0, w = window;
  var known = function () { try { return JSON.parse(localStorage.getItem('servers')) || []; } catch (e) { return []; } };
  var keep = function (base) { try { localStorage.setItem('servers', JSON.stringify([base].concat(known().filter(function (b) { return b !== base; })).slice(0, 5))); } catch (e) { /* it only has to be typed again */ } };
  var show = function (title, text) { $('title').textContent = title; $('text').textContent = text || ''; document.body.className = 'on'; if (document.activeElement === document.body) $('go').focus(); };
  /** Whether an address has the TV page. A picture says so to every page, where anything else would need permission. */
  var page = function (base, ms) { return new Promise(function (done) { var i = new Image(), t = setTimeout(function () { i.onload = i.onerror = null; i.src = ''; done(false); }, ms); i.onload = function () { clearTimeout(t); done(true); }; i.onerror = function () { clearTimeout(t); done(false); }; i.src = base + '/tv/here.png?' + Date.now(); }); };
  /** What the server says about itself. Only some TVs let this through. */
  var about = function (base, ms) { var stop = new AbortController(), t = setTimeout(function () { stop.abort(); }, ms); return fetch(base + '/api/server', { signal: stop.signal }).then(function (r) { return r.json(); }).then(function (i) { return i && i.app === 'mako' ? i : null; }).catch(function () { return null; }).then(function (i) { clearTimeout(t); return i; }); };
  var open = function (base) { keep(base); show('Opening Mako', ''); location.href = base + '/tv/?app=1'; };

  function add(base, name) {
    if (found.some(function (f) { return f === base; })) return; found.push(base);
    var b = document.createElement('button'), s = document.createElement('small'); b.type = 'button'; b.textContent = name || 'Mako'; s.textContent = base.replace(/^http:\/\//, ''); b.appendChild(s); b.onclick = function () { open(base); }; $('list').appendChild(b);
    show(found.length > 1 ? 'Choose your server' : 'Is this your server?'); if (found.length === 1 && !$('address').value) b.focus();
  }
  /** This TV's own address, which tells where the others at home are. */
  function own() {
    return new Promise(function (done) {
      setTimeout(function () { done(''); }, 3000);
      try { if (w.webapis && w.webapis.network) { done(w.webapis.network.getIp()); return; } } catch (e) { /* not allowed */ }
      var Bridge = w.WebOSServiceBridge || w.PalmServiceBridge; if (!Bridge) { done(''); return; }
      var b = new Bridge(); b.onservicecallback = function (m) { var r = {}; try { r = JSON.parse(m); } catch (e) { /* nothing */ } done((r.wired && r.wired.ipAddress) || (r.wifi && r.wifi.ipAddress) || ''); }; b.call('luna://com.webos.service.connectionmanager/getStatus', '{}');
    });
  }
  function scan() {
    var run = ++ran; show('Looking for your server', 'Searching your home network');
    known().forEach(function (b) { page(b, 5000).then(function (ok) { if (ok && run === ran) about(b, 1500).then(function (i) { if (run === ran) add(b, i && i.name); }); }); });
    own().then(function (ip) {
      var p = String(ip).split('.'), nets = p.length === 4 && ip !== '0.0.0.0' ? [p.slice(0, 3).join('.')] : ['192.168.1', '192.168.0', '10.0.0'], all = [], next = 0, busy = 0;
      nets.forEach(function (n) { for (var i = 1; i < 255; i++) all.push('http://' + n + '.' + i + ':' + PORT); });
      var step = function () {
        while (busy < 24 && next < all.length) { busy++; (function (base) { page(base, 1500).then(function (ok) { return ok && run === ran ? about(base, 1500).then(function (i) { if (run === ran) add(base, i && i.name); }) : null; }).then(function () { busy--; step(); }); })(all[next++]); }
        if (!busy && next >= all.length && run === ran && !found.length) { show('Find your server', 'Nothing answered on this network. Is the server on, and is this TV on the same network?'); $('go').focus(); }
      };
      step();
    });
  }
  /** Whether a name or number only means something at home. */
  var home = function (h) { return /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|169\.254\.|[^/]*\.(local|lan|home)(:|$)|[^./:]+(:|$))/i.test(h); };
  function typed() {
    var t = $('address').value.trim().replace(/\/+$/, ''); if (!t) { $('address').focus(); return; }
    // Out on the internet the safe way comes first, at home the plain one.
    var host = t.split('/')[0], plain = 'http://' + host + (host.indexOf(':') > 0 ? '' : ':' + PORT), tries = /^https?:\/\//i.test(t) ? [t] : home(host) ? [plain, 'https://' + t] : ['https://' + t, plain];
    $('error').textContent = ''; $('go').textContent = 'Connecting';
    var run = ++ran, asked = tries.map(function (b) { return page(b, 7000).then(function (ok) { return ok ? b : about(b, 4000).then(function (i) { return i ? 'old' : ''; }); }); });
    // The first in that order that answers is taken, without waiting for the rest.
    var next = function (i, l) { return i < asked.length ? asked[i].then(function (b) { return b && b !== 'old' ? [b] : next(i + 1, l.concat(b)); }) : l; };
    Promise.resolve(next(0, [])).then(function (l) {
      if (run !== ran) return; $('go').textContent = 'Connect'; var hit = l.filter(function (b) { return b && b !== 'old'; })[0]; if (hit) { ran++; open(hit); return; }
      $('error').textContent = l.indexOf('old') >= 0 ? 'That server is too old for this app. Update Mako on it first.' : 'No Mako server answered there. Check the address and try again.';
    });
  }
  $('form').onsubmit = function (e) { e.preventDefault(); $('address').blur(); typed(); $('go').focus(); };

  document.addEventListener('keydown', function (e) {
    var k = e.keyCode, a = document.activeElement, field = a === $('address');
    if (k === 10009 || k === 461 || k === 27) { e.preventDefault(); if (field && a.value) { a.blur(); $('go').focus(); return; } try { w.tizen.application.getCurrentApplication().exit(); } catch (x) { /* not a Samsung */ } try { (w.webOSSystem || w.PalmSystem).platformBack(); } catch (x) { /* not an LG */ } return; }
    if (field && (k === 65376 || k === 13)) { e.preventDefault(); $('form').onsubmit(e); return; }
    if (k === 13 && a.tagName === 'BUTTON') { e.preventDefault(); if (!e.repeat) a.click(); return; }
    if (k !== 38 && k !== 40) return; e.preventDefault();
    var l = [].slice.call(document.querySelectorAll('button, input')), i = l.indexOf(a); l[Math.max(0, Math.min(l.length - 1, i < 0 ? 0 : i + (k === 40 ? 1 : -1)))].focus();
  });
  /** Coming back from the server's page means that somebody wants another one. */
  function begin(back) {
    found = []; $('list').textContent = ''; var l = known(); if (back || !l.length) { scan(); return; }
    // The one used last goes first, and the others get a chance after a moment. A server that starts together with the TV needs longer.
    var over = false, left = 3, look = function () { Promise.all(l.map(function (b, i) { return new Promise(function (r) { setTimeout(r, i * 400); }).then(function () { return over ? false : page(b, 4000); }).then(function (ok) { if (ok && !over) { over = true; open(b); } }); })).then(function () { if (over) return; if (--left) { show('Looking for your server', l[0].replace(/^http:\/\//, '')); setTimeout(look, 1500); } else scan(); }); };
    look(); setTimeout(function () { if (!over) show('Looking for your server', l[0].replace(/^http:\/\//, '')); }, 1200);
  }
  // Not before this page is done loading: the next one would take its place then, and nobody could come back here to choose another server.
  w.addEventListener('load', function () { setTimeout(function () { var nav = performance.getEntriesByType && performance.getEntriesByType('navigation')[0]; begin(!!nav && nav.type === 'back_forward'); }, 0); });
  w.addEventListener('pageshow', function (e) { if (e.persisted) begin(true); });
})();
