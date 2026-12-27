//! Decides which showings the series rules record, and on which channel, before anything airs.
use std::{collections::{HashMap, HashSet}, sync::Arc};

use sqlx::FromRow;

use crate::{app::{App, now}, parse::fold};

/// What the guide says about one showing on one channel.
#[derive(FromRow, Clone, Debug, Default, PartialEq)]
pub struct Airing { pub channel_id: String, pub channel: String, pub source_id: i64, pub quality: String, pub ord: i64, pub title: String, pub sub: String, pub descr: String, pub genre: String, pub start: i64, pub stop: i64, pub season: Option<i64>, pub episode: Option<i64>, pub fresh: Option<bool>, pub movie: bool, pub date: String, pub pid: String }
pub const AIRING: &str = "c.id AS channel_id, c.name AS channel, c.source_id, c.quality, c.ord, p.title, p.sub, p.descr, p.genre, p.start, p.stop, p.season, p.episode, p.fresh, p.movie, p.date, p.pid FROM programmes p JOIN channels c ON c.guide = p.ch AND c.stale = 0";

#[derive(FromRow, Clone, Debug, Default)]
pub struct Rule { pub id: i64, pub user_id: i64, pub channel_id: String, pub title: String, /// The show's number in American guides, without which two shows of the same name would be one
    pub sid: String, pub anywhere: bool, pub only_new: bool, pub library_id: Option<i64>, pub early: Option<i64>, pub late: Option<i64>, pub keep: i64, pub ads: bool }

/// "EP04251658.0067" and "SH04251658.0000" are the same show.
pub fn show_of(pid: &str) -> String { if pid.starts_with("EP") || pid.starts_with("SH") { pid[2..].split('.').next().unwrap_or("").into() } else { String::new() } }

/// What tells one episode from another. Seasons that are years belong to daily shows, where the number is the day.
#[derive(Clone, Debug, Default)]
pub struct Which { pub pid: String, pub season: Option<i64>, pub episode: Option<i64>, pub sub: String, pub start: i64 }
impl Which {
    /// Set when the guide only says which show this is, as it does for the news.
    fn vague(&self) -> bool { self.pid.starts_with("SH") || self.pid.ends_with(".0000") }
    fn number(&self) -> Option<(i64, i64)> { self.season.filter(|s| *s < 1900).zip(self.episode) }
    pub fn same(&self, o: &Which) -> bool {
        let vague = self.vague() || o.vague();
        if !vague && !self.pid.is_empty() && !o.pid.is_empty() { return self.pid == o.pid; }
        if let (false, Some(a), Some(b)) = (vague, self.number(), o.number()) { return a == b; }
        if !vague && !self.sub.is_empty() && !o.sub.is_empty() { return fold(&self.sub) == fold(&o.sub); }
        self.start == o.start
    }
}
impl Airing {
    pub fn which(&self) -> Which { Which { pid: self.pid.clone(), season: self.season, episode: self.episode, sub: self.sub.clone(), start: self.start } }
    /// Guides that never say whether something is new often give the date it was first shown.
    pub fn is_new(&self) -> bool {
        self.fresh.unwrap_or_else(|| match chrono::NaiveDate::parse_from_str(&self.date, "%Y%m%d") { Ok(d) => self.start - d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp() < 10 * 86400, Err(_) => true })
    }
}

/// A stretch of time during which a channel of a source is being recorded.
#[derive(Clone, Debug)]
pub struct Slot { pub source: i64, pub channel: String, pub start: i64, pub stop: i64 }
/// Whether a source has a connection left for all of this showing. Two recordings on one channel share a connection.
/// Extra minutes at the ends are not counted: a recording gives those up when the next one needs the connection.
fn fits(s: &Slot, taken: &[Slot], limits: &HashMap<i64, i64>) -> bool {
    let limit = limits.get(&s.source).copied().unwrap_or(0); if limit <= 0 { return true; }
    let others: Vec<&Slot> = taken.iter().filter(|t| t.source == s.source && t.channel != s.channel && t.start < s.stop && t.stop > s.start).collect();
    others.iter().map(|t| t.start.max(s.start)).chain([s.start]).all(|at| (others.iter().filter(|t| t.start <= at && t.stop > at).map(|t| t.channel.as_str()).collect::<HashSet<_>>().len() as i64) < limit)
}

/// One showing for each episode, the most important series first. The flag says that there is no connection for it.
pub fn choose(wants: Vec<(Rule, Vec<Airing>)>, taken: &mut Vec<Slot>, limits: &HashMap<i64, i64>, t: i64) -> Vec<(i64, Airing, bool)> {
    let mut out = vec![];
    for (rule, mut list) in wants {
        // The soonest that has not begun; where several start together, the channel that was picked, then the sharper one.
        list.sort_by_key(|a| (a.start < t, a.start, a.channel_id != rule.channel_id, a.quality.is_empty(), a.ord));
        let mut episodes: Vec<(Which, Vec<Airing>)> = vec![];
        for a in list { let w = a.which(); match episodes.iter_mut().find(|e| e.0.same(&w)) { Some(e) => e.1.push(a), None => episodes.push((w, vec![a])) } }
        for (_, all) in episodes {
            let slot = |a: &Airing| Slot { source: a.source_id, channel: a.channel_id.clone(), start: a.start, stop: a.stop };
            match all.iter().find(|a| fits(&slot(a), taken, limits)) {
                Some(a) => { taken.push(slot(a)); out.push((rule.id, a.clone(), false)); }
                None => out.push((rule.id, all[0].clone(), true)),
            }
        }
    }
    out
}

#[derive(FromRow)]
struct Have { id: i64, rule_id: Option<i64>, channel_id: String, source_id: Option<i64>, title: String, sub: String, start: i64, stop: i64, season: Option<i64>, episode: Option<i64>, pid: String, state: String, clash: Option<String> }
impl Have { fn which(&self) -> Which { Which { pid: self.pid.clone(), season: self.season, episode: self.episode, sub: self.sub.clone(), start: self.start } } }

/// Brings the schedule in line with the guide and the rules. Runs after every guide import and every change.
pub async fn plan(app: &Arc<App>) -> anyhow::Result<()> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(()); let _one = ONE.lock().await;
    let t = now();
    follow(app, t).await?;
    let sources: Vec<(i64, String, i64)> = sqlx::query_as("SELECT id, name, COALESCE(streams_set, streams) FROM sources").fetch_all(&app.db).await?;
    let limits: HashMap<i64, i64> = sources.iter().map(|s| (s.0, s.2)).collect();
    let clash = |source: i64| sources.iter().find(|s| s.0 == source).map(|s| if s.2 == 1 { format!("{} allows one channel at a time, and something else comes first.", s.1) } else { format!("{} allows {} channels at a time, and others come first.", s.1, s.2) });
    let have: Vec<Have> = sqlx::query_as("SELECT r.id, r.rule_id, r.channel_id, c.source_id, r.title, r.sub, r.start, r.stop, r.season, r.episode, r.pid, r.state, r.clash FROM recordings r LEFT JOIN channels c ON c.id = r.channel_id ORDER BY r.start").fetch_all(&app.db).await?;
    // What someone picked by hand, and what is running, comes before any series.
    let mut taken: Vec<Slot> = vec![];
    for r in have.iter().filter(|r| r.stop > t && (r.state == "recording" || (r.state == "scheduled" && r.rule_id.is_none()))) {
        let Some(source) = r.source_id else { continue };
        let s = Slot { source, channel: r.channel_id.clone(), start: r.start, stop: r.stop };
        let c = if r.state == "recording" || fits(&s, &taken, &limits) { None } else { clash(source) };
        if c.is_none() { taken.push(s); }
        if c != r.clash { sqlx::query("UPDATE recordings SET clash = ? WHERE id = ?").bind(c).bind(r.id).execute(&app.db).await?; }
    }
    let rules: Vec<Rule> = sqlx::query_as("SELECT * FROM rules ORDER BY ord, id").fetch_all(&app.db).await?;
    // Undecided again each time; everything else counts as having the episode, also what someone skipped or deleted.
    let open = |r: &Have| r.state == "scheduled" && r.rule_id.is_some();
    let mut wants = vec![];
    // The episodes there are, read once for all the series rather than once for each.
    let names: HashSet<String> = rules.iter().map(|r| fold(&r.title)).collect(); let mut shelves: HashMap<String, Vec<(i64, i64, String)>> = HashMap::new();
    for (id, title) in sqlx::query_as::<_, (i64, String)>("SELECT id, title FROM titles WHERE kind = 'show'").fetch_all(&app.db).await? {
        let name = fold(&title); if !names.contains(&name) { continue; }
        shelves.entry(name).or_default().extend(sqlx::query_as::<_, (i64, i64, String)>("SELECT season, number, name FROM episodes WHERE title_id = ?").bind(id).fetch_all(&app.db).await?.into_iter().map(|e| (e.0, e.1, fold(&e.2))));
    }
    let none = vec![];
    for r in rules {
        let mut l: Vec<Airing> = sqlx::query_as(&format!("SELECT {AIRING} WHERE p.title = ? COLLATE NOCASE AND p.stop > ? AND NOT p.movie AND (? OR c.id = ?)")).bind(&r.title).bind(t + 60).bind(r.anywhere).bind(&r.channel_id).fetch_all(&app.db).await?;
        let name = fold(&r.title);
        let had: Vec<Which> = have.iter().filter(|h| !open(h) && h.state != "failed" && fold(&h.title) == name).map(Have::which).collect();
        let missed: HashSet<(&str, i64)> = have.iter().filter(|h| h.state == "failed").map(|h| (h.channel_id.as_str(), h.start)).collect();
        let shelf = shelves.get(&name).unwrap_or(&none);
        l.retain(|a| {
            let (w, sid) = (a.which(), show_of(&a.pid));
            (r.sid.is_empty() || sid.is_empty() || r.sid == sid) && (!r.only_new || a.is_new()) && !missed.contains(&(a.channel_id.as_str(), a.start)) && !had.iter().any(|h| h.same(&w))
                && !shelf.iter().any(|(s, n, name)| match w.number() { Some(x) => x == (*s, *n), None => !w.vague() && !w.sub.is_empty() && *name == fold(&w.sub) })
        });
        wants.push((r, l));
    }
    let picks = choose(wants, &mut taken, &limits, t);
    let keep: HashSet<(&str, i64)> = picks.iter().map(|p| (p.1.channel_id.as_str(), p.1.start)).collect();
    let mut tx = app.db.begin_with("BEGIN IMMEDIATE").await?;
    for r in have.iter().filter(|r| open(r) && !keep.contains(&(r.channel_id.as_str(), r.start))) { sqlx::query("DELETE FROM recordings WHERE id = ? AND state = 'scheduled'").bind(r.id).execute(&mut *tx).await?; }
    for (rule, a, no) in &picks {
        sqlx::query("INSERT INTO recordings (user_id, rule_id, channel_id, channel, title, sub, descr, genre, start, stop, season, episode, fresh, movie, date, pid, clash) VALUES ((SELECT user_id FROM rules WHERE id = ?1),?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
            ON CONFLICT(channel_id, start) DO UPDATE SET rule_id=excluded.rule_id, title=excluded.title, sub=excluded.sub, descr=excluded.descr, genre=excluded.genre, stop=excluded.stop, season=excluded.season, episode=excluded.episode, fresh=excluded.fresh, date=excluded.date, pid=excluded.pid, clash=excluded.clash WHERE state = 'scheduled'")
            .bind(rule).bind(&a.channel_id).bind(&a.channel).bind(&a.title).bind(&a.sub).bind(&a.descr).bind(&a.genre).bind(a.start).bind(a.stop).bind(a.season).bind(a.episode).bind(a.fresh).bind(a.movie).bind(&a.date).bind(&a.pid).bind(no.then(|| clash(a.source_id)).flatten()).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Something picked by hand moves along when the guide moves it, and gets longer when the guide makes it longer.
async fn follow(app: &App, t: i64) -> anyhow::Result<()> {
    let mine: Vec<Have> = sqlx::query_as("SELECT r.id, r.rule_id, r.channel_id, c.source_id, r.title, r.sub, r.start, r.stop, r.season, r.episode, r.pid, r.state, r.clash FROM recordings r LEFT JOIN channels c ON c.id = r.channel_id WHERE r.stop > ? AND ((r.state = 'scheduled' AND r.rule_id IS NULL) OR r.state = 'recording')").bind(t).fetch_all(&app.db).await?;
    for r in mine {
        let l: Vec<Airing> = sqlx::query_as(&format!("SELECT {AIRING} WHERE c.id = ? AND p.title = ? COLLATE NOCASE AND p.start BETWEEN ? AND ? AND p.stop > ?")).bind(&r.channel_id).bind(&r.title).bind(r.start - 6 * 3600).bind(r.start + 6 * 3600).bind(t).fetch_all(&app.db).await?;
        let w = r.which(); let going = r.state == "recording";
        let Some(a) = l.iter().find(|a| a.start == r.start).or_else(|| l.iter().filter(|a| !going && (w.same(&a.which()) || (w.vague() && a.which().vague()))).min_by_key(|a| (a.start - r.start).abs())) else { continue };
        if (a.start, a.stop) != (r.start, r.stop) { sqlx::query("UPDATE OR IGNORE recordings SET start = ?, stop = ? WHERE id = ?").bind(a.start).bind(a.stop).bind(r.id).execute(&app.db).await?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn air(ch: &str, pid: &str, start: i64, mins: i64) -> Airing { Airing { channel_id: ch.into(), channel: ch.into(), source_id: 1, title: "Show".into(), pid: pid.into(), start, stop: start + mins * 60, ..Default::default() } }
    fn rule(id: i64, ch: &str) -> Rule { Rule { id, channel_id: ch.into(), title: "Show".into(), anywhere: true, ..Default::default() } }
    #[test] fn one_showing_per_episode() {
        let mut hd = air("c", "EP1.0002", 5000, 60); hd.quality = "HD".into();
        let l = vec![air("b", "EP1.0001", 9000, 60), air("a", "EP1.0001", 5000, 60), air("a", "EP1.0002", 90000, 60), air("b", "EP1.0002", 5000, 60), hd];
        let got = choose(vec![(rule(1, "a"), l)], &mut vec![], &HashMap::new(), 100);
        let mut g: Vec<_> = got.iter().map(|g| (g.1.pid.as_str(), g.1.channel_id.as_str(), g.1.start, g.2)).collect(); g.sort();
        // The first showing of each; of two at once the one in high definition.
        assert_eq!(g, [("EP1.0001", "a", 5000, false), ("EP1.0002", "c", 5000, false)]);
    }
    #[test] fn a_later_showing_when_the_first_does_not_fit() {
        let limits = HashMap::from([(1, 2)]);
        let mut taken = vec![Slot { source: 1, channel: "x".into(), start: 4000, stop: 8000 }];
        let got = choose(vec![
            (rule(1, "a"), vec![air("a", "EP1.0001", 5000, 60)]),
            (rule(2, "b"), vec![air("b", "EP2.0001", 5400, 60), air("b", "EP2.0001", 50000, 60)]),
            (rule(3, "c"), vec![air("c", "EP3.0001", 5400, 60)]),
            (rule(4, "a"), vec![air("a", "EP4.0001", 5300, 30)]),
        ], &mut taken, &limits, 100);
        // Two at once: the second series waits for its repeat, the third has none, the fourth is on a channel that is on anyway.
        assert_eq!(got.iter().map(|g| (g.0, g.1.start, g.2)).collect::<Vec<_>>(), [(1, 5000, false), (2, 50000, false), (3, 5400, true), (4, 5300, false)]);
    }
    #[test] fn back_to_back_fits() {
        let limits = HashMap::from([(1, 1)]);
        let s = |ch: &str, start: i64, stop: i64| Slot { source: 1, channel: ch.into(), start, stop };
        assert!(fits(&s("b", 200, 300), &[s("a", 100, 200), s("c", 300, 400)], &limits));
        assert!(!fits(&s("b", 100, 400), &[s("a", 200, 300)], &limits));
    }
    #[test] fn the_same_episode() {
        let w = |pid: &str, s: Option<i64>, e: Option<i64>, sub: &str, start| Which { pid: pid.into(), season: s, episode: e, sub: sub.into(), start };
        assert!(w("EP1.0007", None, None, "", 1).same(&w("EP1.0007", None, None, "", 2)));
        assert!(!w("EP1.0007", None, None, "Pilot", 1).same(&w("EP1.0008", None, None, "Pilot", 2)));
        assert!(w("", Some(2), Some(5), "A", 1).same(&w("EP1.0007", Some(2), Some(5), "B", 2)));
        assert!(w("", None, None, "The One", 1).same(&w("", None, None, "the one", 2)));
        // The news has the same number every day.
        assert!(!w("SH1.0000", Some(2026), Some(1225), "", 1).same(&w("SH1.0000", Some(2026), Some(1225), "", 2)));
        assert!(!w("", None, None, "", 1).same(&w("", None, None, "", 2)));
        assert_eq!((show_of("EP04251658.0067"), show_of("SH04251658.0000"), show_of("MV001.0")), ("04251658".into(), "04251658".into(), String::new()));
    }
    #[test] fn new_or_not() {
        let mut a = air("a", "", 1798243200, 60); assert!(a.is_new());
        a.date = "20250208".into(); assert!(!a.is_new());
        a.fresh = Some(true); assert!(a.is_new());
        (a.fresh, a.date) = (None, "20261225".into()); assert!(a.is_new());
    }
}
