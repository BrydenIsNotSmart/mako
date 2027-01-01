//! Forgiving in-memory search for titles and episodes, refreshed when the library changes.
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex, RwLock}, time::{Duration, Instant, UNIX_EPOCH}};

use crate::{app::{App, R}, auth::User, parse};

/// Exact matches come first (today's order), then fuzzy title words, then overview words.
pub const MAX_TITLES: usize = 40;
pub const MAX_EPISODES: usize = 12;

/// Size and time of the database and its log, which change with every commit. Only ever asked from the file system: opening either file
/// here and closing it again would drop SQLite's own locks on it for this whole process, and that can damage the database.
#[derive(Clone, PartialEq, Eq)]
struct FileStamp { db: (u64, u128), wal: (u64, u128) }
/// The signature below misses a few edits, such as two letters that swap places. They are found after this long.
const STALE: Duration = Duration::from_secs(300);

/// Database-level signature of titles and episodes so unrelated writes (sessions, pings) skip rebuilding.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct DbSig { titles: i64, max_title: i64, title_sum: i64, eps: i64, max_ep: i64, ep_sum: i64 }

struct TitleEntry {
    id: i64,
    library_id: i64,
    age: Option<i64>,
    year: Option<i64>,
    rating: Option<f64>,
    sort: String,
    key: String,
    folded: String,
    /// Lowercased `people` JSON when non-empty, matching today's SQL `t.people LIKE`.
    people: String,
}

struct EpEntry {
    id: i64,
    title_idx: u32,
    season: i64,
    number: i64,
    /// Lowercased raw name, matching today's SQL `e.name LIKE`.
    lower: String,
}

/// Inverted word index over titles and episodes. Immutable once built; swapped atomically via Arc.
pub struct Index {
    titles: Vec<TitleEntry>,
    /// Title words partitioned by their first char, sorted lexicographically for binary-search prefixes.
    title_words: HashMap<char, Vec<(String, Vec<u32>)>>,
    /// Whole overview words (4+ chars) to sorted title indices.
    overview_words: HashMap<String, Vec<u32>>,
    eps: Vec<EpEntry>,
    /// Episode name words partitioned by first char, sorted lexicographically.
    ep_words: HashMap<char, Vec<(String, Vec<u32>)>>,
    /// Whole episode overview words (4+ chars) to sorted episode indices.
    ep_overview: HashMap<String, Vec<u32>>,
}

struct Slot {
    stamp: FileStamp,
    sig: DbSig,
    built: Instant,
    index: Arc<Index>,
}

struct Store {
    slot: RwLock<Option<Slot>>,
    /// Ensures only one caller refreshes a given database at a time.
    refresh: tokio::sync::Mutex<()>,
}

static STORES: LazyLock<Mutex<HashMap<PathBuf, Arc<Store>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn store_for(data: &Path) -> Arc<Store> {
    let mut m = STORES.lock().unwrap();
    if m.len() > 64 { m.retain(|p, _| p.exists()); }
    m.entry(data.to_path_buf()).or_insert_with(|| Arc::new(Store { slot: RwLock::new(None), refresh: tokio::sync::Mutex::new(()) })).clone()
}

fn file_stamp(data: &Path) -> FileStamp {
    let of = |name: &str| fs::metadata(data.join(name)).map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos()))).unwrap_or((0, 0));
    FileStamp { db: of("mako.db"), wal: of("mako.db-wal") }
}

async fn db_sig(app: &App) -> R<DbSig> {
    let (titles, max_title, title_sum): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(UNICODE(title) + LENGTH(title) * 31 + LENGTH(overview) * 7 + LENGTH(people) * 3 + COALESCE(year, 0) + COALESCE(age, -1) * 13 + library_id * 17), 0) FROM titles"
    ).fetch_one(&app.db).await?;
    let (eps, max_ep, ep_sum): (i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(UNICODE(name) + LENGTH(name) * 31 + LENGTH(overview) * 7 + season * 13 + number), 0) FROM episodes"
    ).fetch_one(&app.db).await?;
    Ok(DbSig { titles, max_title, title_sum, eps, max_ep, ep_sum })
}

/// Fast ASCII-accelerated equivalent of `parse::fold(s).split_whitespace()`, falling back to `parse::fold` for non-ASCII.
pub(crate) fn fold_words(s: &str, out: &mut Vec<String>) {
    out.clear();
    if !s.is_ascii() {
        let f = parse::fold(s);
        if !f.is_empty() { out.extend(f.split(' ').map(str::to_string)); }
        return;
    }
    let mut cur = String::new();
    for b in s.bytes() {
        if b == b'\'' { continue; }
        if b == b'&' {
            if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            out.push("and".into());
        } else if b.is_ascii_alphanumeric() {
            cur.push(b.to_ascii_lowercase() as char);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() { out.push(cur); }
}

fn finish_buckets(map: HashMap<String, Vec<u32>>) -> HashMap<char, Vec<(String, Vec<u32>)>> {
    let mut by_first: HashMap<char, Vec<(String, Vec<u32>)>> = HashMap::new();
    for (w, ids) in map {
        if let Some(c) = w.chars().next() { by_first.entry(c).or_default().push((w, ids)); }
    }
    for v in by_first.values_mut() { v.sort_by(|a, b| a.0.cmp(&b.0)); }
    by_first
}

async fn build_index(app: &App) -> R<Index> {
    type TRow = (i64, i64, Option<i64>, Option<i64>, Option<f64>, String, String, String, String, String);
    let rows: Vec<TRow> = sqlx::query_as(
        "SELECT id, library_id, age, year, rating, title, sort, key, overview, people FROM titles ORDER BY id"
    ).fetch_all(&app.db).await?;
    let mut titles = Vec::with_capacity(rows.len());
    let mut id_to_idx: HashMap<i64, u32> = HashMap::with_capacity(rows.len());
    let mut t_words: HashMap<String, Vec<u32>> = HashMap::new();
    let mut o_words: HashMap<String, Vec<u32>> = HashMap::new();
    let mut buf = Vec::new();
    let mut seen_w: HashSet<String> = HashSet::new();

    for (idx, (id, library_id, age, year, rating, title, sort, key, overview, people)) in rows.into_iter().enumerate() {
        let i = idx as u32;
        id_to_idx.insert(id, i);
        fold_words(&title, &mut buf);
        let folded = buf.join(" ");
        seen_w.clear();
        for w in &buf { if seen_w.insert(w.clone()) { t_words.entry(w.clone()).or_default().push(i); } }
        let sort_low = sort.to_lowercase();
        for w in sort_low.split(' ').filter(|w| !w.is_empty()) {
            if !seen_w.contains(w) { seen_w.insert(w.to_string()); t_words.entry(w.to_string()).or_default().push(i); }
        }
        if !overview.is_empty() {
            fold_words(&overview, &mut buf);
            seen_w.clear();
            for w in &buf {
                if w.chars().count() >= 4 && seen_w.insert(w.clone()) { o_words.entry(w.clone()).or_default().push(i); }
            }
        }
        let people_low = if people == "[]" || people.is_empty() { String::new() } else { people.to_lowercase() };
        titles.push(TitleEntry { id, library_id, age, year, rating, sort: sort_low, key: key.to_lowercase(), folded, people: people_low });
    }

    type ERow = (i64, i64, i64, i64, String, String);
    let ep_rows: Vec<ERow> = sqlx::query_as("SELECT id, title_id, season, number, name, overview FROM episodes ORDER BY id").fetch_all(&app.db).await?;
    let mut eps = Vec::with_capacity(ep_rows.len());
    let mut e_words: HashMap<String, Vec<u32>> = HashMap::new();
    let mut e_over: HashMap<String, Vec<u32>> = HashMap::new();

    for (id, title_id, season, number, name, overview) in ep_rows {
        let Some(&title_idx) = id_to_idx.get(&title_id) else { continue };
        let i = eps.len() as u32;
        if !name.is_empty() {
            fold_words(&name, &mut buf);
            seen_w.clear();
            for w in &buf { if seen_w.insert(w.clone()) { e_words.entry(w.clone()).or_default().push(i); } }
        }
        if !overview.is_empty() {
            fold_words(&overview, &mut buf);
            seen_w.clear();
            for w in &buf {
                if w.chars().count() >= 4 && seen_w.insert(w.clone()) { e_over.entry(w.clone()).or_default().push(i); }
            }
        }
        eps.push(EpEntry { id, title_idx, season, number, lower: name.to_lowercase() });
    }

    Ok(Index {
        titles,
        title_words: finish_buckets(t_words),
        overview_words: o_words,
        eps,
        ep_words: finish_buckets(e_words),
        ep_overview: e_over,
    })
}

/// Returns the current index for this server, rebuilding only when titles or episodes changed.
pub async fn index(app: &App) -> R<Arc<Index>> {
    let store = store_for(&app.cfg.data);
    let stamp = file_stamp(&app.cfg.data);
    if let Some(slot) = store.slot.read().unwrap().as_ref() && slot.stamp == stamp {
        return Ok(slot.index.clone());
    }
    let _guard = store.refresh.lock().await;
    let stamp = file_stamp(&app.cfg.data);
    let existing = store.slot.read().unwrap().as_ref().map(|s| (s.stamp.clone(), s.sig, s.built, s.index.clone()));
    if let Some((ref st, _, _, ref idx)) = existing && *st == stamp {
        return Ok(idx.clone());
    }
    let sig = db_sig(app).await?;
    if let Some((_, old_sig, built, idx)) = existing && old_sig == sig && built.elapsed() < STALE {
        *store.slot.write().unwrap() = Some(Slot { stamp, sig, built, index: idx.clone() });
        return Ok(idx);
    }
    // What is written while this reads is newer than the stamp, and found the next time.
    let built = Instant::now();
    let idx = Arc::new(build_index(app).await?);
    *store.slot.write().unwrap() = Some(Slot { stamp, sig, built, index: idx.clone() });
    Ok(idx)
}

/// Allowed mistake count for one folded word: 0 under 4 letters (or pure numbers), 1 from 4, 2 from 8.
pub(crate) fn budget(w: &str) -> usize {
    if w.bytes().all(|b| b.is_ascii_digit()) { return 0; }
    let n = w.chars().count();
    if n >= 8 { 2 } else if n >= 4 { 1 } else { 0 }
}

/// Four-digit year in a query, e.g. "2021" in "dune 2021".
fn as_year(w: &str) -> Option<i64> {
    (w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit())).then(|| w.parse::<i64>().ok()).flatten().filter(|y| (1880..=2099).contains(y))
}

/// Minimum Optimal String Alignment (Damerau-Levenshtein) distance between `q` and any prefix of `target`,
/// requiring the first character to match and returning `None` if distance exceeds `max` (<= 2).
pub(crate) fn prefix_osa(q: &str, target: &str, max: usize) -> Option<usize> {
    if q.is_ascii() && target.is_ascii() {
        return prefix_osa_slice(q.as_bytes(), target.as_bytes(), max);
    }
    let a: Vec<char> = q.chars().collect();
    let b: Vec<char> = target.chars().collect();
    prefix_osa_slice(&a, &b, max)
}

fn prefix_osa_slice<T: PartialEq>(q: &[T], target: &[T], max: usize) -> Option<usize> {
    if q.is_empty() || target.is_empty() || q[0] != target[0] { return None; }
    if max == 0 {
        return (target.len() >= q.len() && target[..q.len()] == *q).then_some(0);
    }
    let a = &q[1..];
    let b_full = &target[1..];
    let m = a.len();
    let n = b_full.len().min(m + max);
    if n + max < m { return None; }
    if m == 0 { return Some(0); }
    let b = &b_full[..n];
    let inf = (max + 1) as u8;
    // Fast stack-allocated banded rows for normal words (up to 60 chars).
    let cols = n + 1;
    let mut s_prev2 = [0u8; 64];
    let mut s_prev1 = [0u8; 64];
    let mut s_curr = [0u8; 64];
    let mut v_prev2;
    let mut v_prev1;
    let mut v_curr;
    let (prev2, prev1, curr): (&mut [u8], &mut [u8], &mut [u8]) = if cols <= 64 {
        (&mut s_prev2[..cols], &mut s_prev1[..cols], &mut s_curr[..cols])
    } else {
        v_prev2 = vec![inf; cols];
        v_prev1 = vec![inf; cols];
        v_curr = vec![inf; cols];
        (&mut v_prev2, &mut v_prev1, &mut v_curr)
    };
    prev2.fill(inf);
    for (j, cell) in prev1.iter_mut().enumerate() { *cell = (j.min(inf as usize)) as u8; }

    for i in 1..=m {
        let lo = i.saturating_sub(max);
        let hi = (i + max).min(n);
        if lo > 0 { curr[lo - 1] = inf; }
        if hi + 1 < cols { curr[hi + 1] = inf; }
        if lo == 0 { curr[0] = (i.min(inf as usize)) as u8; }
        let mut row_min = if lo == 0 { curr[0] } else { inf };
        let j_start = lo.max(1);
        for j in j_start..=hi {
            let cost = u8::from(a[i - 1] != b[j - 1]);
            let mut d = prev1[j].saturating_add(1).min(curr[j - 1].saturating_add(1)).min(prev1[j - 1].saturating_add(cost));
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d = d.min(prev2[j - 2].saturating_add(1));
            }
            if d > inf { d = inf; }
            curr[j] = d;
            if d < row_min { row_min = d; }
        }
        if row_min > max as u8 { return None; }
        prev2.copy_from_slice(prev1);
        prev1.copy_from_slice(curr);
    }
    let lo = m.saturating_sub(max);
    let best = prev1[lo..=n].iter().copied().min().unwrap_or(inf) as usize;
    (best <= max).then_some(best)
}

fn allowed(u: &User, libs: &Option<Vec<i64>>, library_id: i64, age: Option<i64>) -> bool {
    if u.only > 0 && library_id != u.only { return false; }
    if u.admin { return true; }
    if let Some(l) = libs && !l.contains(&library_id) { return false; }
    if let Some(max) = u.max_age && !age.is_some_and(|a| a <= max) { return false; }
    true
}

/// Rating descending, with `None` last (matching SQLite `t.rating DESC`).
fn rating_key(r: Option<f64>) -> (bool, i64) {
    match r { Some(x) if x.is_finite() => (false, -(x * 10_000.0).round() as i64), _ => (true, 0) }
}

/// Collects matching indices and their best edit cost for a single query word against a first-char word index.
fn match_word(vocab: &HashMap<char, Vec<(String, Vec<u32>)>>, w: &str, max: usize, out: &mut HashMap<u32, u8>) {
    out.clear();
    let Some(first) = w.chars().next() else { return };
    let Some(bucket) = vocab.get(&first) else { return };
    if max == 0 {
        let start = bucket.partition_point(|(word, _)| word.as_str() < w);
        for (word, ids) in &bucket[start..] {
            if !word.starts_with(w) { break; }
            for &id in ids { out.insert(id, 0); }
        }
        return;
    }
    let ascii = w.is_ascii();
    let w_len = w.len();
    for (word, ids) in bucket {
        if ascii && word.is_ascii() && word.len() + max < w_len { continue; }
        if let Some(d) = prefix_osa(w, word, max) {
            let d = d as u8;
            for &id in ids {
                out.entry(id).and_modify(|e| { if d < *e { *e = d; } }).or_insert(d);
            }
        }
    }
}

pub struct Hits {
    pub titles: Vec<i64>,
    pub episodes: Vec<i64>,
}

impl Index {
    pub fn search(&self, u: &User, raw: &str) -> Hits {
        let f = parse::fold(raw);
        if f.is_empty() { return Hits { titles: vec![], episodes: vec![] }; }
        let words: Vec<&str> = f.split(' ').take(6).collect();
        let trimmed = raw.trim().replace('%', "").replace('_', " ").to_lowercase();
        let libs = (!u.admin && u.libraries.is_some()).then(|| u.libs().unwrap_or_default());
        let ok = |e: &TitleEntry| allowed(u, &libs, e.library_id, e.age);

        let titles = self.search_titles(&words, &trimmed, ok);
        let episodes = self.search_episodes(&words, &trimmed, ok);
        Hits { titles, episodes }
    }

    fn search_titles(&self, words: &[&str], trimmed: &str, ok: impl Fn(&TitleEntry) -> bool) -> Vec<i64> {
        // Tier 0 & 1: Exact results in today's order (`cond` first, then `people`, then `sort LIKE words[0]%`, then rating).
        let check_people = trimmed.len() > 3;
        let years: Vec<Option<i64>> = words.iter().map(|w| as_year(w)).collect();
        let mut exact: Vec<(bool, bool, (bool, i64), i64, u32)> = vec![];
        for (idx, e) in self.titles.iter().enumerate() {
            if !ok(e) { continue; }
            let cond = words.iter().enumerate().all(|(i, w)| {
                e.sort.contains(w) || e.key.contains(w) || e.folded.contains(w) || years[i].is_some_and(|y| e.year == Some(y))
            });
            let people = !cond && check_people && !e.people.is_empty() && e.people.contains(trimmed);
            if cond || people {
                exact.push((!cond, !e.sort.starts_with(words[0]), rating_key(e.rating), e.id, idx as u32));
            }
        }
        exact.sort_unstable();
        let mut out: Vec<i64> = Vec::with_capacity(MAX_TITLES);
        let mut seen: HashSet<u32> = HashSet::with_capacity(MAX_TITLES * 2);
        for (_, _, _, id, idx) in exact.into_iter().take(MAX_TITLES) {
            seen.insert(idx);
            out.push(id);
        }
        if out.len() >= MAX_TITLES { return out; }

        let q_words: Vec<(&str, Option<i64>, usize)> = words.iter().map(|w| (*w, as_year(w), budget(w))).collect();
        // Per-word title matches (idx -> edit distance).
        let mut per_word: Vec<HashMap<u32, u8>> = Vec::with_capacity(q_words.len());
        let has_non_year = q_words.iter().any(|(_, y, _)| y.is_none());
        for &(w, _, max) in &q_words {
            let mut m = HashMap::new();
            match_word(&self.title_words, w, max, &mut m);
            per_word.push(m);
        }

        // Tier 2: Fuzzy title matches (every word must match a title word at start of word, or match release year).
        let mut fuzzy: Vec<(u16, bool, (bool, i64), i64, u32)> = vec![];
        if let Some(seed_pos) = q_words.iter().enumerate().filter(|(_, (_, y, _))| y.is_none() || !has_non_year).min_by_key(|(i, _)| per_word[*i].len()).map(|(i, _)| i) {
            for (&idx, &d0) in &per_word[seed_pos] {
                if seen.contains(&idx) { continue; }
                let e = &self.titles[idx as usize];
                if !ok(e) { continue; }
                let mut total = d0 as u16;
                let mut all = true;
                for (i, &(_, y, _)) in q_words.iter().enumerate() {
                    if i == seed_pos { continue; }
                    if let Some(&d) = per_word[i].get(&idx) {
                        total += d as u16;
                    } else if y.is_some_and(|yr| e.year == Some(yr)) {
                        // Year matches release year (0 edits).
                    } else {
                        all = false;
                        break;
                    }
                }
                if all {
                    let lead = per_word[0].get(&idx).is_some_and(|&d| d == 0) && e.sort.starts_with(words[0].chars().next().unwrap_or(' '));
                    fuzzy.push((total, !lead, rating_key(e.rating), e.id, idx));
                }
            }
        }
        fuzzy.sort_unstable();
        for (_, _, _, id, idx) in fuzzy {
            if out.len() >= MAX_TITLES { return out; }
            if seen.insert(idx) { out.push(id); }
        }

        // Tier 3: Overview matches (whole words from 4 letters; mixed title+overview queries allowed; year narrows).
        let over_candidates: Vec<Option<&Vec<u32>>> = q_words.iter().map(|&(w, _, _)| {
            (w.chars().count() >= 4).then(|| self.overview_words.get(w)).flatten()
        }).collect();
        // Every non-year word must match in title OR overview, with at least one matching in overview.
        let mut overview_hits: Vec<(usize, u16, (bool, i64), i64, u32)> = vec![];
        // Pick the smallest non-year word's combined candidate set (title + overview) to iterate over.
        let mut best_seed: Option<(usize, usize)> = None;
        let mut possible = true;
        for (i, &(_, y, _)) in q_words.iter().enumerate() {
            if y.is_some() && has_non_year { continue; }
            let t_len = per_word[i].len();
            let o_len = over_candidates[i].map_or(0, Vec::len);
            let total = t_len + o_len;
            if total == 0 { possible = false; break; }
            if best_seed.is_none_or(|(_, n)| total < n) { best_seed = Some((i, total)); }
        }
        // Only run if at least one query word can actually match an overview word.
        if possible && over_candidates.iter().any(Option::is_some) && let Some((seed_i, _)) = best_seed {
            let mut visited: HashSet<u32> = HashSet::new();
            let mut consider = |idx: u32| {
                if seen.contains(&idx) || !visited.insert(idx) { return; }
                let e = &self.titles[idx as usize];
                if !ok(e) { return; }
                let mut title_hits = 0usize;
                let mut edits = 0u16;
                let mut used_overview = false;
                for (i, &(_, y, _)) in q_words.iter().enumerate() {
                    if let Some(&d) = per_word[i].get(&idx) {
                        title_hits += 1;
                        edits += d as u16;
                    } else if over_candidates[i].is_some_and(|v| v.binary_search(&idx).is_ok()) {
                        used_overview = true;
                    } else if y.is_some_and(|yr| e.year == Some(yr)) {
                        // Year narrows overview matches too.
                    } else {
                        return;
                    }
                }
                if used_overview {
                    overview_hits.push((usize::MAX - title_hits, edits, rating_key(e.rating), e.id, idx));
                }
            };
            if let Some(v) = over_candidates[seed_i] { for &idx in v { consider(idx); } }
            for &idx in per_word[seed_i].keys() { consider(idx); }
            overview_hits.sort_unstable();
            for (_, _, _, id, idx) in overview_hits {
                if out.len() >= MAX_TITLES { break; }
                if seen.insert(idx) { out.push(id); }
            }
        }
        out
    }

    fn search_episodes(&self, words: &[&str], trimmed: &str, ok: impl Fn(&TitleEntry) -> bool) -> Vec<i64> {
        if self.eps.is_empty() { return vec![]; }
        // Tier 0: Today's exact episode matches (`e.name LIKE '%q%'`, ordered by `t.sort, e.season, e.number`).
        let mut exact: Vec<(&str, i64, i64, i64, u32)> = vec![];
        if !trimmed.is_empty() {
            for (idx, e) in self.eps.iter().enumerate() {
                let t = &self.titles[e.title_idx as usize];
                if !ok(t) { continue; }
                if e.lower.contains(trimmed) {
                    exact.push((&t.sort, e.season, e.number, e.id, idx as u32));
                }
            }
        }
        exact.sort_unstable();
        let mut out: Vec<i64> = Vec::with_capacity(MAX_EPISODES);
        let mut seen: HashSet<u32> = HashSet::with_capacity(MAX_EPISODES * 2);
        for (_, _, _, id, idx) in exact.into_iter().take(MAX_EPISODES) {
            seen.insert(idx);
            out.push(id);
        }
        if out.len() >= MAX_EPISODES { return out; }

        let q_words: Vec<(&str, Option<i64>, usize)> = words.iter().map(|w| (*w, as_year(w), budget(w))).collect();
        let has_non_year = q_words.iter().any(|(_, y, _)| y.is_none());
        let mut per_word: Vec<HashMap<u32, u8>> = Vec::with_capacity(q_words.len());
        for &(w, _, max) in &q_words {
            let mut m = HashMap::new();
            match_word(&self.ep_words, w, max, &mut m);
            per_word.push(m);
        }

        // Tier 1: Fuzzy episode name words.
        let mut fuzzy: Vec<(u16, &str, i64, i64, i64, u32)> = vec![];
        if let Some(seed_pos) = q_words.iter().enumerate().filter(|(_, (_, y, _))| y.is_none() || !has_non_year).min_by_key(|(i, _)| per_word[*i].len()).map(|(i, _)| i) {
            for (&idx, &d0) in &per_word[seed_pos] {
                if seen.contains(&idx) { continue; }
                let e = &self.eps[idx as usize];
                let t = &self.titles[e.title_idx as usize];
                if !ok(t) { continue; }
                let mut total = d0 as u16;
                let mut all = true;
                for (i, &(_, y, _)) in q_words.iter().enumerate() {
                    if i == seed_pos { continue; }
                    if let Some(&d) = per_word[i].get(&idx) {
                        total += d as u16;
                    } else if y.is_some_and(|yr| t.year == Some(yr)) {
                    } else {
                        all = false;
                        break;
                    }
                }
                if all { fuzzy.push((total, &t.sort, e.season, e.number, e.id, idx)); }
            }
        }
        fuzzy.sort_unstable();
        for (_, _, _, _, id, idx) in fuzzy {
            if out.len() >= MAX_EPISODES { return out; }
            if seen.insert(idx) { out.push(id); }
        }

        // Tier 2: Episode overview whole words (4+ letters).
        let over_candidates: Vec<Option<&Vec<u32>>> = q_words.iter().map(|&(w, _, _)| {
            (w.chars().count() >= 4).then(|| self.ep_overview.get(w)).flatten()
        }).collect();
        let mut best_seed: Option<(usize, usize)> = None;
        let mut possible = true;
        for (i, &(_, y, _)) in q_words.iter().enumerate() {
            if y.is_some() && has_non_year { continue; }
            let total = per_word[i].len() + over_candidates[i].map_or(0, Vec::len);
            if total == 0 { possible = false; break; }
            if best_seed.is_none_or(|(_, n)| total < n) { best_seed = Some((i, total)); }
        }
        if possible && over_candidates.iter().any(Option::is_some) && let Some((seed_i, _)) = best_seed {
            let mut visited: HashSet<u32> = HashSet::new();
            let mut over_hits: Vec<(usize, u16, &str, i64, i64, i64, u32)> = vec![];
            let mut consider = |idx: u32| {
                if seen.contains(&idx) || !visited.insert(idx) { return; }
                let e = &self.eps[idx as usize];
                let t = &self.titles[e.title_idx as usize];
                if !ok(t) { return; }
                let mut name_hits = 0usize;
                let mut edits = 0u16;
                let mut used_overview = false;
                for (i, &(_, y, _)) in q_words.iter().enumerate() {
                    if let Some(&d) = per_word[i].get(&idx) { name_hits += 1; edits += d as u16; }
                    else if over_candidates[i].is_some_and(|v| v.binary_search(&idx).is_ok()) { used_overview = true; }
                    else if y.is_some_and(|yr| t.year == Some(yr)) {}
                    else { return; }
                }
                if used_overview { over_hits.push((usize::MAX - name_hits, edits, &t.sort, e.season, e.number, e.id, idx)); }
            };
            if let Some(v) = over_candidates[seed_i] { for &idx in v { consider(idx); } }
            for &idx in per_word[seed_i].keys() { consider(idx); }
            over_hits.sort_unstable();
            for (_, _, _, _, _, id, idx) in over_hits {
                if out.len() >= MAX_EPISODES { break; }
                if seen.insert(idx) { out.push(id); }
            }
        }
        out
    }
}

pub async fn find(app: &App, u: &User, q: &str) -> R<Hits> {
    let idx = index(app).await?;
    Ok(idx.search(u, q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(admin: bool, max_age: Option<i64>, libraries: Option<&str>) -> User {
        User { id: 1, name: "u".into(), admin, hue: 0, face: String::new(), look: None, max_age, live: true, libraries: libraries.map(str::to_string), remote: true, record: true, download: true, streams: 0, request: 0, paused: false, session: 1, device: String::new(), platform: String::new(), apart: false, only: 0 }
    }

    fn make_index(rows: &[(i64, i64, Option<i64>, &str, Option<i64>, Option<f64>, &str, &str)], eps: &[(i64, i64, i64, i64, &str, &str)]) -> Index {
        let mut titles = vec![];
        let mut id_to_idx = HashMap::new();
        let mut t_words: HashMap<String, Vec<u32>> = HashMap::new();
        let mut o_words: HashMap<String, Vec<u32>> = HashMap::new();
        let mut buf = vec![];
        let mut seen = HashSet::new();
        for (i, &(id, lib, age, title, year, rating, overview, people)) in rows.iter().enumerate() {
            let idx = i as u32;
            id_to_idx.insert(id, idx);
            let sort = parse::sort_key(title);
            let key = format!("{}|{}", parse::fold(title), year.map(|y| y.to_string()).unwrap_or_default());
            fold_words(title, &mut buf);
            let folded = buf.join(" ");
            seen.clear();
            for w in &buf { if seen.insert(w.clone()) { t_words.entry(w.clone()).or_default().push(idx); } }
            for w in sort.split(' ').filter(|w| !w.is_empty()) { if !seen.contains(w) { seen.insert(w.to_string()); t_words.entry(w.to_string()).or_default().push(idx); } }
            fold_words(overview, &mut buf);
            seen.clear();
            for w in &buf { if w.chars().count() >= 4 && seen.insert(w.clone()) { o_words.entry(w.clone()).or_default().push(idx); } }
            titles.push(TitleEntry { id, library_id: lib, age, year, rating, sort, key, folded, people: people.to_lowercase() });
        }
        let mut ep_list = vec![];
        let mut e_words: HashMap<String, Vec<u32>> = HashMap::new();
        let mut e_over: HashMap<String, Vec<u32>> = HashMap::new();
        for &(id, tid, season, number, name, overview) in eps {
            let Some(&tidx) = id_to_idx.get(&tid) else { continue };
            let idx = ep_list.len() as u32;
            fold_words(name, &mut buf);
            seen.clear();
            for w in &buf { if seen.insert(w.clone()) { e_words.entry(w.clone()).or_default().push(idx); } }
            fold_words(overview, &mut buf);
            seen.clear();
            for w in &buf { if w.chars().count() >= 4 && seen.insert(w.clone()) { e_over.entry(w.clone()).or_default().push(idx); } }
            ep_list.push(EpEntry { id, title_idx: tidx, season, number, lower: name.to_lowercase() });
        }
        Index { titles, title_words: finish_buckets(t_words), overview_words: o_words, eps: ep_list, ep_words: finish_buckets(e_words), ep_overview: e_over }
    }

    #[test]
    fn osa_distance_and_rules() {
        assert_eq!(prefix_osa("dnue", "dune", 1), Some(1));
        assert_eq!(prefix_osa("incpet", "inception", 1), Some(1));
        assert_eq!(prefix_osa("incpeton", "inception", 2), Some(2));
        assert_eq!(prefix_osa("incpeto", "inception", 1), None);
        assert_eq!(prefix_osa("amtr", "matrix", 1), None); // wrong first letter
        assert_eq!(prefix_osa("dne", "dune", 0), None); // short word (<4)
        assert_eq!(prefix_osa("mat", "matrix", 0), Some(0)); // exact prefix
        assert_eq!(prefix_osa("amelie", "amelie", 1), Some(0));
        assert_eq!(budget("cat"), 0);
        assert_eq!(budget("dune"), 1);
        assert_eq!(budget("godfther"), 2);
        assert_eq!(budget("2021"), 0);
    }

    #[test]
    fn forgiving_search_rules() {
        let idx = make_index(&[
            (1, 1, Some(13), "Dune", Some(1984), Some(6.3), "A duke's son leads desert warriors on Arrakis.", ""),
            (2, 1, Some(13), "Dune", Some(2021), Some(8.0), "Paul Atreides unites with the Fremen on Arrakis.", ""),
            (3, 1, Some(16), "The Matrix", Some(1999), Some(8.7), "A hacker discovers reality is a cat simulation.", r#"[{"name":"Keanu Reeves"}]"#),
            (4, 1, Some(13), "Inception", Some(2010), Some(8.8), "A thief steals secrets through shared dreaming.", ""),
            (5, 1, Some(10), "Amélie", Some(2001), Some(8.3), "A shy waitress in Paris decides to help others.", ""),
            (6, 1, Some(16), "Blade Runner 2049", Some(2017), Some(8.0), "A young replicant uncovers a buried secret.", ""),
            (7, 2, Some(7), "Paddington", Some(2014), Some(7.3), "A polite bear travels from Peru to London.", ""),
            (8, 1, Some(18), "Secret Horror", Some(2020), Some(7.0), "Contains the hidden keyword marmalade for testing.", ""),
            (9, 1, Some(13), "The Animatrix", Some(2003), Some(7.4), "Animated shorts in the world.", ""),
        ], &[
            (101, 7, 1, 1, "Marmalade Morning", "Paddington makes orange jam in London."),
            (102, 8, 1, 1, "Bloody Midnight", "A frightening secret in the attic."),
        ]);
        let boss = user(true, None, None);
        let kid = user(false, Some(7), Some("[2]"));

        // Typos (1 from 4, 2 from 8) and swaps
        assert_eq!(idx.search(&boss, "mtrix").titles, vec![3]);
        assert_eq!(idx.search(&boss, "dnue").titles, vec![2, 1]);
        assert_eq!(idx.search(&boss, "incpetion").titles, vec![4]);
        assert_eq!(idx.search(&boss, "incpeton").titles, vec![4]); // 2 edits on 8 letters
        assert_eq!(idx.search(&boss, "incpeto").titles, Vec::<i64>::new()); // 7 letters -> only 1 edit allowed

        // First letter must be right
        assert_eq!(idx.search(&boss, "amtrxi").titles, Vec::<i64>::new());
        assert_eq!(idx.search(&boss, "bune").titles, Vec::<i64>::new());

        // Short words (< 4): exact prefix only, no typos, no overview
        assert_eq!(idx.search(&boss, "dne").titles, Vec::<i64>::new());
        assert_eq!(idx.search(&boss, "cat").titles, Vec::<i64>::new()); // "cat" is in Matrix overview, <4 letters
        assert_eq!(idx.search(&boss, "mat").titles, vec![3, 9]); // exact prefix/substring matches Matrix & Animatrix

        // Accents & punctuation
        assert_eq!(idx.search(&boss, "amelie").titles, vec![5]);
        assert_eq!(idx.search(&boss, "Amélie!").titles, vec![5]);
        assert_eq!(idx.search(&boss, "amleie").titles, vec![5]); // swap after folding

        // Any order & year narrows
        assert_eq!(idx.search(&boss, "runner blde").titles, vec![6]);
        assert_eq!(idx.search(&boss, "dune 2021").titles, vec![2]);
        assert_eq!(idx.search(&boss, "dnue 2021").titles, vec![2]);
        assert_eq!(idx.search(&boss, "2021 dune").titles, vec![2]);
        assert_eq!(idx.search(&boss, "blade runner 2049").titles, vec![6]);

        // Exact order preserved before fuzzy/overview: Matrix (starts with sort) > Animatrix (contains) > overview
        assert_eq!(idx.search(&boss, "matrix").titles, vec![3, 9]);
        // Overview whole words from 4 letters, come last
        assert_eq!(idx.search(&boss, "arrakis").titles, vec![2, 1]);
        assert_eq!(idx.search(&boss, "arrak").titles, Vec::<i64>::new()); // prefix does not match overview
        assert_eq!(idx.search(&boss, "arrakis 2021").titles, vec![2]); // year narrows overview too
        assert_eq!(idx.search(&boss, "marmalade").titles, vec![8]);

        // Restricted user sees nothing hidden, even via overview or fuzzy or episodes
        assert_eq!(idx.search(&kid, "marmalade").titles, Vec::<i64>::new());
        assert_eq!(idx.search(&kid, "arrakis").titles, Vec::<i64>::new());
        assert_eq!(idx.search(&kid, "mtrix").titles, Vec::<i64>::new());
        assert_eq!(idx.search(&kid, "paddngton").titles, vec![7]);
        assert_eq!(idx.search(&kid, "london").titles, vec![7]); // overview match on allowed title
        assert_eq!(idx.search(&kid, "marmalde").episodes, vec![101]); // fuzzy episode name
        assert_eq!(idx.search(&kid, "orange").episodes, vec![101]); // episode overview
        assert_eq!(idx.search(&kid, "frightening").episodes, Vec::<i64>::new()); // hidden show's episode overview
    }

    #[test]
    fn fold_words_matches_parse_fold() {
        let mut buf = vec![];
        for s in ["The Matrix", "Amélie & Co.", "Schindler's List", "Spider-Man: No Way Home (2021)", "  a--b  c'd & e  "] {
            fold_words(s, &mut buf);
            assert_eq!(buf.join(" "), parse::fold(s), "{s}");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn timing_with_20000_generated_titles() {
        const ADJ: &[&str] = &["Dark", "Bright", "Silent", "Hidden", "Lost", "Crimson", "Golden", "Broken", "Endless", "Electric", "Frozen", "Wild", "Last", "Secret", "Velvet", "Shadow", "Silver", "Iron", "Midnight", "Solar"];
        const NOUN: &[&str] = &["Horizon", "Kingdom", "Journey", "Protocol", "Empire", "Voyage", "Labyrinth", "Echo", "Chronicle", "Frontier", "Sanctuary", "Odyssey", "Mirage", "Reckoning", "Fortress", "Eclipse", "Tempest", "Whisper", "Vanguard", "Legacy"];
        const PLACE: &[&str] = &["Paris", "Tokyo", "Mars", "Atlantis", "London", "Venice", "Prague", "Cairo", "Vienna", "Kyoto", "Arrakis", "Oslo", "Lisbon", "Dublin", "Nairobi", "Havana", "Geneva", "Athens", "Seoul", "Zurich"];
        const PLOT: &[&str] = &["detective", "astronaut", "archaeologist", "musician", "diplomat", "inventor", "smuggler", "journalist", "biologist", "architect"];
        let dir = std::env::temp_dir().join(format!("mako-bench-{}", crate::app::random_id(8)));
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::new(crate::app::Config { data: dir.clone(), port: 18940, tls_port: 18941, ffmpeg: "ffmpeg".into(), ffprobe: "ffprobe".into(), comskip: String::new() }).await.unwrap();
        sqlx::query("INSERT INTO users (id, name, hash, admin, hue, created) VALUES (1, 'boss', '', 1, 0, 0)").execute(&app.db).await.unwrap();
        sqlx::query("INSERT INTO libraries (id, name, kind, paths, created) VALUES (1, 'Films', 'movie', '[]', 0)").execute(&app.db).await.unwrap();
        let insert = async |from: usize, to: usize| {
            let mut tx = app.db.begin().await.unwrap();
            for i in from..to {
                let a = ADJ[i % ADJ.len()];
                let n = NOUN[(i / ADJ.len()) % NOUN.len()];
                let p = PLACE[(i / (ADJ.len() * NOUN.len())) % PLACE.len()];
                let title = if i == 3_456 { "Blade Runner 2049".into() }
                    else if i == 3_457 { "Inception".into() }
                    else if i == 3_458 { "Dune".into() }
                    else { format!("The {a} {n} of {p} {}", i % 50) };
                let sort = parse::sort_key(&title);
                let year = if i == 3_458 { 2021 } else { 1970 + (i % 56) as i64 };
                let key = format!("{}|{year}|{i}", parse::fold(&title));
                let overview = format!("A lone {} travels across {} searching for the {} artifact before {} falls.", PLOT[i % PLOT.len()], p, a.to_lowercase(), n.to_lowercase());
                let rating = 5.0 + (i % 45) as f64 / 10.0;
                sqlx::query("INSERT INTO titles (library_id, kind, key, title, sort, year, rating, overview, age, added) VALUES (1, 'movie', ?, ?, ?, ?, ?, ?, 13, 1)")
                    .bind(&key).bind(&title).bind(&sort).bind(year).bind(rating).bind(&overview).execute(&mut *tx).await.unwrap();
            }
            tx.commit().await.unwrap();
        };
        let u = user(true, None, None);
        let queries = ["dune 2021", "incpetion", "runner blde", "horizn prague", "archaeologist", "crimsn labrynth"];
        let measure = |label: &'static str, app: Arc<App>, u: User| async move {
            let t_build = std::time::Instant::now();
            let _ = index(&app).await.unwrap();
            let build_ms = t_build.elapsed().as_secs_f64() * 1000.0;
            let mut times = vec![];
            for q in queries {
                let t0 = std::time::Instant::now();
                let h = find(&app, &u, q).await.unwrap();
                let cards = crate::catalog::in_order(&app, &u, &h.titles).await.unwrap();
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                assert!(!cards.is_empty(), "expected hit for {q}");
                times.push(ms);
            }
            // Concurrent typing: 4 users searching simultaneously.
            let t_par = std::time::Instant::now();
            let mut set = tokio::task::JoinSet::new();
            for q in ["incpetion", "runner blde", "archaeologist", "dune 2021"] {
                let (a, uu) = (app.clone(), u.clone());
                set.spawn(async move {
                    let t0 = std::time::Instant::now();
                    let h = find(&a, &uu, q).await.unwrap();
                    let cards = crate::catalog::in_order(&a, &uu, &h.titles).await.unwrap();
                    assert!(!cards.is_empty());
                    t0.elapsed().as_secs_f64() * 1000.0
                });
            }
            let mut par_max = 0.0f64;
            while let Some(r) = set.join_next().await { par_max = par_max.max(r.unwrap()); }
            let par_wall = t_par.elapsed().as_secs_f64() * 1000.0;
            let avg = times.iter().sum::<f64>() / times.len() as f64;
            let worst = times.iter().copied().fold(0.0f64, f64::max);
            eprintln!("{label}: build={build_ms:.2}ms, avg={avg:.2}ms, worst={worst:.2}ms, 4x_concurrent_max={par_max:.2}ms (wall={par_wall:.2}ms)");
        };
        insert(0, 5_000).await;
        measure("5,000 titles", app.clone(), u.clone()).await;
        insert(5_000, 20_000).await;
        measure("20,000 titles", app.clone(), u.clone()).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
