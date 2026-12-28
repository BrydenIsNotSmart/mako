//! Works out what a video file is from its path.
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

macro_rules! re { ($n:ident, $s:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($s).unwrap()); }; }

re!(YEAR, r"(?:^|[\s(\[.])((?:19|20)\d\d)(?:$|[\s)\].])");
re!(PAREN_YEAR, r"[(\[]((?:19|20)\d\d)[)\]]");
re!(JUNK, r"(?i)(?:^|[\s\[(])(2160p|1440p|1080[pi]|720p|576p|480[pi]|4k|uhd|blu-?ray|bdrip|brrip|bdremux|remux|web-?dl|web-?rip|web|hdtv|dvd-?rip|dvd|hdrip|x26[45]|h ?26[45]|hevc|avc|av1|xvid|divx|hdr10?\+?|dolby|dts|aac|ac3|ddp?5|proper|repack|extended|unrated|theatrical|remastered|directors? cut|imax|multi|internal|limited)(?:$|[\s\])-])");
re!(TAG_ID, r"(?i)[\[{(](tmdb|tvdb|imdb)(?:id)?[-=]((?:tt)?\d+)[\]})]");
re!(LEAD_GROUP, r"^\s*\[[^\]]+\]\s*");
re!(SXE, r"(?i)(?:^|[\s._\-\[(])s(\d{1,3})[\s._-]*e(\d{1,4})(?:(?:[\s._-]*e|-)(\d{1,4}))?(?:$|[^\d])");
re!(NXN, r"(?i)(?:^|[\s._\-\[(])(\d{1,2})x(\d{2,3})(?:$|[^\d])");
re!(DATED, r"(?:^|[^\d])((?:19|20)\d\d)[-._ ](\d\d)[-._ ](\d\d)(?:$|[^\d])");
re!(LEAD_NUM, r"(?i)^\s*(?:e|ep|episode)?[\s._-]*(\d{1,3})(?:$|[\s._-])");
re!(DASH_NUM, r"\s-\s(?:e|ep|episode)?\s?(\d{1,4})(?:v\d)?(?:$|[\s\[(])");
re!(SEASON_DIR, r"(?i)^(?:season|series|staffel|saison|s)[\s._-]*(\d{1,4})(?:$|[^\d])");
re!(EXTRA_DIR, r"(?i)^(extras?|featurettes?|behind the scenes|deleted scenes|interviews|scenes|shorts|trailers?|samples?|bonus|other|theme-music|backdrops|\..*|@eadir|#recycle|lost\+found|\$recycle\.bin)$");
re!(EXTRA_FILE, r"(?i)(?:(?:^|[-._ ])(trailer|sample)|-(featurette|behindthescenes|deleted|deletedscene|interview|scene|short|other))$");
// An episode may be called "The Interview" or "Trailer".
re!(NAMED, r"(?i)(?:s\d{1,3}[ .]?e\d{1,4}|\d{4}-\d\d-\d\d) - \S");
re!(SPACES, r"\s+");
re!(CLOCK, r"^\s*[-._ T]*\d\d[-._: ]\d\d(?:[-._: ]\d\d)?(?:$|[\s._-]+)");

pub const VIDEO: &[&str] = &["mkv", "mp4", "m4v", "mov", "avi", "webm", "ts", "m2ts", "mts", "wmv", "mpg", "mpeg", "flv", "ogv", "vob", "3gp", "divx"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Named { pub title: String, pub year: Option<i64>, /// e.g. "tmdb:603"
    pub hint: Option<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct Episode { pub show: Named, pub season: i64, pub number: i64, pub last: i64, pub name: String }

pub fn skip_dir(name: &str) -> bool { EXTRA_DIR.is_match(name) }
pub fn skip_file(stem: &str) -> bool { EXTRA_FILE.is_match(stem) && !NAMED.is_match(stem) }

fn spaced(s: &str) -> String {
    // Dots are separators only when the name has no real spaces ("Mr. Robot" keeps its dot).
    let s = if s.contains(' ') { s.replace('_', " ") } else { s.replace(['.', '_'], " ") };
    SPACES.replace_all(s.trim(), " ").into_owned()
}
fn tidy(s: &str) -> String { s.trim_matches(|c: char| c.is_whitespace() || "-._([{,".contains(c)).to_string() }

pub fn name(raw: &str) -> Named {
    let hint = TAG_ID.captures(raw).map(|c| format!("{}:{}", c[1].to_lowercase(), &c[2]));
    let s = spaced(&LEAD_GROUP.replace(&TAG_ID.replace_all(raw, " "), ""));
    if let Some(m) = PAREN_YEAR.captures(&s) {
        let t = tidy(&s[..m.get(0).unwrap().start()]);
        if !t.is_empty() { return Named { title: t, year: m[1].parse().ok(), hint }; }
    }
    let junk = JUNK.find(&s).map(|m| m.start()).unwrap_or(s.len());
    // The last year before the release tags wins, so "2001 A Space Odyssey 1968" works.
    let (mut at, mut year) = (junk, None);
    let mut from = 0;
    while let Some(c) = YEAR.captures_at(&s, from) {
        let y = c.get(1).unwrap();
        if y.start() > junk { break; }
        if y.start() > 0 && !tidy(&s[..y.start()]).is_empty() { at = y.start(); year = y.as_str().parse().ok(); }
        from = y.end();
    }
    let t = tidy(&s[..at.min(junk)]);
    Named { title: if t.is_empty() { tidy(&s) } else { t }, year, hint }
}

/// `dirs` are the folders between the library root and the file.
pub fn movie(dirs: &[&str], stem: &str) -> Named {
    let own = name(stem);
    if let Some(d) = dirs.last() {
        let dir = name(d);
        // A folder that names a year describes one movie; a bare folder may just be "Action".
        if dir.year.is_some() || dir.hint.is_some() { return Named { hint: dir.hint.or(own.hint), ..dir }; }
    }
    own
}

pub fn episode(dirs: &[&str], stem: &str) -> Option<Episode> {
    let season_dir = dirs.iter().rev().find_map(|d| {
        if d.eq_ignore_ascii_case("specials") { return Some(0); }
        SEASON_DIR.captures(d).and_then(|c| c[1].parse().ok())
    });
    let top = dirs.first().filter(|d| !SEASON_DIR.is_match(d)).map(|d| name(d));
    let (season, number, last, start, end) = if let Some(c) = SXE.captures(stem) {
        let n: i64 = c[2].parse().ok()?;
        let l = c.get(3).and_then(|m| m.as_str().parse().ok()).filter(|l| *l > n && *l < n + 20).unwrap_or(n);
        (c[1].parse().ok()?, n, l, c.get(0)?.start(), c.get(3).or(c.get(2))?.end())
    } else if let Some(c) = NXN.captures(stem) {
        let n = c[2].parse().ok()?;
        (c[1].parse().ok()?, n, n, c.get(0)?.start(), c.get(2)?.end())
    } else if let Some(c) = DATED.captures(stem) {
        let n = c[2].parse::<i64>().ok()? * 100 + c[3].parse::<i64>().ok()?;
        (c[1].parse().ok()?, n, n, c.get(1)?.start(), c.get(3)?.end())
    } else {
        let s = LEAD_GROUP.replace(stem, "").into_owned();
        let off = stem.len() - s.len();
        let c = if season_dir.is_some() { LEAD_NUM.captures(&s).or_else(|| DASH_NUM.captures(&s)) } else { DASH_NUM.captures(&s) }?;
        let n = c[1].parse().ok()?;
        (season_dir.unwrap_or(1), n, n, off + c.get(0)?.start(), off + c.get(1)?.end())
    };
    let show = match top { Some(t) => t, None => name(&stem[..start]) };
    if show.title.is_empty() { return None; }
    let rest = spaced(&stem[end.min(stem.len())..]);
    let cut = JUNK.find(&rest).map(|m| m.start()).unwrap_or(rest.len());
    let title = own_name(&tidy(if rest.starts_with('[') { "" } else { &rest[..cut] }.split(" [").next().unwrap_or("").trim_end_matches(')')), &show.title, season);
    Some(Episode { show, season, number, last, name: title })
}

/// Recorders name the news after its date: `News - 2026-07-06 22 00 00 - News`. The clock and the show's own name say nothing about one evening.
pub fn own_name(name: &str, show: &str, season: i64) -> String {
    if season < 1900 { return name.into(); }
    let n = tidy(&CLOCK.replace(name, "")); if fold(&n) == fold(show) { String::new() } else { n }
}
/// The day an episode was on, when that is what its season and number stand for: 2026 and 706 are July 6.
pub fn day_of(season: i64, number: i64) -> Option<chrono::NaiveDate> { if season < 1900 { return None; } chrono::NaiveDate::from_ymd_opt(season as i32, (number / 100) as u32, (number % 100) as u32) }
/// The day a recorded broadcast was on, from the file alone: a tuner's file is finished when the show is. Other files say nothing about that.
pub fn taped(path: &str, mtime: i64, duration: f64) -> Option<chrono::NaiveDate> {
    let ext = path.rsplit('.').next()?.to_lowercase();
    if !matches!(ext.as_str(), "ts" | "wtv" | "dvr-ms") || mtime <= 0 { return None; }
    Some(chrono::DateTime::from_timestamp(mtime - duration.max(0.0) as i64, 0)?.with_timezone(&chrono::Local).date_naive())
}
/// "CBS Evening News With Norah O'Donnell" is "CBS Evening News" to everybody else. Only for a name at the end.
pub fn without_host(title: &str) -> Option<&str> {
    let (at, _) = [" with ", " starring "].iter().filter_map(|w| title.to_ascii_lowercase().rfind(w).map(|i| (i, i + w.len()))).max()?;
    let host = title[at..].split_whitespace().skip(1).collect::<Vec<_>>();
    ((2..=4).contains(&host.len()) && host.iter().all(|w| w.chars().next().is_some_and(char::is_uppercase)) && at > 0).then(|| title[..at].trim_end())
}
/// What an episode without a name is called.
pub fn called(name: &str, season: i64, number: i64) -> String { if !name.is_empty() { name.into() } else { day_of(season, number).map(|d| d.format("%B %-d, %Y").to_string()).unwrap_or_else(|| format!("Episode {number}")) } }

/// Lower case, no accents or punctuation: used for keys and for comparing names.
pub fn fold(s: &str) -> String {
    let t: String = s.nfkd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase().replace('&', " and ");
    let t: String = t.chars().filter(|c| !matches!(c, '\'' | '’')).map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    SPACES.replace_all(t.trim(), " ").into_owned()
}
pub fn sort_key(title: &str) -> String {
    let f = fold(title);
    for a in ["the ", "a ", "an "] { if let Some(r) = f.strip_prefix(a) && !r.is_empty() { return r.to_string(); } }
    f
}

/// The youngest age a certificate is meant for. None when the certificate is unknown.
pub fn age_of(cert: &str) -> Option<i64> {
    let c = cert.trim().to_uppercase().replace("RATED ", "").replace("US:", "");
    Some(match c.as_str() {
        "G" | "TV-Y" | "TV-G" | "U" | "ALL" | "0" | "FSK 0" => 0,
        "TV-Y7" | "TV-Y7-FV" | "6" | "7" => 7,
        "PG" | "TV-PG" | "9" | "10" => 10,
        "12" | "12A" | "PG-13" | "13" => 13,
        "TV-14" | "14" | "14A" => 14,
        "15" | "16" | "M" | "MA15+" => 16,
        "R" | "TV-MA" | "NC-17" | "X" | "18" | "18A" | "R18" | "R18+" => 18,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn m(dirs: &[&str], s: &str) -> (String, Option<i64>) { let n = movie(dirs, s); (n.title, n.year) }
    #[test] fn hosts_and_tapes() {
        assert_eq!(without_host("CBS Evening News With Norah O'Donnell"), Some("CBS Evening News"));
        assert_eq!(without_host("The Tonight Show Starring Jimmy Fallon"), Some("The Tonight Show"));
        for t in ["Dinner With Friends", "Gone With the Wind", "With Love, Meghan", "Dancing with the Stars", "Gold Rush Mine Rescue With Freddy & Juan"] { assert_eq!(without_host(t), None, "{t}"); }
        // Finished two minutes after midnight, so it was on the day before.
        let end = chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap().and_hms_opt(0, 2, 0).unwrap().and_local_timezone(chrono::Local).unwrap().timestamp();
        assert_eq!(taped("/r/News - S02E336.ts", end, 1900.0), chrono::NaiveDate::from_ymd_opt(2026, 12, 27)); assert_eq!(taped("/r/Film.mkv", end, 1900.0), None);
    }
    #[test] fn dated_shows() {
        let e = episode(&["KRIS 6 News at Ten (1999)", "Season 2026"], "KRIS 6 News at Ten (1999) - 2026-07-06 22 00 00 - KRIS 6 News at Ten").unwrap();
        assert_eq!((e.season, e.number, e.name.as_str()), (2026, 706, "")); assert_eq!(called(&e.name, e.season, e.number), "July 6, 2026");
        assert_eq!(episode(&[], "The Daily Show - 2024-02-13 - Guest Name").unwrap().name, "Guest Name"); assert_eq!(day_of(2026, 1340), None); assert_eq!(day_of(3, 12), None);
        assert_eq!(own_name("12 30 at the table", "Lunch", 1), "12 30 at the table");
    }
    #[test] fn movies() {
        assert_eq!(m(&[], "The.Matrix.1999.1080p.BluRay.x264-GRP"), ("The Matrix".into(), Some(1999)));
        assert_eq!(m(&["Alien (1979)"], "alien-directors-cut"), ("Alien".into(), Some(1979)));
        assert_eq!(m(&[], "2001 A Space Odyssey (1968)"), ("2001 A Space Odyssey".into(), Some(1968)));
        assert_eq!(m(&[], "2001.A.Space.Odyssey.1968.2160p"), ("2001 A Space Odyssey".into(), Some(1968)));
        assert_eq!(m(&[], "Blade.Runner.2049.2017.2160p.WEB-DL"), ("Blade Runner 2049".into(), Some(2017)));
        assert_eq!(m(&[], "1917.2019.1080p"), ("1917".into(), Some(2019)));
        assert_eq!(m(&["Action"], "Heat (1995) [1080p]"), ("Heat".into(), Some(1995)));
        assert_eq!(m(&[], "Sintel"), ("Sintel".into(), None));
        assert_eq!(movie(&["Dune (2021) {tmdb-438631}"], "Dune").hint.as_deref(), Some("tmdb:438631"));
    }
    fn e(dirs: &[&str], s: &str) -> (String, i64, i64, i64, String) { let x = episode(dirs, s).unwrap(); (x.show.title, x.season, x.number, x.last, x.name) }
    #[test] fn episodes() {
        assert_eq!(e(&["The Expanse", "Season 01"], "The.Expanse.S01E02.The.Big.Empty.1080p.BluRay"), ("The Expanse".into(), 1, 2, 2, "The Big Empty".into()));
        assert_eq!(e(&[], "Mr. Robot - S02E01-E02 - unm4sk"), ("Mr. Robot".into(), 2, 1, 2, "unm4sk".into()));
        assert_eq!(e(&["Doctor Who (2005)", "Specials"], "Doctor Who - 3x05 - Gridlock"), ("Doctor Who".into(), 3, 5, 5, "Gridlock".into()));
        assert_eq!(e(&["Planet Earth", "Season 1"], "03 - Fresh Water"), ("Planet Earth".into(), 1, 3, 3, "Fresh Water".into()));
        assert_eq!(e(&["Cowboy Bebop"], "[Group] Cowboy Bebop - 05 [1080p]"), ("Cowboy Bebop".into(), 1, 5, 5, "".into()));
        assert_eq!(e(&["The Daily Show"], "The Daily Show 2024-02-12 Jon Stewart"), ("The Daily Show".into(), 2024, 212, 212, "Jon Stewart".into()));
        assert!(episode(&["Show"], "random clip").is_none());
    }
    #[test] fn names() {
        assert_eq!(sort_key("The Office"), "office");
        assert_eq!(fold("Amélie & Co."), "amelie and co");
        assert_eq!(age_of("PG-13"), Some(13));
        assert!(skip_file("Dune (2021)-trailer") && skip_file("The Big Short (2015)-short") && !skip_file("The Interview") && skip_file("Dune-trailer") && !skip_file("The Big Short (2015)") && !skip_file("Seinfeld - S09E03 - The Trailer") && !skip_file("Tonight - 2026-07-06 - Interview") && skip_file("Show S01E05-trailer") && skip_dir("Featurettes"));
    }
}
