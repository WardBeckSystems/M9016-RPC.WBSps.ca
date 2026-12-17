// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Events to registered clients, as an RRCS server calls its registered ones back: each client is an XML-RPC server of
//! its own (http://host:port/path), called with its TransKey first:
//!
//!   ParameterChange(TransKey, [{Path, Value, Rev}])    values changed (one call for all that changed together)
//!   ControlChange(TransKey, Control)                   CONTROL turned on or off
//!   ConfigurationChange(TransKey, Parameters)          parameters came or went (a module plugged in)
//!   GetAlive(TransKey)                                 every 10 s; three failed calls in a row and the client is dropped
//!
//! Each client has its own thread, so a slow one never holds the others up. A client is at the address it calls from
//! (methods.rs `own_host`), and there are at most MAX of them (Tap #54).

use crate::{lock, xml};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
const ALIVE: Duration = Duration::from_secs(10);
const FAILS: u32 = 3;
/// Most clients at one time. Why: each has a thread and is called every 10 s.
pub const MAX: usize = 16;
/// Most changes in one ParameterChange.
const BATCH: usize = 500;

/// A client registered for events: an XML-RPC server that is called back.
pub struct Client {
    pub id: u64,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub tk: Value,
    /// paths or prefixes (None: all)
    pub filter: Option<Vec<String>>,
    pub sent: u64,
    pub fails: u32,
    pub last: Option<Instant>,
    pub error: String,
    gone: bool,
}

impl Client {
    /// The address that the events go to.
    pub fn url(&self) -> String {
        let h = if self.host.contains(':') && !self.host.starts_with('[') { format!("[{}]", self.host) } else { self.host.clone() };
        format!("http://{h}:{}{}", self.port, self.path)
    }
    fn wants(&self, path: &str) -> bool {
        self.filter.as_ref().is_none_or(|f| f.iter().any(|x| path == x || (x.ends_with('/') && path.starts_with(x.as_str())) || path.starts_with(&format!("{x}/"))))
    }
}

type Shared = Arc<Mutex<Client>>;

fn clients() -> &'static Mutex<Vec<Shared>> {
    static C: OnceLock<Mutex<Vec<Shared>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// How many clients are registered.
pub fn count() -> usize {
    lock(clients()).len()
}

/// A client registered (the same host, port and path again: its TransKey and filter replaced). Its id, or None when MAX
/// clients are registered.
pub fn add(host: &str, port: u16, path: &str, tk: Value, filter: Option<Vec<String>>) -> Option<u64> {
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let mut list = lock(clients());
    if let Some(c) = list.iter().find(|c| { let c = lock(c); c.host == host && c.port == port && c.path == path }) {
        let mut g = lock(c);
        g.tk = tk;
        g.filter = filter;
        g.fails = 0;
        return Some(g.id);
    }
    if list.len() >= MAX {
        return None;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let c = Arc::new(Mutex::new(Client { id, host: host.into(), port, path, tk, filter, sent: 0, fails: 0, last: None, error: String::new(), gone: false }));
    list.push(c.clone());
    drop(list);
    crate::event(format!("client {id} registered: {}", lock(&c).url()));
    std::thread::Builder::new().name(format!("rpc-client-{id}")).spawn(move || run(c)).ok();
    Some(id)
}

/// Clients at host:port path stopped (path "" = any). How many.
pub fn remove(host: &str, port: u16, path: &str) -> usize {
    let mut list = lock(clients());
    let before = list.len();
    list.retain(|c| {
        let mut g = lock(c);
        let hit = g.host == host && g.port == port && (path.is_empty() || path == "/" || g.path == path);
        if hit {
            g.gone = true;
        }
        !hit
    });
    before - list.len()
}

/// A client stopped by its id (the face's DROP).
pub fn drop_id(id: u64) -> bool {
    let mut list = lock(clients());
    let before = list.len();
    list.retain(|c| {
        let mut g = lock(c);
        if g.id == id {
            g.gone = true;
        }
        g.id != id
    });
    before != list.len()
}

/// Every client as JSON, for GET /api/rpc.
pub fn list() -> Vec<Value> {
    lock(clients())
        .iter()
        .map(|c| {
            let g = lock(c);
            json!({"id": g.id, "url": g.url(), "host": g.host, "port": g.port, "path": g.path, "tk": g.tk, "filter": g.filter,
                   "sent": g.sent, "fails": g.fails, "ago": g.last.map(|t| t.elapsed().as_secs_f64()), "error": g.error})
        })
        .collect()
}

fn agent() -> ureq::Agent {
    // no redirects: a client's answer must not send the Tap to another address
    ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).redirects(0).build()
}

/// One call to the client; its answer's fault (if any) is not a failure, a dead line is.
fn send(a: &ureq::Agent, c: &Shared, method: &str, params: Vec<Value>) -> bool {
    let (url, tk) = { let g = lock(c); (g.url(), g.tk.clone()) };
    let mut all = vec![tk];
    all.extend(params);
    let r = a.post(&url).set("Content-Type", "text/xml").send_string(&xml::call(method, &all));
    let mut g = lock(c);
    match r {
        Ok(_) | Err(ureq::Error::Status(..)) => {
            g.sent += 1;
            g.fails = 0;
            g.last = Some(Instant::now());
            g.error.clear();
            true
        }
        Err(e) => {
            g.fails += 1;
            g.error = e.to_string();
            false
        }
    }
}

fn run(c: Shared) {
    let a = agent();
    let (mut rev, _) = wbs_plugin::params::since(u64::MAX);
    let mut flips = crate::CONTROL_FLIPS.load(Ordering::Relaxed);
    let mut n = wbs_plugin::params::count();
    let mut alive = Instant::now();
    loop {
        std::thread::sleep(TICK);
        let (gone, fails, id) = { let g = lock(&c); (g.gone, g.fails, g.id) };
        if gone || wbs_common::is_shutting_down() {
            return;
        }
        if fails >= FAILS {
            let url = lock(&c).url();
            drop_id(id);
            crate::event(format!("client {id} dropped: {url} did not answer {FAILS} times"));
            return;
        }
        // someone listens: the registry reads at its quick rate
        wbs_plugin::params::want();
        let (now, changed) = wbs_plugin::params::since(rev);
        if !changed.is_empty() {
            let list: Vec<Value> = { let g = lock(&c); changed.iter().filter(|e| g.wants(&e.param.path)).map(|e| json!({"Path": e.param.path, "Value": e.value, "Rev": e.rev})).collect() };
            for chunk in list.chunks(BATCH) {
                if !send(&a, &c, "ParameterChange", vec![Value::Array(chunk.to_vec())]) {
                    break;
                }
            }
        }
        rev = now;
        let f = crate::CONTROL_FLIPS.load(Ordering::Relaxed);
        if f != flips {
            flips = f;
            send(&a, &c, "ControlChange", vec![json!(crate::control())]);
        }
        let count = wbs_plugin::params::count();
        if count != n {
            n = count;
            send(&a, &c, "ConfigurationChange", vec![json!(count)]);
        }
        if alive.elapsed() >= ALIVE {
            alive = Instant::now();
            send(&a, &c, "GetAlive", vec![]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(filter: Option<Vec<&str>>) -> Client {
        Client { id: 0, host: "10.0.0.5".into(), port: 3000, path: "/".into(), tk: json!("K"), filter: filter.map(|f| f.into_iter().map(String::from).collect()), sent: 0, fails: 0, last: None, error: String::new(), gone: false }
    }

    #[test]
    fn filters_by_path_or_prefix() {
        assert!(c(None).wants("faders/3/level"));
        let f = c(Some(vec!["faders/3", "coms/"]));
        assert!(f.wants("faders/3/level"));
        assert!(f.wants("faders/3"));
        assert!(!f.wants("faders/30/level"));
        assert!(f.wants("coms/stn/1/mic"));
        assert!(!f.wants("headphones/mute"));
        assert_eq!(c(None).url(), "http://10.0.0.5:3000/");
        let mut v6 = c(None);
        v6.host = "::1".into();
        assert_eq!(v6.url(), "http://[::1]:3000/");
    }
}
