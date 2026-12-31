//! Transient SyncPlay groups. REST requests change the group clock and queue;
//! Jellyfin members receive socket commands and Mako players follow the same clock by long polling.
pub(crate) mod native;
use super::{
    auth::JfUser,
    ids::{Id, secs_to_ticks},
    sessions::{self, Hub, Sender, envelope, field, guid},
};
use crate::{
    app::{App, E, R, S},
    auth::User,
    tuner::LiveClock,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{SecondsFormat, Utc};
use rand::seq::SliceRandom;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

fn stamp(delay_ms: i64) -> String {
    (Utc::now() + chrono::Duration::milliseconds(delay_ms)).to_rfc3339_opts(SecondsFormat::Micros, true)
}

pub async fn clock() -> Json<Value> {
    Json(json!({"RequestReceptionTime":stamp(0), "ResponseTransmissionTime":stamp(0)}))
}

fn normalize(id: &str) -> String {
    id.replace('-', "").to_ascii_lowercase()
}
fn text<'a>(b: &'a Value, key: &str) -> &'a str {
    field(b, key).as_str().unwrap_or_default()
}
fn index(b: &Value, key: &str) -> R<usize> {
    field(b, key).as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| E::bad("Invalid playlist index."))
}

struct Member {
    user: User,
    tx: Option<Sender>,
    number: u64,
    heard: Instant,
    ready: bool,
    ignore: bool,
    ping: i64,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "PascalCase")]
struct Entry {
    item_id: String,
    playlist_item_id: String,
}
impl Entry {
    fn new(item_id: String) -> Self {
        Self { item_id, playlist_item_id: guid() }
    }
}

#[derive(Clone, Copy, PartialEq, serde::Serialize)]
enum StateType {
    Idle,
    Waiting,
    Paused,
    Playing,
}

pub(super) struct Group {
    id: String,
    name: String,
    members: HashMap<String, Member>,
    queue: Vec<Entry>,
    sorted: Vec<String>,
    current: usize,
    repeat: &'static str,
    state: StateType,
    resume: bool,
    position: i64,
    live: Option<Arc<LiveClock>>,
    // Invalidate a cached master playlist when a player reopens the same URL after a seek.
    seek: u64,
    since: Instant,
    revision: u64,
    updates: native::Updates,
}

impl Group {
    fn new(name: String) -> Self {
        Self {
            id: guid(),
            name,
            members: HashMap::new(),
            queue: vec![],
            sorted: vec![],
            current: 0,
            repeat: "RepeatNone",
            state: StateType::Idle,
            resume: false,
            position: 0,
            live: None,
            seek: 0,
            since: Instant::now(),
            revision: 0,
            updates: Default::default(),
        }
    }

    fn info(&self) -> Value {
        let names: std::collections::BTreeSet<_> = self.members.values().map(|m| &m.user.name).collect();
        json!({"GroupId":self.id,"GroupName":self.name,"State":self.state,"Participants":names,"LastUpdatedAt":stamp(0)})
    }

    fn position(&self) -> i64 {
        let mut pos = self.position;
        if self.state == StateType::Playing {
            pos = pos.saturating_add((self.since.elapsed().as_nanos() / 100) as i64);
        }
        self.clamp_position(pos)
    }

    fn clamp_position(&self, pos: i64) -> i64 {
        match self.live.as_ref().and_then(|clock| clock.bounds()) {
            Some((from, edge)) => pos.clamp(secs_to_ticks(from), secs_to_ticks(edge)),
            None => pos,
        }
    }

    // A new selection starts a fresh broadcast timeline, even when a channel
    // appears twice in the queue. Moving or shuffling it preserves the clock.
    fn select_clock(&mut self) {
        self.live = matches!(Id::decode(&self.queue[self.current].item_id), Some(Id::Channel(_)))
            .then(|| Arc::new(LiveClock::default()));
    }

    fn current_id(&self) -> &str {
        self.queue.get(self.current).map_or("00000000000000000000000000000000", |e| &e.playlist_item_id)
    }

    fn update(&self, kind: &str, data: Value) {
        self.updates.notify();
        let msg = envelope("SyncPlayGroupUpdate", json!({"GroupId":self.id,"Type":kind,"Data":data}));
        for tx in self.members.values().filter_map(|m| m.tx.as_ref()) {
            let _ = tx.send(msg.clone());
        }
    }

    fn state(&mut self, state: StateType, reason: &str) {
        self.state = state;
        self.update("StateUpdate", json!({"State":state,"Reason":reason}));
    }

    fn command(&self, cmd: &str, delay: i64) {
        let msg = envelope(
            "SyncPlayCommand",
            json!({"GroupId":self.id, "PlaylistItemId":self.current_id(),
            "When":stamp(delay), "Command":cmd,"PositionTicks":self.position,"EmittedAt":stamp(0)}),
        );
        for tx in self.members.values().filter_map(|m| m.tx.as_ref()) {
            let _ = tx.send(msg.clone());
        }
    }

    fn queue_update(&self, reason: &str) -> Value {
        json!({"Reason":reason, "LastUpdate":stamp(0), "Playlist":self.queue,
            "PlayingItemIndex":self.current,"StartPositionTicks":self.position(),"IsPlaying":self.state == StateType::Playing,
            "ShuffleMode":if self.sorted.is_empty() {"Sorted"} else {"Shuffle"}, "RepeatMode":self.repeat})
    }

    fn playlist(&mut self, reason: &str) {
        self.revision += 1;
        self.update("PlayQueue", self.queue_update(reason));
    }

    fn wait(&mut self, reason: &str) {
        self.since = Instant::now();
        self.state(StateType::Waiting, reason);
        self.resume_if_ready();
    }

    fn resume_if_ready(&mut self) {
        if self.state == StateType::Waiting && self.members.values().all(|m| m.ready || m.ignore) {
            self.run(self.resume, "Ready");
        }
    }

    fn run(&mut self, playing: bool, reason: &str) {
        self.position = self.position();
        self.resume = playing;
        let delay = if playing { 250 + self.members.values().map(|m| m.ping).max().unwrap_or(0) } else { 0 };
        self.since = Instant::now() + Duration::from_millis(delay as u64);
        self.command(if playing { "Unpause" } else { "Pause" }, delay);
        self.state(if playing { StateType::Playing } else { StateType::Paused }, reason);
    }

    pub fn timeout(&mut self, now: Instant) {
        if self.state == StateType::Waiting && now.saturating_duration_since(self.since) >= Duration::from_secs(20) {
            // Keep the actual readiness of slow players. Otherwise their next
            // heartbeat looks like a new stall and pauses everyone all over again.
            self.run(self.resume, "Ready");
        }
    }

    fn load(&mut self, idx: usize, pos: i64, reason: &str, action: &str) {
        self.current = idx;
        self.updates.moved += 1;
        self.select_clock();
        self.position = if self.live.is_some() { 0 } else { pos };
        self.state = StateType::Waiting;
        self.resume = true;
        for member in self.members.values_mut() {
            member.ready = false;
        }
        self.playlist(reason);
        self.wait(action);
    }

    fn stop(&mut self) {
        self.position = 0;
        self.command("Stop", 0);
        self.live = None;
        self.queue.clear();
        self.sorted.clear();
        self.current = 0;
        self.revision += 1;
        self.resume = false;
        self.state(StateType::Idle, "Stop");
    }

    fn add(&mut self, key: String, user: User, tx: Sender) {
        self.revision += 1;
        self.update("UserJoined", json!(user.name));
        let number = self.updates.next();
        self.updates.note(number, &user.name, "join", 0.0);
        self.members.insert(
            key,
            Member { user, number, heard: Instant::now(), tx: Some(tx.clone()), ready: false, ignore: false, ping: 0 },
        );
        let _ = tx
            .send(envelope("SyncPlayGroupUpdate", json!({"GroupId":self.id,"Type":"GroupJoined","Data":self.info()})));
        if !self.queue.is_empty() {
            self.position = self.position();
            if self.state == StateType::Playing {
                self.command("Pause", 0);
            }
            self.state = StateType::Waiting;
            let _ = tx.send(envelope(
                "SyncPlayGroupUpdate",
                json!({"GroupId":self.id,"Type":"PlayQueue",
                "Data":self.queue_update("NewPlaylist")}),
            ));
            self.wait("Buffer");
        }
    }

    fn apply(&mut self, key: &str, action: &str, b: &Value, entries: Vec<Entry>) -> R<()> {
        let target = normalize(text(b, "PlaylistItemId"));
        let selected = self.current_id().to_owned();
        let len = self.queue.len();
        let pos = |name| field(b, name).as_i64().unwrap_or_default().max(0);
        let member = &self.members[key];
        let who = (member.number, member.user.name.clone());
        if self.members.values().any(|m| m.tx.is_none()) && entries.iter().any(|e| native::item(&e.item_id).is_none()) {
            return Err(E::bad("A Mako video player in this group cannot play audio tracks."));
        }
        match action {
            "ping" => self.members.get_mut(key).unwrap().ping = pos("Ping").min(2000),
            "setignorewait" => {
                self.members.get_mut(key).unwrap().ignore = field(b, "IgnoreWait") == true;
                self.resume_if_ready();
            }
            "stop" => self.stop(),
            "setnewqueue" => {
                let idx = if field(b, "PlayingItemPosition").is_null() { 0 } else { index(b, "PlayingItemPosition")? };
                if idx >= entries.len() {
                    return Err(E::bad("Invalid playlist position."));
                }
                self.queue = entries;
                self.sorted.clear();
                self.load(idx, pos("StartPositionTicks"), "NewPlaylist", "Play");
            }
            "queue" => {
                if entries.len() + len > 500 {
                    return Err(E::bad("Playlist too long."));
                }
                let next = text(b, "Mode") == "QueueNext";
                if !self.sorted.is_empty() {
                    self.sorted.extend(entries.iter().map(|e| e.playlist_item_id.clone()));
                }
                let at = if next && len > 0 { self.current + 1 } else { len };
                self.queue.splice(at..at, entries);
                if len == 0 {
                    self.load(0, 0, "NewPlaylist", "Play");
                } else {
                    self.playlist(if next { "QueueNext" } else { "Queue" });
                }
            }
            "setrepeatmode" => {
                self.repeat = match text(b, "Mode") {
                    "RepeatAll" => "RepeatAll",
                    "RepeatOne" => "RepeatOne",
                    "RepeatNone" => "RepeatNone",
                    _ => return Err(E::bad("Invalid repeat mode.")),
                };
                self.playlist("RepeatMode");
            }
            _ if len == 0 => return Err(E::bad("Start a playlist first.")),
            "pause" | "unpause" => {
                let play = action == "unpause";
                self.resume = play;
                if self.state == StateType::Waiting {
                    self.resume_if_ready();
                } else {
                    self.run(play, if play { "Unpause" } else { "Pause" });
                }
            }
            "seek" => {
                self.position = self.clamp_position(pos("PositionTicks"));
                self.seek = self.seek.wrapping_add(1);
                self.updates.moved += 1;
                self.command("Seek", 0);
                for member in self.members.values_mut() {
                    member.ready = false;
                }
                self.wait("Seek");
            }
            "buffering" | "ready" | "nextitem" | "previousitem" if !target.is_empty() && target != selected => {
                // Ignore a late event for an item that has already been replaced.
                return Ok(());
            }
            "buffering" => {
                if self.state != StateType::Waiting {
                    self.position = self.position();
                    self.command("Pause", 0);
                }
                self.members.get_mut(key).unwrap().ready = false;
                if self.state != StateType::Waiting {
                    self.wait("Buffer");
                }
            }
            "ready" => {
                self.members.get_mut(key).unwrap().ready = true;
                self.updates.notify();
                self.resume_if_ready();
            }
            "setplaylistitem" => {
                let i = self.queue.iter().position(|e| e.playlist_item_id == target).ok_or_else(E::not_found)?;
                self.load(i, 0, "SetCurrentItem", "SetPlaylistItem");
            }
            "nextitem" | "previousitem" => {
                let next = action == "nextitem";
                let idx = if self.repeat == "RepeatOne" {
                    self.current
                } else if next && self.current + 1 < len {
                    self.current + 1
                } else if !next && self.current > 0 {
                    self.current - 1
                } else if self.repeat == "RepeatAll" {
                    if next { 0 } else { len - 1 }
                } else if next {
                    self.stop();
                    return Ok(());
                } else {
                    0
                };
                let reason = if next { "NextItem" } else { "PreviousItem" };
                self.load(idx, 0, reason, reason);
            }
            "moveplaylistitem" => {
                let from = self.queue.iter().position(|e| e.playlist_item_id == target).ok_or_else(E::not_found)?;
                let to = index(b, "NewIndex")?;
                if to >= len {
                    return Err(E::bad("Invalid playlist index."));
                }
                let entry = self.queue.remove(from);
                self.queue.insert(to, entry);
                self.current = self.queue.iter().position(|e| e.playlist_item_id == selected).unwrap();
                self.playlist("MoveItem");
            }
            "removefromplaylist" => {
                let ids: HashSet<_> = field(b, "PlaylistItemIds")
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(normalize)
                    .collect();
                let clear = field(b, "ClearPlaylist") == true;
                let playing = field(b, "ClearPlayingItem") == true;
                self.queue.retain(|e| {
                    if clear { !playing && e.playlist_item_id == selected } else { !ids.contains(&e.playlist_item_id) }
                });
                self.sorted.retain(|id| self.queue.iter().any(|e| &e.playlist_item_id == id));
                if self.queue.is_empty() {
                    self.stop();
                } else if let Some(i) = self.queue.iter().position(|e| e.playlist_item_id == selected) {
                    self.current = i;
                    self.playlist("RemoveItems");
                } else {
                    self.load(self.current.min(self.queue.len() - 1), 0, "RemoveItems", "RemoveFromPlaylist");
                }
            }
            "setshufflemode" => {
                match text(b, "Mode") {
                    "Shuffle" => {
                        if self.sorted.is_empty() {
                            self.sorted = self.queue.iter().map(|e| e.playlist_item_id.clone()).collect();
                        }
                        self.queue.shuffle(&mut rand::rng());
                    }
                    "Sorted" => {
                        self.queue.sort_by_key(|e| self.sorted.iter().position(|id| id == &e.playlist_item_id));
                        self.sorted.clear();
                    }
                    _ => return Err(E::bad("Invalid shuffle mode.")),
                }
                self.current = self.queue.iter().position(|e| e.playlist_item_id == selected).unwrap();
                self.playlist("ShuffleMode");
            }
            _ => return Err(E::not_found()),
        }
        let note = match action {
            "pause" => "pause",
            "unpause" => "play",
            "seek" => "seek",
            "setnewqueue" | "nextitem" | "previousitem" | "setplaylistitem" => "open",
            _ => "",
        };
        if !note.is_empty() {
            self.updates.note(who.0, &who.1, note, self.native_position());
        }
        Ok(())
    }
}

impl Hub {
    pub(super) fn live_playback(&self, key: &str, item: &Id) -> Option<(Arc<LiveClock>, i64, u64)> {
        let g = self.groups.values().find(|g| g.members.contains_key(key))?;
        let clock = g.live.as_ref()?;
        (g.queue[g.current].item_id == item.encode()).then(|| (clock.clone(), g.position(), g.seek))
    }

    pub(super) fn leave(&mut self, key: &str) {
        self.groups.retain(|_, group| {
            if let Some(m) = group.members.remove(key) {
                group.revision += 1;
                if let Some(tx) = m.tx {
                    let _ = tx.send(envelope(
                        "SyncPlayGroupUpdate",
                        json!({"GroupId":group.id, "Type":"GroupLeft", "Data":group.id}),
                    ));
                }
                group.updates.note(m.number, &m.user.name, "left", 0.0);
                group.update("UserLeft", json!(m.user.name));
                if !group.members.is_empty() {
                    group.resume_if_ready();
                }
            }
            !group.members.is_empty()
        });
    }
}

// Take a snapshot before async database access. Only reveal groups whose whole
// queue is visible to this account, including on direct lookups.
async fn visible_groups(app: &App, user: &User, id: Option<&str>) -> R<Vec<Value>> {
    let groups: Vec<_> = app
        .jellyfin
        .hub
        .lock()
        .unwrap()
        .groups
        .values()
        .filter(|g| id.is_none_or(|id| g.id == id))
        .map(|g| (g.info(), g.queue.iter().map(|e| e.item_id.clone()).collect::<Vec<_>>()))
        .collect();
    let mut visible = vec![];
    for (info, items) in groups {
        match validate(app, std::slice::from_ref(user), &items).await {
            Ok(()) => visible.push(info),
            Err(E(StatusCode::NOT_FOUND | StatusCode::FORBIDDEN, _)) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(visible)
}

pub async fn list(State(app): S, u: JfUser) -> R<Json<Value>> {
    Ok(Json(Value::Array(visible_groups(&app, &u.user, None).await?)))
}

pub async fn info(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    Ok(Json(visible_groups(&app, &u.user, Some(&normalize(&id))).await?.pop().ok_or_else(E::not_found)?))
}

// Check all entries with one query per distinct account, without loading art,
// metadata or playback state for each track on a long playlist.
async fn validate(app: &App, users: &[User], items: &[String]) -> R<()> {
    if items.is_empty() {
        return Ok(());
    }
    let mut keys = vec![];
    for id in items {
        keys.push(match Id::decode(id) {
            Some(Id::Movie(n)) => ("movie", json!(n)),
            Some(Id::Episode(n)) => ("episode", json!(n)),
            Some(Id::Track(n)) => ("track", json!(n)),
            Some(Id::Recording(n)) => ("recording", json!(n)),
            Some(Id::Channel(ch)) => ("channel", json!(ch)),
            _ => return Err(E::bad("This item cannot be synchronized.")),
        });
    }
    let keys = serde_json::to_string(&keys)?;
    let mut checked = HashSet::new();
    for user in users {
        if !checked.insert(user.id) {
            continue;
        }
        let visible = user.sees();
        let music = crate::listen::sees_album(user);
        let clean = crate::listen::clean(user);
        let live = user.live().is_ok();
        let sql = format!("WITH queue(kind, id) AS (SELECT json_extract(value,'$[0]'), json_extract(value,'$[1]') FROM json_each(?))
            SELECT CASE q.kind
                WHEN 'movie' THEN EXISTS(SELECT 1 FROM titles t WHERE t.id=q.id AND t.kind='movie' AND {visible})
                WHEN 'episode' THEN EXISTS(SELECT 1 FROM episodes e JOIN titles t ON t.id=e.title_id WHERE e.id=q.id AND {visible})
                WHEN 'track' THEN EXISTS(SELECT 1 FROM tracks k JOIN albums a ON a.id=k.album_id WHERE k.id=q.id AND {music} AND (NOT {clean} OR NOT k.explicit))
                WHEN 'recording' THEN {live} AND r.state='done'
                WHEN 'channel' THEN {live} AND EXISTS(SELECT 1 FROM channels c WHERE c.id=q.id AND c.stale=0)
            END, r.library_id FROM queue q LEFT JOIN recordings r ON q.kind='recording' AND r.id=q.id");
        let rows: Vec<(Option<bool>, Option<i64>)> = sqlx::query_as(&sql).bind(&keys).fetch_all(&app.db).await?;
        if rows.iter().any(|(ok, lib)| *ok != Some(true) || !user.may_open(lib.unwrap_or_default())) {
            return Err(E::not_found());
        }
    }
    Ok(())
}

pub async fn request(State(app): S, u: JfUser, Path(action): Path<String>, body: Option<Json<Value>>) -> R<Response> {
    let b = body.map(|j| j.0).unwrap_or_default();
    let key = u.key();
    let session = sessions::register(&app, &u.user, &u.client, u.from);
    let success = || StatusCode::NO_CONTENT.into_response();
    if action == "leave" {
        app.jellyfin.hub.lock().unwrap().leave(&key);
        return Ok(success());
    }
    if action == "new" {
        let name = text(&b, "GroupName").trim().chars().take(100).collect::<String>();
        let mut group = Group::new(if name.is_empty() { u.user.name.clone() } else { name });
        if let Some(item) = session["NowPlayingItem"]["Id"].as_str() {
            // A queue may contain the same track multiple times. Prefer the
            // client's playlist entry ID when selecting the starting position.
            let queue = session["NowPlayingQueue"].as_array().map_or(&[][..], Vec::as_slice);
            let selected = &session["PlaylistItemId"];
            let index = queue
                .iter()
                .position(|e| e["Id"] == item && !selected.is_null() && e["PlaylistItemId"] == *selected)
                .or_else(|| queue.iter().position(|e| e["Id"] == item));
            let items = if let Some(index) = index {
                group.current = index;
                queue.iter().filter_map(|e| e["Id"].as_str().map(str::to_owned)).collect()
            } else {
                vec![item.to_owned()]
            };
            validate(&app, std::slice::from_ref(&u.user), &items).await?;
            group.queue = items.into_iter().map(Entry::new).collect();
            group.select_clock();
            if group.live.is_some() {
                // Keep the current broadcast position when a viewer creates a group mid-stream.
                let active = app.jellyfin.hub.lock().unwrap().clients.get(&key).and_then(|c| c.play_session.clone());
                let sessions = app.jellyfin.sessions.lock().unwrap();
                let mut matching = sessions.values().filter(|s| {
                    s.owner == u.user.session
                        && s.item.encode() == item
                        && active.as_ref().is_none_or(|id| s.play_session.eq_ignore_ascii_case(id))
                });
                if let Some(live) = matching.next().and_then(|s| s.live.as_ref())
                    && matching.next().is_none()
                {
                    group.live = Some(live.clock.clone());
                    group.seek = live.seek;
                }
            }
            group.position = session["PlayState"]["PositionTicks"].as_i64().unwrap_or_default();
            group.resume = session["PlayState"]["IsPaused"] != true;
            group.state = StateType::Waiting;
        }
        let mut hub = app.jellyfin.hub.lock().unwrap();
        let tx = hub.clients.get(&key).ok_or_else(E::not_found)?.tx.clone();
        hub.leave(&key);
        group.add(key, u.user, tx);
        let result = group.info();
        hub.groups.insert(group.id.clone(), group);
        return Ok(Json(result).into_response());
    }
    let joining = action == "join";
    // A membership or queue change invalidates permission checks in flight.
    let (group_id, revision, users, items) = {
        let hub = app.jellyfin.hub.lock().unwrap();
        let group = if joining {
            hub.groups.get(&normalize(text(&b, "GroupId")))
        } else {
            hub.groups.values().find(|g| g.members.contains_key(&key))
        }
        .ok_or_else(E::not_found)?;
        let (users, items) = if joining {
            if group.members.contains_key(&key) {
                return Ok(success());
            }
            (vec![u.user.clone()], group.queue.iter().map(|e| e.item_id.clone()).collect())
        } else if matches!(action.as_str(), "setnewqueue" | "queue") {
            let ids = field(&b, if action == "queue" { "ItemIds" } else { "PlayingQueue" })
                .as_array()
                .filter(|a| !a.is_empty() && a.len() <= 500)
                .ok_or_else(|| E::bad("Invalid play queue."))?;
            (
                group.members.values().map(|m| m.user.clone()).collect(),
                ids.iter().map(|v| normalize(v.as_str().unwrap_or_default())).collect(),
            )
        } else {
            (vec![], vec![])
        };
        (group.id.clone(), group.revision, users, items)
    };
    validate(&app, &users, &items).await?;
    let mut hub = app.jellyfin.hub.lock().unwrap();
    if hub.groups.get(&group_id).is_none_or(|g| g.revision != revision) {
        return Err(E(StatusCode::CONFLICT, "The group changed. Please retry.".into()));
    }
    if joining {
        let tx = hub.clients.get(&key).ok_or_else(E::not_found)?.tx.clone();
        hub.leave(&key);
        hub.groups.get_mut(&group_id).unwrap().add(key, u.user, tx);
    } else {
        let entries = items.into_iter().map(Entry::new).collect();
        hub.groups.get_mut(&group_id).unwrap().apply(&key, &action, &b, entries)?;
    }
    Ok(success())
}
