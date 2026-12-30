/** What this browser remembers. */
export const prefs = {
  get<T>(k: string, or: T): T { try { const v = localStorage.getItem(`mako.${k}`); return v === null ? or : JSON.parse(v); } catch { return or; } },
  set(k: string, v: unknown) { try { localStorage.setItem(`mako.${k}`, JSON.stringify(v)); } catch { /* storage full or blocked */ } },
};
