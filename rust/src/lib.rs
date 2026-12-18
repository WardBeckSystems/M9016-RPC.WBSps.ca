// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! RPC (the XTM's CONTROL → RPC rack; user, 2026-12-12: "a control rack created called RPC: the remote procedure calls
//! for all of the IS-12 parameters … the classic gets and sets", the skeleton after jlommori/riedel_rrcs, a client of
//! Riedel's RRCS).
//!
//! The server (server.rs): XML-RPC and JSON-RPC 2.0 over HTTP on :9016 (WBS_RPC_PORT; IS-07 is :9013, IS-12 :9014,
//! ST 2138 :9015). The procedures (methods.rs): every parameter of every module's IS-12 device (the Tap's parameter
//! registry) its own GetX / SetX / FireX, the generic GetValue / SetValue / Fire, the object lists and descriptions,
//! XML-RPC introspection and multicall. Every call's first param is a TransKey, echoed first in its answer, as RRCS
//! does. Events (events.rs): a client registers its own XML-RPC server (RegisterForAllEvents / RegisterForEvents)
//! and is called back with ParameterChange, ControlChange, ConfigurationChange and GetAlive.
//!
//! Writes only while CONTROL is on (off by default, kept in rpc.json beside the log). Served on every interface while
//! the install profile announces, else on this machine only (127.0.0.1); WBS_RPC_LIVE=1 serves every interface anyway.
//!
//!   GET  /api/rpc          {port, local_only, control, protocol, procedures, parameters, modules, clients, calls, events}
//!   GET  /api/rpc/methods  {methods: [{name, signature, help, path?, module?, verb?}]}
//!   POST /api/rpc          {"control": bool} | {"drop": client id} | {"call": {"method": name, "params": [TransKey, …]}}
//!                          (a call answers {result} or {fault: {code, message}}, and shows in the calls as from XTM)

pub mod events;
pub mod methods;
mod plugin;
pub mod server;
pub mod xml;
pub use plugin::plug;

use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use wbs_common::bind::Binding;
use wbs_common::now_f64;

/// This protocol's name and version (GetVersion).
pub const PROTOCOL: &str = "WBS RPC 1.0";
const CALLS: usize = 60;
const EVENTS: usize = 40;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who called (an IP, or "XTM" for the face's own calls).
pub struct Call {
    /// The caller's IP, or "XTM".
    pub from: String,
}

/// The port that the server listens on: WBS_RPC_PORT, else 9016.
pub fn port() -> u16 {
    std::env::var("WBS_RPC_PORT").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(9016)
}

/// Serve this machine only: the install profile announces nothing, or a dry run (WBS_RPC_LIVE=1: every interface).
pub fn quiet() -> bool {
    !wbs_common::profile::announce_with(Some("WBS_RPC_LIVE"))
}

struct State {
    control: bool,
    calls: VecDeque<Value>,
    events: VecDeque<(f64, String)>,
    requests: u64,
    faults: u64,
}

fn save_path() -> std::path::PathBuf {
    std::env::var("WBS_RPC_FILE").map(Into::into).unwrap_or_else(|_| wbs_log::log_path().with_file_name("rpc.json"))
}

fn state() -> MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    lock(S.get_or_init(|| {
        let v: Value = std::fs::read_to_string(save_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        Mutex::new(State { control: v["control"].as_bool().unwrap_or(false), calls: VecDeque::new(), events: VecDeque::new(), requests: 0, faults: 0 })
    }))
}

/// CONTROL: Set and Fire work only while it is on.
pub fn control() -> bool {
    state().control
}

/// Bumped on every CONTROL flip (a client told of a quick on → off as well).
pub(crate) static CONTROL_FLIPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn set_control(on: bool) {
    let mut st = state();
    if st.control == on {
        return;
    }
    st.control = on;
    CONTROL_FLIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let v = json!({"control": on});
    if let Err(e) = std::fs::write(save_path(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
        wbs_log::warn("RPC", &format!("save {}: {e}", save_path().display()));
    }
    drop(st);
    event(format!("CONTROL {}", if on { "on: clients may set" } else { "off: read only" }));
}

pub(crate) fn event(msg: String) {
    wbs_log::info("RPC", &msg);
    let mut st = state();
    st.events.push_back((now_f64(), msg));
    while st.events.len() > EVENTS {
        st.events.pop_front();
    }
}

/// A call answered, kept for the face's CALLS list (the last 60).
pub(crate) fn log_call(from: &str, via: &str, method: &str, tk: &Value, r: &methods::Out, took: Duration) {
    let mut st = state();
    st.requests += 1;
    let mut c = Map::new();
    c.insert("t".into(), json!(now_f64()));
    c.insert("from".into(), json!(from));
    c.insert("via".into(), json!(via));
    c.insert("method".into(), json!(method));
    c.insert("tk".into(), tk.clone());
    c.insert("ms".into(), json!((took.as_secs_f64() * 1000.0 * 10.0).round() / 10.0));
    match r {
        Ok(_) => {
            c.insert("ok".into(), json!(true));
        }
        Err((code, s)) => {
            st.faults += 1;
            c.insert("ok".into(), json!(false));
            c.insert("fault".into(), json!({"code": code, "message": s}));
        }
    }
    st.calls.push_back(Value::Object(c));
    while st.calls.len() > CALLS {
        st.calls.pop_front();
    }
}

/// The port, bound at the start or tried again each 30 s while taken (Tap #74).
static SERVING: OnceLock<Arc<Binding>> = OnceLock::new();

/// (port, this machine only) while served.
pub fn serving() -> Option<(u16, bool)> {
    SERVING.get().and_then(|b| b.served())
}

/// True while the port is taken by another program (the face says PORT TAKEN).
pub fn port_taken() -> bool {
    SERVING.get().is_some_and(|b| b.port_taken())
}

/// Binds the port and serves on a thread of its own. The plugin calls it once, when the Tap starts. A port taken now
/// is tried again each 30 s (Tap #74).
pub fn start() {
    // every interface only where the profile's firewall opens :9016 (linux/tap-ports.tsv, Tap #83)
    let _ = SERVING.set(listen(port(), !wbs_common::profile::lan("rpc", Some("WBS_RPC_LIVE")), wbs_common::bind::RETRY));
}

/// Binds `p` (this machine only when `local`), each `every` until free, and serves it. Why: start() and the test of a
/// taken port.
pub(crate) fn listen(p: u16, local: bool, every: std::time::Duration) -> Arc<Binding> {
    let ip = if local { "127.0.0.1" } else { "0.0.0.0" };
    wbs_common::bind::keep_bound_every(every, "RPC", "RPC", p, local, move || std::net::TcpListener::bind((ip, p)), move |l| {
        std::thread::Builder::new().name("rpc-server".into()).spawn(move || server::serve(l)).ok();
        wbs_log::info("RPC", &format!("XML-RPC / JSON-RPC on {}:{p}", if local { "127.0.0.1" } else { "every interface" }));
    })
}

/// Its device for GET /api/plugins: the server. Counters only.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (control, requests, faults) = { let st = state(); (st.control, st.requests, st.faults) };
    vec![wbs_plugin::Device {
        id: "server".into(),
        label: "RPC SERVER".into(),
        kind: "rpc-server".into(),
        on: serving().is_some(),
        endpoints: vec!["/api/rpc#control".into(), "/api/rpc/methods".into()],
        extra: json!({"port": serving().map(|s| s.0).unwrap_or_else(port), "local_only": serving().map(|s| s.1), "port_taken": port_taken(), "control": control,
                      "requests": requests, "faults": faults, "clients": events::count()}),
        ..Default::default()
    }]
}

/// GET /api/rpc
pub fn status() -> Value {
    let all = wbs_plugin::params::served();
    let mut mods: Vec<&str> = all.iter().map(|e| e.param.module).collect();
    mods.dedup();
    let st = state();
    json!({
        "port": serving().map(|s| s.0).unwrap_or_else(port),
        "serving": serving().is_some(),
        "port_taken": port_taken(),
        "local_only": serving().map(|s| s.1),
        "control": st.control,
        "protocol": PROTOCOL,
        "procedures": methods::GENERIC.len() + all.iter().map(|e| { let (g, s) = methods::names(&e.param); g.is_some() as usize + s.is_some() as usize }).sum::<usize>(),
        "parameters": all.len(),
        "modules": mods.len(),
        "requests": st.requests,
        "faults": st.faults,
        "clients": events::list(),
        "calls": st.calls.iter().rev().cloned().collect::<Vec<_>>(),
        "events": st.events.iter().rev().map(|(t, m)| json!({"t": t, "msg": m})).collect::<Vec<_>>(),
    })
}

/// POST /api/rpc
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    if let Some(on) = d.get("control").and_then(Value::as_bool) {
        set_control(on);
    }
    if let Some(id) = d.get("drop").and_then(Value::as_u64) {
        if events::drop_id(id) {
            event(format!("client {id} dropped from the XTM"));
        }
    }
    if let Some(c) = d.get("call") {
        let name = c["method"].as_str().ok_or("call.method: a procedure's name")?;
        let params = c["params"].as_array().cloned().unwrap_or_default();
        let at = std::time::Instant::now();
        let r = methods::dispatch(&Call { from: "XTM".into() }, name, &params);
        log_call("XTM", "xtm", name, params.first().unwrap_or(&Value::Null), &r, at.elapsed());
        return Ok(match r {
            Ok(v) => json!({"result": v}),
            Err((code, s)) => json!({"fault": {"code": code, "message": s}}),
        });
    }
    Ok(status())
}

#[cfg(test)]
mod tests;
