//! `omsi.ws`: a read-only WebSocket client for the public live feeds a plugin may listen to
//! (today OBIS, `wss://obis.kr/...`: the buses of the other players). It never sends
//! anything, only the hosts of [`ALLOWED_HOSTS`] are reachable and a plugin holds one
//! connection. The connection lives on its own thread, so the game never waits for the
//! network; a plugin drains the messages that came in with `omsi.ws.poll()`.
//!
//! `omsi.obis` (K-OMSI): the OBIS client's routes and stop names, read from its folder.
//! (K-OMSI Lite: the game itself sends nothing to OBIS - the OBIS client does, from the
//! game's `telemetry.json`.)
//!
//! These parts work only for a player who has the originals: OBIS (`omsi.ws`, `omsi.obis`)
//! with the OBIS client installed (`omsi.komsi.original`).

use super::{def, p};
use crate::api::fns::core::ok_or_reason;
use crate::api::{ApiError, ApiFn, Value};
use std::collections::VecDeque;
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::client::IntoClientRequest;
use tungstenite::{Error as WsError, Message, WebSocket};

const NEW: &str = crate::api::VERSION;

/// The only hosts `omsi.ws.open` connects to (wss, port 443).
const ALLOWED_HOSTS: &[&str] = &["obis.kr"];
/// Longest message taken in; a longer one ends the connection (it is opened again).
const MAX_MESSAGE: usize = 8 * 1024 * 1024;
/// Messages kept for `poll`; the oldest goes first (the feeds send whole snapshots).
const QUEUE_MAX: usize = 4;
/// Wait before a broken connection is opened again.
const RETRY: Duration = Duration::from_secs(5);

const IDLE: u8 = 0;
const CONNECTING: u8 = 1;
const OPEN: u8 = 2;
const WAITING: u8 = 3;

struct Shared {
    stop: AtomicBool,
    state: AtomicU8,
    queue: Mutex<VecDeque<String>>,
}

/// A plugin's `omsi.ws` connection.
#[derive(Default)]
pub struct WsClient {
    shared: Option<Arc<Shared>>,
}

impl Drop for WsClient {
    fn drop(&mut self) {
        self.close();
    }
}

impl WsClient {
    fn close(&mut self) {
        if let Some(s) = self.shared.take() {
            s.stop.store(true, Ordering::Relaxed);
        }
    }

    fn open(&mut self, url: &str) -> Result<(), String> {
        if !has_original("obis") {
            return Err(NO_OBIS.into());
        }
        check_url(url)?;
        self.close();
        let shared = Arc::new(Shared { stop: AtomicBool::new(false), state: AtomicU8::new(CONNECTING), queue: Mutex::new(VecDeque::new()) });
        let (s, u) = (shared.clone(), url.to_string());
        std::thread::Builder::new().name("plugin ws".into()).spawn(move || run(s, u)).map_err(|e| e.to_string())?;
        self.shared = Some(shared);
        Ok(())
    }

    fn poll(&self) -> Vec<Value> {
        let Some(s) = &self.shared else { return Vec::new() };
        let mut q = s.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.drain(..).map(Value::Str).collect()
    }

    fn state(&self) -> &'static str {
        match self.shared.as_ref().map_or(IDLE, |s| s.state.load(Ordering::Relaxed)) {
            CONNECTING => "connecting",
            OPEN => "open",
            WAITING => "waiting",
            _ => "closed",
        }
    }
}

// ------------------------------------------------------------------ the originals

/// An original program: OBIS's client (relative to an OMSI folder); TACO's programs - Light-TACO's
/// scheduler (`OmsiLightTaco`) or the digital tachograph, either will do - by their file names,
/// in the OMSI folder, in `OMSI Addon Patch` or one folder below it (where their packages put them).
fn original_files(name: &str) -> &'static [&'static str] {
    match name {
        "obis" => &["OBIS-client/OBIS-client.exe"],
        "taco" => &["OMSI2_Scheduler.exe", "OmsiDTG_Personal.exe"],
        _ => &[],
    }
}

/// The OMSI folders to look in: the one `--root` names, and the game's folder and those above
/// it (the game is `<OMSI>/OMSI Addon Patch/openOMSI/openomsi.exe`).
fn omsi_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let args: Vec<String> = std::env::args().collect();
    if let Some(r) = args.iter().position(|a| a == "--root").and_then(|i| args.get(i + 1)) {
        roots.push(PathBuf::from(r));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())) {
        roots.extend(dir.ancestors().take(4).map(|p| p.to_path_buf()));
    }
    roots
}

fn find_original(name: &str) -> bool {
    let files = original_files(name);
    for root in omsi_roots() {
        if files.iter().any(|f| root.join(f).is_file()) {
            return true;
        }
        if name == "taco" {
            let addons = root.join("OMSI Addon Patch");
            let mut dirs = vec![addons.clone()];
            if let Ok(rd) = std::fs::read_dir(&addons) {
                dirs.extend(rd.flatten().map(|d| d.path()).filter(|p| p.is_dir()));
            }
            if dirs.iter().any(|d| files.iter().any(|f| d.join(f).is_file())) {
                return true;
            }
        }
    }
    false
}

/// Whether the player has the original (`"obis"`, `"taco"`); looked for once a session.
pub fn has_original(name: &str) -> bool {
    static FOUND: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    let mut f = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = f.iter().find(|(n, _)| n == name) {
        return *v;
    }
    let v = std::env::var("OMSI_ORIGINALS").map(|s| s.split(',').any(|x| x.trim() == name)).unwrap_or_else(|_| find_original(name));
    log::info!("K-OMSI: the original {name} is {}", if v { "installed: its plugin parts are on" } else { "not installed: its plugin parts are off" });
    f.push((name.to_string(), v));
    v
}

// ------------------------------------------------------------ the OBIS client's routes

/// The OBIS client's folder (the one with `OBIS-client.exe`).
fn obis_client_dir() -> Option<PathBuf> {
    // (tests: OMSI_OBIS_CLIENT_DIR names it)
    if let Some(d) = std::env::var_os("OMSI_OBIS_CLIENT_DIR").map(PathBuf::from).filter(|d| d.is_dir()) {
        return Some(d);
    }
    omsi_roots().into_iter().map(|r| r.join("OBIS-client")).find(|d| d.join("OBIS-client.exe").is_file())
}

/// `routes/<file>` as the OBIS client keeps them: the name alone, a `.json` file.
fn route_file_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && name.to_ascii_lowercase().ends_with(".json") && !name.contains(['/', '\\', ':']) && !name.contains("..")
}

/// The trip file a route is for, as the OBIS client matches it: its name, lower case, no `.ttp`.
fn norm_trip(name: &str) -> String {
    let s = name.trim().replace('\\', "/");
    let s = s.rsplit('/').next().unwrap_or("").to_lowercase();
    s.strip_suffix(".ttp").map(str::to_string).unwrap_or(s)
}

fn field<'a>(m: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    m.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The index of the client's routes: `{default_map, routes = {key = {file, line, map, stops}},
/// trips = {trip file = {keys}}}` (what the plugin needs to match a trip to a route).
fn build_route_index(dir: &std::path::Path) -> Value {
    let mut maps: Vec<String> = std::fs::read_dir(dir.join("maps")).map(|rd| rd.flatten().filter(|d| d.path().is_dir()).map(|d| d.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    maps.sort();
    let mut files: Vec<String> = std::fs::read_dir(dir.join("data/routes")).map(|rd| rd.flatten().map(|d| d.file_name().to_string_lossy().into_owned()).filter(|n| route_file_ok(n)).collect()).unwrap_or_default();
    files.sort();
    let mut routes: Vec<(String, Value)> = Vec::new();
    let mut trips: Vec<(String, Value)> = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(dir.join("data/routes").join(&f)) else { continue };
        let Ok(Value::Map(r)) = crate::api::json::decode(&text, false) else { continue };
        let s = |k: &str| match field(&r, k) {
            Some(Value::Str(t)) => t.clone(),
            Some(Value::Int(n)) => n.to_string(),
            Some(Value::Num(n)) => n.to_string(),
            _ => String::new(),
        };
        let key = Some(s("routeKey")).filter(|k| !k.is_empty()).unwrap_or_else(|| f.trim_end_matches(".json").to_string());
        let stops: Vec<Value> = match field(&r, "stations") {
            Some(Value::List(l)) => l.iter().filter_map(|st| match st {
                Value::Map(m) => match field(m, "id") {
                    Some(Value::Int(n)) => Some(Value::Int(*n)),
                    Some(Value::Num(n)) => Some(Value::Int(*n as i64)),
                    _ => None,
                },
                _ => None,
            }).collect(),
            _ => Vec::new(),
        };
        let trip = norm_trip(&s("fileName"));
        if !trip.is_empty() {
            match trips.iter_mut().find(|(t, _)| *t == trip) {
                Some((_, Value::List(l))) => l.push(Value::Str(key.clone())),
                _ => trips.push((trip, Value::List(vec![Value::Str(key.clone())]))),
            }
        }
        routes.push((key, Value::Map(vec![
            ("file".into(), Value::Str(f)),
            ("line".into(), Value::Str(s("lineNumber"))),
            ("map".into(), Value::Str(s("mapId"))),
            ("stops".into(), Value::List(stops)),
        ])));
    }
    log::info!("plugin obis: {} routes of the OBIS client read ({})", routes.len(), dir.display());
    Value::Map(vec![
        ("default_map".into(), maps.first().map(|m| Value::Str(m.clone())).unwrap_or(Value::Nil)),
        ("routes".into(), Value::Map(routes)),
        ("trips".into(), Value::Map(trips)),
    ])
}

/// A map's stop names as the OBIS client has them (`maps/<map>/map.json`, its `stations`:
/// the map's name of a stop -> the Korean one): the folder named so, or the one whose
/// `mapId` it is.
fn map_names(map: &str) -> Value {
    let Some(dir) = obis_client_dir() else { return Value::Nil };
    let read = |p: &std::path::Path| -> Option<Vec<(String, Value)>> {
        match crate::api::json::decode(&std::fs::read_to_string(p).ok()?, false).ok()? {
            Value::Map(m) => Some(m),
            _ => None,
        }
    };
    let maps = dir.join("maps");
    let mut found = None;
    if !map.contains(['/', '\\', ':']) && !map.contains("..") {
        found = read(&maps.join(map).join("map.json"));
    }
    if found.is_none() {
        found = std::fs::read_dir(&maps).ok().and_then(|rd| {
            rd.flatten().filter_map(|d| read(&d.path().join("map.json"))).find(|m| matches!(field(m, "mapId"), Some(Value::Str(id)) if id == map))
        });
    }
    match found.and_then(|m| field(&m, "stations").cloned()) {
        Some(v @ Value::Map(_)) => v,
        _ => Value::Nil,
    }
}

/// The index, read on a worker the first time it is asked for (`nil` until it is there).
fn route_index() -> Value {
    static INDEX: Mutex<Option<Option<Value>>> = Mutex::new(None);
    let mut g = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    match &*g {
        Some(Some(v)) => return v.clone(),
        Some(None) => return Value::Nil,
        None => {}
    }
    let Some(dir) = obis_client_dir() else { return Value::Nil };
    *g = Some(None);
    drop(g);
    let _ = std::thread::Builder::new().name("plugin obis routes".into()).spawn(move || {
        let v = build_route_index(&dir);
        *INDEX.lock().unwrap_or_else(|e| e.into_inner()) = Some(Some(v));
    });
    Value::Nil
}

const NO_OBIS: &str = "the OBIS client (OBIS-client\\OBIS-client.exe in the OMSI folder) is not installed";

/// `wss://<allowed host>/<path>`: no other scheme, no port, no user info.
fn check_url(url: &str) -> Result<(), String> {
    let rest = url.strip_prefix("wss://").ok_or("only wss:// addresses are allowed")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains(['@', ':']) {
        return Err("the address must not have user info or a port".into());
    }
    if !ALLOWED_HOSTS.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return Err(format!("{host} is not an allowed host (allowed: {})", ALLOWED_HOSTS.join(", ")));
    }
    Ok(())
}

fn connect(url: &str) -> Result<WebSocket<MaybeTlsStream<TcpStream>>, String> {
    let cfg = WebSocketConfig::default().max_message_size(Some(MAX_MESSAGE)).max_frame_size(Some(MAX_MESSAGE));
    let req = url.into_client_request().map_err(|e| e.to_string())?;
    // (no redirects: the host must stay the checked one)
    let (mut ws, _) = tungstenite::client::connect_with_config(req, Some(cfg), 0).map_err(|e| e.to_string())?;
    match ws.get_mut() {
        MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(Duration::from_millis(200))),
        MaybeTlsStream::Rustls(s) => s.get_mut().set_read_timeout(Some(Duration::from_millis(200))),
        _ => Ok(()),
    }
    .map_err(|e| e.to_string())?;
    Ok(ws)
}

fn sleep_unless_stopped(stop: &AtomicBool, d: Duration) {
    let end = Instant::now() + d;
    while !stop.load(Ordering::Relaxed) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn run(s: Arc<Shared>, url: String) {
    while !s.stop.load(Ordering::Relaxed) {
        s.state.store(CONNECTING, Ordering::Relaxed);
        match connect(&url) {
            Ok(mut ws) => {
                log::info!("plugin ws: connected to {url}");
                s.state.store(OPEN, Ordering::Relaxed);
                while !s.stop.load(Ordering::Relaxed) {
                    match ws.read() {
                        Ok(Message::Text(t)) => {
                            let mut q = s.queue.lock().unwrap_or_else(|e| e.into_inner());
                            if q.len() >= QUEUE_MAX {
                                q.pop_front();
                            }
                            q.push_back(t.as_str().to_string());
                        }
                        Ok(Message::Close(_)) => break,
                        Ok(_) => {}
                        Err(WsError::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                        Err(e) => {
                            log::warn!("plugin ws: {url}: {e}");
                            break;
                        }
                    }
                    // answers pings the read queued
                    let _ = ws.flush();
                }
                let _ = ws.close(None);
            }
            Err(e) => log::warn!("plugin ws: {url}: {e}"),
        }
        s.state.store(WAITING, Ordering::Relaxed);
        sleep_unless_stopped(&s.stop, RETRY);
    }
    s.state.store(IDLE, Ordering::Relaxed);
}

pub static FNS: &[ApiFn] = &[
    def!("komsi.original", "network", [p("name", "string")], "boolean", "Whether the player has the original program a part of K-OMSI's OBIS edition stands in for: `\"obis\"` (the OBIS client, `OBIS-client\\OBIS-client.exe` in the OMSI folder: without it `omsi.ws` and `omsi.obis` do nothing) or `\"taco\"` (Light-TACO's `OMSI2_Scheduler.exe` or the tachograph's `OmsiDTG_Personal.exe`, in or under `OMSI Addon Patch`: the tachograph plugin works only with one of them).", NEW, None, false, |c, a| {
        let name = a.str(0)?;
        Ok::<_, ApiError>(Value::Bool(has_original(&name)))
    }),
    def!("ws.open", "network", [p("url", "string")], "true, or false and the reason", "Starts listening to a public live feed over a WebSocket, read-only: the plugin never sends. Only `wss://obis.kr/...` (OBIS, the buses of the other players) is allowed, no port and no other host. The connection runs in the background and is opened again every 5 seconds after a break; opening again replaces the old one. Read what came in with `omsi.ws.poll`.", NEW, NetworkRemote, true, |c, a| {
        let url = a.str(0)?;
        Ok::<_, ApiError>(ok_or_reason(c.state().ws.open(&url)))
    }),
    def!("ws.poll", "network", [], "list of strings", "The text messages that came in since the last call, oldest first (at most the last 4: a feed sends whole snapshots). Empty without a connection.", NEW, NetworkRemote, false, |c, a| {
        Value::List(c.state().ws.poll())
    }),
    def!("ws.state", "network", [], "string", "`\"connecting\"`, `\"open\"`, `\"waiting\"` (broken, opened again soon) or `\"closed\"` (never opened, or `omsi.ws.close`).", NEW, NetworkRemote, false, |c, a| {
        c.state().ws.state()
    }),
    def!("ws.close", "network", [], "nil", "Ends the connection.", NEW, NetworkRemote, false, |c, a| {
        c.state().ws.close();
    }),
    def!("obis.routes", "network", [], "table or nil", "The OBIS client's routes, to match the player's trip to one: `{default_map, routes = {[key] = {file, line, map, stops}}, trips = {[trip file] = {keys}}}` (`stops` the stop object ids in order; a trip file lower case, without `.ttp`). Read from the client's `data\\routes` on a worker the first time: `nil` until then, and without the OBIS client.", NEW, NetworkRemote, false, |c, a| {
        if has_original("obis") { route_index() } else { Value::Nil }
    }),
    def!("obis.route_text", "network", [p("file", "string")], "string or nil", "One route of the OBIS client (a `file` of `obis.routes`) as its JSON text.", NEW, NetworkRemote, false, |c, a| {
        let name = a.str(0)?;
        let text = (has_original("obis") && route_file_ok(&name)).then(obis_client_dir).flatten().and_then(|d| std::fs::read_to_string(d.join("data/routes").join(&name)).ok());
        Ok::<_, ApiError>(text.map(Value::Str).unwrap_or(Value::Nil))
    }),
    def!("obis.map_names", "network", [p("map", "string")], "table or nil", "A map's stop names as the OBIS client has them: the map's name of a stop -> the Korean one (its `maps\\<map>\\map.json`). `map` is a route's `map` of `obis.routes`. `nil` without the OBIS client or the map.", NEW, NetworkRemote, false, |c, a| {
        let map = a.str(0)?;
        Ok::<_, ApiError>(if has_original("obis") { map_names(&map) } else { Value::Nil })
    }),
];

#[cfg(test)]
mod tests {
    use super::check_url;

    #[test]
    fn only_the_listed_host_over_wss() {
        assert!(check_url("wss://obis.kr/api/ws").is_ok());
        assert!(check_url("wss://OBIS.kr/api/ws").is_ok());
        assert!(check_url("ws://obis.kr/api/ws").is_err());
        assert!(check_url("wss://obis.kr:8443/api/ws").is_err());
        assert!(check_url("wss://obis.kr@evil.example/api/ws").is_err());
        assert!(check_url("wss://evil.example/obis.kr").is_err());
        assert!(check_url("wss://obis.kr.evil.example/ws").is_err());
        assert!(check_url("https://obis.kr/").is_err());
    }
}
