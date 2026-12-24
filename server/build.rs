/// The web app is baked into release builds, so a new one has to trigger a new server.
fn main() { println!("cargo:rerun-if-changed=../apps/web/dist"); }
