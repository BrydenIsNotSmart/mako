//! How well the antenna gets a channel. An HDHomeRun tells anybody at home, also when the channel came here through a playlist
//! that passes on the tuner's own addresses, as Dispatcharr does.
use std::{collections::{BTreeMap, HashMap, VecDeque}, sync::{Arc, LazyLock, Mutex, Weak}, time::{Duration, Instant}};

use axum::{Json, extract::State};
use futures::future::join_all;
use regex::Regex;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S, now}, auth::Admin, tuner::Tuner};

static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^http://([A-Za-z0-9._-]+)(:\d+)?/(auto|tuner\d+)/v(\d+(?:\.\d+)?)(?:\?.*)?$").unwrap());
/// Where an antenna channel comes from.
#[derive(Clone, PartialEq, Debug)]
pub struct Aerial { host: String, tuner: Option<String>, pub number: String }
/// Reads it from the channel's address, which for these is always built the same way.
pub fn aerial(url: &str) -> Option<Aerial> { let c = ADDRESS.captures(url)?; Some(Aerial { host: c[1].into(), tuner: (&c[3] != "auto").then(|| c[3].into()), number: c[4].into() }) }

/// One look at a tuner, in percent. `clean` is below 100 when part of the picture was lost.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading { strength: i64, quality: i64, clean: i64 }
fn read(all: &Value, a: &Aerial) -> Option<Reading> {
    let t = all.as_array()?.iter().find(|t| t["VctNumber"] == *a.number && a.tuner.as_ref().is_none_or(|n| t["Resource"] == **n))?;
    Some(Reading { strength: t["SignalStrengthPercent"].as_i64()?, quality: t["SignalQualityPercent"].as_i64()?, clean: t["SymbolQualityPercent"].as_i64().unwrap_or(100) })
}
/// Bars and a word, by the limits HDHomeRun's own apps use for their colors.
fn judge(quality: i64, breaking: bool) -> (i64, &'static str) { if breaking { (1, "Breaking up") } else { match quality { 85.. => (4, "Excellent"), 70.. => (3, "Good"), 50.. => (2, "Fair"), _ => (1, "Weak") } } }

/// The last minute of a channel.
#[derive(Default)]
pub struct Meter { last: VecDeque<(Instant, Reading)> }
/// Seconds between two looks.
const EVERY: u64 = 3;
impl Meter {
    fn add(&mut self, r: Reading) { self.last.push_back((Instant::now(), r)); while self.last.len() > 20 { self.last.pop_front(); } }
    /// A signal goes up and down all the time, so this is what it was over the last quarter of a minute.
    pub fn json(&self) -> Option<Value> {
        let (at, r) = self.last.back()?; if at.elapsed() > Duration::from_secs(20) { return None; }
        let few: Vec<i64> = self.last.iter().rev().take(5).map(|x| x.1.quality).collect(); let quality = few.iter().sum::<i64>() / few.len() as i64;
        let lost = self.last.iter().filter(|x| x.1.clean < 100).count(); let (bars, word) = judge(quality, lost > 2);
        Some(json!({ "strength": r.strength, "quality": quality, "clean": r.clean, "bars": bars, "word": word }))
    }
}

/// What was measured lately, by tuner and channel, and whether somebody has it measure everything.
#[derive(Default)]
pub struct Signals { seen: Mutex<HashMap<(String, String), (i64, Reading)>>, run: Mutex<Option<(usize, usize)>> }

async fn get(app: &App, host: &str, what: &str) -> Option<Value> {
    // Its pages are on the usual port, and only the channels on 5004. A test has another one.
    let port = std::env::var("MAKO_HDHOMERUN_PORT").unwrap_or_else(|_| "80".into());
    let r = app.http.get(format!("http://{host}:{port}/{what}")).timeout(Duration::from_secs(4)).send().await.ok()?;
    if !r.status().is_success() { return None; } r.json().await.ok()
}
/// Follows the signal for as long as a channel is tuned.
pub async fn follow(app: Arc<App>, a: Aerial, tuner: Weak<Tuner>) {
    let mut deaf = 0;
    loop {
        // The first seconds, while it finds the channel, say nothing.
        tokio::time::sleep(Duration::from_secs(EVERY)).await;
        if tuner.upgrade().is_none_or(|t| t.dead().is_some()) { return; }
        // Other programs that look like an HDHomeRun know nothing about signals.
        let Some(all) = get(&app, &a.host, "status.json").await.filter(Value::is_array) else { deaf += 1; if deaf > 5 { return; } continue };
        deaf = 0;
        if let Some(r) = read(&all, &a) {
            app.signals.seen.lock().unwrap().insert((a.host.clone(), a.number.clone()), (now(), r));
            if let Some(t) = tuner.upgrade() { t.meter.lock().unwrap().add(r); }
        }
    }
}
/// Why a tuner does not send a channel, in words that help. Nothing when it is not about the antenna.
pub async fn excuse(app: &App, url: &str) -> Option<String> {
    aerial(url)?;
    let r = app.http.get(url).timeout(Duration::from_secs(12)).send().await.ok()?;
    reason(r.headers().get("x-hdhomerun-error")?.to_str().ok()?).map(Into::into)
}
fn reason(said: &str) -> Option<&'static str> {
    match said.split_whitespace().next()? { "807" => Some("The antenna does not get this channel right now. The signal is too weak."), "805" => Some("Every tuner of the HDHomeRun is in use right now."), "801" => Some("The HDHomeRun does not know this channel anymore. Scan for channels in its app."), _ => None }
}

/// Every antenna channel with its signal, for the owner.
pub async fn list(State(app): S, _: Admin) -> R<Json<Value>> {
    let boxes = channels(&app).await?;
    let all = join_all(boxes.iter().map(async |(host, list)| {
        let (about, lineup, status) = tokio::join!(get(&app, host, "discover.json"), get(&app, host, "lineup.json"), get(&app, host, "status.json"));
        let status = status.filter(Value::is_array)?; let lineup = lineup.unwrap_or_default(); let tuners = status.as_array()?;
        let seen = app.signals.seen.lock().unwrap();
        let rows: Vec<Value> = list.iter().map(|(a, id, num, name)| {
            let live = read(&status, a);
            // What the tuner itself remembers is from its last scan.
            let old = || { let c = lineup.as_array()?.iter().find(|c| c["GuideNumber"] == *a.number)?; Some((None, Reading { strength: c["SignalStrength"].as_i64()?, quality: c["SignalQuality"].as_i64()?, clean: 100 })) };
            let r = live.map(|r| (Some(now()), r)).or_else(|| seen.get(&(host.clone(), a.number.clone())).map(|x| (Some(x.0), x.1))).or_else(old);
            let (bars, word) = r.map_or((0, "Not known"), |(_, r)| judge(r.quality, r.clean < 100));
            json!({ "id": id, "num": num, "name": name, "antenna": a.number, "strength": r.map(|r| r.1.strength), "quality": r.map(|r| r.1.quality), "bars": bars, "word": word, "at": r.and_then(|r| r.0), "live": live.is_some() })
        }).collect();
        Some(json!({ "host": host, "name": about.as_ref().and_then(|a| a["FriendlyName"].as_str()).unwrap_or("HDHomeRun"), "tuners": tuners.len(), "used": tuners.iter().filter(|t| t["VctNumber"].is_string() || t["Frequency"].is_i64()).count(), "channels": rows }))
    })).await;
    let run = *app.signals.run.lock().unwrap();
    Ok(Json(json!({ "boxes": all.into_iter().flatten().collect::<Vec<_>>(), "measuring": run.map(|(done, all)| json!({ "done": done, "all": all })) })))
}
type Row = (Aerial, String, i64, String);
async fn channels(app: &App) -> anyhow::Result<BTreeMap<String, Vec<Row>>> {
    let all: Vec<(String, i64, String, String)> = sqlx::query_as("SELECT id, num, name, url FROM channels WHERE stale = 0 AND url LIKE 'http://%/v%' ORDER BY num").fetch_all(&app.db).await?;
    let mut m: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for (id, num, name, url) in all { if let Some(a) = aerial(&url) { m.entry(a.host.clone()).or_default().push((a, id, num, name)); } }
    Ok(m)
}
/// Tunes to every station for a few seconds, one after the other. Channels like 6.1 and 6.2 come from one station and share its signal.
pub async fn measure(State(app): S, _: Admin) -> R<Json<Value>> {
    let boxes = channels(&app).await?; if boxes.is_empty() { return Err(E::bad("There are no antenna channels.")); }
    { let mut run = app.signals.run.lock().unwrap(); if run.is_some() { return Ok(Json(json!({}))); } *run = Some((0, 0)); }
    tokio::spawn(async move { let _over = Over(app.clone()); sweep(&app, boxes).await; });
    Ok(Json(json!({})))
}
struct Over(Arc<App>);
impl Drop for Over { fn drop(&mut self) { *self.0.signals.run.lock().unwrap() = None; } }
fn stations(list: Vec<Row>) -> BTreeMap<String, Vec<Row>> { let mut m: BTreeMap<String, Vec<Row>> = BTreeMap::new(); for r in list { m.entry(r.0.number.split('.').next().unwrap_or_default().into()).or_default().push(r); } m }
async fn sweep(app: &App, boxes: BTreeMap<String, Vec<Row>>) {
    let all: Vec<Vec<Row>> = boxes.into_values().flat_map(|l| stations(l).into_values()).collect(); let n = all.len();
    for (i, station) in all.into_iter().enumerate() {
        *app.signals.run.lock().unwrap() = Some((i, n));
        let a = &station[0].0; let Some(status) = get(app, &a.host, "status.json").await else { continue };
        let mut r = station.iter().find_map(|s| read(&status, &s.0));
        if r.is_none() {
            // The last free tuner is left alone: somebody may want to watch or a recording may start.
            if status.as_array().is_none_or(|t| t.iter().filter(|t| t["VctNumber"].is_null() && t["Frequency"].is_null()).count() < 2) { continue; }
            let url = format!("http://{}:5004/{}/v{}", a.host, a.tuner.as_deref().unwrap_or("auto"), a.number);
            // Reading along keeps the tuner on the channel; it is let go as soon as this ends.
            let tune = async { if let Ok(mut s) = app.http.get(url).send().await && s.status().is_success() { while let Ok(Some(_)) = s.chunk().await {} } std::future::pending::<()>().await };
            let look = async { let mut got: Option<Reading> = None; for _ in 0..6 { tokio::time::sleep(Duration::from_secs(1)).await; if let Some(x) = get(app, &a.host, "status.json").await.and_then(|s| read(&s, a)) { let steady = got.is_some_and(|g| (g.quality - x.quality).abs() <= 3 && x.quality > 0); got = Some(x); if steady { break; } } } got };
            r = tokio::select! { r = look => r, _ = tune => None };
        }
        // A station that is not there at all is as weak as it gets.
        let r = r.unwrap_or(Reading { strength: 0, quality: 0, clean: 100 }); let mut seen = app.signals.seen.lock().unwrap();
        for s in &station { seen.insert((s.0.host.clone(), s.0.number.clone()), (now(), r)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn addresses() {
        assert_eq!(aerial("http://10.0.0.9:5004/auto/v6.2"), Some(Aerial { host: "10.0.0.9".into(), tuner: None, number: "6.2".into() }));
        assert_eq!(aerial("http://hdhr.local:5004/tuner1/v10.1?transcode=none").map(|a| (a.tuner, a.number)), Some((Some("tuner1".into()), "10.1".into())));
        for u in ["http://x/live/a/b/12.ts", "https://x/auto/v6.2", "http://x/proxy/auto/v6.2", "http://a@b/auto/v6.1", "http://x/auto/v6.2/y"] { assert_eq!(aerial(u), None, "{u}"); }
    }
    #[test] fn reads_a_tuner() {
        let s = json!([{ "Resource": "tuner0" }, { "Resource": "tuner1", "VctNumber": "6.2", "SignalStrengthPercent": 91, "SignalQualityPercent": 99, "SymbolQualityPercent": 100 }]);
        assert_eq!(read(&s, &aerial("http://x:5004/auto/v6.2").unwrap()), Some(Reading { strength: 91, quality: 99, clean: 100 }));
        for u in ["http://x:5004/auto/v6.1", "http://x:5004/tuner0/v6.2"] { assert_eq!(read(&s, &aerial(u).unwrap()), None); }
        assert_eq!(reason("807 No Video Data"), Some("The antenna does not get this channel right now. The signal is too weak.")); assert_eq!(reason("999 New"), None);
    }
    #[test] fn a_dip_is_not_a_bad_signal() {
        let mut m = Meter::default(); assert!(m.json().is_none()); let mut add = |q, c| { m.add(Reading { strength: 80, quality: q, clean: c }); let v = m.json().unwrap(); (v["bars"].as_i64().unwrap(), v["word"].as_str().unwrap().to_string()) };
        for _ in 0..5 { assert_eq!(add(90, 100), (4, "Excellent".into())); }
        assert_eq!(add(20, 40), (3, "Good".into())); add(20, 40); assert_eq!(add(20, 40), (1, "Breaking up".into()));
        for _ in 0..18 { add(75, 100); } assert_eq!(add(75, 100), (3, "Good".into()));
    }
}
