//! Mako's long-poll transport for the same groups Jellyfin controls over WebSockets.
use super::*;
use crate::{
    jellyfin::ids::ticks_to_secs,
    together::{Start, Tell},
};
use tokio::sync::watch;

pub(super) struct Updates {
    news: watch::Sender<u64>,
    pub moved: u64,
    count: u64,
    note: Value,
}
impl Default for Updates {
    fn default() -> Self {
        Self { news: watch::channel(1).0, moved: 1, count: 0, note: Value::Null }
    }
}
impl Updates {
    pub fn next(&mut self) -> u64 {
        self.count += 1;
        self.count
    }
    pub fn notify(&self) {
        self.news.send_modify(|n| *n += 1);
    }
    pub fn note(&mut self, by: u64, who: &str, what: &str, to: f64) {
        self.note = json!({"n":self.next(), "by":by, "who":who, "what":what, "to":to});
        self.notify();
    }
}

// Keep browser tabs distinct, including two tabs signed into the same account.
fn key(code: &str, session: i64, me: &str) -> String {
    format!("mako:{code}:{session}:{me}")
}

fn encode(kind: &str, id: &Value) -> R<String> {
    let bad = || E::bad("Choose a movie, episode, recording or live channel.");
    let numeric = || id.as_i64().filter(|n| *n > 0).ok_or_else(bad);
    Ok(match kind {
        "movie" => Id::Movie(numeric()?),
        "episode" => Id::Episode(numeric()?),
        "recording" => Id::Recording(numeric()?),
        "channel" => Id::Channel(
            id.as_str()
                .filter(|s| s.len() == 12 && s.bytes().all(|c| c.is_ascii_hexdigit()))
                .ok_or_else(bad)?
                .to_owned(),
        ),
        _ => return Err(bad()),
    }
    .encode())
}

pub(super) fn item(id: &str) -> Option<(&'static str, Value)> {
    Some(match Id::decode(id)? {
        Id::Movie(n) => ("movie", json!(n)),
        Id::Episode(n) => ("episode", json!(n)),
        Id::Channel(ch) => ("channel", json!(ch)),
        Id::Recording(n) => ("recording", json!(n)),
        _ => return None,
    })
}

impl Group {
    fn current(&self) -> R<(&'static str, Value)> {
        self.queue
            .get(self.current)
            .and_then(|e| item(&e.item_id))
            .ok_or_else(|| E(StatusCode::GONE, "Group playback has stopped.".into()))
    }

    pub(super) fn native_position(&self) -> f64 {
        match &self.live {
            Some(clock) => clock.origin().map_or(0.0, |start| start + ticks_to_secs(self.position())),
            None => ticks_to_secs(self.position()),
        }
    }

    fn relative(&self, seconds: f64) -> i64 {
        self.clamp_position(secs_to_ticks(seconds - self.live.as_ref().and_then(|c| c.origin()).unwrap_or_default()))
    }

    fn bind_channel(&mut self, app: &App, user: &User, position: f64) {
        if let Some(clock) = &self.live
            && clock.origin().is_none()
            && let Ok(("channel", id)) = self.current()
            && let Some(tuner) = app.plays.live_source(user.session, id.as_str().unwrap_or_default())
        {
            clock.bind(&tuner);
            self.position = self.relative(position);
            self.since = Instant::now();
            self.updates.notify();
        }
    }

    fn add_native(&mut self, key: String, user: User) {
        let number = self.updates.next();
        if !self.members.is_empty() {
            self.updates.note(number, &user.name, "join", 0.0);
            self.update("UserJoined", json!(user.name));
        }
        self.revision += 1;
        // A viewer catching up does not pause everyone already playing.
        self.members.insert(
            key,
            Member { user, number, heard: Instant::now(), tx: None, ready: false, ignore: false, ping: 0 },
        );
    }

    fn view(&self, key: &str) -> R<Value> {
        let member = self.members.get(key).ok_or_else(E::not_found)?;
        let (kind, id) = self.current()?;
        let mut members = self.members.values().collect::<Vec<_>>();
        members.sort_by_key(|m| m.number);
        let waiting: Vec<_> = members
            .iter()
            .filter(|m| self.state == StateType::Waiting && !m.ready && !m.ignore)
            .map(|m| m.number)
            .collect();
        let people: Vec<_> =
            members.iter().map(|m| json!({"n":m.number,"name":m.user.name,"device":m.user.device})).collect();
        let delay = self.since.saturating_duration_since(Instant::now()).as_millis() as u64;
        Ok(json!({"code":self.id,"rev":*self.updates.news.borrow(),"kind":kind,"id":id,
            "playing":self.resume,"moving":self.state==StateType::Playing,"delay":delay,
            "position":self.native_position(),"moved":self.updates.moved,"you":member.number,
            "people":people,"waiting":waiting,"note":self.updates.note}))
    }
}

impl Hub {
    fn prune_native(&mut self, remove: impl Fn(&Member) -> bool) {
        let keys: Vec<_> = self
            .groups
            .values()
            .flat_map(|g| &g.members)
            .filter(|(_, m)| m.tx.is_none() && remove(m))
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            self.leave(&key);
        }
    }
    pub(in crate::jellyfin) fn expire_native(&mut self) {
        self.prune_native(|m| m.heard.elapsed() > Duration::from_secs(35));
    }
    pub(in crate::jellyfin) fn revoke_native(&mut self, session: Option<i64>, user: Option<i64>) {
        self.prune_native(|m| session == Some(m.user.session) || user == Some(m.user.id));
    }
}

/// A group may be closer to live than the normal startup cushion allows.
/// Only relax that cushion for a member opening the group's current channel.
pub(crate) fn live_edge(app: &App, session: i64, channel: &str) -> Option<f64> {
    let hub = app.jellyfin.hub.lock().unwrap();
    let clock = hub.groups.values().find_map(|g| {
        let clock = g.live.as_ref()?;
        (g.members.values().any(|m| m.tx.is_none() && m.user.session == session)
            && g.current().is_ok_and(|(_, id)| id == channel))
        .then(|| clock.clone())
    })?;
    drop(hub);
    Some(clock.origin()? + clock.bounds()?.1)
}

pub(crate) async fn start(app: &App, user: User, b: Start) -> R<String> {
    let id = encode(&b.kind, &b.id)?;
    validate(app, std::slice::from_ref(&user), std::slice::from_ref(&id)).await?;
    let mut g = Group::new(user.name.clone());
    g.queue.push(Entry::new(id));
    g.select_clock();
    g.bind_channel(app, &user, b.position);
    if g.live.is_none() {
        g.position = secs_to_ticks(b.position);
    }
    g.resume = b.playing;
    g.state = if b.playing { StateType::Playing } else { StateType::Paused };
    let code = g.id.clone();
    // The first listen supplies the tab identifier and claims this seat.
    g.add_native(key(&code, user.session, ""), user);
    let mut hub = app.jellyfin.hub.lock().unwrap();
    if hub.groups.len() >= 50 {
        return Err(E::bad("Too many groups are watching right now."));
    }
    hub.groups.insert(code.clone(), g);
    Ok(code)
}

pub(crate) async fn list(app: &App, user: &User) -> R<Vec<Value>> {
    let groups: Vec<_> = app
        .jellyfin
        .hub
        .lock()
        .unwrap()
        .groups
        .values()
        .filter_map(|g| {
            if g.members.values().any(|m| m.user.session == user.session) {
                return None;
            }
            let (kind, id) = g.current().ok()?;
            let who: std::collections::BTreeSet<_> = g.members.values().map(|m| &m.user.name).collect();
            Some((
                json!({"code":g.id,"kind":kind,"id":id,"who":who}),
                g.queue.iter().map(|e| e.item_id.clone()).collect::<Vec<_>>(),
            ))
        })
        .collect();
    let mut out = vec![];
    for (view, ids) in groups {
        if ids.iter().any(|i| item(i).is_none()) {
            continue;
        }
        match validate(app, std::slice::from_ref(user), &ids).await {
            Ok(()) => out.push(view),
            Err(E(StatusCode::NOT_FOUND | StatusCode::FORBIDDEN, _)) => {}
            Err(e) => return Err(e),
        }
    }
    out.sort_by(|a, b| a["code"].as_str().cmp(&b["code"].as_str()));
    Ok(out)
}

pub(crate) async fn listen(app: &App, user: User, code: &str, me: &str, rev: Option<u64>) -> R<Value> {
    if me.is_empty() || me.len() > 40 {
        return Err(E::bad("Invalid player identifier."));
    }
    let k = key(code, user.session, me);
    let (revision, ids) = {
        let hub = app.jellyfin.hub.lock().unwrap();
        let g = hub.groups.get(code).ok_or_else(E::not_found)?;
        g.current()?;
        (g.revision, g.queue.iter().map(|e| e.item_id.clone()).collect::<Vec<_>>())
    };
    if ids.iter().any(|i| item(i).is_none()) {
        return Err(E::bad("This queue contains music."));
    }
    validate(app, std::slice::from_ref(&user), &ids).await?;
    let mut news = {
        let mut hub = app.jellyfin.hub.lock().unwrap();
        let g = hub.groups.get_mut(code).ok_or_else(E::not_found)?;
        if revision != g.revision {
            return Err(E(StatusCode::SERVICE_UNAVAILABLE, "The group changed. Try again.".into()));
        }
        if !g.members.contains_key(&k) {
            if let Some(host) = g.members.remove(&key(code, user.session, "")) {
                g.members.insert(k.clone(), host);
            } else {
                if g.members.len() >= 30 {
                    return Err(E::bad("This group is full."));
                }
                g.add_native(k.clone(), user);
            }
        }
        g.members.get_mut(&k).unwrap().heard = Instant::now();
        let news = g.updates.news.subscribe();
        if rev != Some(*news.borrow()) {
            return g.view(&k);
        }
        news
    };
    // Never hold the group lock over a long poll.
    let _ = tokio::time::timeout(Duration::from_secs(25), news.changed()).await;
    let hub = app.jellyfin.hub.lock().unwrap();
    hub.groups.get(code).ok_or_else(E::not_found)?.view(&k)
}

pub(crate) async fn tell(app: &App, user: &User, code: &str, b: Tell) -> R<Value> {
    let k = key(code, user.session, &b.me);
    let change = if b.order == "open" {
        let id = encode(b.kind.as_deref().unwrap_or_default(), &b.id)?;
        let (revision, users) = {
            let hub = app.jellyfin.hub.lock().unwrap();
            let g = hub.groups.get(code).filter(|g| g.members.contains_key(&k)).ok_or_else(E::not_found)?;
            (g.revision, g.members.values().map(|m| m.user.clone()).collect::<Vec<_>>())
        };
        validate(app, &users, std::slice::from_ref(&id)).await?;
        Some((revision, id))
    } else {
        None
    };
    let mut hub = app.jellyfin.hub.lock().unwrap();
    let g = hub.groups.get_mut(code).ok_or_else(E::not_found)?;
    let (kind, id) = g.current()?;
    let m = g.members.get_mut(&k).ok_or_else(E::not_found)?;
    m.heard = Instant::now();
    if !b.on.is_null() && b.on != id || b.on_kind.as_deref().is_some_and(|s| s != kind) {
        return g.view(&k);
    }
    let was_ready = m.ready;
    if let Some((revision, id)) = change {
        if revision != g.revision {
            return Err(E(StatusCode::CONFLICT, "The group changed.".into()));
        }
        if g.queue.get(g.current + 1).is_some_and(|e| e.item_id == id) {
            g.apply(&k, "nextitem", &Value::Null, vec![])?;
        } else {
            g.apply(&k, "setnewqueue", &Value::Null, vec![Entry::new(id)])?;
        }
        return g.view(&k);
    }
    if let Some(pos) = b.position {
        g.bind_channel(app, user, pos);
        if g.members.len() == 1 && b.seen == g.updates.moved && b.ready {
            g.position = g.relative(pos);
            g.since = Instant::now();
        }
    }
    if b.seen == g.updates.moved && b.ready != was_ready {
        g.apply(&k, if b.ready { "ready" } else { "buffering" }, &Value::Null, vec![])?;
    }
    match b.order.as_str() {
        "play" if !g.resume => g.apply(&k, "unpause", &Value::Null, vec![])?,
        "pause" if g.resume => {
            if let Some(at) = b.to.filter(|at| (*at - g.native_position()).abs() < 3.0) {
                g.position = g.relative(at);
                g.since = Instant::now();
            }
            g.apply(&k, "pause", &Value::Null, vec![])?;
        }
        "seek" => {
            let at = b.to.ok_or_else(|| E::bad("Choose a position."))?;
            g.apply(&k, "seek", &json!({"PositionTicks":g.relative(at)}), vec![])?;
        }
        _ => {}
    }
    g.view(&k)
}

pub(crate) fn leave(app: &App, user: &User, code: &str, me: &str) {
    app.jellyfin.hub.lock().unwrap().leave(&key(code, user.session, me));
}
