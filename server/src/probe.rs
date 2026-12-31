use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::process::Command;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Video { pub codec: String, pub width: i64, pub height: i64, pub bits: i64, pub hdr: bool, pub hlg: bool, pub interlaced: bool, pub fps: f64, pub level: i64, pub profile: String, /// More color detail than 4:2:0, which hardly any TV or phone decodes
    pub fine: bool, /// Held sideways or upside down while filming. Width and height are what one sees.
    pub turned: bool, /// Dolby Vision profile, 0 without
    pub dolby: i64, /// Does not say how its colors are meant. Players then go by the size.
    pub vague: bool }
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
pub struct Probe { /// Which version of this list it was read with. Older ones miss something and are read again.
    pub read: i64, pub format: String, pub duration: f64, /// Many .ts files do not start at zero
    pub start: f64, /// An MP4 in many parts without a list of them: most devices cannot jump in it
    pub parts: bool, pub kbps: i64, pub video: Option<Video>, pub audio: Vec<Audio>, pub subs: Vec<Subtitle>, pub chapters: Vec<Chapter> }

/// Goes up when Mako starts to look at something new in files.
pub const READS: i64 = 1;
impl Probe {
    /// Recordings of TV. Their places can only be found roughly, and their keyframes are not listed anywhere.
    pub fn ts(&self) -> bool { self.format.contains("mpegts") }
}

pub fn is_text_sub(codec: &str) -> bool { matches!(codec, "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text" | "ttml") }

pub async fn file(ffprobe: &str, path: &Path) -> anyhow::Result<Probe> {
    let mut c = Command::new(ffprobe);
    c.args(["-v", "error"]).args(quick(path).await);
    c.args(["-show_format", "-show_streams", "-show_chapters", "-of", "json", "-i"]).arg(path);
    // A busy hard drive can need a while for a file in thousands of parts.
    let mut p = run(c, 180).await?; p.parts = mp4(path) && index(path).await.is_ok_and(|x| x.1); Ok(p)
}
/// ffmpeg visits every block of an MP4 before it opens it, which takes many seconds when a download left thousands of them.
/// That is only needed when the index is at the end or in fragments, so files with one index in front skip it.
pub async fn quick(path: &Path) -> &'static [&'static str] {
    if mp4(path) && index(path).await.is_ok_and(|x| x.0) { &["-fflags", "+ignidx"] } else { &[] }
}
fn mp4(path: &Path) -> bool { path.extension().is_some_and(|e| ["mp4", "m4v", "mov"].iter().any(|x| e.eq_ignore_ascii_case(x))) }
/// Whether one index is in front of everything, and whether there are parts that nothing lists.
async fn index(path: &Path) -> std::io::Result<(bool, bool)> {
    let mut f = tokio::fs::File::open(path).await?;
    let (mut at, mut inside, mut found, mut parts) = (0u64, 0u64, false, false);
    for _ in 0..64 {
        // The blocks inside `moov` are looked at too: `mvex` announces fragments.
        if inside != 0 && at >= inside { inside = 0; found = true; }
        f.seek(std::io::SeekFrom::Start(at)).await?;
        let mut h = [0u8; 16]; f.read_exact(&mut h).await?;
        let size = match u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64 { 1 => u64::from_be_bytes(h[8..].try_into().unwrap()), n => n };
        match &h[4..8] {
            b"moov" if size > 8 => { inside = at + size; at += 8; continue; }
            b"sidx" => return Ok((false, false)),
            b"moof" => return Ok((false, parts)),
            b"mdat" => return Ok((found && !parts, parts)),
            _ if size < 8 => return Ok((false, false)),
            b"mvex" => { parts = true; at += size; }
            _ => at += size,
        }
    }
    Ok((false, false))
}
/// Network streams only ever get network protocols, so a playlist cannot point ffmpeg at local files.
pub const NET: &str = "http,https,tcp,tls,crypto,udp,rtp,rtsp,hls,data";
pub fn net_args(ua: &str, referer: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-protocol_whitelist", NET].map(String::from).into();
    if !ua.is_empty() { a.extend(["-user_agent".into(), ua.replace(['\r', '\n'], "")]); }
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
    let mut p = Probe { read: READS, format: s(&v["format"]["format_name"]), duration: num(&v["format"]["duration"]), start: num(&v["format"]["start_time"]), kbps: num(&v["format"]["bit_rate"]) as i64 / 1000, ..Default::default() };
    for st in v["streams"].as_array().into_iter().flatten() {
        let (codec, tags, disp) = (s(&st["codec_name"]), &st["tags"], &st["disposition"]);
        let lang = { let l = s(&tags["language"]); if l == "und" { String::new() } else { l } };
        match st["codec_type"].as_str() {
            Some("video") if disp["attached_pic"].as_i64() != Some(1) && p.video.is_none() => {
                let pix = s(&st["pix_fmt"]);
                let fps = s(&st["avg_frame_rate"]).split_once('/').and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)).filter(|f| f.is_finite()).unwrap_or(0.0);
                let side = |k: &str| st["side_data_list"].as_array().into_iter().flatten().find_map(|d| d[k].as_i64().or(d[k].as_f64().map(|x| x as i64)));
                let turned = side("rotation").unwrap_or(0).rem_euclid(360);
                let (mut width, mut height) = (st["width"].as_i64().unwrap_or(0), st["height"].as_i64().unwrap_or(0));
                if turned % 180 == 90 { std::mem::swap(&mut width, &mut height); }
                p.video = Some(Video {
                    codec, width, height, turned: turned != 0, vague: matches!(st["color_space"].as_str(), None | Some("unknown" | "reserved")), dolby: side("dv_profile").unwrap_or(0), fine: pix.contains("422") || pix.contains("444") || pix.contains("440") || pix.starts_with("gbr"),
                    bits: if pix.contains("10") { 10 } else if pix.contains("12") { 12 } else { 8 },
                    hdr: matches!(st["color_transfer"].as_str(), Some("smpte2084" | "arib-std-b67")), hlg: st["color_transfer"] == "arib-std-b67",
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

#[cfg(test)]
mod tests {
    use super::*;
    fn block(name: &[u8; 4], body: &[u8]) -> Vec<u8> { [&(body.len() as u32 + 8).to_be_bytes()[..], name, body].concat() }
    #[tokio::test]
    async fn finds_the_index() {
        let dir = std::env::temp_dir().join(format!("mako-{}", crate::app::random_id(8))); std::fs::create_dir_all(&dir).unwrap();
        let (head, data) = (block(b"ftyp", b"isomiso2avc1mp41"), block(b"mdat", &[0; 64]));
        let (whole, parts) = (block(b"moov", &block(b"mvhd", &[0; 100])), block(b"moov", &[block(b"mvhd", &[0; 100]), block(b"mvex", &[0; 24])].concat()));
        for (name, bytes, want) in [("a.mp4", [head.clone(), whole.clone(), data.clone()].concat(), true), ("b.mp4", [head.clone(), data.clone(), whole.clone()].concat(), false), ("c.mp4", [head.clone(), parts, data.clone()].concat(), false), ("d.mp4", vec![0; 40], false), ("e.mkv", [head, whole, data].concat(), false)] {
            let p = dir.join(name); std::fs::write(&p, bytes).unwrap();
            assert_eq!(!quick(&p).await.is_empty(), want, "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
