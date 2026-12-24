use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Video { pub codec: String, pub width: i64, pub height: i64, pub bits: i64, pub hdr: bool, pub interlaced: bool, pub fps: f64, pub level: i64, pub profile: String }
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Audio { pub codec: String, pub channels: i64, pub lang: String, pub title: String, pub default: bool }
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Subtitle { pub codec: String, pub lang: String, pub title: String, pub default: bool, pub forced: bool, pub text: bool }
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Chapter { pub start: f64, pub end: f64, pub title: String }
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Probe { pub format: String, pub duration: f64, /// Many .ts files do not start at zero
    pub start: f64, pub kbps: i64, pub video: Option<Video>, pub audio: Vec<Audio>, pub subs: Vec<Subtitle>, pub chapters: Vec<Chapter> }

pub fn is_text_sub(codec: &str) -> bool { matches!(codec, "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text" | "ttml") }

pub async fn file(ffprobe: &str, path: &Path) -> anyhow::Result<Probe> {
    let mut c = Command::new(ffprobe);
    c.args(["-v", "error", "-show_format", "-show_streams", "-show_chapters", "-of", "json", "-i"]).arg(path);
    run(c, 60).await
}
/// Network streams only ever get network protocols, so a playlist cannot point ffmpeg at local files.
pub const NET: &str = "http,https,tcp,tls,crypto,udp,rtp,rtsp,hls,data";
pub fn net_args(ua: &str, referer: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-protocol_whitelist", NET].map(String::from).into();
    if !ua.is_empty() { a.extend(["-user_agent".into(), ua.into()]); }
    if !referer.is_empty() { a.extend(["-headers".into(), format!("Referer: {}\r\n", referer.replace(['\r', '\n'], ""))]); }
    a
}
async fn run(mut c: Command, secs: u64) -> anyhow::Result<Probe> {
    c.kill_on_drop(true).stdin(std::process::Stdio::null());
    let out = tokio::time::timeout(std::time::Duration::from_secs(secs), c.output()).await.map_err(|_| anyhow::anyhow!("took too long to read"))??;
    if !out.status.success() { anyhow::bail!("{}", String::from_utf8_lossy(&out.stderr).lines().last().and_then(|l| l.rsplit(": ").next()).unwrap_or("could not be read").to_string()); }
    Ok(read(&serde_json::from_slice(&out.stdout)?))
}

fn read(v: &Value) -> Probe {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let num = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).or(v.as_f64()).unwrap_or(0.0);
    let mut p = Probe { format: s(&v["format"]["format_name"]), duration: num(&v["format"]["duration"]), start: num(&v["format"]["start_time"]), kbps: num(&v["format"]["bit_rate"]) as i64 / 1000, ..Default::default() };
    for st in v["streams"].as_array().into_iter().flatten() {
        let (codec, tags, disp) = (s(&st["codec_name"]), &st["tags"], &st["disposition"]);
        let lang = { let l = s(&tags["language"]); if l == "und" { String::new() } else { l } };
        match st["codec_type"].as_str() {
            Some("video") if disp["attached_pic"].as_i64() != Some(1) && p.video.is_none() => {
                let pix = s(&st["pix_fmt"]);
                let fps = s(&st["avg_frame_rate"]).split_once('/').and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|f| f.is_finite()).unwrap_or(0.0);
                p.video = Some(Video {
                    codec, width: st["width"].as_i64().unwrap_or(0), height: st["height"].as_i64().unwrap_or(0),
                    bits: if pix.contains("10") { 10 } else if pix.contains("12") { 12 } else { 8 },
                    hdr: matches!(st["color_transfer"].as_str(), Some("smpte2084" | "arib-std-b67")),
                    interlaced: matches!(st["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt")), fps, level: st["level"].as_i64().unwrap_or(0), profile: s(&st["profile"]),
                });
            }
            Some("audio") => p.audio.push(Audio { codec, channels: st["channels"].as_i64().unwrap_or(2), lang, title: s(&tags["title"]), default: disp["default"].as_i64() == Some(1) }),
            Some("subtitle") => p.subs.push(Subtitle { text: is_text_sub(&codec), codec, lang, title: s(&tags["title"]), default: disp["default"].as_i64() == Some(1), forced: disp["forced"].as_i64() == Some(1) }),
            _ => {}
        }
    }
    for c in v["chapters"].as_array().into_iter().flatten() { p.chapters.push(Chapter { start: num(&c["start_time"]), end: num(&c["end_time"]), title: s(&c["tags"]["title"]) }); }
    p
}
