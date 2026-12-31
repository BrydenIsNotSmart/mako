//! Newer versions of this app: what the latest one is, fetching it, and putting it in place of this one.
//! Every release has a list of its files with their fingerprints, signed with Mako's own key. Nothing is installed that is not on it.
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::Command, sync::Mutex, time::Duration};

use anyhow::{Result, anyhow, bail};
use aws_lc_rs::{digest, signature};
use futures::StreamExt;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State, ipc::Channel};

const LATEST: &str = "https://api.github.com/repos/BrydenIsNotSmart/mako/releases/latest";
const FILES: &str = "https://github.com/BrydenIsNotSmart/mako/releases/download";
/// The public half of the key that signs releases, in hexadecimal.
const KEY: &str = include_str!("../update.pub");
/// Tests bring their own releases and their own key. The app people install cannot be pointed elsewhere.
fn from(name: &str, or: &str) -> String { if cfg!(feature = "drive") { std::env::var(name).unwrap_or_else(|_| or.into()) } else { or.into() } }

/// How this copy got here, which is also how the next one gets here.
#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
enum Kind { Exe, Dmg, Deb, Rpm, Arch }
impl Kind {
    fn file(self, v: &str) -> String {
        match self { Kind::Exe => format!("Mako_{v}_x64-setup.exe"), Kind::Dmg => format!("Mako_{v}_aarch64.dmg"), Kind::Deb => format!("Mako_{v}_amd64.deb"), Kind::Rpm => format!("Mako-{v}-1.x86_64.rpm"), Kind::Arch => format!("mako-desktop-{v}-1-x86_64.pkg.tar.zst") }
    }
}
/// None when it was built by hand or lies somewhere it cannot be replaced.
#[cfg(windows)]
fn kind() -> Option<Kind> { std::env::current_exe().ok()?.with_file_name("uninstall.exe").exists().then_some(Kind::Exe) }
#[cfg(target_os = "macos")]
fn kind() -> Option<Kind> { bundle().filter(|_| cfg!(target_arch = "aarch64")).map(|_| Kind::Dmg) }
#[cfg(target_os = "linux")]
fn kind() -> Option<Kind> {
    let exe = std::env::current_exe().ok()?; let exe = exe.to_str()?.trim_end_matches(" (deleted)"); if !cfg!(target_arch = "x86_64") || !exe.starts_with("/usr/") { return None; }
    let owns = |by: &str, how: &str| Command::new(by).args([how, exe]).output().is_ok_and(|o| o.status.success());
    if owns("pacman", "-Qo") { Some(Kind::Arch) } else if owns("dpkg", "-S") { Some(Kind::Deb) } else if owns("rpm", "-qf") { Some(Kind::Rpm) } else { None }
}
/// Mako.app, unless it still lies in the disk image or macOS runs it from a hidden copy.
#[cfg(target_os = "macos")]
fn bundle() -> Option<PathBuf> { let e = std::env::current_exe().ok()?; let b = e.ancestors().nth(3)?.to_path_buf(); (b.extension()? == "app" && !b.starts_with("/Volumes") && !b.to_string_lossy().contains("/AppTranslocation/")).then_some(b) }

#[derive(Default)]
pub struct Update { got: Mutex<Option<(Kind, PathBuf, String)>>, busy: tokio::sync::Mutex<()> }
type U<'a> = State<'a, Update>;
fn http() -> reqwest::Client { reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).read_timeout(Duration::from_secs(30)).user_agent("Mako").build().unwrap_or_default() }
fn told(e: anyhow::Error) -> String { if e.is::<reqwest::Error>() { "GitHub could not be reached. Try again later.".into() } else { e.to_string() } }

/// What GitHub says about the latest release, and whether this copy can become it by itself.
#[tauri::command]
pub async fn latest() -> Result<Value, String> {
    let ask = async { Ok(http().get(from("MAKO_LATEST", LATEST)).timeout(Duration::from_secs(20)).send().await?.error_for_status()?.json::<Value>().await?) };
    let v = ask.await.map_err(told)?; let own = tokio::task::spawn_blocking(kind).await.ok().flatten().is_some();
    Ok(json!({ "tag_name": v["tag_name"], "body": v["body"], "self": own }))
}
#[tauri::command]
pub async fn fetch_update(app: AppHandle, u: U<'_>, version: String, at: Channel<f64>) -> Result<(), String> {
    let _one = u.busy.lock().await; *u.got.lock().unwrap() = None;
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("update");
    let got = fetch(&dir, &version, |n| { let _ = at.send(n); }).await.map_err(told)?; *u.got.lock().unwrap() = Some(got); Ok(())
}
/// Installs what was fetched, and starts the new Mako.
#[tauri::command]
pub async fn install_update(app: AppHandle, u: U<'_>) -> Result<(), String> {
    let _one = u.busy.lock().await; let Some((kind, file, sum)) = u.got.lock().unwrap().clone() else { return Err("The update has to be downloaded first.".into()) };
    tokio::task::spawn_blocking(move || {
        // It may have waited there for a while.
        if fingerprint(&file).ok().as_ref() != Some(&sum) { bail!("The download changed since it was checked. Download it again."); }
        install(kind, &file, &sum)
    }).await.map_err(|e| e.to_string())?.map_err(told)?;
    // The installer on Windows closes Mako and starts it again by itself.
    if kind == Kind::Exe { app.exit(0) } else { app.request_restart() }
    Ok(())
}

fn plain(v: &str) -> bool { let p: Vec<_> = v.split('.').collect(); p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.len() < 5 && x.bytes().all(|b| b.is_ascii_digit())) }
fn above(a: &str, b: &str) -> bool { let n = |v: &str| v.split('.').map(|x| x.parse().unwrap_or(0)).collect::<Vec<u32>>(); n(a) > n(b) }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> { let s = s.trim(); if !s.is_ascii() || s.len() % 2 != 0 { return None; } (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect() }
fn fingerprint(file: &Path) -> Result<String> {
    let mut f = std::fs::File::open(file)?; let mut c = digest::Context::new(&digest::SHA256); let mut b = vec![0; 1 << 20];
    loop { let n = f.read(&mut b)?; if n == 0 { return Ok(hex(c.finish().as_ref())); } c.update(&b[..n]); }
}
/// The fingerprint of a file, if the list with it is really Mako's. The version is part of the file's name, so an old release cannot pass for a new one.
fn signed(list: &[u8], sig: &str, key: &str, file: &str) -> Result<String> {
    let (Some(key), Some(sig)) = (unhex(key), unhex(sig)) else { bail!("The update is not signed correctly, so it was not installed.") };
    signature::UnparsedPublicKey::new(&signature::ED25519, key).verify(list, &sig).map_err(|_| anyhow!("The update is not signed by Mako, so it was not installed."))?;
    std::str::from_utf8(list)?.lines().filter_map(|l| l.split_once([' ', '\t'])).find(|(_, n)| n.trim_start_matches([' ', '*']) == file).map(|(s, _)| s.to_ascii_lowercase()).ok_or_else(|| anyhow!("This release has nothing for this computer yet."))
}
async fn fetch(dir: &Path, version: &str, at: impl Fn(f64)) -> Result<(Kind, PathBuf, String)> {
    if !plain(version) || !above(version, &from("MAKO_VERSION", env!("CARGO_PKG_VERSION"))) { bail!("That is not a newer version."); }
    let kind = tokio::task::spawn_blocking(kind).await?.ok_or_else(|| anyhow!("This copy of Mako cannot replace itself. Download the new one from the releases page."))?;
    let name = kind.file(version); let from_ = format!("{}/v{version}", from("MAKO_FILES", FILES)); let http = http();
    let get = async |n: &str| -> Result<reqwest::Response> { let r = http.get(format!("{from_}/{n}")).send().await?; if r.status() == 404 { bail!("This release has no signed download for this computer. Get it from the releases page."); } Ok(r.error_for_status()?) };
    let list = get("SHA256SUMS").await?.bytes().await?; let sig = get("SHA256SUMS.sig").await?.text().await?;
    let sum = signed(&list, &sig, &from("MAKO_UPDATE_KEY", KEY), &name)?;
    let _ = std::fs::remove_dir_all(dir); std::fs::create_dir_all(dir)?;
    let r = get(&name).await?; let size = r.content_length().unwrap_or(0); let (file, mut n) = (dir.join(&name), 0u64);
    let mut f = std::fs::File::create(&file)?; let mut s = r.bytes_stream();
    while let Some(b) = s.next().await { let b = b?; f.write_all(&b)?; n += b.len() as u64; if size > 0 { at(n as f64 / size as f64); } }
    f.sync_all()?; drop(f);
    if fingerprint(&file)? != sum { let _ = std::fs::remove_file(&file); bail!("The download arrived damaged. Try again."); }
    Ok((kind, file, sum))
}

#[cfg(windows)]
fn install(_: Kind, file: &Path, _: &str) -> Result<()> { Command::new(file).args(["/P", "/R", "/UPDATE"]).spawn()?; Ok(()) }
/// The new app is copied next to the old one first, so that a full disk or a lost connection leaves the old one as it was.
#[cfg(target_os = "macos")]
fn install(_: Kind, file: &Path, _: &str) -> Result<()> {
    let app = bundle().ok_or_else(|| anyhow!("Move Mako to the Applications folder first."))?; let home = app.parent().ok_or_else(|| anyhow!("Mako has no folder"))?;
    let run = |c: &mut Command| -> Result<()> { let o = c.output()?; if o.status.success() { Ok(()) } else { Err(anyhow!("{}", String::from_utf8_lossy(&o.stderr).trim())) } };
    let (disk, new, old) = (file.with_extension("disk"), home.join(".Mako-new.app"), home.join(".Mako-old.app")); std::fs::create_dir_all(&disk)?; for x in [&new, &old] { let _ = std::fs::remove_dir_all(x); }
    run(Command::new("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&disk).arg(file))?;
    let copied = run(Command::new("ditto").arg(disk.join("Mako.app")).arg(&new)); let _ = run(Command::new("hdiutil").args(["detach", "-force"]).arg(&disk));
    if let Err(e) = copied { let _ = std::fs::remove_dir_all(&new); bail!("Mako may not change its folder ({e}). Drag the new version there from the releases page."); }
    std::fs::rename(&app, &old)?; if let Err(e) = std::fs::rename(&new, &app) { std::fs::rename(&old, &app)?; return Err(e.into()); }
    let _ = std::fs::remove_dir_all(&old); Ok(())
}
/// What runs once the password is given. Until then the download lies where every program of this person can change it, so it is checked again in a copy
/// only the system can touch, and that copy is what gets installed. `$1` is the file, `$2` its fingerprint, and the rest is the package manager.
#[cfg(target_os = "linux")]
const SAFELY: &str = r#"d=$(mktemp -d /var/tmp/mako.XXXXXXXX) || exit 98; trap 'rm -rf "$d"' EXIT
cp -- "$1" "$d/${1##*/}" || exit 98; echo "$2  $d/${1##*/}" | sha256sum -c --status - || exit 99
chmod 755 "$d" && chmod 644 "$d/${1##*/}"; f="$d/${1##*/}"; shift 2; "$@" "$f""#;
/// The system's own package manager does it, and the system asks for the password.
#[cfg(target_os = "linux")]
fn install(kind: Kind, file: &Path, sum: &str) -> Result<()> {
    let has = |p: &str| ["/usr/bin", "/bin", "/usr/sbin"].iter().any(|d| Path::new(d).join(p).exists());
    let how: &[&str] = match kind { Kind::Arch => &["pacman", "-U", "--noconfirm"], Kind::Deb => &["apt-get", "install", "-y"], _ if has("dnf") => &["dnf", "install", "-y", "--nogpgcheck"], _ if has("zypper") => &["zypper", "--non-interactive", "install", "--allow-unsigned-rpm"], _ => &["rpm", "-U"] };
    let by_hand = format!("sudo {} \"{}\"", how.join(" "), file.display());
    let o = Command::new("pkexec").args(["--disable-internal-agent", "/bin/sh", "-c", SAFELY, "mako"]).arg(file).arg(sum).args(how).output().map_err(|_| anyhow!("The system cannot ask for your password. Install it by hand: {by_hand}"))?;
    match o.status.code() {
        Some(0) => Ok(()),
        Some(98) => bail!("There is no room for the update. Install it by hand: {by_hand}"),
        Some(99) => bail!("The download changed since it was checked. Download it again."),
        Some(126) => bail!("Nothing was installed, because no password was given."),
        Some(127) => bail!("The system did not allow it. Install it by hand: {by_hand}"),
        _ => { eprintln!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)); bail!("The system could not install it. Try it by hand to see why: {by_hand}") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::signature::KeyPair;
    #[test] fn only_what_mako_signed() {
        let pair = signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap(); let key = hex(pair.public_key().as_ref());
        let list = b"AA11  Mako_0.4.0_amd64.deb\nbb22 *Mako_0.4.0_x64-setup.exe\n"; let sig = hex(pair.sign(list).as_ref());
        assert_eq!(signed(list, &sig, &key, "Mako_0.4.0_amd64.deb").unwrap(), "aa11"); assert_eq!(signed(list, &format!("{sig}\n"), &key, "Mako_0.4.0_x64-setup.exe").unwrap(), "bb22");
        // An old list for a new version, a changed list, somebody else's key, and no signature at all.
        assert!(signed(list, &sig, &key, "Mako_0.4.1_amd64.deb").is_err()); assert!(signed(b"cc33  Mako_0.4.0_amd64.deb\n", &sig, &key, "Mako_0.4.0_amd64.deb").is_err());
        assert!(signed(list, &sig, KEY, "Mako_0.4.0_amd64.deb").is_err()); assert!(signed(list, "", &key, "Mako_0.4.0_amd64.deb").is_err()); assert!(signed(list, "<html>é", &key, "Mako_0.4.0_amd64.deb").is_err());
        assert_eq!(unhex(KEY).unwrap().len(), 32);
    }
    /// Without the password part, which only decides who runs it.
    #[cfg(target_os = "linux")]
    #[test] fn only_what_was_checked_is_installed() {
        let d = std::env::temp_dir().join(format!("mako-safely-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let f = d.join("Mako 1 (x).deb"); std::fs::write(&f, "good").unwrap(); let sum = fingerprint(&f).unwrap();
        let run = || Command::new("/bin/sh").args(["-c", SAFELY, "mako"]).arg(&f).arg(&sum).args(["sh", "-c", "echo $1; cat \"$2\"", "sh", "install"]).output().unwrap();
        let o = run(); let said = String::from_utf8(o.stdout).unwrap(); assert!(o.status.success() && said == "install\ngood", "{said}");
        std::fs::write(&f, "evil").unwrap(); let o = run(); assert_eq!(o.status.code(), Some(99)); assert!(o.stdout.is_empty()); let _ = std::fs::remove_dir_all(d);
    }
    #[test] fn versions() {
        assert!(above("0.10.0", "0.9.9") && above("1.0.0", "0.99.99") && !above("0.3.1", "0.3.1") && !above("0.3.0", "0.3.1"));
        assert!(plain("0.3.1") && !plain("0.3") && !plain("../../x") && !plain("0.3.1/..") && !plain("0..1"));
    }
}
