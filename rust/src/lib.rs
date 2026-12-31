// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! RPC (Remote Procedure Call; the CONTROL → RPC rack of the XTM (Ward-Beck XTM console); user, 2026-12-12: "a control
//! rack created called RPC: the remote procedure calls for all of the IS-12 parameters … the classic gets and sets", the
//! skeleton after jlommori/riedel_rrcs, a client of Riedel's RRCS (Riedel Router Control Service)).
//!
//! The server (server.rs): XML-RPC (eXtensible Markup Language RPC) and JSON-RPC (JavaScript Object Notation RPC) 2.0
//! over HTTP (HyperText Transfer Protocol) on :9016 (WBS_RPC_PORT; IS-07 is :9013, IS-12 :9014,
//! ST 2138 :9015). The procedures (methods.rs): every parameter of every module's IS-12 device (the Tap's parameter
//! registry) its own GetX / SetX / FireX, the generic GetValue / SetValue / Fire, the object lists and descriptions,
//! XML-RPC introspection and multicall. Every call's first parameter is a TransKey, echoed first in its answer, as RRCS
//! does. Events (events.rs): a client registers its own XML-RPC server (RegisterForAllEvents / RegisterForEvents)
//! and is called back with ParameterChange, ControlChange, ConfigurationChange and GetAlive.
//!
//! Writes only while CONTROL is on (on by default; a saved choice in rpc.json beside the log wins). Served on every interface while
//! the install profile announces, else on this machine only (127.0.0.1); WBS_RPC_LIVE=1 serves every interface anyway.
//!
//!   GET  /api/rpc          {port, local_only, control, protocol, procedures, parameters, modules, clients, calls, events}
//!   GET  /api/rpc/methods  {methods: [{name, signature, help, path?, module?, verb?}]}
//!   POST /api/rpc          {"control": true or false} | {"drop": client id} | {"call": {"method": name, "params": [TransKey, …]}}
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
use wbs_common::now_seconds;

/// This protocol's name and version (GetVersion).
pub const PROTOCOL: &str = "WBS RPC 1.0";
const CALLS: usize = 60;
const EVENTS: usize = 40;

pub(crate) fn lock<Guarded>(mutex: &Mutex<Guarded>) -> MutexGuard<'_, Guarded> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Who called (an IP (Internet Protocol) address, or "XTM" for the face's own calls).
pub struct Call {
    /// The caller's IP address, or "XTM".
    pub from: String,
    /// The caller may write (wbs_common::guard::control_write_allowed; always for the XTM's own calls).
    pub may_write: bool,
}

/// The port that the server listens on: WBS_RPC_PORT, else 9016.
pub fn port() -> u16 {
    std::env::var("WBS_RPC_PORT").ok().and_then(|value| value.trim().parse().ok()).unwrap_or(9016)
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
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    lock(STATE.get_or_init(|| {
        let saved: Value = std::fs::read_to_string(save_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        Mutex::new(State { control: saved["control"].as_bool().unwrap_or(true), calls: VecDeque::new(), events: VecDeque::new(), requests: 0, faults: 0 })
    }))
}

/// CONTROL: Set and Fire work only while it is on.
pub fn control() -> bool {
    state().control
}

/// Bumped on every CONTROL flip (a client told of a quick on → off as well).
pub(crate) static CONTROL_FLIPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn set_control(on: bool) {
    let mut current = state();
    if current.control == on {
        return;
    }
    current.control = on;
    CONTROL_FLIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let saved = json!({"control": on});
    if let Err(write_error) = std::fs::write(save_path(), serde_json::to_string_pretty(&saved).unwrap_or_default()) {
        wbs_log::warn("RPC", &format!("save {}: {write_error}", save_path().display()));
    }
    drop(current);
    event(format!("CONTROL {}", if on { "on: clients may set" } else { "off: read only" }));
}

pub(crate) fn event(message: String) {
    wbs_log::information("RPC", &message);
    let mut current = state();
    current.events.push_back((now_seconds(), message));
    while current.events.len() > EVENTS {
        current.events.pop_front();
    }
}

/// Gives a text for the CALLS list, cut at 200 characters. Why: the list keeps 60 calls, and a request can hold a method
/// name or a TransKey of megabytes.
fn clip(text: &str) -> String {
    text.char_indices().nth(200).map_or_else(|| text.to_string(), |(end, _)| format!("{}…", &text[..end]))
}

/// A call answered, kept for the face's CALLS list (the last 60). The keys as on the wire: "t" the time, "tk" the
/// TransKey, "ms" the milliseconds it took.
pub(crate) fn log_call(from: &str, via: &str, method: &str, trans_key: &Value, outcome: &methods::Outcome, took: Duration) {
    let mut current = state();
    current.requests += 1;
    let mut logged = Map::new();
    logged.insert("t".into(), json!(now_seconds()));
    logged.insert("from".into(), json!(from));
    logged.insert("via".into(), json!(via));
    logged.insert("method".into(), json!(clip(method)));
    // any value: a long one shows as its cut text
    let key_text = trans_key.to_string();
    logged.insert("tk".into(), if key_text.len() > 200 { json!(clip(&key_text)) } else { trans_key.clone() });
    logged.insert("ms".into(), json!((took.as_secs_f64() * 1000.0 * 10.0).round() / 10.0));
    match outcome {
        Ok(_) => {
            logged.insert("ok".into(), json!(true));
        }
        Err((code, message)) => {
            current.faults += 1;
            logged.insert("ok".into(), json!(false));
            logged.insert("fault".into(), json!({"code": code, "message": clip(message)}));
        }
    }
    current.calls.push_back(Value::Object(logged));
    while current.calls.len() > CALLS {
        current.calls.pop_front();
    }
}

/// The port, bound at the start or tried again each 30 seconds while taken (Tap #74).
static SERVING: OnceLock<Arc<Binding>> = OnceLock::new();

/// (port, this machine only) while served.
pub fn serving() -> Option<(u16, bool)> {
    SERVING.get().and_then(|binding| binding.served())
}

/// True while the port is taken by another program (the face says PORT TAKEN).
pub fn port_taken() -> bool {
    SERVING.get().is_some_and(|binding| binding.port_taken())
}

/// Binds the port and serves on a thread of its own. The plugin calls it once, when the Tap starts. A port taken now
/// is tried again each 30 seconds (Tap #74).
pub fn start() {
    // every interface only where the profile's firewall opens :9016 (linux/tap-ports.tsv, Tap #83)
    let _ = SERVING.set(listen(port(), !wbs_common::profile::lan("rpc", Some("WBS_RPC_LIVE")), wbs_common::bind::RETRY));
}

/// Binds `port` (this machine only when `local`), each `every` until free, and serves it. Why: start() and the test of
/// a taken port.
pub(crate) fn listen(port: u16, local: bool, every: std::time::Duration) -> Arc<Binding> {
    let address = if local { "127.0.0.1" } else { "0.0.0.0" };
    wbs_common::bind::keep_bound_every(every, "RPC", "RPC", port, local, move || std::net::TcpListener::bind((address, port)), move |listener| {
        std::thread::Builder::new().name("rpc-server".into()).spawn(move || server::serve(listener)).ok();
        wbs_log::information("RPC", &format!("XML-RPC / JSON-RPC on {}:{port}", if local { "127.0.0.1" } else { "every interface" }));
    })
}

/// Its device for GET /api/plugins: the server. Counters only.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let (control, requests, faults) = { let current = state(); (current.control, current.requests, current.faults) };
    vec![wbs_plugin::Device {
        id: "server".into(),
        label: "RPC SERVER".into(),
        kind: "rpc-server".into(),
        on: serving().is_some(),
        endpoints: vec!["/api/rpc#control".into(), "/api/rpc/methods".into()],
        extra: json!({"port": serving().map(|served| served.0).unwrap_or_else(port), "local_only": serving().map(|served| served.1), "port_taken": port_taken(), "control": control,
                      "requests": requests, "faults": faults, "clients": events::count()}),
        ..Default::default()
    }]
}

/// GET /api/rpc
pub fn status() -> Value {
    let all = wbs_plugin::params::served();
    let mut modules: Vec<&str> = all.iter().map(|entry| entry.param.module).collect();
    modules.dedup();
    let current = state();
    json!({
        "port": serving().map(|served| served.0).unwrap_or_else(port),
        "serving": serving().is_some(),
        "port_taken": port_taken(),
        "local_only": serving().map(|served| served.1),
        "control": current.control,
        "protocol": PROTOCOL,
        "procedures": methods::GENERIC.len() + all.iter().map(|entry| { let (getter, setter) = methods::names(&entry.param); getter.is_some() as usize + setter.is_some() as usize }).sum::<usize>(),
        "parameters": all.len(),
        "modules": modules.len(),
        "requests": current.requests,
        "faults": current.faults,
        "clients": events::list(),
        "calls": current.calls.iter().rev().cloned().collect::<Vec<_>>(),
        "events": current.events.iter().rev().map(|(time, message)| json!({"t": time, "msg": message})).collect::<Vec<_>>(),
    })
}

/// POST /api/rpc
pub fn post(body: &Map<String, Value>) -> Result<Value, String> {
    if let Some(on) = body.get("control").and_then(Value::as_bool) {
        set_control(on);
    }
    if let Some(id) = body.get("drop").and_then(Value::as_u64) {
        if events::drop_id(id) {
            event(format!("client {id} dropped from the XTM"));
        }
    }
    if let Some(call) = body.get("call") {
        let name = call["method"].as_str().ok_or("call.method: a procedure's name")?;
        let parameters = call["params"].as_array().cloned().unwrap_or_default();
        let at = std::time::Instant::now();
        let outcome = methods::dispatch(&Call { from: "XTM".into(), may_write: true }, name, &parameters);
        log_call("XTM", "xtm", name, parameters.first().unwrap_or(&Value::Null), &outcome, at.elapsed());
        return Ok(match outcome {
            Ok(result) => json!({"result": result}),
            Err((code, message)) => json!({"fault": {"code": code, "message": message}}),
        });
    }
    Ok(status())
}

#[cfg(test)]
mod tests;
