//! What is on now: games by league with the teams and the score, and movies and shows by kind.
//! The guide says which channel has a game. A public scoreboard adds logos and scores; it is asked for whole leagues, never for what somebody follows.
use std::{collections::{BTreeSet, HashMap, HashSet}, sync::{Arc, LazyLock, Mutex}, time::Duration};

use axum::{Json, extract::{Path, State}};
use futures::StreamExt;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::FromRow;

use crate::{app::{App, E, R, S, now}, auth::User, parse::fold};

/// `family` is whose numbers its teams have: a college has one for all its sports, and a club one for all its cups.
struct League { id: &'static str, name: &'static str, family: &'static str, path: &'static str, more: &'static str, is: Regex }
static LEAGUES: LazyLock<Vec<League>> = LazyLock::new(|| [
    ("nfl", "NFL", "nfl", "football/nfl", "", r"^(nfl( football)?|(sunday|monday|thursday|saturday) night football|futbol americano nfl)$"),
    ("ncaaf", "College Football", "ncaa", "football/college-football", "&groups=80", r"^(ncaaf|college football|cfp .+|college football playoff.*|futbol americano universitario|cuartos de final cfp.*|semifinal(es)? cfp.*)$"),
    ("nba", "NBA", "nba", "basketball/nba", "", r"^(nba( basketball)?|baloncesto nba)$"),
    ("ncaam", "College Basketball", "ncaa", "basketball/mens-college-basketball", "&groups=50", r"^(ncaab|ncaam|(mens )?college basketball|ncaa (mens )?basketball.*|baloncesto universitario)$"),
    ("ncaaw", "Women's College Basketball", "ncaa", "basketball/womens-college-basketball", "&groups=50", r"^(ncaaw|womens college basketball|ncaa womens basketball.*)$"),
    ("nhl", "NHL", "nhl", "hockey/nhl", "", r"^nhl( hockey| on tnt)?$"),
    ("mlb", "MLB", "mlb", "baseball/mlb", "", r"^(mlb( baseball)?|sunday night baseball|beisbol (de grandes ligas|mlb))$"),
    ("wnba", "WNBA", "wnba", "basketball/wnba", "", r"^wnba( basketball)?$"),
    ("epl", "Premier League", "soccer", "soccer/eng.1", "", r"^(epl|(english )?premier league( soccer)?|futbol premier league)$"),
    ("ucl", "Champions League", "soccer", "soccer/uefa.champions", "", r"^(futbol )?uefa champions league( soccer)?$"),
    ("mls", "MLS", "soccer", "soccer/usa.1", "", r"^(futbol )?mls( soccer)?$"),
    ("ligamx", "Liga MX", "soccer", "soccer/mex.1", "", r"^((mexican )?liga mx( soccer)?|futbol (mexicano primera division|liga mx))$"),
    ("laliga", "LaLiga", "soccer", "soccer/esp.1", "", r"^((spanish )?la ?liga( soccer)?|futbol la ?liga)$"),
    ("seriea", "Serie A", "soccer", "soccer/ita.1", "", r"^((italian )?serie a( soccer)?|futbol serie a)$"),
    ("bundesliga", "Bundesliga", "soccer", "soccer/ger.1", "", r"^((german )?bundesliga( soccer)?|futbol (aleman primera division|bundesliga))$"),
    ("ligue1", "Ligue 1", "soccer", "soccer/fra.1", "", r"^((french )?ligue 1( soccer)?|futbol ligue 1)$"),
    ("uel", "Europa League", "soccer", "soccer/uefa.europa", "", r"^(futbol )?uefa europa league( soccer)?$"),
    ("efl", "EFL Championship", "soccer", "soccer/eng.2", "", r"^(efl|english football league) championship( soccer)?$"),
    ("nwsl", "NWSL", "soccer", "soccer/usa.nwsl", "", r"^nwsl( soccer)?$"),
].map(|(id, name, family, path, more, is)| League { id, name, family, path, more, is: Regex::new(is).unwrap() }).into());
fn league(id: &str) -> Option<&'static League> { LEAGUES.iter().find(|l| l.id == id) }

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Team { /// Empty for a team no league here knows. It can be shown, not followed.
    id: String, league: String, name: String, short: String, abbr: String, color: String, logo: Option<String>,
    /// What its half of a card can look like, the best first: a colour, and the logo that was drawn for it.
    #[serde(skip)] looks: Vec<(String, String)> }
#[derive(Default)]
struct Roster { teams: Vec<Arc<Team>>, by: HashMap<String, usize> }
/// "#11 Arizona Wildcats", "No. 11 Arizona Wildcats" and "Arizona Wildcats" are the same.
fn plain(s: &str) -> String {
    static RANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(#|no\.? ?)\d+\s+").unwrap());
    let s = fold(&RANK.replace(s, "")); let s = if s == "los angeles" { "la".into() } else if let Some(r) = s.strip_prefix("los angeles ") { format!("la {r}") } else if let Some(r) = s.strip_prefix("saint ") { format!("st {r}") } else { s };
    match s.as_str() { "connecticut" => "uconn".into(), "southern california" => "usc".into(), "brigham young" => "byu".into(), "southern methodist" => "smu".into(), "central florida" => "ucf".into(), "louisiana state" => "lsu".into(), "mississippi" => "ole miss".into(), "north carolina state" => "nc state".into(), _ => s }
}
impl Roster {
    fn new(l: &League, v: &Value) -> Roster {
        let s = |t: &Value, k: &str| t[k].as_str().unwrap_or("").to_string();
        let mut r = Roster::default(); let mut names: Vec<[String; 5]> = vec![];
        for t in v["sports"][0]["leagues"][0]["teams"].as_array().into_iter().flatten().map(|t| &t["team"]) {
            let (id, name) = (s(t, "id"), s(t, "displayName")); if id.is_empty() || name.is_empty() { continue; }
            let logos = t["logos"].as_array(); let of = |rel: &str| logos.and_then(|l| l.iter().find(|x| x["rel"].as_array().is_some_and(|r| r.iter().any(|r| r == rel)))).and_then(|x| x["href"].as_str()).map(String::from);
            let short = Some(s(t, "shortDisplayName")).filter(|x| !x.is_empty()).unwrap_or(name.clone());
            names.push([plain(&name), plain(&short), plain(&s(t, "location")), plain(&s(t, "name")), plain(&s(t, "abbreviation"))]);
            r.teams.push(Arc::new(Team { id: format!("{}:{id}", l.family), league: l.id.into(), name, short, abbr: s(t, "abbreviation"), color: s(t, "color"), logo: of("dark").or_else(|| of("default")), looks: looks(&s(t, "color"), &s(t, "alternateColor"), of("primary_logo_on_primary_color"), of("primary_logo_on_secondary_color"), of("dark").or_else(|| of("default"))) }));
        }
        // The full name counts most. A shorter one that two teams have stands for neither.
        for k in 0..5 {
            let mut many: HashMap<&str, usize> = HashMap::new(); for n in &names { *many.entry(&n[k]).or_default() += 1; }
            for (i, n) in names.iter().enumerate() { if !n[k].is_empty() && many[n[k].as_str()] == 1 { r.by.entry(n[k].clone()).or_insert(i); } }
        }
        r
    }
    fn find(&self, name: &str) -> Option<&Arc<Team>> { self.by.get(&plain(name)).map(|i| &self.teams[*i]) }
}
fn rgb(hex: &str) -> Option<[u8; 3]> { let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6)?; Some([(n >> 16) as u8, (n >> 8) as u8, n as u8]) }
fn bright(c: [u8; 3]) -> f32 { c[0] as f32 * 0.299 + c[1] as f32 * 0.587 + c[2] as f32 * 0.114 }
/// The ways to show a team. White and yellow halves would outshine everything around them, so a team in those gets its second colour, and slate if that is as bright.
fn looks(own: &str, second: &str, on_own: Option<String>, on_second: Option<String>, logo: Option<String>) -> Vec<(String, String)> {
    // Those drawn for a colour are 4096 pixels wide.
    let small = |u: String| u.strip_prefix("https://a.espncdn.com/guid/").map(|p| format!("https://a.espncdn.com/combiner/i?img=/guid/{p}&w=500&h=500")).unwrap_or(u);
    let mut out = vec![]; let Some(logo) = logo else { return out };
    for (c, drawn) in [(own, on_own), (second, on_second)] {
        let Some(c) = rgb(c).filter(|c| bright(*c) < 170.0) else { continue }; let c = settled(c);
        if let Some(u) = drawn { out.push((c.clone(), small(u))); } out.push((c, logo.clone()));
    }
    // Sky blue and gold are still theirs when they are darker, but only if nothing above is left.
    if let Some(c) = rgb(own).filter(|c| bright(*c) >= 170.0 && c.iter().max().unwrap() - c.iter().min().unwrap() > 40) { out.push((settled(c.map(|v| (v as f32 * 110.0 / bright(c)) as u8)), logo.clone())); }
    out.push((SLATE.into(), logo)); out
}
const SLATE: &str = "2c3242";
/// Screen colours as they come are loud next to each other, and black is a hole in the page.
fn settled(c: [u8; 3]) -> String { let [r, g, b] = { let dark = bright(c) < 24.0; [(c[0], 38.0), (c[1], 40.0), (c[2], 47.0)].map(|(v, to)| (v as f32 * 0.88 + if dark { to } else { to * 0.12 }).round() as u8) }; format!("{r:02x}{g:02x}{b:02x}") }
/// A team nobody knows gets a colour that goes by its name.
fn own_colour(name: &str) -> &'static str { const C: [&str; 8] = ["7a2e3a", "2d4f86", "2f6650", "6a4a24", "5a3a80", "1f6472", "7c3f22", "46547a"]; C[plain(name).bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize)) % C.len()] }
fn alike(a: &str, b: &str) -> bool { let (Some(a), Some(b)) = (rgb(a), rgb(b)) else { return false }; (0..3).map(|i| (a[i] as f32 - b[i] as f32).powi(2)).sum::<f32>().sqrt() < 46.0 }
#[derive(Clone, Debug)]
struct Side { id: String, score: String, rank: i64, won: bool }
#[derive(Clone, Debug)]
struct Event { away: Side, home: Side, start: i64, state: &'static str, detail: String }
fn events(l: &League, v: &Value) -> Vec<Event> {
    v["events"].as_array().into_iter().flatten().filter_map(|e| {
        let c = &e["competitions"][0]; let st = &c["status"]["type"];
        let state = match st["state"].as_str()? { "in" => "live", "post" => "over", _ => "next" };
        let side = |w: &str| { let t = c["competitors"].as_array()?.iter().find(|t| t["homeAway"] == w)?; Some(Side { id: format!("{}:{}", l.family, t["team"]["id"].as_str()?), score: t["score"].as_str().unwrap_or("").into(), rank: t["curatedRank"]["current"].as_i64().filter(|r| (1..=25).contains(r) && l.family == "ncaa").unwrap_or(0), won: t["winner"].as_bool().unwrap_or(false) }) };
        // "2026-12-29T00:30Z" has no seconds.
        let start = chrono::NaiveDateTime::parse_from_str(e["date"].as_str()?.trim_end_matches('Z').get(..16)?, "%Y-%m-%dT%H:%M").ok()?.and_utc().timestamp();
        Some(Event { away: side("away")?, home: side("home")?, start, state, detail: st["shortDetail"].as_str().unwrap_or("").into() })
    }).collect()
}

type Kept<T> = Mutex<HashMap<String, (i64, Arc<T>)>>;
#[derive(Default)]
pub struct Games { rosters: Kept<Roster>, boards: Kept<Vec<Event>>, list: tokio::sync::Mutex<Option<(i64, Arc<Vec<Game>>)>>, /** How well a logo can be seen on a colour */ seen: Mutex<HashMap<String, (i64, f32)>> }
fn base() -> String { std::env::var("MAKO_SCORES_URL").unwrap_or_else(|_| "https://site.api.espn.com/apis/site/v2/sports".into()) }
async fn ask(app: &App, path: &str) -> anyhow::Result<Value> { Ok(app.http.get(format!("{}/{path}", base())).timeout(Duration::from_secs(12)).send().await?.error_for_status()?.json().await?) }
/// Out of date is better than nothing, so what was there stays when nobody answers.
async fn kept<T: Default>(at: &Kept<T>, key: &str, get: impl Future<Output = anyhow::Result<(T, i64)>>) -> Arc<T> {
    let old = at.lock().unwrap().get(key).cloned();
    if let Some((until, v)) = &old && *until > now() { return v.clone(); }
    let (v, ttl) = match get.await { Ok((v, ttl)) => (Arc::new(v), ttl), Err(e) => { tracing::debug!("scores of {key}: {e:#}"); (old.map(|o| o.1).unwrap_or_default(), 180) } };
    at.lock().unwrap().insert(key.into(), (now() + ttl, v.clone())); v
}
async fn roster(app: &App, l: &League) -> Arc<Roster> {
    if !app.settings().scores { return Default::default(); }
    kept(&app.games.rosters, l.id, async { Ok((Roster::new(l, &ask(app, &format!("{}/teams?limit=1000", l.path)).await?), 3 * 86400)) }).await
}
async fn board(app: &App, l: &League, day: &str) -> Arc<Vec<Event>> {
    if !app.settings().scores { return Default::default(); }
    kept(&app.games.boards, &format!("{}/{day}", l.id), async {
        let e = events(l, &ask(app, &format!("{}/scoreboard?dates={day}&limit=400{}", l.path, l.more)).await?); let t = now();
        // Half a minute while something is being played, and until shortly before the next one otherwise.
        let next = e.iter().filter(|e| e.state == "next").map(|e| (e.start - t).max(30)).min().unwrap_or(1800);
        let ttl = if e.iter().any(|e| e.state == "live") { 25 } else { next.min(1800) }; Ok((e, ttl))
    }).await
}

#[derive(FromRow, Clone)]
struct Row { id: i64, start: i64, stop: i64, title: String, sub: String, fresh: Option<bool>, tag: i64, channel: String, num: i64, name: String, quality: String, logo: bool, grp: String, guide: i64 }
#[derive(Clone, Debug, PartialEq)]
struct Pairing { league: String, title: String, away: String, home: String, note: String, /** The guide says it is played right then */ sure: bool }
/// Two teams in what a guide says, in any of the ways guides have for it.
fn pairing(r: &Row) -> Option<Pairing> {
    static PAIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(.+?)\s+(?:at|vs?\.?|@)\s+(.+?)(?:\s+-\s+.*)?$").unwrap());
    static AROUND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(pre ?game|post ?game|preview|review|highlights|replay|upcoming|classics?|rewind|encore|recap|overtime live|postgame final)\b").unwrap());
    static SPORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(hockey|basketball|football|soccer|baseball|softball|cricket|lacrosse|volleyball|rugby|championship|league|cup|bowl|copa|futbol|baloncesto|beisbol|boxing)\b").unwrap());
    let of = |s: &str| { let mut note = vec![]; let mut two = None; for p in s.split(": ") { match PAIR.captures(p.trim()).filter(|_| two.is_none()) { Some(c) => two = Some((c[1].trim().to_string(), c[2].trim().to_string())), None => note.push(p.trim()) } } two.map(|t| (t.0, t.1, note.join(", "))) };
    let title = fold(&r.title); if AROUND.is_match(&title) || AROUND.is_match(&fold(&r.sub)) { return None; }
    let known = |t: &str| LEAGUES.iter().find(|l| l.is.is_match(t));
    if let Some((away, home, note)) = of(&r.sub) {
        // "CFP Quarterfinal at the Rose Bowl" is a title that says which game it is.
        let note = if note.is_empty() && title.starts_with("cfp ") { r.title.clone() } else { note };
        if let Some(l) = known(&title) { return Some(Pairing { league: l.id.into(), title: l.name.into(), away, home, note, sure: r.tag == 1 || r.fresh == Some(true) }); }
        if r.tag != 1 || !SPORT.is_match(&title) { return None; }
        return Some(Pairing { league: format!("x:{title}"), title: r.title.clone(), away, home, note, sure: true });
    }
    // A channel that is there for one game: "Golden State Warriors vs Phoenix Suns" on "NBA 3".
    if !r.sub.is_empty() { return None; }
    let (away, home, note) = of(&r.title)?; let l = known(&fold(&r.grp)).or_else(|| known(fold(&r.name).trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ')))?;
    Some(Pairing { league: l.id.into(), title: l.name.into(), away, home, note, sure: true })
}
#[derive(Clone, Serialize)]
struct Place { id: String, num: i64, name: String, quality: String, logo: bool, programme: i64, start: i64, stop: i64, title: String, /** What is different about this one, like another commentary */ note: String }
#[derive(Clone, Serialize)]
struct Player { #[serde(flatten)] team: Team, score: Option<String>, rank: i64, won: bool, mine: bool, /** The colour of its half of a card, and the logo that goes on it */ back: String, mark: Option<String> }
#[derive(Clone, Serialize)]
struct Game { id: String, league: String, #[serde(skip)] league_name: String, state: &'static str, start: i64, stop: i64, detail: String, note: String, away: Player, home: Player, on: Vec<Place>, #[serde(skip)] guides: HashSet<i64> }
const LONG: i64 = 7 * 86400;
/// Games in New York time have the day the scoreboard goes by.
fn day(t: i64) -> String { chrono::DateTime::from_timestamp(t - 5 * 3600, 0).unwrap_or_default().format("%Y%m%d").to_string() }

async fn gather(app: &App) -> anyhow::Result<Vec<Game>> {
    let t = now();
    // Three hours back, because a game can take longer than the guide thought.
    let rows: Vec<Row> = sqlx::query_as("SELECT p.id, p.start, p.stop, p.title, p.sub, p.fresh, p.tag, c.id AS channel, c.num, c.name, c.quality, c.logo != '' AS logo, c.grp, p.ch AS guide FROM programmes p JOIN channels c ON c.guide = p.ch
        WHERE c.stale = 0 AND p.stop > ?1 AND p.start < ?2 AND ((p.sub LIKE '% at %' OR p.sub LIKE '% vs%' OR p.sub LIKE '% v %' OR p.sub LIKE '% @ %') OR (p.sub = '' AND (p.title LIKE '% at %' OR p.title LIKE '% vs%' OR p.title LIKE '% v %' OR p.title LIKE '% @ %'))) ORDER BY p.start, c.ord")
        .bind(t - 3 * 3600).bind(t + LONG).fetch_all(&app.db).await?;
    let found: Vec<(Row, Pairing)> = rows.into_iter().filter_map(|r| { let p = pairing(&r)?; Some((r, p)) }).collect();
    let near: BTreeSet<&str> = found.iter().filter(|(r, _)| r.start < t + 14 * 3600).map(|(_, p)| p.league.as_str()).collect(); let all: BTreeSet<&str> = found.iter().map(|(_, p)| p.league.as_str()).collect();
    let days: BTreeSet<String> = [t - 4 * 3600, t + 14 * 3600].map(day).into();
    // Whoever looks first waits a little for the scores. If they are late, the next look has them.
    let rosters = futures::future::join_all(LEAGUES.iter().filter(|l| all.contains(l.id)).map(|l| async move { (l.id, roster(app, l).await) }));
    let boards = futures::future::join_all(LEAGUES.iter().filter(|l| near.contains(l.id)).flat_map(|l| days.iter().map(move |d| async move { (l.id, board(app, l, d).await) })));
    let (rosters, boards) = futures::join!(rosters, boards);
    let rosters: HashMap<&str, Arc<Roster>> = rosters.into_iter().collect(); let mut on: HashMap<&str, Vec<Event>> = HashMap::new(); for (l, b) in boards { on.entry(l).or_default().extend(b.iter().cloned()); }
    let mut out = merge(found, &rosters, &on, t); dress(app, &mut out).await; Ok(out)
}
/// Gives every team of these games a colour and a logo that can be seen on it, and two teams that meet different colours where they have any.
async fn dress(app: &App, games: &mut [Game]) {
    let teams: HashMap<String, Vec<(String, String)>> = games.iter().flat_map(|g| [&g.away, &g.home]).filter(|p| !p.team.looks.is_empty()).map(|p| (p.team.id.clone(), p.team.looks.clone())).collect();
    // Every logo is looked at once. Those that are late are there the next time, and until then the team has the one it always had.
    let look = |l: &(String, String)| { let (back, url) = l.clone(); async move {
        let (key, t) = (format!("{back} {url}"), now()); if let Some((until, v)) = app.games.seen.lock().unwrap().get(&key) && *until > t { return *v; }
        let v = match rgb(&back) { Some(c) => tokio::time::timeout(Duration::from_secs(6), crate::images::stands_out(app, &url, c)).await.ok().flatten(), None => None };
        app.games.seen.lock().unwrap().insert(key, (if v.is_some() { i64::MAX } else { t + 900 }, v.unwrap_or(0.0))); v.unwrap_or(0.0)
    } };
    let good = futures::stream::iter(teams).map(|(id, looks)| async move {
        // The first that is easy to see, and one in another colour for when both teams wear the same.
        let mut out: Vec<(String, String)> = vec![];
        for l in &looks { if out.len() < 2 && !out.iter().any(|o| o.0 == l.0) && look(l).await >= 9.0 { out.push(l.clone()); } if out.len() == 2 { break; } }
        (id, out)
    }).buffer_unordered(16);
    let mut done: HashMap<String, Vec<(String, String)>> = HashMap::new(); futures::pin_mut!(good); let end = tokio::time::Instant::now() + Duration::from_secs(8);
    while let Ok(Some((id, l))) = tokio::time::timeout_at(end, good.next()).await { done.insert(id, l); }
    for g in games { let of = |p: &Player| done.get(&p.team.id).cloned().unwrap_or_default(); let (a, h) = (of(&g.away), of(&g.home)); wear(g, &a, &h); }
}
fn wear(g: &mut Game, away: &[(String, String)], home: &[(String, String)]) {
    let first = |p: &Player, l: &[(String, String)]| l.first().cloned().map(|(c, u)| (c, Some(u))).unwrap_or_else(|| (rgb(&p.team.color).filter(|c| bright(*c) < 170.0).map(settled).unwrap_or_else(|| if p.team.logo.is_some() { SLATE.into() } else { own_colour(&p.team.name).into() }), p.team.logo.clone()));
    let (mut a, mut h) = (first(&g.away, away), first(&g.home, home));
    if alike(&a.0, &h.0) {
        // The guests change, as they would on the field. If they have nothing else, the hosts do.
        if let Some(l) = away.get(1).filter(|l| !alike(&l.0, &h.0)) { a = (l.0.clone(), Some(l.1.clone())); } else if let Some(l) = home.get(1).filter(|l| !alike(&l.0, &a.0)) { h = (l.0.clone(), Some(l.1.clone())); }
    }
    (g.away.back, g.away.mark) = a; (g.home.back, g.home.mark) = h;
}
static EVENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(bowl|cup|(quarter|semi)?finals?|round|championship|classic|playoffs?|tournament|day \d|test|series|game \d|match(day)? \d+)\b").unwrap());
/// "6:52 - 2nd" reads better the other way around.
fn turned(s: &str) -> String { match s.split_once(" - ") { Some((clock, part)) if clock.starts_with(|c: char| c.is_ascii_digit()) => format!("{part} {clock}"), _ => s.into() } }
/// One game out of all the channels that have it.
fn merge(found: Vec<(Row, Pairing)>, rosters: &HashMap<&str, Arc<Roster>>, boards: &HashMap<&str, Vec<Event>>, t: i64) -> Vec<Game> {
    let mut out: Vec<Game> = vec![]; let mut at: HashMap<(String, [String; 2]), Vec<usize>> = HashMap::new();
    for (r, p) in found {
        let team = |name: &str| rosters.get(p.league.as_str()).and_then(|x| x.find(name)).map(|t| (**t).clone()).unwrap_or_else(|| Team { id: String::new(), league: p.league.clone(), name: name.into(), short: name.into(), abbr: String::new(), color: String::new(), logo: None, looks: vec![] });
        let (away, home) = (team(&p.away), team(&p.home)); let key = |t: &Team| if t.id.is_empty() { plain(&t.name) } else { t.id.clone() };
        let mut two = [key(&away), key(&home)]; two.sort(); if two[0] == two[1] { continue; }
        let e = boards.get(p.league.as_str()).and_then(|b| b.iter().find(|e| (e.start - r.start).abs() < 100 * 60 && ((e.away.id == away.id && e.home.id == home.id) || (e.away.id == home.id && e.home.id == away.id))));
        if !p.sure && e.is_none() { continue; }
        let same = at.entry((p.league.clone(), two)).or_default();
        let place = |note: String| Place { id: r.channel.clone(), num: r.num, name: r.name.clone(), quality: r.quality.clone(), logo: r.logo, programme: r.id, start: r.start, stop: r.stop, title: r.title.clone(), note };
        if let Some(i) = same.iter().find(|i| (out[**i].start - r.start).abs() < 5 * 3600) {
            let g = &mut out[*i];
            // The same channel in another quality is not another place.
            if g.guides.insert(r.guide) { g.stop = g.stop.max(r.stop); g.on.push(place(p.note.clone())); } continue;
        }
        let (away, home) = match e { Some(e) if e.away.id == home.id => (home, away), _ => (away, home) };
        let (state, detail) = match e { Some(e) => (e.state, turned(&e.detail)), None => (if r.start > t { "next" } else if r.stop > t { "live" } else { "over" }, String::new()) };
        let side = |team: Team, s: Option<&Side>| Player { team, score: s.filter(|s| state != "next" && !s.score.is_empty()).map(|s| s.score.clone()), rank: s.map_or(0, |s| s.rank), won: s.is_some_and(|s| s.won), mine: false, back: String::new(), mark: None };
        same.push(out.len());
        out.push(Game { id: format!("{}:{}:{}:{}", p.league, plain(&away.name), plain(&home.name), r.start).replace(' ', "-"), league: p.league.clone(), league_name: p.title.clone(), state, start: e.map_or(r.start, |e| e.start), stop: r.stop, detail: if state == "next" { String::new() } else { detail }, note: p.note.clone(), away: side(away, e.map(|e| &e.away)), home: side(home, e.map(|e| &e.home)), on: vec![place(p.note)], guides: [r.guide].into() });
    }
    for g in &mut out {
        // "Pop-Tarts Bowl" is about the game, also when one channel leaves it out. Anything else only one says is about that channel.
        let note = g.on.iter().map(|p| &p.note).find(|n| EVENT.is_match(n)).or_else(|| g.on.iter().map(|p| &p.note).min_by_key(|n| n.len())).cloned().unwrap_or_default();
        for p in &mut g.on { if p.note == note { p.note.clear(); } } g.note = note;
        g.on.sort_by_key(|p| !p.note.is_empty());
    }
    // A game that is over stays for as long as a channel still shows it.
    out.retain(|g| g.state == "live" || g.stop > t);
    out.sort_by_key(|g| (match g.state { "live" => 0, "next" => 1, _ => 2 }, g.start)); out
}
async fn games(app: &App) -> R<Arc<Vec<Game>>> {
    let mut l = app.games.list.lock().await;
    if let Some((until, v)) = &*l && *until > now() { return Ok(v.clone()); }
    let v = Arc::new(gather(app).await?); *l = Some((now() + 15, v.clone())); Ok(v)
}
/// A new guide or another setting changes what is there.
pub async fn forget(app: &App) { *app.games.list.lock().await = None; }

#[derive(FromRow)]
struct Followed { team: String, league: String, name: String, short: String, abbr: String, color: String, logo: Option<String> }
async fn followed(app: &App, u: &User) -> R<Vec<Team>> {
    let f: Vec<Followed> = sqlx::query_as("SELECT team, league, name, short, abbr, color, logo FROM teams WHERE user_id = ? ORDER BY added").bind(u.id).fetch_all(&app.db).await?;
    Ok(f.into_iter().map(|f| Team { id: f.team, league: f.league, name: f.name, short: f.short, abbr: f.abbr, color: f.color, logo: f.logo, looks: vec![] }).collect())
}
#[derive(FromRow)]
struct Airing { id: i64, start: i64, stop: i64, title: String, sub: String, genre: String, season: Option<i64>, episode: Option<i64>, fresh: Option<bool>, movie: bool, tag: i64, date: String, icon: String, channel: String, num: i64, name: String, logo: bool, guide: i64 }
const KINDS: &[(&str, &str)] = &[("movies", "Movies"), ("series", "Shows"), ("sports", "More sports"), ("kids", "Kids"), ("factual", "Documentaries and lifestyle"), ("news", "News"), ("music", "Music")];
pub async fn on(State(app): S, u: User) -> R<Json<Value>> {
    u.live()?;
    let t = now(); let mine = followed(&app, &u).await?; let ids: HashSet<&str> = mine.iter().map(|t| t.id.as_str()).collect();
    let mut later: HashSet<String> = HashSet::new(); let mut busy: HashSet<i64> = HashSet::new(); let mut list = vec![]; let mut names: Vec<(String, String)> = vec![];
    for g in games(&app).await?.iter() {
        if g.start <= t { busy.extend(g.on.iter().map(|p| p.programme)); }
        let mut g = g.clone(); for p in [&mut g.away, &mut g.home] { p.mine = ids.contains(p.team.id.as_str()); }
        // Everybody sees the next day. Of your own teams, the next game is there too, however far away.
        let far = g.start > t + 20 * 3600; let own: Vec<String> = [&g.away, &g.home].iter().filter(|p| p.mine).map(|p| p.team.id.clone()).collect();
        if far && !own.iter().any(|o| !later.contains(o)) { continue; }
        later.extend(own); if !names.iter().any(|n| n.0 == g.league) { names.push((g.league.clone(), g.league_name.clone())); }
        list.push(json!({ "far": far, "game": g }));
    }
    let games: Vec<Value> = list.into_iter().map(|x| { let mut g = x["game"].clone(); g["far"] = x["far"].clone(); g }).collect();
    // In the order above, then whatever else is played.
    names.sort_by_key(|n| LEAGUES.iter().position(|l| l.id == n.0).unwrap_or(99));
    let rows: Vec<Airing> = sqlx::query_as("SELECT p.id, p.start, p.stop, p.title, p.sub, p.genre, p.season, p.episode, p.fresh, p.movie, p.tag, p.date, p.icon, c.id AS channel, c.num, c.name, c.logo != '' AS logo, f.user_id IS NOT NULL AS fav, p.ch AS guide
        FROM programmes p JOIN channels c ON c.guide = p.ch LEFT JOIN favorites f ON f.channel_id = c.id AND f.user_id = ?2 WHERE c.stale = 0 AND p.start <= ?1 AND p.stop > ?1 AND p.stop - p.start < 43200 ORDER BY fav DESC, p.start DESC, c.ord").bind(t).bind(u.id).fetch_all(&app.db).await?;
    let (mut seen, mut on): (HashSet<(String, i64)>, HashSet<i64>) = Default::default(); let mut by: HashMap<&str, Vec<Value>> = HashMap::new();
    for a in rows {
        let Some(kind) = KINDS.iter().map(|k| k.0).find(|k| *k == if a.movie { "movies" } else { a.genre.as_str() }) else { continue };
        if busy.contains(&a.id) || !on.insert(a.guide) || !seen.insert((a.title.to_lowercase(), a.start)) { continue; }
        let l = by.entry(kind).or_default(); if l.len() >= 60 { continue; }
        l.push(json!({ "programme": a.id, "start": a.start, "stop": a.stop, "title": a.title, "sub": a.sub, "season": a.season, "episode": a.episode, "fresh": a.fresh, "movie": a.movie, "tag": a.tag, "year": a.date.get(..4).filter(|_| a.movie).and_then(|y| y.parse::<i64>().ok()), "art": crate::images::guide_ref(a.id, &a.icon), "id": a.channel, "num": a.num, "name": a.name, "logo": a.logo }));
    }
    Ok(Json(json!({ "scores": app.settings().scores, "teams": mine, "leagues": names.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(), "games": games, "rows": KINDS.iter().filter_map(|(id, title)| Some(json!({ "id": id, "title": title, "items": by.remove(id)? }))).collect::<Vec<_>>() })))
}
/// The leagues somebody can follow teams of.
pub async fn leagues(State(app): S, u: User) -> R<Json<Value>> {
    u.live()?; let on = app.settings().scores;
    Ok(Json(json!({ "leagues": LEAGUES.iter().filter(|_| on).filter(|l| !matches!(l.id, "ncaam" | "ncaaw" | "uel")).map(|l| json!({ "id": l.id, "name": if l.id == "ncaaf" { "College" } else { l.name } })).collect::<Vec<_>>(), "teams": followed(&app, &u).await? })))
}
/// The teams of a league. Of the many colleges, those with a game in the guide come first.
pub async fn teams(State(app): S, u: User, Path(id): Path<String>) -> R<Json<Value>> {
    u.live()?; let l = league(&id).ok_or_else(E::not_found)?; let r = roster(&app, l).await;
    if r.teams.is_empty() { return Err(E::bad("The teams could not be loaded. Try again in a few minutes.")); }
    let mut out: Vec<(bool, &Arc<Team>)> = r.teams.iter().map(|t| (false, t)).collect();
    if l.family == "ncaa" { let on = games(&app).await?; let soon: HashSet<&str> = on.iter().flat_map(|g| [g.away.team.id.as_str(), g.home.team.id.as_str()]).collect(); for x in &mut out { x.0 = soon.contains(x.1.id.as_str()); } }
    out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    Ok(Json(json!(out.into_iter().map(|(soon, t)| { let mut v = json!(**t); v["soon"] = json!(soon); v }).collect::<Vec<_>>())))
}
#[derive(Deserialize)]
pub struct Follow { id: String, league: String, follow: bool }
pub async fn follow(State(app): S, u: User, Json(b): Json<Follow>) -> R<Json<Value>> {
    u.live()?;
    if !b.follow { sqlx::query("DELETE FROM teams WHERE user_id = ? AND team = ?").bind(u.id).bind(&b.id).execute(&app.db).await?; return Ok(Json(json!({}))); }
    let l = league(&b.league).ok_or_else(E::not_found)?; let r = roster(&app, l).await; let t = r.teams.iter().find(|t| t.id == b.id).ok_or_else(E::not_found)?;
    sqlx::query("INSERT OR IGNORE INTO teams (user_id, team, league, name, short, abbr, color, logo, added) VALUES (?,?,?,?,?,?,?,?,?)").bind(u.id).bind(&t.id).bind(&t.league).bind(&t.name).bind(&t.short).bind(&t.abbr).bind(&t.color).bind(&t.logo).bind(now()).execute(&app.db).await?;
    Ok(Json(json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(title: &str, sub: &str, tag: i64, name: &str, grp: &str, start: i64) -> Row { Row { id: start + name.len() as i64, start, stop: start + 9000, title: title.into(), sub: sub.into(), fresh: Some(tag == 1), tag, channel: name.into(), num: 1, name: name.into(), quality: String::new(), logo: false, grp: grp.into(), guide: name.bytes().map(i64::from).sum() } }
    fn two(r: &Row) -> Option<(String, String, String, String)> { pairing(r).map(|p| (p.league, p.away, p.home, p.note)) }
    #[test] fn finds_the_teams() {
        let f = |t: &str, s: &str, tag| two(&row(t, s, tag, "ESPN", "USA Sports", 0)); let is = |l: &str, a: &str, h: &str, n: &str| Some((l.to_string(), a.to_string(), h.to_string(), n.to_string()));
        assert_eq!(f("NBA Basketball", "Golden State Warriors at Phoenix Suns", 1), is("nba", "Golden State Warriors", "Phoenix Suns", ""));
        assert_eq!(f("College Football", "Pop-Tarts Bowl: Oklahoma State vs. Clemson", 1), is("ncaaf", "Oklahoma State", "Clemson", "Pop-Tarts Bowl"));
        assert_eq!(f("Women's College Basketball", "UConn at Tennessee", 1), is("ncaaw", "UConn", "Tennessee", ""));
        assert_eq!(f("Test Cricket", "Australia vs. New Zealand", 1), is("x:test cricket", "Australia", "New Zealand", ""));
        assert_eq!(f("Cricket Preview", "Australia vs New Zealand: 3rd Test, Day 4", 1), None); assert_eq!(f("Bruins Postgame Final", "Boston at Buffalo", 1), None);
        assert_eq!(f("Dateline", "Death at Sea", 0), None); assert_eq!(f("Live PD", "Officers at Work", 1), None);
        assert_eq!(two(&row("Incarnate Word Cardinals vs #11 Arizona Wildcats", "", 0, "NCAAB 5", "NCAAB", 0)), is("ncaam", "Incarnate Word Cardinals", "#11 Arizona Wildcats", ""));
        assert_eq!(two(&row("Postgame: Kings vs Canucks", "", 0, "NHL 7", "NHL", 0)), None); assert_eq!(two(&row("Kramer vs. Kramer", "", 0, "TCM", "USA Movies", 0)), None);
    }
    fn league_of(id: &str) -> (Arc<Roster>, &'static League) {
        let l = league(id).unwrap(); let team = |id: &str, loc: &str, name: &str| json!({ "team": { "id": id, "location": loc, "name": name, "displayName": format!("{loc} {name}"), "shortDisplayName": name, "abbreviation": "X", "color": "112233", "logos": [{ "href": "https://a/l.png", "rel": ["full", "default"] }, { "href": "https://a/d.png", "rel": ["full", "dark"] }] } });
        (Arc::new(Roster::new(l, &json!({ "sports": [{ "leagues": [{ "teams": [team("9", "Golden State", "Warriors"), team("21", "Phoenix", "Suns"), team("12", "LA", "Clippers"), team("13", "Los Angeles", "Lakers")] }] }] }))), l)
    }
    #[test] fn knows_teams_by_any_name() {
        let (r, _) = league_of("nba"); let id = |n: &str| r.find(n).map(|t| t.id.clone());
        assert_eq!((id("Los Angeles Clippers"), id("Lakers"), id("#3 Phoenix Suns"), id("Golden State")), (Some("nba:12".into()), Some("nba:13".into()), Some("nba:21".into()), Some("nba:9".into())));
        assert_eq!(id("Los Angeles"), None); assert_eq!(r.teams[0].logo.as_deref(), Some("https://a/d.png"));
    }
    #[test] fn dresses_the_teams() {
        let l = looks("ffc72c", "041e42", Some("https://a.espncdn.com/guid/1/on_gold.png".into()), Some("https://a.espncdn.com/guid/1/on_navy.png".into()), Some("dark".into()));
        assert_eq!(l.iter().map(|l| (l.0.as_str(), l.1.as_str())).collect::<Vec<_>>(), [("081f40", "https://a.espncdn.com/combiner/i?img=/guid/1/on_navy.png&w=500&h=500"), ("081f40", "dark"), ("81661b", "dark"), (SLATE, "dark")], "gold is too bright, navy is not");
        assert_eq!(settled([0, 0, 0]), "26282f"); assert!(looks("aa0000", "", None, None, None).is_empty());
        let (r, _) = league_of("nba"); let rows = [row("NBA Basketball", "Golden State Warriors at Phoenix Suns", 1, "ESPN", "", 0)];
        let mut g = merge(rows.into_iter().map(|r| { let p = pairing(&r).unwrap(); (r, p) }).collect(), &[("nba", r)].into(), &Default::default(), 100).remove(0); let is = |c: &str| (c.to_string(), format!("on {c}"));
        wear(&mut g, &[is("aa1020"), is("101010")], &[is("a81424"), is("f0f0f0")]); assert_eq!((g.away.back.as_str(), g.away.mark.as_deref(), g.home.back.as_str()), ("101010", Some("on 101010"), "a81424"), "the guests change");
        wear(&mut g, &[is("aa1020")], &[is("a81424"), is("103060")]); assert_eq!((g.away.back.as_str(), g.home.back.as_str()), ("aa1020", "103060"));
        wear(&mut g, &[], &[]); assert_eq!((g.away.back.as_str(), g.away.mark.as_deref()), ("142333", Some("https://a/d.png")));
    }
    #[test] fn one_game_on_many_channels() {
        let (r, l) = league_of("nba"); let t = 1_798_510_000; let s = 1_798_509_600;
        let b = events(l, &json!({ "events": [{ "date": "2026-12-29T02:00Z", "competitions": [{ "status": { "type": { "state": "in", "shortDetail": "5:12 - 3rd" } }, "competitors": [{ "homeAway": "home", "score": "88", "team": { "id": "21" } }, { "homeAway": "away", "score": "91", "team": { "id": "9" } }] }] }] }));
        let rows = [row("NBA Basketball", "Golden State Warriors at Phoenix Suns", 1, "NBC Sports", "", s), row("NBA Basketball", "Coaches' Corner: Golden State Warriors at Phoenix Suns", 1, "ESPN2", "", s), row("Phoenix Suns vs Golden State Warriors", "", 0, "NBA 3", "NBA", s), row("NBA Basketball", "Golden State Warriors at Phoenix Suns", 0, "NBA TV", "", s + 6 * 3600)];
        let found: Vec<_> = rows.into_iter().map(|r| { let p = pairing(&r).unwrap(); (r, p) }).collect();
        let g = merge(found.clone(), &[("nba", r.clone())].into(), &[("nba", b)].into(), t);
        assert_eq!(g.len(), 1, "the repeat at night is not a game"); let g = &g[0];
        assert_eq!((g.state, g.detail.as_str(), g.away.team.short.as_str(), g.away.score.as_deref(), g.home.score.as_deref()), ("live", "3rd 5:12", "Warriors", Some("91"), Some("88")));
        assert_eq!(g.on.iter().map(|p| (p.name.as_str(), p.note.as_str())).collect::<Vec<_>>(), [("NBC Sports", ""), ("NBA 3", ""), ("ESPN2", "Coaches' Corner")]);
        // Without a scoreboard the guide alone will do.
        let g = merge(found, &Default::default(), &Default::default(), t); assert_eq!((g.len(), g[0].state, g[0].away.score.clone(), g[0].away.team.id.as_str()), (1, "live", None, ""));
    }
}
