// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Events to registered clients, as an RRCS (Riedel Router Control Service) server calls its registered ones back:
//! each client is an XML-RPC (eXtensible Markup Language Remote Procedure Call) server of its own
//! (http://host:port/path), called with its TransKey first:
//!
//!   ParameterChange(TransKey, [{Path, Value, Rev}])    values changed (one call for all that changed together)
//!   ControlChange(TransKey, Control)                   CONTROL turned on or off
//!   ConfigurationChange(TransKey, Parameters)          parameters came or went (a module plugged in)
//!   GetAlive(TransKey)                                 every 10 seconds; three failed calls in a row and the client is dropped
//!
//! Each client has its own thread, so a slow one never holds the others up. A client is at the address it calls from
//! (methods.rs `own_host`), and there are at most MOST_CLIENTS of them (Tap #54).

use crate::{lock, xml};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(100);
const ALIVE: Duration = Duration::from_secs(10);
const FAILURES: u32 = 3;
/// Most clients at one time. Why: each has a thread and is called every 10 seconds.
pub const MOST_CLIENTS: usize = 16;
/// Most changes in one ParameterChange.
const BATCH: usize = 500;

/// A client registered for events: an XML-RPC server that is called back.
pub struct Client {
    pub id: u64,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub trans_key: Value,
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
        let host = if self.host.contains(':') && !self.host.starts_with('[') { format!("[{}]", self.host) } else { self.host.clone() };
        format!("http://{host}:{}{}", self.port, self.path)
    }
    fn wants(&self, path: &str) -> bool {
        self.filter.as_ref().is_none_or(|prefixes| prefixes.iter().any(|prefix| path == prefix || (prefix.ends_with('/') && path.starts_with(prefix.as_str())) || path.starts_with(&format!("{prefix}/"))))
    }
}

type Shared = Arc<Mutex<Client>>;

fn clients() -> &'static Mutex<Vec<Shared>> {
    static CLIENTS: OnceLock<Mutex<Vec<Shared>>> = OnceLock::new();
    CLIENTS.get_or_init(Default::default)
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// How many clients are registered.
pub fn count() -> usize {
    lock(clients()).len()
}

/// A client registered (the same host, port and path again: its TransKey and filter replaced). Its identifier, or None
/// when MOST_CLIENTS clients are registered.
pub fn add(host: &str, port: u16, path: &str, trans_key: Value, filter: Option<Vec<String>>) -> Option<u64> {
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    let mut list = lock(clients());
    if let Some(shared) = list.iter().find(|shared| { let client = lock(shared); client.host == host && client.port == port && client.path == path }) {
        let mut client = lock(shared);
        client.trans_key = trans_key;
        client.filter = filter;
        client.fails = 0;
        return Some(client.id);
    }
    if list.len() >= MOST_CLIENTS {
        return None;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let shared = Arc::new(Mutex::new(Client { id, host: host.into(), port, path, trans_key, filter, sent: 0, fails: 0, last: None, error: String::new(), gone: false }));
    list.push(shared.clone());
    drop(list);
    crate::event(format!("client {id} registered: {}", lock(&shared).url()));
    std::thread::Builder::new().name(format!("rpc-client-{id}")).spawn(move || run(shared)).ok();
    Some(id)
}

/// Clients at host:port path stopped (path "" = any). How many.
pub fn remove(host: &str, port: u16, path: &str) -> usize {
    let mut list = lock(clients());
    let before = list.len();
    list.retain(|shared| {
        let mut client = lock(shared);
        let hit = client.host == host && client.port == port && (path.is_empty() || path == "/" || client.path == path);
        if hit {
            client.gone = true;
        }
        !hit
    });
    before - list.len()
}

/// A client stopped by its identifier (the face's DROP).
pub fn drop_id(id: u64) -> bool {
    let mut list = lock(clients());
    let before = list.len();
    list.retain(|shared| {
        let mut client = lock(shared);
        if client.id == id {
            client.gone = true;
        }
        client.id != id
    });
    before != list.len()
}

/// Every client as JSON (JavaScript Object Notation), for GET /api/rpc (the TransKey under "tk", as on the wire).
pub fn list() -> Vec<Value> {
    lock(clients())
        .iter()
        .map(|shared| {
            let client = lock(shared);
            json!({"id": client.id, "url": client.url(), "host": client.host, "port": client.port, "path": client.path, "tk": client.trans_key, "filter": client.filter,
                   "sent": client.sent, "fails": client.fails, "ago": client.last.map(|time| time.elapsed().as_secs_f64()), "error": client.error})
        })
        .collect()
}

fn agent() -> ureq::Agent {
    // no redirects: a client's answer must not send the Tap to another address
    ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).redirects(0).build()
}

/// One call to the client; its answer's fault (if any) is not a failure, a dead line is.
fn send(agent: &ureq::Agent, shared: &Shared, method: &str, parameters: Vec<Value>) -> bool {
    let (url, trans_key) = { let client = lock(shared); (client.url(), client.trans_key.clone()) };
    let mut all = vec![trans_key];
    all.extend(parameters);
    let reply = agent.post(&url).set("Content-Type", "text/xml").send_string(&xml::call(method, &all));
    let mut client = lock(shared);
    match reply {
        Ok(_) | Err(ureq::Error::Status(..)) => {
            client.sent += 1;
            client.fails = 0;
            client.last = Some(Instant::now());
            client.error.clear();
            true
        }
        Err(send_error) => {
            client.fails += 1;
            client.error = send_error.to_string();
            false
        }
    }
}

fn run(shared: Shared) {
    let agent = agent();
    let (mut revision, _) = wbs_plugin::params::since(u64::MAX);
    let mut flips = crate::CONTROL_FLIPS.load(Ordering::Relaxed);
    let mut parameter_count = wbs_plugin::params::count();
    let mut alive = Instant::now();
    loop {
        std::thread::sleep(TICK);
        let (gone, fails, id) = { let client = lock(&shared); (client.gone, client.fails, client.id) };
        if gone || wbs_common::is_shutting_down() {
            return;
        }
        if fails >= FAILURES {
            let url = lock(&shared).url();
            drop_id(id);
            crate::event(format!("client {id} dropped: {url} did not answer {FAILURES} times"));
            return;
        }
        // someone listens: the registry reads at its quick rate
        wbs_plugin::params::want();
        // only what the procedures serve: never a control protocol's own parameter
        let (now, changed) = wbs_plugin::params::since_served(revision);
        if !changed.is_empty() {
            let list: Vec<Value> = {
                let client = lock(&shared);
                changed.iter().filter(|entry| client.wants(&entry.param.path)).map(|entry| json!({"Path": entry.param.path, "Value": entry.value, "Rev": entry.rev})).collect()
            };
            for chunk in list.chunks(BATCH) {
                if !send(&agent, &shared, "ParameterChange", vec![Value::Array(chunk.to_vec())]) {
                    break;
                }
            }
        }
        revision = now;
        let now_flips = crate::CONTROL_FLIPS.load(Ordering::Relaxed);
        if now_flips != flips {
            flips = now_flips;
            send(&agent, &shared, "ControlChange", vec![json!(crate::control())]);
        }
        let count = wbs_plugin::params::count();
        if count != parameter_count {
            parameter_count = count;
            send(&agent, &shared, "ConfigurationChange", vec![json!(count)]);
        }
        if alive.elapsed() >= ALIVE {
            alive = Instant::now();
            send(&agent, &shared, "GetAlive", vec![]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(filter: Option<Vec<&str>>) -> Client {
        Client { id: 0, host: "10.0.0.5".into(), port: 3000, path: "/".into(), trans_key: json!("K"), filter: filter.map(|prefixes| prefixes.into_iter().map(String::from).collect()), sent: 0, fails: 0, last: None, error: String::new(), gone: false }
    }

    #[test]
    fn filters_by_path_or_prefix() {
        assert!(client(None).wants("faders/3/level"));
        let filtered = client(Some(vec!["faders/3", "coms/"]));
        assert!(filtered.wants("faders/3/level"));
        assert!(filtered.wants("faders/3"));
        assert!(!filtered.wants("faders/30/level"));
        assert!(filtered.wants("coms/stn/1/mic"));
        assert!(!filtered.wants("headphones/mute"));
        assert_eq!(client(None).url(), "http://10.0.0.5:3000/");
        let mut version_six = client(None);
        version_six.host = "::1".into();
        assert_eq!(version_six.url(), "http://[::1]:3000/");
    }
}
