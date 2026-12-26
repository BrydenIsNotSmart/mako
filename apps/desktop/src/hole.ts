import { invoke } from '@tauri-apps/api/core';

/* The video lies behind the page. A mat in the page's colour covers it, with a hole where a page wants to show it. */
const mat = document.createElement('div'); mat.className = 'mat';
export function lay() { document.documentElement.classList.add('desktop'); document.body.prepend(mat); }

let run = 0;
/** Shows the video wherever this element is, until the returned function is called. */
export function place(el: HTMLElement) {
  const mine = ++run; let was = '';
  const look = () => {
    if (mine !== run) return; requestAnimationFrame(look);
    const r = el.getBoundingClientRect(), W = innerWidth, H = innerHeight; if (!r.width || !r.height) { if (was) { was = ''; mat.style.clipPath = ''; } return; }
    const box = el.closest('.player'), c = box ? Math.min(parseFloat(getComputedStyle(box).borderTopLeftRadius) || 0, r.width / 2, r.height / 2) : 0, key = [r.left, r.top, r.width, r.height, W, H, c].join(); if (key === was) return; was = key;
    const { left: x, top: y, right: X, bottom: Y } = r, a = `A${c} ${c} 0 0 1 `;
    mat.style.clipPath = `path(evenodd, "M0 0H${W}V${H}H0Z M${x + c} ${y}H${X - c}${a}${X} ${y + c}V${Y - c}${a}${X - c} ${Y}H${x + c}${a}${x} ${Y - c}V${y + c}${a}${x + c} ${y}Z")`;
    void invoke('play', { order: { do: 'place', left: x / W, top: y / H, right: (W - X) / W, bottom: (H - Y) / H } });
  };
  look();
  return () => { if (mine !== run) return; run++; mat.style.clipPath = ''; };
}
