// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The procedures. Every call's first param is its TransKey (any text, echoed back), as on a Riedel RRCS server; every
//! answer is a struct that starts with it. Errors are XML-RPC faults (JSON-RPC errors) with the codes in `Fault`.
//!
//! The IS-12 parameters (the Tap's registry, wbs_plugin::params: the objects of every module's IS-12 device) each have
//! their own procedures, named from the path: "faders/3/level" → GetFaders3Level, SetFaders3Level; an action
//! "coms/talkback/all/off" → FireComsTalkbackAllOff. Get only where the parameter is read, Set only where it is set.
//! The same through the generic ones: GetValue / SetValue / Fire with the path.

use crate::{events, Call};
use serde_json::{json, Map, Value};
use wbs_plugin::params::{self, Kind, Param};

/// XML-RPC fault codes (JSON-RPC: the same numbers as `error.code`).
pub mod fault {
    /// No such procedure.
    pub const NO_METHOD: i64 = 1;
    /// The TransKey is missing, or a param has the wrong type.
    pub const BAD_PARAMS: i64 = 2;
    /// No such parameter.
    pub const NO_OBJECT: i64 = 3;
    /// CONTROL is off: read only.
    pub const CONTROL_OFF: i64 = 4;
    /// The module refused the set.
    pub const SET_FAILED: i64 = 5;
    /// The parameter is read only.
    pub const READ_ONLY: i64 = 6;
    /// Not an XML-RPC methodCall.
    pub const PARSE: i64 = 7;
    pub const CLIENTS_FULL: i64 = 8;
}

/// What a procedure gives: its answer, or a fault as (code, message).
pub type Out = Result<Value, (i64, String)>;

fn bad(msg: impl Into<String>) -> (i64, String) {
    (fault::BAD_PARAMS, msg.into())
}

/// Tells if `host` is the caller's own address: the same one, or a name of this machine from this machine.
///
/// Why: a caller speaks for itself. Another host would make the Tap call any address (Tap #54).
fn own_host(from: &str, host: &str) -> bool {
    use std::net::IpAddr;
    let Ok(from) = from.parse::<IpAddr>() else { return false }; // the XTM's own calls have no address to be called at
    match host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        Ok(h) => h == from || (h.is_loopback() && from.is_loopback()),
        Err(_) => host.eq_ignore_ascii_case("localhost") && from.is_loopback(),
    }
}

/// A path as a procedure's name: its words and numbers, each word capitalised ("faders/3/level" → "Faders3Level").
pub fn camel(path: &str) -> String {
    path.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect()
}

/// What the parameter's own procedures are: (Get…, Set…) or (None, Fire…) for an action.
pub fn names(p: &Param) -> (Option<String>, Option<String>) {
    let n = camel(&p.path);
    if p.kind == Kind::Action {
        return (None, p.set.is_some().then(|| format!("Fire{n}")));
    }
    (p.get.is_some().then(|| format!("Get{n}")), p.set.is_some().then(|| format!("Set{n}")))
}

/// The XML-RPC type a parameter's value travels as.
fn xtype(p: &Param) -> &'static str {
    match p.kind {
        Kind::Bool => "boolean",
        Kind::Number { step, .. } if step >= 1.0 => "int",
        Kind::Number { .. } => "double",
        Kind::Enum(_) | Kind::Text => "string",
        Kind::Action => "nil",
    }
}

/// A parameter described (GetObjectProperty, the face's browser).
pub fn describe(p: &Param, value: &Value, rev: u64) -> Value {
    let (g, s) = names(p);
    let mut m = Map::new();
    m.insert("Path".into(), json!(p.path));
    m.insert("Label".into(), json!(p.label));
    m.insert("Module".into(), json!(p.module));
    m.insert("Kind".into(), json!(p.kind.name()));
    m.insert("Type".into(), json!(xtype(p)));
    match &p.kind {
        Kind::Number { min, max, unit, step } => {
            m.insert("Min".into(), json!(min));
            m.insert("Max".into(), json!(max));
            m.insert("Unit".into(), json!(unit));
            m.insert("Step".into(), json!(step));
        }
        Kind::Enum(o) => {
            m.insert("Options".into(), json!(o));
        }
        _ => {}
    }
    m.insert("OnAir".into(), json!(p.on_air));
    m.insert("Get".into(), json!(g));
    m.insert(if p.kind == Kind::Action { "Fire" } else { "Set" }.into(), json!(s));
    m.insert("Value".into(), value.clone());
    m.insert("Rev".into(), json!(rev));
    Value::Object(m)
}

/// The generic procedures: name, signature (return then params, XML-RPC introspection), help.
pub const GENERIC: &[(&str, &str, &str)] = &[
    ("GetAlive", "struct string", "Is the server there: {TransKey, Alive: true}."),
    ("GetVersion", "struct string", "{TransKey, Version, Protocol}: the Tap's version and this protocol's."),
    ("GetState", "struct string", "{TransKey, Control, Modules, Parameters, Clients, Rev}: CONTROL, counts, the registry's revision."),
    ("IsControlOn", "struct string", "{TransKey, Control}: Set and Fire work only while CONTROL is on."),
    ("GetModules", "struct string", "{TransKey, Modules: [{Name, Parameters}]}: every module that has parameters."),
    ("GetObjectList", "struct string string", "{TransKey, Objects: [path]}: the parameters of a module (\"\": all)."),
    ("GetObjectProperty", "struct string string", "{TransKey, Object}: a parameter: Label, Kind, Type, Min/Max/Unit/Step or Options, its Get/Set/Fire procedures, Value."),
    ("GetValue", "struct string string", "{TransKey, Path, Value, Rev}: a parameter's value."),
    ("GetValues", "struct string array", "{TransKey, Values: {path: value}}: several (an array of paths, or a module's name as a string)."),
    ("GetChanges", "struct string int", "{TransKey, Rev, Values: {path: value}}: every value changed after Rev (0: all); poll with the Rev it answers."),
    ("SetValue", "struct string string any", "{TransKey, Path, Value}: a parameter set (CONTROL on); a number is clamped to its range."),
    ("SetValues", "struct string struct", "{TransKey, Values, Errors}: several set ({path: value}); each one's error said, the rest still set."),
    ("Fire", "struct string string", "{TransKey, Path}: an action fired (CONTROL on)."),
    ("RegisterForAllEvents", "struct string int string string", "{TransKey, Client}: ParameterChange, ControlChange, ConfigurationChange and GetAlive are called on http://<host>:<port><path> (host: the caller, also when left out; another address is a fault). At most 16 clients."),
    ("RegisterForEvents", "struct string int string array string", "{TransKey, Client}: as RegisterForAllEvents, only for these paths or path prefixes (\"faders/\", \"coms/stn/3/\")."),
    ("UnregisterForAllEvents", "struct string int string string", "{TransKey, Removed}: that client's events stopped."),
    ("system.listMethods", "array", "Every procedure's name."),
    ("system.methodHelp", "string string", "A procedure's help."),
    ("system.methodSignature", "array string", "A procedure's signature: [[return, params…]]."),
    ("system.multicall", "array array", "Several calls at once: [{methodName, params}] → [[result] or {faultCode, faultString}]."),
];

/// A parameter's procedure: (entry, Get | Set | Fire).
fn by_name(name: &str) -> Option<(params::Entry, &'static str)> {
    let (verb, rest) = ["Get", "Set", "Fire"].iter().find_map(|v| name.strip_prefix(v).map(|r| (*v, r)))?;
    if rest.is_empty() || GENERIC.iter().any(|g| g.0 == name) {
        return None;
    }
    params::served().into_iter().find(|e| camel(&e.param.path) == rest).filter(|e| {
        let (g, s) = names(&e.param);
        match verb {
            "Get" => g.is_some(),
            _ => s.as_deref() == Some(name),
        }
    }).map(|e| (e, verb))
}

/// Every procedure: the generic ones, then each parameter's.
pub fn list() -> Vec<Value> {
    let mut v: Vec<Value> = GENERIC.iter().map(|(n, sig, help)| json!({"name": n, "signature": sig, "help": help})).collect();
    let mut seen = std::collections::HashSet::new();
    for e in params::served() {
        let p = &e.param;
        let (g, s) = names(p);
        let t = xtype(p);
        if let Some(g) = g.filter(|g| seen.insert(g.clone())) {
            v.push(json!({"name": g, "signature": format!("struct string"), "help": format!("{}: {{TransKey, Value}} ({t})", p.label), "path": p.path, "module": p.module, "verb": "Get"}));
        }
        if let Some(s) = s.filter(|s| seen.insert(s.clone())) {
            let (sig, help) = if p.kind == Kind::Action {
                ("struct string".to_string(), format!("{}: fired (CONTROL on)", p.label))
            } else {
                (format!("struct string {t}"), format!("{}: set to the value (CONTROL on){}", p.label, range(p)))
            };
            v.push(json!({"name": s, "signature": sig, "help": help, "path": p.path, "module": p.module, "verb": if p.kind == Kind::Action { "Fire" } else { "Set" }}));
        }
    }
    v
}

fn range(p: &Param) -> String {
    match &p.kind {
        Kind::Number { min, max, unit, .. } => format!(", {min} … {max}{}", if unit.is_empty() { String::new() } else { format!(" {unit}") }),
        Kind::Enum(o) => format!(", one of {}", o.join(", ")),
        _ => String::new(),
    }
}

fn tk(params: &[Value]) -> Result<Value, (i64, String)> {
    match params.first() {
        Some(v @ (Value::String(_) | Value::Number(_))) => Ok(v.clone()),
        Some(Value::Null) | None => Err(bad("the first param is the TransKey (any text)")),
        Some(_) => Err(bad("the TransKey is text")),
    }
}

fn arg<'a>(params: &'a [Value], i: usize, what: &str) -> Result<&'a Value, (i64, String)> {
    params.get(i).ok_or_else(|| bad(format!("param {} is {what}", i + 1)))
}

fn text<'a>(params: &'a [Value], i: usize, what: &str) -> Result<&'a str, (i64, String)> {
    arg(params, i, what)?.as_str().ok_or_else(|| bad(format!("param {} ({what}) is text", i + 1)))
}

fn entry(path: &str) -> Result<params::Entry, (i64, String)> {
    params::find_served(path).ok_or_else(|| (fault::NO_OBJECT, format!("no parameter {path}")))
}

fn answer(tk: Value, rest: Value) -> Value {
    let mut m = Map::new();
    m.insert("TransKey".into(), tk);
    if let Value::Object(r) = rest {
        m.extend(r);
    }
    Value::Object(m)
}

/// Set one: CONTROL, then the parameter's own checks (read only, kind, range), through its module's POST.
fn set(path: &str, value: &Value) -> Result<Value, (i64, String)> {
    if !crate::control() {
        return Err((fault::CONTROL_OFF, "CONTROL is off: RPC is read only".into()));
    }
    let e = entry(path)?;
    if e.param.set.is_none() {
        return Err((fault::READ_ONLY, format!("{path} is read only")));
    }
    if e.param.kind == Kind::Action {
        return Err(bad(format!("{path} is an action: Fire it")));
    }
    params::set(path, value).map_err(|m| (fault::SET_FAILED, m))?;
    Ok(params::value(path))
}

fn fire(path: &str) -> Result<(), (i64, String)> {
    if !crate::control() {
        return Err((fault::CONTROL_OFF, "CONTROL is off: RPC is read only".into()));
    }
    let e = entry(path)?;
    if e.param.kind != Kind::Action {
        return Err(bad(format!("{path} is not an action")));
    }
    if e.param.set.is_none() {
        return Err((fault::READ_ONLY, format!("{path} has nothing to fire")));
    }
    params::set(path, &Value::Null).map(|_| ()).map_err(|m| (fault::SET_FAILED, m))
}

/// One call, answered.
pub fn dispatch(c: &Call, name: &str, p: &[Value]) -> Out {
    match name {
        "system.listMethods" => return Ok(json!(list().iter().map(|m| m["name"].clone()).collect::<Vec<_>>())),
        "system.methodHelp" | "system.methodSignature" => {
            let n = p.first().and_then(Value::as_str).ok_or_else(|| bad("param 1 is a procedure's name"))?;
            let m = list().into_iter().find(|m| m["name"] == n).ok_or_else(|| (fault::NO_METHOD, format!("no procedure {n}")))?;
            return Ok(if name == "system.methodHelp" {
                m["help"].clone()
            } else {
                json!([m["signature"].as_str().unwrap_or("").split(' ').collect::<Vec<_>>()])
            });
        }
        "system.multicall" => {
            let calls = p.first().and_then(Value::as_array).ok_or_else(|| bad("param 1 is an array of {methodName, params}"))?;
            let out = calls
                .iter()
                .map(|x| {
                    let n = x["methodName"].as_str().unwrap_or("");
                    let a = x["params"].as_array().cloned().unwrap_or_default();
                    if n == "system.multicall" {
                        return json!({"faultCode": fault::BAD_PARAMS, "faultString": "system.multicall inside system.multicall"});
                    }
                    match dispatch(c, n, &a) {
                        Ok(v) => json!([v]),
                        Err((code, s)) => json!({"faultCode": code, "faultString": s}),
                    }
                })
                .collect();
            return Ok(Value::Array(out));
        }
        _ => {}
    }
    let t = tk(p);
    match name {
        "GetAlive" => Ok(answer(t?, json!({"Alive": true}))),
        "GetVersion" => Ok(answer(t?, json!({"Version": env!("CARGO_PKG_VERSION"), "Protocol": crate::PROTOCOL}))),
        "IsControlOn" => Ok(answer(t?, json!({"Control": crate::control()}))),
        "GetState" => {
            let all = params::served();
            let mut mods: Vec<&str> = all.iter().map(|e| e.param.module).collect();
            mods.dedup();
            let (rev, _) = params::since_served(u64::MAX);
            Ok(answer(t?, json!({"Control": crate::control(), "Modules": mods.len(), "Parameters": all.len(), "Clients": events::count(), "Rev": rev})))
        }
        "GetModules" => {
            let mut mods: Vec<(&'static str, usize)> = Vec::new();
            for e in params::served() {
                match mods.iter_mut().find(|m| m.0 == e.param.module) {
                    Some(m) => m.1 += 1,
                    None => mods.push((e.param.module, 1)),
                }
            }
            Ok(answer(t?, json!({"Modules": mods.iter().map(|(n, c)| json!({"Name": n, "Parameters": c})).collect::<Vec<_>>()})))
        }
        "GetObjectList" => {
            let t = t?;
            let m = p.get(1).and_then(Value::as_str).unwrap_or("");
            let list: Vec<String> = params::served().into_iter().filter(|e| m.is_empty() || e.param.module == m).map(|e| e.param.path).collect();
            Ok(answer(t, json!({"Objects": list})))
        }
        "GetObjectProperty" => {
            let t = t?;
            let e = entry(text(p, 1, "a parameter's path")?)?;
            Ok(answer(t, json!({"Object": describe(&e.param, &e.value, e.rev)})))
        }
        "GetValue" => {
            let t = t?;
            params::want();
            let e = entry(text(p, 1, "a parameter's path")?)?;
            Ok(answer(t, json!({"Path": e.param.path, "Value": e.value, "Rev": e.rev})))
        }
        "GetValues" => {
            let t = t?;
            params::want();
            let mut out = Map::new();
            match arg(p, 1, "an array of paths, or a module's name")? {
                Value::Array(a) => {
                    for x in a {
                        let path = x.as_str().ok_or_else(|| bad("a path is text"))?;
                        out.insert(path.to_string(), entry(path)?.value);
                    }
                }
                Value::String(m) => {
                    for e in params::served().into_iter().filter(|e| m.is_empty() || e.param.module == m.as_str()) {
                        out.insert(e.param.path, e.value);
                    }
                }
                _ => return Err(bad("param 2 is an array of paths, or a module's name")),
            }
            Ok(answer(t, json!({"Values": out})))
        }
        "GetChanges" => {
            let t = t?;
            params::want();
            let since = p.get(1).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as u64;
            // 0: every parameter, also those not read yet
            let (rev, list) = if since == 0 { (params::since_served(u64::MAX).0, params::served()) } else { params::since_served(since) };
            let vals: Map<String, Value> = list.into_iter().map(|e| (e.param.path, e.value)).collect();
            Ok(answer(t, json!({"Rev": rev, "Values": vals})))
        }
        "SetValue" => {
            let t = t?;
            let path = text(p, 1, "a parameter's path")?;
            let v = set(path, arg(p, 2, "the value")?)?;
            Ok(answer(t, json!({"Path": path, "Value": v})))
        }
        "SetValues" => {
            let t = t?;
            let m = arg(p, 1, "a struct {path: value}")?.as_object().ok_or_else(|| bad("param 2 is a struct {path: value}"))?;
            let mut vals = Map::new();
            let mut errs = Map::new();
            for (path, v) in m {
                match set(path, v) {
                    Ok(now) => {
                        vals.insert(path.clone(), now);
                    }
                    Err((code, s)) if code == fault::CONTROL_OFF => return Err((code, s)),
                    Err((_, s)) => {
                        errs.insert(path.clone(), json!(s));
                    }
                }
            }
            Ok(answer(t, json!({"Values": vals, "Errors": errs})))
        }
        "Fire" => {
            let t = t?;
            let path = text(p, 1, "an action's path")?;
            fire(path)?;
            Ok(answer(t, json!({"Path": path})))
        }
        "RegisterForAllEvents" | "RegisterForEvents" | "UnregisterForAllEvents" => {
            let t = t?;
            let port = arg(p, 1, "the client's port")?.as_f64().filter(|n| *n >= 1.0 && *n <= 65535.0).ok_or_else(|| bad("param 2 is the client's port"))? as u16;
            let path = p.get(2).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("/");
            let (filter, host_at) = if name == "RegisterForEvents" {
                let f: Vec<String> = arg(p, 3, "an array of paths or prefixes")?
                    .as_array()
                    .ok_or_else(|| bad("param 4 is an array of paths or prefixes"))?
                    .iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect();
                (Some(f), 4)
            } else {
                (None, 3)
            };
            let host = p.get(host_at).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| c.from.clone());
            if !own_host(&c.from, &host) {
                return Err(bad(format!("host {host} is not your own address ({}): a client registers only itself", c.from)));
            }
            if name == "UnregisterForAllEvents" {
                return Ok(answer(t, json!({"Removed": events::remove(&host, port, path)})));
            }
            let id = events::add(&host, port, path, t.clone(), filter)
                .ok_or_else(|| (fault::CLIENTS_FULL, format!("{} clients are registered, the most there can be: unregister one first", events::MAX)))?;
            Ok(answer(t, json!({"Client": id})))
        }
        _ => {
            let (e, verb) = by_name(name).ok_or_else(|| (fault::NO_METHOD, format!("no procedure {name} (system.listMethods lists them)")))?;
            let t = t?;
            let path = e.param.path.clone();
            match verb {
                "Get" => {
                    params::want();
                    Ok(answer(t, json!({"Value": e.value, "Rev": e.rev})))
                }
                "Set" => {
                    let v = set(&path, arg(p, 1, "the value")?)?;
                    Ok(answer(t, json!({"Value": v})))
                }
                _ => {
                    fire(&path)?;
                    Ok(answer(t, json!({"Fired": true})))
                }
            }
        }
    }
}
