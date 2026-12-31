//! Exercise real HTTP upgrades and the JSON wire format with independent logins.
use super::{ids::Id, tests::test_app};
use crate::{
    app::App,
    auth::{Origin, create_session},
};
use futures::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::net::TcpListener;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;
struct Server {
    app: Arc<App>,
    host: String,
    client: Client,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.app.cfg.data);
    }
}
impl Server {
    async fn start() -> Self {
        let app = test_app(true).await;
        sqlx::raw_sql("INSERT INTO users(name, hash, created, libraries) VALUES ('Alice','',1,NULL), ('Bob','',1,NULL), ('Eve','',1,'[]');
            INSERT INTO libraries(name,kind,paths,created) VALUES ('Films','movie','[]',1);
            INSERT INTO titles(library_id,kind,key,title,sort,added) VALUES (1,'movie','m','Test Film','test',1);")
            .execute(&app.db).await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let r = crate::router(app.clone());
        let task = tokio::spawn(async move {
            axum::serve(listener, r).await.unwrap();
        });
        Self { app, host, client: Client::new(), task }
    }
    async fn token(&self, uid: i64) -> String {
        let from = Origin { ip: [127, 0, 0, 1].into(), local: true, secure: false };
        create_session(&self.app, uid, "Phone", "phone", from).await.unwrap().0
    }
    fn url(&self, path: &str) -> String {
        format!("http://{}/jellyfin{path}", self.host)
    }
    async fn ws(&self, token: &str, device: &str) -> Socket {
        let mut socket = connect_async(format!("ws://{}/jellyfin/socket?api_key={token}&deviceId={device}", self.host))
            .await
            .unwrap()
            .0;
        assert_eq!(recv(&mut socket, "ForceKeepAlive").await, 60);
        socket
    }
    async fn post(&self, token: &str, path: &str, data: Value) -> reqwest::Response {
        let mut req = self.client.post(self.url(path)).header("X-Emby-Token", token);
        if !data.is_null() {
            req = req.json(&data);
        }
        req.send().await.unwrap()
    }
    async fn ok(&self, token: &str, path: &str, data: Value) {
        assert_eq!(self.post(token, path, data).await.status(), StatusCode::NO_CONTENT, "{path}");
    }
    async fn get(&self, token: &str, path: &str) -> Value {
        self.client
            .get(self.url(path))
            .header("X-Emby-Token", token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    }
}

async fn recv(ws: &mut Socket, kind: &str) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        while let Some(msg) = ws.next().await {
            if let Message::Text(txt) = msg.unwrap() {
                let v: Value = serde_json::from_str(&txt).unwrap();
                if v["MessageType"] == kind {
                    return v["Data"].clone();
                }
            }
        }
        panic!("socket closed waiting for {kind}")
    })
    .await
    .unwrap_or_else(|_| panic!("missing {kind}"))
}

#[tokio::test]
async fn quick_connect_approvals_are_single_use() {
    let s = Server::start().await;
    let phone = s.token(1).await;
    assert_eq!(s.get("", "/QuickConnect/Enabled").await, true);
    for native in [false, true] {
        let start: Value = s
            .client
            .post(s.url("/QuickConnect/Initiate"))
            .header("Authorization", r#"MediaBrowser Device="Bedroom", DeviceId="tv1", Client="TV", Version="1.0""#)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let code = start["Code"].as_str().unwrap();
        assert_eq!(code.len(), 6);
        let poll = format!("/QuickConnect/Connect?secret={}", start["Secret"].as_str().unwrap());
        let path = "/Users/AuthenticateWithQuickConnect";
        let secret = json!({"Secret":start["Secret"]});
        assert_eq!(s.get("", &poll).await["Authenticated"], false);
        assert_eq!(s.post("", path, secret.clone()).await.status(), StatusCode::UNAUTHORIZED);
        if native {
            s.client
                .post(format!("http://{}/api/link/approve", s.host))
                .bearer_auth(&phone)
                .json(&json!({"code":code}))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
        } else {
            let authorize = format!("/QuickConnect/Authorize?code={code}");
            assert_eq!(s.post("", &authorize, Value::Null).await.status(), StatusCode::UNAUTHORIZED);
            let foreign = format!("{authorize}&userId={}", Id::User(2).encode());
            assert_eq!(s.post(&phone, &foreign, Value::Null).await.status(), StatusCode::FORBIDDEN);
            assert!(s.post(&phone, &authorize, Value::Null).await.json::<bool>().await.unwrap());
            assert!(!s.post(&phone, &authorize, Value::Null).await.json::<bool>().await.unwrap());
        }
        assert_eq!(s.get("", &poll).await["Authenticated"], true);
        let result: Value = s.post("", path, secret.clone()).await.json().await.unwrap();
        assert_eq!(result["SessionInfo"]["DeviceId"], "tv1");
        assert_eq!(s.get(result["AccessToken"].as_str().unwrap(), "/Users/Me").await["Name"], "Alice");
        assert_eq!(s.post("", path, secret).await.status(), StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn remote_targets_only_controllable_sockets_owned_by_the_user() {
    let s = Server::start().await;
    let tv = s.token(1).await;
    let phone = s.token(1).await;
    let other = s.token(2).await;
    assert!(connect_async(format!("ws://{}/jellyfin/socket", s.host)).await.is_err());
    let mut receiver = s.ws(&tv, "tv").await;
    let mut sender = s.ws(&phone, "phone").await;
    s.ok(&tv, "/Sessions/Capabilities/Full", json!({"SupportsMediaControl":true,"SupportedCommands":["VolumeUp"]}))
        .await;
    let list = format!("/Sessions?controllableByUserId={}", Id::User(1).encode());
    let peers = s.get(&phone, &list).await;
    assert_eq!(peers[0]["DeviceId"], "tv");
    let path = format!("/Sessions/{}", peers[0]["Id"].as_str().unwrap());
    assert_eq!(s.get(&other, &list).await, json!([]));
    assert_eq!(s.post(&other, &format!("{path}/Playing/Pause"), Value::Null).await.status(), StatusCode::NOT_FOUND);
    s.ok(&phone, &format!("{path}/Playing/Seek?seekPositionTicks=123"), Value::Null).await;
    assert_eq!(recv(&mut receiver, "Playstate").await["SeekPositionTicks"], 123);
    s.ok(&phone, &format!("{path}/Command/VolumeUp"), Value::Null).await;
    assert_eq!(recv(&mut receiver, "GeneralCommand").await["Name"], "VolumeUp");
    let movie = Id::Movie(1).encode();
    s.ok(&phone, &format!("{path}/Playing?itemIds={movie}&playCommand=PlayNow"), Value::Null).await;
    assert_eq!(recv(&mut receiver, "Play").await["ItemIds"][0], movie);
    s.ok(&phone, &format!("{path}/Viewing?itemId={movie}"), Value::Null).await;
    let display = recv(&mut receiver, "GeneralCommand").await;
    assert_eq!(display["Name"], "DisplayContent");
    assert_eq!(display["Arguments"]["ItemId"], movie);
    s.ok(&tv, "/Sessions/Playing", json!({"ItemId":movie,"PositionTicks":10,"CanSeek":false})).await;
    s.ok(
        &tv,
        "/Sessions/Playing/Progress",
        json!({"ItemId":movie,"PositionTicks":15,"IsPaused":true,"IsMuted":true,"VolumeLevel":57}),
    )
    .await;
    sender
        .send(Message::Text(json!({"MessageType":"SessionsStart","Data":"0,1000"}).to_string().into()))
        .await
        .unwrap();
    let sessions = recv(&mut sender, "Sessions").await;
    let screen = sessions.as_array().unwrap().iter().find(|v| v["DeviceId"] == "tv").unwrap();
    assert_eq!(screen["NowPlayingItem"]["Name"], "Test Film");
    assert_eq!(screen["PlayState"]["IsPaused"], true);
    assert_eq!(screen["PlayState"]["IsMuted"], true);
    assert_eq!(screen["PlayState"]["VolumeLevel"], 57);
    assert_eq!(screen["PlayState"]["CanSeek"], false);
    s.ok(&tv, "/Sessions/Logout", Value::Null).await;
    assert_eq!(s.get(&phone, &list).await, json!([]));
}

#[tokio::test]
async fn syncplay_two_players_wait_and_follow_the_same_clock() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let b = s.token(2).await;
    let restricted = s.token(3).await;
    let mut first = s.ws(&a, "one").await;
    let mut second = s.ws(&b, "two").await;
    let group: Value = s.post(&a, "/SyncPlay/New", json!({"GroupName":"Movies"})).await.json().await.unwrap();
    assert_eq!(recv(&mut first, "SyncPlayGroupUpdate").await["Type"], "GroupJoined");
    let join = json!({"GroupId":group["GroupId"]});
    s.ok(&b, "/SyncPlay/Join", join.clone()).await;
    assert_eq!(recv(&mut second, "SyncPlayGroupUpdate").await["Type"], "GroupJoined");
    assert_eq!(recv(&mut first, "SyncPlayGroupUpdate").await["Type"], "UserJoined");
    let movie = Id::Movie(1).encode();
    s.ok(
        &a,
        "/SyncPlay/SetNewQueue",
        json!({"PlayingQueue":[movie,movie],"PlayingItemPosition":0,"StartPositionTicks":42}),
    )
    .await;
    let queue = recv(&mut first, "SyncPlayGroupUpdate").await;
    assert_eq!(queue, recv(&mut second, "SyncPlayGroupUpdate").await);
    assert_eq!(queue["Type"], "PlayQueue");
    let items = &queue["Data"]["Playlist"];
    assert_ne!(items[0]["PlaylistItemId"], items[1]["PlaylistItemId"]);
    assert_eq!(s.post(&restricted, "/SyncPlay/Join", join).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(s.get(&restricted, "/SyncPlay/List").await, json!([]));
    let path = format!("/SyncPlay/{}", group["GroupId"].as_str().unwrap());
    assert_eq!(s.get(&b, &path).await["GroupName"], "Movies");
    assert_eq!(
        s.client.get(s.url(&path)).header("X-Emby-Token", &restricted).send().await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    let current = json!({"PlaylistItemId":items[0]["PlaylistItemId"]});
    s.ok(&a, "/SyncPlay/Ready", current.clone()).await;
    assert_eq!(s.get(&b, "/SyncPlay/List").await[0]["State"], "Waiting");
    s.ok(&b, "/SyncPlay/Ready", current.clone()).await;
    let cmd = recv(&mut first, "SyncPlayCommand").await;
    assert_eq!(cmd, recv(&mut second, "SyncPlayCommand").await);
    assert_eq!(cmd["Command"], "Unpause");
    assert_eq!(cmd["PositionTicks"], 42);
    assert!(cmd["When"].as_str().unwrap() > cmd["EmittedAt"].as_str().unwrap());
    s.ok(&b, "/SyncPlay/Pause", Value::Null).await;
    assert_eq!(recv(&mut first, "SyncPlayCommand").await["Command"], "Pause");
    s.ok(&a, "/SyncPlay/Seek", json!({"PositionTicks":555})).await;
    assert_eq!(recv(&mut first, "SyncPlayCommand").await["PositionTicks"], 555);
    s.ok(&a, "/SyncPlay/Ready", current).await;
    s.ok(&b, "/SyncPlay/Leave", Value::Null).await;
    assert_eq!(recv(&mut first, "SyncPlayCommand").await["Command"], "Pause");
    s.ok(&a, "/SyncPlay/Stop", Value::Null).await;
    assert_eq!(recv(&mut first, "SyncPlayCommand").await["Command"], "Stop");
    s.ok(&a, "/SyncPlay/Leave", Value::Null).await;
    assert_eq!(s.get(&a, "/SyncPlay/List").await, json!([]));
}

async fn playlist(ws: &mut Socket) -> Value {
    loop {
        let update = recv(ws, "SyncPlayGroupUpdate").await;
        if update["Type"] == "PlayQueue" {
            return update["Data"].clone();
        }
    }
}

#[tokio::test]
async fn syncplay_edits_preserve_the_current_entry_and_disconnect_cleans_up() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let restricted = s.token(3).await;
    let mut ws = s.ws(&a, "one").await;
    let group: Value = s.post(&a, "/SyncPlay/New", json!({"GroupName":"Music"})).await.json().await.unwrap();
    s.ok(&restricted, "/SyncPlay/Join", json!({"GroupId":group["GroupId"]})).await;
    let movie = Id::Movie(1).encode();
    let data = json!({"PlayingQueue":[movie]});
    assert_eq!(s.post(&a, "/SyncPlay/SetNewQueue", data.clone()).await.status(), StatusCode::NOT_FOUND);
    s.ok(&restricted, "/SyncPlay/Leave", Value::Null).await;
    s.ok(&a, "/SyncPlay/SetNewQueue", data).await;
    let queue = playlist(&mut ws).await;
    assert_eq!(queue["Playlist"][0]["ItemId"], movie);
    let current = &queue["Playlist"][0]["PlaylistItemId"];
    s.ok(&a, "/SyncPlay/Ready", json!({"PlaylistItemId":current})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
    s.ok(&a, "/SyncPlay/Queue", json!({"Mode":"QueueNext","ItemIds":[movie]})).await;
    let queue = playlist(&mut ws).await;
    assert_eq!(queue["Reason"], "QueueNext");
    let second = &queue["Playlist"][1]["PlaylistItemId"];
    s.ok(&a, "/SyncPlay/MovePlaylistItem", json!({"PlaylistItemId":current,"NewIndex":1})).await;
    let moved = playlist(&mut ws).await;
    assert_eq!(moved["PlayingItemIndex"], 1);
    for mode in ["Shuffle", "Sorted"] {
        s.ok(&a, "/SyncPlay/SetShuffleMode", json!({"Mode":mode})).await;
        let queue = playlist(&mut ws).await;
        assert_eq!(queue["ShuffleMode"], mode);
        let index = queue["PlayingItemIndex"].as_u64().unwrap() as usize;
        assert_eq!(queue["Playlist"][index]["PlaylistItemId"], *current);
        if mode == "Sorted" {
            assert_eq!(queue["Playlist"], moved["Playlist"]);
        }
    }
    s.ok(&a, "/SyncPlay/SetRepeatMode", json!({"Mode":"RepeatAll"})).await;
    assert_eq!(playlist(&mut ws).await["RepeatMode"], "RepeatAll");
    s.ok(&a, "/SyncPlay/RemoveFromPlaylist", json!({"PlaylistItemIds":[second]})).await;
    let queue = playlist(&mut ws).await;
    assert_eq!(queue["Playlist"].as_array().unwrap().len(), 1);
    assert_eq!(queue["PlayingItemIndex"], 0);
    s.ok(&a, "/SyncPlay/Buffering", json!({"PlaylistItemId":current})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Pause");
    s.ok(&a, "/SyncPlay/SetIgnoreWait", json!({"IgnoreWait":true})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
    ws.close(None).await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while s.get(&a, "/SyncPlay/List").await != json!([]) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn syncplay_preserves_an_existing_paused_queue() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let mut ws = s.ws(&a, "tv").await;
    let movie = Id::Movie(1).encode();
    s.ok(
        &a,
        "/Sessions/Playing",
        json!({
            "ItemId":movie,"PositionTicks":1234,"IsPaused":true,"PlaylistItemId":"second",
            "NowPlayingQueue":[{"Id":movie,"PlaylistItemId":"first"},{"Id":movie,"PlaylistItemId":"second"}]
        }),
    )
    .await;
    s.post(&a, "/SyncPlay/New", json!({"GroupName":"Films"})).await.error_for_status().unwrap();
    let queue = playlist(&mut ws).await;
    assert_eq!(queue["PlayingItemIndex"], 1);
    assert_eq!(queue["StartPositionTicks"], 1234);
    let current = &queue["Playlist"][1]["PlaylistItemId"];
    s.ok(&a, "/SyncPlay/Ready", json!({"PlaylistItemId":current})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Pause");
    s.ok(&a, "/SyncPlay/Unpause", Value::Null).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
}

const CHANNEL: &str = "abc000000000";

async fn channel(s: &Server, url: &str) -> String {
    sqlx::raw_sql(
        "UPDATE users SET live=0 WHERE name='Eve';
        INSERT INTO sources (kind,name,url,streams) VALUES ('playlist','TV','',1);",
    )
    .execute(&s.app.db)
    .await
    .unwrap();
    sqlx::query("INSERT INTO channels (id,source_id,ord,num,name,url) VALUES (?,1,1,1,'News',?)")
        .bind(CHANNEL)
        .bind(url)
        .execute(&s.app.db)
        .await
        .unwrap();
    Id::Channel(CHANNEL.into()).encode()
}

#[tokio::test]
async fn live_syncplay_checks_every_viewer_and_channel() {
    let s = Server::start().await;
    let tv = channel(&s, "").await;
    let a = s.token(1).await;
    let b = s.token(2).await;
    let restricted = s.token(3).await;
    let mut ws = s.ws(&a, "tv").await;
    let group: Value = s.post(&a, "/SyncPlay/New", json!({"GroupName":"Game"})).await.json().await.unwrap();
    let join = json!({"GroupId":group["GroupId"]});
    s.ok(&restricted, "/SyncPlay/Join", join.clone()).await;
    let queue = json!({"PlayingQueue":[tv]});
    assert_eq!(s.post(&a, "/SyncPlay/SetNewQueue", queue.clone()).await.status(), StatusCode::NOT_FOUND);
    s.ok(&restricted, "/SyncPlay/Leave", Value::Null).await;
    let extra = json!({"ItemIds":[Id::Channel("cab000000000".into()).encode()]});
    assert_eq!(s.post(&a, "/SyncPlay/Queue", extra).await.status(), StatusCode::NOT_FOUND);
    s.ok(&a, "/SyncPlay/SetNewQueue", queue.clone()).await;
    let state = playlist(&mut ws).await;
    assert_eq!(state["Playlist"][0]["ItemId"], tv);
    assert_eq!(s.get(&restricted, "/SyncPlay/List").await, json!([]));
    assert_eq!(s.post(&restricted, "/SyncPlay/Join", join.clone()).await.status(), StatusCode::NOT_FOUND);
    s.ok(&b, "/SyncPlay/Join", join).await;
    let current = json!({"PlaylistItemId":state["Playlist"][0]["PlaylistItemId"]});
    s.ok(&a, "/SyncPlay/Ready", current.clone()).await;
    s.ok(&b, "/SyncPlay/Ready", current.clone()).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
    s.ok(&b, "/SyncPlay/Queue", json!({"ItemIds":[Id::Movie(1).encode()]})).await;
    assert_eq!(playlist(&mut ws).await["Playlist"].as_array().unwrap().len(), 2);
    s.ok(&b, "/SyncPlay/NextItem", current).await;
    assert_eq!(playlist(&mut ws).await["PlayingItemIndex"], 1);
    sqlx::query("UPDATE channels SET stale=1").execute(&s.app.db).await.unwrap();
    assert_eq!(s.post(&a, "/SyncPlay/SetNewQueue", queue).await.status(), StatusCode::NOT_FOUND);
}

async fn open_channel(s: &Server, token: &str, tv: &str) -> (String, f64, String) {
    let pb: Value = s
        .post(token, &format!("/Items/{tv}/PlaybackInfo"), json!({"StartTimeTicks":0}))
        .await
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let url = pb["MediaSources"][0]["TranscodingUrl"].as_str().unwrap();
    let master = s.client.get(s.url(url)).send().await.unwrap().error_for_status().unwrap().text().await.unwrap();
    let path = master.lines().last().unwrap();
    let at = path.split_once("?at=").unwrap().1.parse::<f64>().unwrap();
    let media = s.client.get(s.url(&format!("/Videos/{tv}/{path}"))).send().await.unwrap().error_for_status().unwrap();
    let base = media.url().clone();
    let playlist = media.text().await.unwrap();
    let segment = playlist.lines().find(|s| s.ends_with(".m4s")).unwrap();
    let bytes = s
        .client
        .get(base.join(segment).unwrap())
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert!(!bytes.is_empty());
    (pb["PlaySessionId"].as_str().unwrap().to_owned(), at, playlist)
}

#[tokio::test]
#[ignore = "requires ffmpeg with libx264 and ffprobe"]
async fn live_syncplay_late_join_uses_the_same_broadcast_time() {
    use crate::tuner::{self, Why};
    let s = Server::start().await;
    // Serve a burst of test video over a single open connection, like an IPTV provider.
    let clip = tokio::process::Command::new(&s.app.cfg.ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x90:rate=24",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=r=48000:cl=stereo",
            "-t",
            "55",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-g",
            "24",
            "-c:a",
            "aac",
            "-f",
            "mpegts",
            "pipe:1",
        ])
        .output()
        .await
        .unwrap();
    assert!(clip.status.success());
    let bytes = axum::body::Bytes::from(clip.stdout);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tv = channel(&s, &format!("http://{}/tv.ts", listener.local_addr().unwrap())).await;
    let source = axum::Router::new().route(
        "/tv.ts",
        axum::routing::get(move || async move {
            axum::body::Body::from_stream(
                futures::stream::once(async move { Ok::<_, std::io::Error>(bytes) }).chain(futures::stream::pending()),
            )
        }),
    );
    let provider = tokio::spawn(async move {
        axum::serve(listener, source).await.unwrap();
    });
    let tuned = tuner::tune(&s.app, CHANNEL, Why::View).await.unwrap();
    tuned.tuner.ready(50.0).await.unwrap();
    let a = s.token(1).await;
    let b = s.token(2).await;
    let mut host = s.ws(&a, "host").await;
    let mut guest = s.ws(&b, "guest").await;
    let (ps, start, first) = open_channel(&s, &a, &tv).await;
    assert!(start > tuned.tuner.window().from + 10.0);
    s.ok(&a, "/Sessions/Playing", json!({"ItemId":tv,"PlaySessionId":ps,"PositionTicks":30000000,"IsPaused":true}))
        .await;
    let group: Value = s.post(&a, "/SyncPlay/New", json!({"GroupName":"News"})).await.json().await.unwrap();
    let q = playlist(&mut host).await;
    let current = json!({"PlaylistItemId":q["Playlist"][0]["PlaylistItemId"]});
    s.ok(&a, "/SyncPlay/Ready", current.clone()).await;
    assert_eq!(recv(&mut host, "SyncPlayCommand").await["Command"], "Pause");
    s.ok(&b, "/SyncPlay/Join", json!({"GroupId":group["GroupId"]})).await;
    assert_eq!(playlist(&mut guest).await["StartPositionTicks"], 30000000);
    let (_, at, second) = open_channel(&s, &b, &tv).await;
    assert!((at - start - 3.0).abs() < 0.002);
    assert!(first.contains("TIME-OFFSET=0.000,") && second.contains("TIME-OFFSET=3.000,"), "{first}\n{second}");
    assert_eq!(s.app.plays.watching(CHANNEL), 2);
    assert_eq!(tuner::used(&s.app).await.get(&1), Some(&1));
    s.ok(&b, "/SyncPlay/Ready", current.clone()).await;
    assert_eq!(recv(&mut host, "SyncPlayCommand").await, recv(&mut guest, "SyncPlayCommand").await);
    s.ok(&b, "/SyncPlay/Seek", json!({"PositionTicks":i64::MAX})).await;
    let seek = recv(&mut host, "SyncPlayCommand").await;
    assert_eq!(seek, recv(&mut guest, "SyncPlayCommand").await);
    assert_eq!(seek["Command"], "Seek");
    let target = seek["PositionTicks"].as_i64().unwrap();
    assert!(target > 30000000 && target < 550000000);
    // A player may reopen its original URL, still carrying StartTimeTicks=0.
    s.ok(&a, "/SyncPlay/Seek", json!({"PositionTicks":10000000})).await;
    let reload = s
        .client
        .get(s.url(&format!("/Videos/{tv}/live.m3u8?PlaySessionId={ps}&StartTimeTicks=0")))
        .header("X-Emby-Token", &a)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .text()
        .await
        .unwrap();
    let resumed = reload.lines().last().unwrap().split_once("?at=").unwrap().1.parse::<f64>().unwrap();
    assert!((resumed - start - 1.0).abs() < 0.002);
    assert_eq!(s.app.plays.watching(CHANNEL), 2);
    // The native player measures positions in seconds on the tuner timeline.
    let mako = s.token(1).await;
    let path = format!("/together/{}", group["GroupId"].as_str().unwrap());
    let view = s.native(&mako, &format!("{path}/listen"), json!({"me":"tablet"})).await;
    let position = view["position"].as_f64().unwrap();
    assert!((position - resumed).abs() < 0.002);
    let play = s
        .native(
            &mako,
            "/play",
            json!({"kind":"channel","id":CHANNEL,"start":position,
        "caps":{"video":["h264"],"audio":["aac"],"containers":["mp4"]}}),
        )
        .await;
    assert!((play["start"].as_f64().unwrap() - resumed).abs() < 0.002, "Mako {} vs group {resumed}", play["start"]);
    s.native(&mako, &path, json!({"me":"tablet","do":"seek","to":position+1.0})).await;
    // Skip the last command from the Jellyfin host, then read the native seek.
    assert_eq!(recv(&mut guest, "SyncPlayCommand").await["PositionTicks"], 10000000);
    let to = recv(&mut guest, "SyncPlayCommand").await["PositionTicks"].as_i64().unwrap();
    assert!(to.abs_diff(20000000) < 10);
    s.native(&mako, &format!("{path}/leave"), json!({"me":"tablet"})).await;

    // Start in Mako, then join in Jellyfin, maintaining exactly the same instant.
    let group =
        s.native(&mako, "/together", json!({"kind":"channel","id":CHANNEL,"position":position,"playing":false})).await;
    s.native(&mako, &format!("/together/{}/listen", group["code"].as_str().unwrap()), json!({"me":"tablet"})).await;
    s.ok(&b, "/SyncPlay/Join", json!({"GroupId":group["code"]})).await;
    let (_, guest_at, _) = open_channel(&s, &b, &tv).await;
    assert!((guest_at - position).abs() < 0.002);
    crate::stream::end_all(&s.app).await;
    provider.abort();
}

impl Server {
    async fn mako(&self, token: &str, path: &str, data: Value) -> reqwest::Response {
        let url = format!("http://{}/api{path}", self.host);
        let request = if data.is_null() { self.client.get(url) } else { self.client.post(url).json(&data) };
        request.bearer_auth(token).send().await.unwrap()
    }
    async fn native(&self, token: &str, path: &str, data: Value) -> Value {
        self.mako(token, path, data).await.error_for_status().unwrap().json().await.unwrap()
    }
}

#[tokio::test]
async fn native_syncplay_without_bridge() {
    let s = Server::start().await;
    let mut settings = s.app.settings();
    settings.jellyfin = false;
    s.app.save_settings(settings).await.unwrap();
    let a = s.token(1).await;
    let b = s.token(2).await;
    let eve = s.token(3).await;
    let code = s.native(&a, "/together", json!({"kind":"movie","id":1,"position":45,"playing":false})).await["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/together/{code}");
    let listen = format!("{path}/listen");
    let host = s.native(&a, &listen, json!({"me":"a"})).await;
    assert_eq!(host["position"], 45.0);
    assert_eq!(s.native(&eve, "/together", Value::Null).await, json!([]));
    assert_eq!(s.mako(&eve, &listen, json!({"me":"x"})).await.status(), StatusCode::NOT_FOUND);
    let view = s.native(&b, &listen, json!({"me":"b"})).await;
    assert_eq!(view["people"].as_array().unwrap().len(), 2);
    assert_eq!(s.mako(&eve, &path, json!({"me":"a","do":"play"})).await.status(), StatusCode::NOT_FOUND);
    s.native(&a, &path, json!({"me":"a","do":"play","seen":1,"ready":true})).await;
    let waiting = s.native(&b, &path, json!({"me":"b","do":"seek","to":70})).await;
    assert_eq!(waiting["moving"], false);
    let ready = s.native(&a, &path, json!({"me":"a","seen":waiting["moved"],"ready":true})).await;
    assert_eq!(ready["waiting"], json!([view["you"]]));
    let running = s.native(&b, &path, json!({"me":"b","seen":waiting["moved"],"ready":true})).await;
    assert_eq!(running["moving"], true);
    assert_eq!(running["position"], 70.0);
    let buffering = json!({"me":"b","seen":waiting["moved"],"ready":false});
    assert_eq!(s.native(&b, &path, buffering.clone()).await["moving"], false);
    {
        let mut hub = s.app.jellyfin.hub.lock().unwrap();
        let group = hub.groups.get_mut(&code).unwrap();
        group.timeout(std::time::Instant::now() + Duration::from_secs(21));
    }
    // Still buffering after the timeout. The next heartbeat must not pause the group again.
    assert_eq!(s.native(&b, &path, buffering).await["moving"], true);
    s.native(&a, &format!("{path}/leave"), json!({"me":"a"})).await;
    s.native(&b, &format!("{path}/leave"), json!({"me":"b"})).await;
    assert_eq!(s.native(&a, "/together", Value::Null).await, json!([]));
}

#[tokio::test]
async fn native_syncplay_shares_controls_with_jellyfin() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let b = s.token(2).await;
    let tv = channel(&s, "").await;
    let mut ws = s.ws(&b, "tv").await;
    let code = s.native(&a, "/together", json!({"kind":"movie","id":1,"position":120})).await["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/together/{code}");
    let listen = format!("{path}/listen");
    s.native(&a, &listen, json!({"me":"web"})).await;
    s.native(&a, &path, json!({"me":"web","seen":1,"ready":true})).await;
    assert_eq!(s.get(&b, "/SyncPlay/List").await[0]["GroupId"], code);
    s.ok(&b, "/SyncPlay/Join", json!({"GroupId":code})).await;
    let q = playlist(&mut ws).await;
    assert_eq!(q["Playlist"][0]["ItemId"], Id::Movie(1).encode());
    s.ok(&b, "/SyncPlay/Ready", json!({"PlaylistItemId":q["Playlist"][0]["PlaylistItemId"]})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
    let paused = s.native(&a, &path, json!({"me":"web","do":"pause","ready":true,"seen":1})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Pause");
    let (view, ()) = tokio::join!(
        s.native(&a, &listen, json!({"me":"web","rev":paused["rev"]})),
        s.ok(&b, "/SyncPlay/Seek", json!({"PositionTicks":425000000}))
    );
    assert_eq!(view["position"], 42.5);
    assert_eq!(view["moving"], false);
    s.native(&a, &path, json!({"me":"web","do":"open","kind":"channel","id":CHANNEL})).await;
    assert_eq!(playlist(&mut ws).await["Playlist"][0]["ItemId"], tv);
    s.native(&a, &format!("{path}/leave"), json!({"me":"web"})).await;
    assert_eq!(s.native(&a, "/together", Value::Null).await[0]["id"], CHANNEL);
    let home = s.native(&a, "/home", Value::Null).await;
    assert_eq!(home["rows"][0]["items"][0]["together"]["id"], CHANNEL);
    assert_eq!(home["rows"][0]["items"][0]["title"], "News");
    let joined = s.native(&a, &listen, json!({"me":"phone"})).await;
    assert_eq!(joined["kind"], "channel");
    let home = s.native(&a, "/home", Value::Null).await;
    assert!(!home["rows"].as_array().unwrap().iter().any(|r| r["id"] == "together"));
}

#[tokio::test]
async fn native_syncplay_only_shares_finished_recordings_with_permitted_viewers() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let b = s.token(2).await;
    let eve = s.token(3).await;
    sqlx::query(
        "INSERT INTO recordings (id, channel_id, channel, title, sub, descr, genre, start, stop, state, library_id)
        VALUES (1, ?, 'News', 'Morning edition', '', '', '', 1, 2, 'recording', 1)",
    )
    .bind(CHANNEL)
    .execute(&s.app.db)
    .await
    .unwrap();
    let recording = json!({"kind":"recording","id":1,"position":12,"playing":false});
    assert_eq!(s.mako(&a, "/together", recording.clone()).await.status(), StatusCode::NOT_FOUND);
    sqlx::query("UPDATE recordings SET state='done' WHERE id=1").execute(&s.app.db).await.unwrap();
    let group = s.native(&a, "/together", recording).await;
    let path = format!("/together/{}", group["code"].as_str().unwrap());
    let listen = format!("{path}/listen");
    let home = s.native(&b, "/home", Value::Null).await;
    let card = &home["rows"][0]["items"][0];
    assert_eq!(card["title"], "Morning edition");
    assert_eq!(card["together"]["kind"], "recording");
    assert_eq!(s.native(&eve, "/together", Value::Null).await, json!([]));
    assert_eq!(s.mako(&eve, &listen, json!({"me":"tv"})).await.status(), StatusCode::NOT_FOUND);
    let view = s.native(&b, &listen, json!({"me":"tv"})).await;
    assert_eq!(view["position"], 12.0);
    // Numeric movie and recording IDs can coincide. Ignore stale movie controls.
    let stale = s.native(&b, &path, json!({"me":"tv","do":"seek","to":35,"on":1,"onKind":"movie"})).await;
    assert_eq!(stale["position"], 12.0);
}

#[tokio::test]
async fn signing_out_revokes_only_that_viewer_in_a_mixed_group() {
    let s = Server::start().await;
    let a = s.token(1).await;
    let b = s.token(2).await;
    let mut ws = s.ws(&b, "tv").await;
    let group = s.native(&a, "/together", json!({"kind":"movie","id":1,"position":90})).await;
    let path = format!("/together/{}", group["code"].as_str().unwrap());
    let listen = format!("{path}/listen");
    s.native(&a, &listen, json!({"me":"phone"})).await;
    s.ok(&b, "/SyncPlay/Join", json!({"GroupId":group["code"]})).await;
    let q = playlist(&mut ws).await;
    s.ok(&b, "/SyncPlay/Ready", json!({"PlaylistItemId":q["Playlist"][0]["PlaylistItemId"]})).await;
    // The TV was waiting for the phone. Signing out on the phone should release that wait.
    s.native(&a, "/logout", json!({})).await;
    assert_eq!(recv(&mut ws, "SyncPlayCommand").await["Command"], "Unpause");
    assert_eq!(s.get(&b, "/SyncPlay/List").await[0]["Participants"], json!(["Bob"]));
    assert_eq!(s.mako(&a, &listen, json!({"me":"phone"})).await.status(), StatusCode::UNAUTHORIZED);
    s.ok(&b, "/Sessions/Logout", Value::Null).await;
    let other = s.token(1).await;
    assert_eq!(s.native(&other, "/together", Value::Null).await, json!([]));
}
