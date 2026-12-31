//! Jellyfin session discovery and per-login WebSocket delivery.
use super::{
    auth::{ClientInfo, JfUser, session_dto},
    ids::{Id, iso_time},
    items::{Params, fetch_single_item},
    syncplay::Group,
};
use crate::{
    app::{App, E, R, S, now, sha},
    auth::{Origin, User},
};
use axum::{
    Json,
    extract::{
        Path, RawQuery, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::StatusCode,
    response::Response,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::broadcast;

pub(super) type Sender = broadcast::Sender<Arc<str>>;
pub(super) struct Client {
    pub user: User,
    pub dto: Value,
    pub tx: Sender,
    pub play_session: Option<String>,
    seen: Instant,
}
#[derive(Default)]
pub(super) struct Hub {
    pub clients: HashMap<String, Client>,
    pub groups: HashMap<String, Group>,
}

pub(super) fn guid() -> String {
    format!("{:032x}", rand::random::<u128>())
}

pub(super) fn envelope(kind: &str, data: Value) -> Arc<str> {
    json!({"MessageId":guid(), "MessageType":kind, "Data":data}).to_string().into()
}

// A SQLite session number may be reused after logout. Bind a socket to one login only.
fn key(c: &ClientInfo) -> String {
    sha(format!("jf-session:{}", c.token.as_deref().unwrap_or_default()))[..32].to_owned()
}

impl JfUser {
    pub(super) fn key(&self) -> String {
        key(&self.client)
    }
}

impl Hub {
    pub fn remove(&mut self, key: &str) {
        self.leave(key);
        self.clients.remove(key);
    }

    fn visible(&self, uid: i64, p: &Params) -> Value {
        let mut list = vec![];
        for peer in self.clients.values().filter(|c| c.user.id == uid) {
            let mut dto = peer.dto.clone();
            let active = peer.tx.receiver_count() > 0;
            let remote = active && dto["SupportsMediaControl"] == true;
            if p.get("controllablebyuserid").is_some_and(|id| !remote || Id::decode(id) != Some(Id::User(uid))) {
                continue;
            }
            if p.get("deviceid").is_some_and(|id| dto["DeviceId"] != id) {
                continue;
            }
            if !active && peer.seen.elapsed().as_secs() > p.usize("activewithinseconds").unwrap_or(300) as u64 {
                continue;
            }
            dto["SupportsRemoteControl"] = json!(remote);
            list.push(dto);
        }
        Value::Array(list)
    }

    pub fn sweep(&mut self) {
        self.expire_native();
        let expired: Vec<_> = self
            .clients
            .iter()
            .filter(|(_, c)| c.tx.receiver_count() == 0 && c.seen.elapsed().as_secs() > 300)
            .map(|(k, _)| k.clone())
            .collect();
        for key in expired {
            self.remove(&key);
        }
        let now = Instant::now();
        for group in self.groups.values_mut() {
            group.timeout(now);
        }
    }
}

impl super::Bridge {
    pub(crate) fn disconnect(&self, session: Option<i64>, user: Option<i64>) {
        let mut hub = self.hub.lock().unwrap();
        hub.revoke_native(session, user);
        let keys: Vec<_> = hub
            .clients
            .iter()
            .filter(|(_, c)| Some(c.user.session) == session || Some(c.user.id) == user)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            hub.remove(&key);
        }
    }

    pub(crate) fn reset_clients(&self) {
        let mut hub = self.hub.lock().unwrap();
        let keys: Vec<_> = hub.clients.keys().cloned().collect();
        for key in keys {
            hub.remove(&key);
        }
    }
}

pub fn register(app: &App, u: &User, c: &ClientInfo, from: Origin) -> Value {
    let id = key(c);
    let mut hub = app.jellyfin.hub.lock().unwrap();
    let peer = hub.clients.entry(id.clone()).or_insert_with(|| {
        let dto = session_dto(app, u, c, from, &id);
        Client { user: u.clone(), dto, play_session: None, tx: broadcast::channel(64).0, seen: Instant::now() }
    });
    peer.seen = Instant::now();
    peer.user = u.clone();
    peer.dto["LastActivityDate"] = json!(iso_time(now()));
    for (key, value) in [
        ("DeviceId", &c.device_id),
        ("DeviceName", &c.device),
        ("Client", &c.client),
        ("ApplicationVersion", &c.version),
    ] {
        if !value.is_empty() {
            peer.dto[key] = json!(value);
        }
    }
    peer.dto.clone()
}

pub async fn list(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> Json<Value> {
    register(&app, &u.user, &u.client, u.from);
    Json(app.jellyfin.hub.lock().unwrap().visible(u.user.id, &Params::parse(raw.as_deref())))
}

pub(super) fn field<'a>(v: &'a Value, name: &str) -> &'a Value {
    v.as_object().and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))).map_or(&Value::Null, |(_, v)| v)
}

pub async fn capabilities(
    State(app): S,
    u: JfUser,
    RawQuery(raw): RawQuery,
    body: Option<Json<Value>>,
) -> R<StatusCode> {
    let p = Params::parse(raw.as_deref());
    let b = body.map(|j| j.0).unwrap_or_default();
    let mut caps = json!({});
    for name in ["PlayableMediaTypes", "SupportedCommands"] {
        let values = field(&b, name);
        let list = if let Some(a) = values.as_array() {
            a.iter().filter_map(Value::as_str).map(str::to_owned).collect()
        } else {
            p.list(name)
        };
        if list.len() > 256 || list.iter().any(|s| s.len() > 128) {
            return Err(E::bad("Invalid client capabilities."));
        }
        caps[name] = json!(list);
    }
    for name in ["SupportsMediaControl", "SupportsPersistentIdentifier"] {
        caps[name] = json!(field(&b, name).as_bool().or_else(|| p.bool(name)).unwrap_or(false));
    }
    register(&app, &u.user, &u.client, u.from);
    let mut hub = app.jellyfin.hub.lock().unwrap();
    let peer = hub.clients.get_mut(&u.key()).ok_or_else(E::not_found)?;
    for name in ["PlayableMediaTypes", "SupportedCommands", "SupportsMediaControl"] {
        peer.dto[name] = caps[name].clone();
    }
    peer.dto["Capabilities"] = caps;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn report(app: &App, u: &JfUser, report: &super::playback::PlayReport, stopped: bool) -> R<()> {
    let id = report.item_id.as_str();
    let queue = report.now_playing_queue.as_deref();
    let playlist_id = report.playlist_item_id.as_deref();
    let key = u.key();
    let id = Id::decode(id).map(|id| id.encode()).unwrap_or_else(|| id.to_owned());
    register(app, &u.user, &u.client, u.from);
    let changed = app
        .jellyfin
        .hub
        .lock()
        .unwrap()
        .clients
        .get(&key)
        .is_some_and(|c| !id.is_empty() && c.dto["NowPlayingItem"]["Id"] != id);
    let item = if !stopped && changed && !id.is_empty() {
        Some(fetch_single_item(app, &u.user, &id, false).await?)
    } else {
        None
    };
    // Keep only queue identifiers, never client-supplied media metadata.
    let queue = queue.map(|entries| {
        entries
            .iter()
            .take(500)
            .filter_map(|entry| {
                let id = Id::decode(field(entry, "Id").as_str()?)?.encode();
                let playlist_id = field(entry, "PlaylistItemId").as_str().filter(|id| id.len() <= 128);
                Some(json!({"Id":id, "PlaylistItemId":playlist_id}))
            })
            .collect::<Vec<_>>()
    });
    if let Some(peer) = app.jellyfin.hub.lock().unwrap().clients.get_mut(&key) {
        if let Some(item) = item {
            peer.dto["NowPlayingItem"] = item;
        }
        if stopped {
            peer.dto["NowPlayingItem"] = Value::Null;
        }
        peer.dto["LastPlaybackCheckIn"] = json!(iso_time(now()));
        if changed || stopped {
            peer.play_session = None;
            peer.dto["PlayState"] = super::auth::default_play_state();
            peer.dto["NowPlayingQueue"] = json!([]);
            peer.dto["PlaylistItemId"] = Value::Null;
        }
        if !stopped && let Value::Object(fields) = report.state() {
            if let Some(ps) = report.play_session_id.as_ref().filter(|ps| !ps.is_empty() && ps.len() <= 128) {
                peer.play_session = Some(ps.clone());
            }
            if let Some(queue) = queue {
                peer.dto["NowPlayingQueue"] = Value::Array(queue);
            }
            if let Some(id) = playlist_id.filter(|id| id.len() <= 128) {
                peer.dto["PlaylistItemId"] = json!(id);
            }
            for (name, value) in fields {
                if !value.is_null() {
                    peer.dto["PlayState"][name] = value;
                }
            }
        }
    }
    Ok(())
}

pub async fn socket(State(app): S, mut u: JfUser, RawQuery(raw): RawQuery, ws: WebSocketUpgrade) -> Response {
    if let Some(device) = Params::parse(raw.as_deref()).get("deviceId") {
        u.client.device_id = device.to_owned();
    }
    ws.max_message_size(65536).max_frame_size(65536).on_upgrade(move |socket| serve(app, u, socket))
}

async fn serve(app: Arc<App>, u: JfUser, mut socket: WebSocket) {
    let key = u.key();
    register(&app, &u.user, &u.client, u.from);
    let mut rx = {
        let hub = app.jellyfin.hub.lock().unwrap();
        let Some(peer) = hub.clients.get(&key) else { return };
        peer.tx.subscribe()
    };
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut subscribed = None;
    let mut last_seen = Instant::now();
    let mut ping = Instant::now();
    let mut next = Some(envelope("ForceKeepAlive", json!(60)));
    loop {
        if let Some(msg) = next.take() {
            if !matches!(
                tokio::time::timeout(Duration::from_secs(10), socket.send(Message::Text(msg.to_string().into()))).await,
                Ok(Ok(()))
            ) {
                break;
            }
        }
        tokio::select! {
            message = rx.recv() => match message {
                Ok(text) => next = Some(text),
                Err(_) => break, // disconnected or too far behind to apply commands safely
            },
            message = socket.recv() => {
                let Some(Ok(frame)) = message else { break };
                last_seen = Instant::now();
                if matches!(frame, Message::Close(_)) { break; }
                let Message::Text(text) = frame else { continue };
                let Ok(body) = serde_json::from_str::<Value>(&text) else { continue };
                match field(&body,"MessageType").as_str() {
                    Some("KeepAlive") => next = Some(envelope("KeepAlive", Value::Null)),
                    Some("SessionsStart") => {
                        let data = field(&body,"Data").as_str().unwrap_or_default();
                        let (delay, period) = data.split_once(',').unwrap_or(("0",data));
                        let delay = Duration::from_millis(delay.parse::<u64>().unwrap_or(0).min(60000));
                        let period = Duration::from_millis(period.parse::<u64>().unwrap_or(1000).clamp(1000,60000));
                        subscribed = Some((Instant::now() + delay, period));
                    }
                    Some("SessionsStop") => subscribed = None,
                    _ => {}
                }
            }
            _ = interval.tick() => {
                if !app.settings().jellyfin || last_seen.elapsed().as_secs() > 120 { break; }
                if ping.elapsed().as_secs() >= 30 {
                    if crate::auth::session_user(&app, u.client.token.as_deref().unwrap_or_default(), u.from).await.is_err() { break; }
                    if !matches!(tokio::time::timeout(Duration::from_secs(10),socket.send(Message::Ping(Default::default()))).await, Ok(Ok(()))) { break; }
                    ping = Instant::now();
                }
                if let Some((due, period)) = &mut subscribed && Instant::now() >= *due {
                    let sessions = app.jellyfin.hub.lock().unwrap().visible(u.user.id, &Params::default());
                    next = Some(envelope("Sessions", sessions));
                    *due = Instant::now() + *period;
                }
            }
        }
    }
    drop(rx);
    let mut hub = app.jellyfin.hub.lock().unwrap();
    if hub.clients.get(&key).is_some_and(|p| p.tx.receiver_count() == 0) {
        hub.leave(&key);
    }
}

fn deliver(app: &App, u: &JfUser, id: &str, kind: &str, mut data: Value) -> R<StatusCode> {
    let hub = app.jellyfin.hub.lock().unwrap();
    let target = hub
        .clients
        .get(id)
        .filter(|c| c.user.id == u.user.id && c.dto["SupportsMediaControl"] == true)
        .ok_or_else(E::not_found)?;
    data["ControllingUserId"] = json!(Id::User(u.user.id).encode());
    let msg = envelope(kind, data);
    if msg.len() > 65536 {
        return Err(E::bad("Command is too large."));
    }
    target.tx.send(msg).map_err(|_| E::not_found())?;
    Ok(StatusCode::NO_CONTENT)
}

fn canonical(name: &str, choices: &'static str) -> R<&'static str> {
    choices.split_ascii_whitespace().find(|s| s.eq_ignore_ascii_case(name)).ok_or_else(|| E::bad("Unknown command."))
}

fn command(app: &App, u: &JfUser, id: &str, name: &str, args: &Value) -> R<StatusCode> {
    let name = canonical(
        name,
        "MoveUp MoveDown MoveLeft MoveRight PageUp PageDown PreviousLetter NextLetter ToggleOsd ToggleContextMenu Select Back TakeScreenshot SendKey SendString GoHome GoToSettings VolumeUp VolumeDown Mute Unmute ToggleMute SetVolume SetAudioStreamIndex SetSubtitleStreamIndex ToggleFullscreen DisplayContent GoToSearch DisplayMessage SetRepeatMode ChannelUp ChannelDown Guide ToggleStats PlayMediaSource PlayTrailers SetShuffleQueue PlayState PlayNext ToggleOsdMenu Play SetMaxStreamingBitrate SetPlaybackOrder",
    )?;
    let mut arguments = json!({});
    if let Some(map) = args.as_object() {
        for (k, v) in map {
            if v.is_string() || v.is_boolean() || v.is_number() {
                arguments[k] = json!(v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()));
            }
        }
    }
    deliver(app, u, id, "GeneralCommand", json!({"Name":name,"Arguments":arguments}))
}

pub async fn general(State(app): S, u: JfUser, Path(id): Path<String>, Json(b): Json<Value>) -> R<StatusCode> {
    command(&app, &u, &id, field(&b, "Name").as_str().unwrap_or(""), field(&b, "Arguments"))
}
pub async fn named(State(app): S, u: JfUser, Path((id, name)): Path<(String, String)>) -> R<StatusCode> {
    command(&app, &u, &id, &name, &Value::Null)
}
pub async fn message(State(app): S, u: JfUser, Path(id): Path<String>, Json(b): Json<Value>) -> R<StatusCode> {
    command(
        &app,
        &u,
        &id,
        "DisplayMessage",
        &json!({"Header":field(&b,"Header"),"Text":field(&b,"Text"),"TimeoutMs":field(&b,"TimeoutMs")}),
    )
}
pub async fn playstate(
    State(app): S,
    u: JfUser,
    Path((id, name)): Path<(String, String)>,
    RawQuery(raw): RawQuery,
) -> R<StatusCode> {
    let cmd = canonical(&name, "Stop Pause Unpause NextTrack PreviousTrack Seek Rewind FastForward PlayPause")?;
    let pos = Params::parse(raw.as_deref()).i64("seekPositionTicks").filter(|v| *v >= 0);
    if cmd == "Seek" && pos.is_none() {
        return Err(E::bad("A seek needs a position."));
    }
    deliver(&app, &u, &id, "Playstate", json!({"Command":cmd,"SeekPositionTicks":pos}))
}
pub async fn play(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let p = Params::parse(raw.as_deref());
    let cmd =
        canonical(p.get("playCommand").unwrap_or("PlayNow"), "PlayNow PlayNext PlayLast PlayInstantMix PlayShuffle")?;
    let ids = p.list("itemIds");
    if ids.is_empty() || ids.len() > 500 {
        return Err(E::bad("Invalid play queue."));
    }
    let mut items = vec![];
    for id in ids {
        items.push(fetch_single_item(&app, &u.user, &id, false).await?["Id"].clone());
    }
    deliver(
        &app,
        &u,
        &id,
        "Play",
        json!({"PlayCommand":cmd,"ItemIds":items,
        "StartPositionTicks":p.i64("startPositionTicks"),"StartIndex":p.usize("startIndex").unwrap_or(0),
        "AudioStreamIndex":p.i64("audioStreamIndex"),"SubtitleStreamIndex":p.i64("subtitleStreamIndex"),"MediaSourceId":p.get("mediaSourceId")}),
    )
}

pub async fn viewing(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let params = Params::parse(raw.as_deref());
    let item = fetch_single_item(&app, &u.user, params.get("itemId").ok_or_else(E::not_found)?, false).await?;
    register(&app, &u.user, &u.client, u.from);
    let mut hub = app.jellyfin.hub.lock().unwrap();
    let peer = hub.clients.get_mut(&u.key()).ok_or_else(E::not_found)?;
    peer.dto["NowViewingItem"] = item;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn display(State(app): S, u: JfUser, Path(id): Path<String>, RawQuery(raw): RawQuery) -> R<StatusCode> {
    let params = Params::parse(raw.as_deref());
    let item = fetch_single_item(&app, &u.user, params.get("itemId").ok_or_else(E::not_found)?, false).await?;
    command(
        &app,
        &u,
        &id,
        "DisplayContent",
        &json!({"ItemId":item["Id"],"ItemType":item["Type"],"ItemName":item["Name"]}),
    )
}
