//! Commercials in recordings. comskip looks for them, and what it finds goes in a small .edl file next to the video:
//! nothing is ever cut out, and other players understand that file too.
use std::{path::{Path, PathBuf}, process::Stdio, sync::Arc, time::Duration};

use tokio::process::Command;

use crate::{app::App, probe};

/// The command, or nothing when it is not on this computer.
pub fn installed(cmd: String) -> String { if std::process::Command::new(&cmd).arg("--help").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok() { cmd } else { String::new() } }
pub fn beside(video: &Path) -> PathBuf { video.with_extension("edl") }

/// Lines of "start end kind" in seconds. Kind 0 is something to cut and 3 a commercial; the rest is not for skipping.
fn parse(s: &str) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = s.lines().filter_map(|l| { let mut w = l.split_whitespace(); let (a, b): (f64, f64) = (w.next()?.parse().ok()?, w.next()?.parse().ok()?); (matches!(w.next(), Some("0" | "3")) && a >= 0.0 && b - a >= 5.0 && b.is_finite()).then_some((a, b)) }).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0)); v.truncate(200); v
}
pub async fn read(video: &Path) -> Vec<(f64, f64)> { match tokio::fs::read_to_string(beside(video)).await { Ok(s) if s.len() < 100_000 => parse(&s), _ => vec![] } }

/// Commercials minus the pieces that are the programme's own.
pub fn without(ads: Vec<(f64, f64)>, own: &[(f64, f64)]) -> Vec<(f64, f64)> {
    own.iter().fold(ads, |v, o| v.into_iter().flat_map(|a| if o.1 <= a.0 || o.0 >= a.1 { vec![a] } else { vec![(a.0, o.0), (o.1, a.1)] }).filter(|a| a.1 - a.0 >= 5.0).collect())
}

/// Looks in the background, one recording at a time and out of everyone's way.
pub fn find(app: Arc<App>, video: PathBuf) {
    static ONE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    if app.cfg.comskip.is_empty() { return; }
    tokio::spawn(async move {
        let _one = ONE.acquire().await;
        let dir = app.cfg.data.join("cache").join(format!("ads-{}", crate::app::random_id(8)));
        match look(&app, &video, &dir).await { Ok(n) => tracing::info!("{n} commercial breaks found in {}", video.file_name().unwrap_or_default().to_string_lossy()), Err(e) => tracing::warn!("looking for commercials: {e:#}") }
        let _ = tokio::fs::remove_dir_all(&dir).await;
    });
}
async fn look(app: &App, video: &Path, dir: &Path) -> anyhow::Result<usize> {
    tokio::fs::create_dir_all(dir).await?;
    let ini = dir.join("comskip.ini");
    tokio::fs::write(&ini, "detect_method=43\noutput_default=0\noutput_edl=1\nedl_skip_field=3\nthread_count=2\nlive_tv=0\nverbose=0\n").await?;
    let mut c = Command::new("nice"); c.args(["-n", "15"]).arg(&app.cfg.comskip).arg(format!("--ini={}", ini.display())).arg(format!("--output={}", dir.display())).arg("--output-filename=ads").arg(video).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    // Its exit code only says whether it found any.
    tokio::time::timeout(Duration::from_secs(4 * 3600), c.status()).await.map_err(|_| anyhow::anyhow!("it took too long"))??;
    let found = parse(&tokio::fs::read_to_string(dir.join("ads.edl")).await.unwrap_or_default());
    let (long, all) = (probe::file(&app.cfg.ffprobe, video).await?.duration, found.iter().map(|a| a.1 - a.0).sum::<f64>());
    // Half a programme is no commercial break: a wrong guess is worse than none.
    if found.is_empty() || all > long * 0.5 { return Ok(0); }
    let text: String = found.iter().map(|(a, b)| format!("{a:.2}\t{b:.2}\t3\n")).collect();
    let (tmp, out) = (video.with_extension("edl.part"), beside(video));
    tokio::fs::write(&tmp, text).await?; tokio::fs::rename(tmp, out).await?;
    Ok(found.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_edl() {
        assert_eq!(parse("600.10\t780.5\t3\n0.00 45.00 0\n100 102 3\n5 90 1\nx y 3\n900 800 3\n"), [(0.0, 45.0), (600.1, 780.5)]);
        assert_eq!(without(vec![(311.0, 463.0), (900.0, 1000.0)], &[(311.9, 357.7), (3000.0, 3100.0)]), [(357.7, 463.0), (900.0, 1000.0)]);
        assert_eq!(beside(Path::new("/a/B S01E01.mkv")), Path::new("/a/B S01E01.edl"));
    }
}
