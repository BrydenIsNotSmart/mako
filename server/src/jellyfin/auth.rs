//! Jellyfin authentication, authorization header parsing, system info, and user DTOs.
use std::sync::Arc;

use axum::{Json, extract::{FromRequestParts, Path, RawQuery, State}, http::{HeaderMap, StatusCode, header, request::Parts}, response::IntoResponse};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{app::{App, E, R, S}, auth::{self, Origin, User}};
use super::items::Params;
use super::ids::{self, Id};

/// Compatibility target for client APIs, from Jellyfin's stable OpenAPI spec.
pub const JF_VERSION: &str = "12.4.0";
pub const JF_PRODUCT: &str = "Jellyfin Server";

/// Parsed `MediaBrowser` / `Emby` authorization header metadata.
#[derive(Clone, Debug, Default)]
pub struct ClientInfo {
    pub client: String,
    pub device: String,
    pub device_id: String,
    pub version: String,
    pub token: Option<String>,
}

pub fn parse_auth_header(h: &HeaderMap) -> ClientInfo {
    let mut info = ClientInfo::default();
    let raw = h.get(header::AUTHORIZATION)
        .filter(|v| v.to_str().is_ok_and(|s| s.to_ascii_lowercase().starts_with("mediabrowser ")))
        .or_else(|| h.get("x-emby-authorization"))
        .or_else(|| h.get(header::AUTHORIZATION))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let rest = raw.trim().split_once(char::is_whitespace)
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("MediaBrowser") || scheme.eq_ignore_ascii_case("Emby"))
        .map_or(raw, |(_, rest)| rest).trim();
    // Parse comma-separated Key="Value" or Key=Value pairs.
    let mut s = rest;
    while !s.is_empty() {
        s = s.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
        let Some((k, after)) = s.split_once('=') else { break };
        let k = k.trim().to_ascii_lowercase();
        let after = after.trim_start();
        let (v, next) = if let Some(q) = after.strip_prefix('"') {
            match q.find('"') { Some(i) => (&q[..i], &q[i + 1..]), None => (q, "") }
        } else {
            match after.find(',') { Some(i) => (after[..i].trim(), &after[i + 1..]), None => (after.trim(), "") }
        };
        let v = percent_decode(v);
        match k.as_str() {
            "client" => info.client = v,
            "device" => info.device = v,
            "deviceid" => info.device_id = v,
            "version" => info.version = v,
            "token" if !v.is_empty() => info.token = Some(v),
            _ => {}
        }
        s = next;
    }
    if info.token.is_none() {
        info.token = h.get("x-emby-token")
            .or_else(|| h.get("x-mediabrowser-token"))
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| raw.strip_prefix("Bearer ").map(str::to_string));
    }
    info
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(hi), Some(lo)) = (hex_val(b[i + 1]), hex_val(b[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn hex_val(b: u8) -> Option<u8> {
    match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10), b'A'..=b'F' => Some(b - b'A' + 10), _ => None }
}

fn query_token(query: Option<&str>) -> Option<String> {
    let q = query?;
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        if k.eq_ignore_ascii_case("api_key") || k.eq_ignore_ascii_case("apikey") || k.eq_ignore_ascii_case("token") {
            let v = percent_decode(v);
            if !v.is_empty() { return Some(v); }
        }
    }
    None
}

/// Authenticated Jellyfin user + client header metadata.
pub struct JfUser {
    pub user: User,
    pub client: ClientInfo,
    pub from: Origin,
}

impl FromRequestParts<Arc<App>> for JfUser {
    type Rejection = E;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        let no = || E(StatusCode::UNAUTHORIZED, "Unauthorized".into());
        let mut client = parse_auth_header(&p.headers);
        let tok = client.token.clone()
            .or_else(|| query_token(p.uri.query()))
            .ok_or_else(no)?;
        client.token = Some(tok.clone());
        let from = Origin::from_request_parts(p, app).await?;
        let user = auth::session_user(app, &tok, from).await?;
        Ok(JfUser { user, client, from })
    }
}

/// Optional Jellyfin user (used for endpoints like Images or Streams that may be called without a token).
pub struct JfUserOpt(pub Option<JfUser>);

impl FromRequestParts<Arc<App>> for JfUserOpt {
    type Rejection = E;
    async fn from_request_parts(p: &mut Parts, app: &Arc<App>) -> R<Self> {
        Ok(JfUserOpt(JfUser::from_request_parts(p, app).await.ok()))
    }
}

pub fn user_dto(app: &App, u: &User) -> Value {
    let uid = Id::User(u.id).encode();
    let sid = ids::server_id(app);
    let policy = json!({
        "IsAdministrator": u.admin,
        "IsHidden": false,
        "IsDisabled": u.paused,
        "EnableCollectionManagement": false,
        "EnableSubtitleManagement": false,
        "EnableLyricManagement": false,
        "EnablePublicSharing": false,
        "LoginAttemptsBeforeLockout": 0,
        "RemoteClientBitrateLimit": i64::from(app.settings().remote_kbps) * 1000,
        "EnableUserPreferenceAccess": true,
        "EnableRemoteControlOfOtherUsers": false,
        "EnableSharedDeviceControl": false,
        "EnableRemoteAccess": u.remote || u.admin,
        "EnableLiveTvManagement": false,
        "EnableLiveTvAccess": u.live || u.admin,
        "EnableMediaPlayback": true,
        "EnableAudioPlaybackTranscoding": true,
        "EnableVideoPlaybackTranscoding": true,
        "EnablePlaybackRemuxing": true,
        "ForceRemoteSourceTranscoding": false,
        "EnableContentDeletion": false,
        "EnableContentDownloading": u.download || u.admin,
        "EnableSyncTranscoding": false,
        "EnableMediaConversion": false,
        "EnableAllDevices": true,
        "EnableAllChannels": true,
        "EnableAllFolders": u.admin || u.libraries.is_none(),
        "EnabledFolders": u.libs().unwrap_or_default().into_iter().map(|id| Id::Library(id).encode()).collect::<Vec<_>>(),
        "InvalidLoginAttemptCount": 0,
        "MaxActiveSessions": u.streams,
        "AuthenticationProviderId": "Jellyfin.Server.Implementations.Users.DefaultAuthenticationProvider",
        "PasswordResetProviderId": "Jellyfin.Server.Implementations.Users.DefaultPasswordResetProvider",
        "SyncPlayAccess": "CreateAndJoinGroups"
    });
    let mut v = json!({
        "Name": u.name,
        "ServerId": sid,
        "Id": uid,
        "HasPassword": true,
        "HasConfiguredPassword": true,
        "HasConfiguredEasyPassword": false,
        "EnableAutoLogin": false,
        "Configuration": {
            "PlayDefaultAudioTrack": true,
            "SubtitleLanguagePreference": "",
            "DisplayMissingEpisodes": false,
            "GroupedFolders": [],
            "SubtitleMode": "Default",
            "DisplayCollectionsView": true,
            "EnableLocalPassword": false,
            "OrderedViews": [],
            "LatestItemsExcludes": [],
            "MyMediaExcludes": [],
            "HidePlayedInLatest": true,
            "RememberAudioSelections": true,
            "RememberSubtitleSelections": true,
            "EnableNextEpisodeAutoPlay": true
        },
        "Policy": policy
    });
    if u.face.starts_with("photo:") {
        v["PrimaryImageTag"] = json!(ids::image_tag(&u.face));
    }
    v
}

pub(super) fn default_play_state() -> Value {
    json!({"CanSeek":true, "IsPaused":false, "IsMuted":false, "PlaybackOrder":"Default", "RepeatMode":"RepeatNone"})
}

pub(super) fn session_dto(app: &App, u: &User, c: &ClientInfo, from: Origin, id: &str) -> Value {
    let device_name = if !c.device.is_empty() { c.device.clone() } else { u.device.clone() };
    let client_name = if !c.client.is_empty() { c.client.clone() } else { "Jellyfin Client".into() };
    let device_id = if !c.device_id.is_empty() { c.device_id.clone() } else { format!("mako-session-{}", u.session) };
    json!({
        "Id": id,
        "AdditionalUsers": [],
        "NowPlayingQueue": [],
        "UserId": Id::User(u.id).encode(),
        "UserName": u.name,
        "Client": client_name,
        "LastActivityDate": ids::iso_time(crate::app::now()),
        "LastPlaybackCheckIn": ids::iso_time(crate::app::now()),
        "DeviceName": device_name,
        "DeviceId": device_id,
        "ApplicationVersion": if c.version.is_empty() { "1.0.0" } else { &c.version },
        "IsActive": true,
        "SupportsMediaControl": false,
        "SupportsRemoteControl": false,
        "HasCustomDeviceName": false,
        "ServerId": ids::server_id(app),
        "RemoteEndPoint": from.ip.to_string(),
        "PlayableMediaTypes": ["Audio", "Video"],
        "SupportedCommands": [],
        "PlayState": default_play_state()
    })
}

/* ---------- Handlers ---------- */

pub fn local_address(app: &App) -> String {
    let s = app.settings();
    let host = crate::remote::lan_ip().map(|i| i.to_string()).unwrap_or_else(|| "127.0.0.1".into());
    if s.jellyfin_port > 0 && app.jellyfin.error().is_none() {
        format!("http://{host}:{}", s.jellyfin_port)
    } else {
        format!("http://{host}:{}/jellyfin", app.cfg.port)
    }
}

pub async fn system_info_public(State(app): S) -> Json<Value> {
    let s = app.settings();
    Json(json!({
        "LocalAddress": local_address(&app),
        "ServerName": s.name,
        "Version": JF_VERSION,
        "ProductName": JF_PRODUCT,
        "OperatingSystem": std::env::consts::OS,
        "Id": ids::server_id(&app),
        "StartupWizardCompleted": true
    }))
}

pub async fn system_info(State(app): S, _u: JfUser) -> Json<Value> {
    let s = app.settings();
    Json(json!({
        "LocalAddress": local_address(&app),
        "ServerName": s.name,
        "Version": JF_VERSION,
        "ProductName": JF_PRODUCT,
        "OperatingSystem": std::env::consts::OS,
        "OperatingSystemDisplayName": std::env::consts::OS,
        "Id": ids::server_id(&app),
        "StartupWizardCompleted": true,
        "HasPendingRestart": false,
        "IsShuttingDown": false,
        "SupportsLibraryMonitor": true,
        "WebSocketPortNumber": if s.jellyfin_port > 0 && app.jellyfin.error().is_none() { s.jellyfin_port } else { app.cfg.port },
        "CanSelfRestart": false,
        "CanLaunchWebBrowser": false,
        "HasUpdateAvailable": false,
        "EncoderLocation": "System",
        "SystemArchitecture": std::env::consts::ARCH
    }))
}

pub async fn system_ping(headers: HeaderMap) -> axum::response::Response {
    if headers.get(header::ACCEPT).and_then(|h| h.to_str().ok()).is_some_and(|h| h.contains("application/json")) {
        Json(JF_PRODUCT).into_response()
    } else {
        JF_PRODUCT.into_response()
    }
}
pub async fn health() -> &'static str { "Healthy" }
pub async fn system_endpoint(from: Origin) -> Json<Value> {
    Json(json!({ "IsLocal": from.local, "IsInNetwork": from.local }))
}
pub async fn branding() -> Json<Value> {
    Json(json!({ "LoginDisclaimer": "", "CustomCss": "", "SplashscreenEnabled": false }))
}
pub async fn branding_css() -> &'static str { "" }
pub async fn quick_connect_enabled() -> Json<bool> { Json(true) }

fn quick_result(c: &ClientInfo, code: &str, secret: &str, created: i64, authorized: bool) -> Json<Value> {
    Json(json!({ "Authenticated": authorized, "Secret": secret, "Code": code,
        "DeviceId": c.device_id, "DeviceName": c.device, "AppName": c.client,
        "AppVersion": c.version, "DateAdded": ids::iso_time(created) }))
}

pub async fn initiate(State(app): S, from: Origin, headers: HeaderMap) -> R<Json<Value>> {
    let mut client = parse_auth_header(&headers);
    client.token = None;
    let (code, secret, created) = auth::begin_link(&app, from, device(&client), Some(client.clone()))?;
    Ok(quick_result(&client, &code, &secret, created, false))
}

pub async fn connect(State(app): S, RawQuery(raw): RawQuery) -> R<Json<Value>> {
    let params = Params::parse(raw.as_deref());
    let secret = params.get("secret").ok_or_else(E::not_found)?;
    let (client, code, created, user) = auth::quick_link(&app, secret, false)?;
    Ok(quick_result(&client, &code, secret, created, user.is_some()))
}

pub async fn authorize(State(app): S, u: JfUser, RawQuery(raw): RawQuery) -> R<Json<bool>> {
    let p = Params::parse(raw.as_deref());
    if let Some(uid) = p.get("userid") && Id::decode(uid) != Some(Id::User(u.user.id)) {
        return Err(E::denied("Only your own account can approve this sign-in."));
    }
    match auth::approve_link(&app, &u.user, p.get("code").unwrap_or_default(), true) {
        Ok(_) => Ok(Json(true)),
        Err(E(StatusCode::BAD_REQUEST, _)) => Ok(Json(false)),
        Err(e) => Err(e),
    }
}

#[derive(Deserialize)]
pub struct QuickSecret { #[serde(alias = "Secret")] secret: String }

pub async fn exchange(State(app): S, from: Origin, Json(b): Json<QuickSecret>) -> R<Json<Value>> {
    let (client, _, _, user) = auth::quick_link(&app, &b.secret, true)?;
    let uid = user.ok_or_else(|| E(StatusCode::UNAUTHORIZED, "Approval is pending.".into()))?;
    sign_in(&app, uid, client, from).await
}

pub async fn display_prefs(_u: JfUser, Path(id): Path<String>) -> Json<Value> {
    Json(json!({ "Id": id, "SortBy": "SortName", "SortOrder": "Ascending", "CustomPrefs": {},
        "RememberIndexing": false, "RememberSorting": false, "PrimaryImageHeight": 250, "PrimaryImageWidth": 250,
        "ScrollDirection": "Vertical", "ShowBackdrop": true, "ShowSidebar": false }))
}
pub async fn ok_no_content(_u: JfUser) -> StatusCode { StatusCode::NO_CONTENT }

pub async fn users_public(State(app): S, from: Origin) -> R<Json<Value>> {
    let s = app.settings();
    if !from.local || !s.show_names { return Ok(Json(json!([]))); }
    let users: Vec<User> = sqlx::query_as(&format!("SELECT {} FROM users u ORDER BY u.id", auth::COLS)).fetch_all(&app.db).await?;
    Ok(Json(json!(users.iter().map(|u| user_dto(&app, u)).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
pub struct AuthByName {
    #[serde(alias = "Username", alias = "UserName", alias = "userName")]
    username: String,
    #[serde(default, alias = "Pw", alias = "Password", alias = "password")]
    pw: String,
}

pub async fn authenticate_by_name(State(app): S, from: Origin, headers: HeaderMap, Json(b): Json<AuthByName>) -> R<Json<Value>> {
    let wrong = || E(StatusCode::UNAUTHORIZED, "Invalid username or password.".into());
    let name = b.username.trim();
    if name.is_empty() || name.chars().count() > 32 { return Err(wrong()); }
    let who = auth::whose(from.ip); let keys = [format!("ip:{who}"), format!("name:{}:{who}", name.to_lowercase())];
    for k in &keys { app.auth.attempt(k)?; }
    let row: Option<(i64, String)> = sqlx::query_as("SELECT id, hash FROM users WHERE name = ?").bind(name).fetch_optional(&app.db).await?;
    let (id, hash) = row.unzip();
    if !auth::verify(b.pw, hash).await? { return Err(wrong()); }
    for k in &keys { app.auth.clear(k); }
    sign_in(&app, id.unwrap(), parse_auth_header(&headers), from).await
}

fn device(c: &ClientInfo) -> auth::Device {
    let device = match (c.client.as_str(), c.device.as_str()) {
        ("", "") => "Jellyfin Client".into(),
        (cl, "") => cl.into(),
        ("", d) => d.into(),
        (cl, d) if d.to_lowercase().contains(&cl.to_lowercase()) => d.into(),
        (cl, d) => format!("{cl} ({d})"),
    };
    let platform = if c.device.to_lowercase().contains("tv") || c.client.to_lowercase().contains("tv") {
        "tv"
    } else if c.client.to_lowercase().contains("web") || c.device.to_lowercase().contains("chrome") || c.device.to_lowercase().contains("firefox") || c.device.to_lowercase().contains("safari") {
        "web"
    } else if c.device.to_lowercase().contains("mac") || c.device.to_lowercase().contains("windows") || c.device.to_lowercase().contains("linux") {
        "desktop"
    } else {
        "phone"
    };
    auth::Device { device, platform: platform.into() }
}

async fn sign_in(app: &App, id: i64, mut c: ClientInfo, from: Origin) -> R<Json<Value>> {
    let d = device(&c);
    let (token, u) = auth::create_session(app, id, &d.device, &d.platform, from).await?;
    c.token = Some(token.clone());
    let session = super::sessions::register(app, &u, &c, from);
    Ok(Json(json!({
        "User": user_dto(&app, &u),
        "SessionInfo": session,
        "AccessToken": token,
        "ServerId": ids::server_id(&app)
    })))
}

pub async fn user_me(State(app): S, u: JfUser) -> Json<Value> {
    Json(user_dto(&app, &u.user))
}

pub async fn user_by_id(State(app): S, u: JfUser, Path(id): Path<String>) -> R<Json<Value>> {
    match Id::decode(&id) {
        Some(Id::User(uid)) if uid == u.user.id => Ok(Json(user_dto(&app, &u.user))),
        Some(Id::User(uid)) if u.user.admin => {
            let target: User = sqlx::query_as(&format!("SELECT {} FROM users u WHERE u.id = ?", auth::COLS))
                .bind(uid).fetch_optional(&app.db).await?.ok_or_else(E::not_found)?;
            Ok(Json(user_dto(&app, &target)))
        }
        _ => Err(E::not_found()),
    }
}

pub async fn sessions_logout(State(app): S, u: JfUser) -> R<impl IntoResponse> {
    sqlx::query("DELETE FROM sessions WHERE id = ?").bind(u.user.session).execute(&app.db).await?;
    app.controls.forget(u.user.session); crate::stream::end_session(&app, u.user.session).await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn localization_cultures() -> Json<Value> {
    Json(json!([{ "Name": "English", "DisplayName": "English", "TwoLetterISOLanguageName": "en", "ThreeLetterISOLanguageName": "eng", "ThreeLetterISOLanguageNames": ["eng"] }]))
}
pub async fn localization_countries() -> Json<Value> {
    Json(json!([{ "Name": "US", "DisplayName": "United States", "TwoLetterISORegionName": "US", "ThreeLetterISORegionName": "USA" }]))
}
pub async fn localization_options() -> Json<Value> {
    Json(json!([{ "Name": "English", "Value": "en-us" }]))
}
