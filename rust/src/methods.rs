// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The procedures. Every call's first parameter is its TransKey (any text, echoed back), as on a Riedel RRCS (Riedel
//! Router Control Service) server; every answer is a struct that starts with it. Errors are XML-RPC (eXtensible Markup
//! Language Remote Procedure Call) faults (JSON-RPC (JavaScript Object Notation Remote Procedure Call) errors) with the
//! codes in `fault`.
//!
//! The IS-12 parameters (the Tap's parameter registry in the wbs_plugin crate: the objects of every module's IS-12 device) each have
//! their own procedures, named from the path: "faders/3/level" → GetFaders3Level, SetFaders3Level; an action
//! "coms/talkback/all/off" → FireComsTalkbackAllOff. Get only where the parameter is read, Set only where it is set.
//! The same through the generic ones: GetValue / SetValue / Fire with the path.

use crate::{events, Call};
use serde_json::{json, Map, Value};
use wbs_plugin::params::{self, Kind, Parameter};

/// XML-RPC fault codes (JSON-RPC: the same numbers as `error.code`).
pub mod fault {
    /// No such procedure.
    pub const NO_METHOD: i64 = 1;
    /// The TransKey is missing, or a parameter has the wrong type.
    pub const BAD_PARAMETERS: i64 = 2;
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
    /// As many clients are registered as there can be.
    pub const CLIENTS_FULL: i64 = 8;
}

/// What a procedure gives: its answer, or a fault as (code, message).
pub type Outcome = Result<Value, (i64, String)>;

fn bad(message: impl Into<String>) -> (i64, String) {
    (fault::BAD_PARAMETERS, message.into())
}

/// Tells if `host` is the caller's own address: the same one, or a name of this machine from this machine.
///
/// Why: a caller speaks for itself. Another host would make the Tap call any address (Tap #54).
fn own_host(from: &str, host: &str) -> bool {
    use std::net::IpAddr;
    let Ok(from) = from.parse::<IpAddr>() else { return false }; // the own calls of the XTM (Ward-Beck XTM console) have no address to be called at
    match host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
        Ok(address) => address == from || (address.is_loopback() && from.is_loopback()),
        Err(_) => host.eq_ignore_ascii_case("localhost") && from.is_loopback(),
    }
}

/// A path as a procedure's name: its words and numbers, each word capitalised ("faders/3/level" → "Faders3Level").
pub fn camel(path: &str) -> String {
    path.split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut characters = word.chars();
            characters.next().map(|first| first.to_ascii_uppercase().to_string() + characters.as_str()).unwrap_or_default()
        })
        .collect()
}

/// What the parameter's own procedures are: (Get…, Set…) or (None, Fire…) for an action.
pub fn names(parameter: &Parameter) -> (Option<String>, Option<String>) {
    let name = camel(&parameter.path);
    if parameter.kind == Kind::Action {
        return (None, parameter.set.is_some().then(|| format!("Fire{name}")));
    }
    (parameter.get.is_some().then(|| format!("Get{name}")), parameter.set.is_some().then(|| format!("Set{name}")))
}

/// The XML-RPC type a parameter's value travels as.
fn value_type(parameter: &Parameter) -> &'static str {
    match parameter.kind {
        Kind::Bool => "boolean",
        Kind::Number { step, .. } if step >= 1.0 => "int",
        Kind::Number { .. } => "double",
        Kind::Enum(_) | Kind::Text => "string",
        Kind::Action => "nil",
    }
}

/// A parameter described (GetObjectProperty, the face's browser).
pub fn describe(parameter: &Parameter, value: &Value, revision: u64) -> Value {
    let (getter, setter) = names(parameter);
    let mut described = Map::new();
    described.insert("Path".into(), json!(parameter.path));
    described.insert("Label".into(), json!(parameter.label));
    described.insert("Module".into(), json!(parameter.module));
    described.insert("Kind".into(), json!(parameter.kind.name()));
    described.insert("Type".into(), json!(value_type(parameter)));
    match &parameter.kind {
        Kind::Number { min, max, unit, step } => {
            described.insert("Min".into(), json!(min));
            described.insert("Max".into(), json!(max));
            described.insert("Unit".into(), json!(unit));
            described.insert("Step".into(), json!(step));
        }
        Kind::Enum(options) => {
            described.insert("Options".into(), json!(options));
        }
        _ => {}
    }
    described.insert("OnAir".into(), json!(parameter.on_air));
    described.insert("Get".into(), json!(getter));
    described.insert(if parameter.kind == Kind::Action { "Fire" } else { "Set" }.into(), json!(setter));
    described.insert("Value".into(), value.clone());
    described.insert("Rev".into(), json!(revision));
    Value::Object(described)
}

/// The generic procedures: name, signature (return then parameters, XML-RPC introspection), help.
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
    let (verb, rest) = ["Get", "Set", "Fire"].iter().find_map(|verb| name.strip_prefix(verb).map(|rest| (*verb, rest)))?;
    if rest.is_empty() || GENERIC.iter().any(|generic| generic.0 == name) {
        return None;
    }
    params::served().into_iter().find(|entry| camel(&entry.param.path) == rest).filter(|entry| {
        let (getter, setter) = names(&entry.param);
        match verb {
            "Get" => getter.is_some(),
            _ => setter.as_deref() == Some(name),
        }
    }).map(|entry| (entry, verb))
}

/// Every procedure: the generic ones, then each parameter's.
pub fn list() -> Vec<Value> {
    let mut procedures: Vec<Value> = GENERIC.iter().map(|(name, signature, help)| json!({"name": name, "signature": signature, "help": help})).collect();
    let mut seen = std::collections::HashSet::new();
    for entry in params::served() {
        let parameter = &entry.param;
        let (getter, setter) = names(parameter);
        let travels_as = value_type(parameter);
        if let Some(getter) = getter.filter(|getter| seen.insert(getter.clone())) {
            procedures.push(json!({"name": getter, "signature": format!("struct string"), "help": format!("{}: {{TransKey, Value}} ({travels_as})", parameter.label), "path": parameter.path, "module": parameter.module, "verb": "Get"}));
        }
        if let Some(setter) = setter.filter(|setter| seen.insert(setter.clone())) {
            let (signature, help) = if parameter.kind == Kind::Action {
                ("struct string".to_string(), format!("{}: fired (CONTROL on)", parameter.label))
            } else {
                (format!("struct string {travels_as}"), format!("{}: set to the value (CONTROL on){}", parameter.label, range(parameter)))
            };
            procedures.push(json!({"name": setter, "signature": signature, "help": help, "path": parameter.path, "module": parameter.module, "verb": if parameter.kind == Kind::Action { "Fire" } else { "Set" }}));
        }
    }
    procedures
}

fn range(parameter: &Parameter) -> String {
    match &parameter.kind {
        Kind::Number { min, max, unit, .. } => format!(", {min} … {max}{}", if unit.is_empty() { String::new() } else { format!(" {unit}") }),
        Kind::Enum(options) => format!(", one of {}", options.join(", ")),
        _ => String::new(),
    }
}

fn trans_key(parameters: &[Value]) -> Result<Value, (i64, String)> {
    match parameters.first() {
        Some(key @ (Value::String(_) | Value::Number(_))) => Ok(key.clone()),
        Some(Value::Null) | None => Err(bad("the first param is the TransKey (any text)")),
        Some(_) => Err(bad("the TransKey is text")),
    }
}

fn argument<'parameters>(parameters: &'parameters [Value], index: usize, what: &str) -> Result<&'parameters Value, (i64, String)> {
    parameters.get(index).ok_or_else(|| bad(format!("param {} is {what}", index + 1)))
}

fn text<'parameters>(parameters: &'parameters [Value], index: usize, what: &str) -> Result<&'parameters str, (i64, String)> {
    argument(parameters, index, what)?.as_str().ok_or_else(|| bad(format!("param {} ({what}) is text", index + 1)))
}

fn entry(path: &str) -> Result<params::Entry, (i64, String)> {
    params::find_served(path).ok_or_else(|| (fault::NO_OBJECT, format!("no parameter {path}")))
}

fn answer(trans_key: Value, rest: Value) -> Value {
    let mut answer = Map::new();
    answer.insert("TransKey".into(), trans_key);
    if let Value::Object(members) = rest {
        answer.extend(members);
    }
    Value::Object(answer)
}

/// Set one: the caller's address, CONTROL, then the parameter's own checks (read only, kind, range), through its module's POST.
fn set(caller: &Call, path: &str, value: &Value) -> Result<Value, (i64, String)> {
    may_write(caller)?;
    if !crate::control() {
        return Err((fault::CONTROL_OFF, "CONTROL is off: RPC is read only".into()));
    }
    let found = entry(path)?;
    if found.param.set.is_none() {
        return Err((fault::READ_ONLY, format!("{path} is read only")));
    }
    if found.param.kind == Kind::Action {
        return Err(bad(format!("{path} is an action: Fire it")));
    }
    params::set(path, value).map_err(|message| (fault::SET_FAILED, message))?;
    Ok(params::value(path))
}

fn fire(caller: &Call, path: &str) -> Result<(), (i64, String)> {
    may_write(caller)?;
    if !crate::control() {
        return Err((fault::CONTROL_OFF, "CONTROL is off: RPC is read only".into()));
    }
    let found = entry(path)?;
    if found.param.kind != Kind::Action {
        return Err(bad(format!("{path} is not an action")));
    }
    if found.param.set.is_none() {
        return Err((fault::READ_ONLY, format!("{path} has nothing to fire")));
    }
    params::set(path, &Value::Null).map(|_| ()).map_err(|message| (fault::SET_FAILED, message))
}

/// Refuses a write from a caller that `WBS_CONTROL_PEERS` does not allow. Why: each Set and Fire asks before it acts.
fn may_write(caller: &Call) -> Result<(), (i64, String)> {
    caller.may_write.then_some(()).ok_or_else(|| (fault::CONTROL_OFF, wbs_common::guard::CONTROL_PEER_REFUSAL.to_string()))
}

/// A fault as (code, message).
type Fault = (i64, String);

/// A procedure that answers without a TransKey: the caller, the name it was called by, the parameters.
type SystemProcedure = fn(&Call, &str, &[Value]) -> Outcome;

/// A generic procedure: the caller, the TransKey, the parameters. It gives the members of the answer; `dispatch` puts the
/// TransKey in front of them.
type KeyedProcedure = fn(&Call, &Value, &[Value]) -> Result<Value, Fault>;

/// The system.* procedures (XML-RPC introspection), by name.
pub(crate) const SYSTEM_PROCEDURES: &[(&str, SystemProcedure)] = &[
    ("system.listMethods", list_methods),
    ("system.methodHelp", describe_method),
    ("system.methodSignature", describe_method),
    ("system.multicall", multicall),
];

/// The generic procedures that take a TransKey, by name. With `SYSTEM_PROCEDURES` these are the names of `GENERIC`.
pub(crate) const KEYED_PROCEDURES: &[(&str, KeyedProcedure)] = &[
    ("GetAlive", |_, _, _| Ok(json!({"Alive": true}))),
    ("GetVersion", |_, _, _| Ok(json!({"Version": env!("CARGO_PKG_VERSION"), "Protocol": crate::PROTOCOL}))),
    ("IsControlOn", |_, _, _| Ok(json!({"Control": crate::control()}))),
    ("GetState", get_state),
    ("GetModules", get_modules),
    ("GetObjectList", get_object_list),
    ("GetObjectProperty", get_object_property),
    ("GetValue", get_value),
    ("GetValues", get_values),
    ("GetChanges", get_changes),
    ("SetValue", set_value),
    ("SetValues", set_values),
    ("Fire", fire_action),
    ("RegisterForAllEvents", register_for_all_events),
    ("RegisterForEvents", register_for_events),
    ("UnregisterForAllEvents", unregister_for_all_events),
];

/// One call, answered. A name in neither table is a parameter's own procedure.
pub fn dispatch(caller: &Call, name: &str, parameters: &[Value]) -> Outcome {
    if let Some((_, procedure)) = SYSTEM_PROCEDURES.iter().find(|(known, _)| *known == name) {
        return procedure(caller, name, parameters);
    }
    if let Some((_, procedure)) = KEYED_PROCEDURES.iter().find(|(known, _)| *known == name) {
        let key = trans_key(parameters)?;
        let members = procedure(caller, &key, parameters)?;
        return Ok(answer(key, members));
    }
    parameter_procedure(caller, name, parameters)
}

/// system.listMethods.
fn list_methods(_caller: &Call, _name: &str, _parameters: &[Value]) -> Outcome {
    Ok(json!(list().iter().map(|procedure| procedure["name"].clone()).collect::<Vec<_>>()))
}

/// system.methodHelp and system.methodSignature.
fn describe_method(_caller: &Call, name: &str, parameters: &[Value]) -> Outcome {
    let wanted = parameters.first().and_then(Value::as_str).ok_or_else(|| bad("param 1 is a procedure's name"))?;
    let procedure = list().into_iter().find(|procedure| procedure["name"] == wanted).ok_or_else(|| (fault::NO_METHOD, format!("no procedure {wanted}")))?;
    Ok(if name == "system.methodHelp" {
        procedure["help"].clone()
    } else {
        json!([procedure["signature"].as_str().unwrap_or("").split(' ').collect::<Vec<_>>()])
    })
}

/// The most calls in one request, and about how many bytes their answers can have together.
const MOST_CALLS: usize = 1000;
const MOST_ANSWER_BYTES: usize = 16 << 20;

/// What is left of the limits of one request with many calls (system.multicall, a JSON-RPC batch).
///
/// Why: a small call can have an answer of a megabyte (all parameters), and a request has room for thousands of calls.
pub struct Allowance {
    calls: usize,
    bytes: usize,
}

impl Allowance {
    /// The full limits, for a new request.
    pub fn new() -> Allowance {
        Allowance { calls: MOST_CALLS, bytes: MOST_ANSWER_BYTES }
    }
    /// Makes one call within the limits. Past them the answer is a fault and the call is not made.
    pub fn dispatch(&mut self, caller: &Call, name: &str, parameters: &[Value]) -> Outcome {
        if self.calls == 0 || self.bytes == 0 {
            return Err(bad("too many calls in one request, or too long an answer"));
        }
        self.calls -= 1;
        let outcome = dispatch(caller, name, parameters);
        if let Ok(result) = &outcome {
            self.bytes = self.bytes.saturating_sub(result.to_string().len());
        }
        outcome
    }
}

/// system.multicall: each call answered in turn, its fault in its place.
fn multicall(caller: &Call, _name: &str, parameters: &[Value]) -> Outcome {
    let calls = parameters.first().and_then(Value::as_array).ok_or_else(|| bad("param 1 is an array of {methodName, params}"))?;
    let mut allowance = Allowance::new();
    let results = calls
        .iter()
        .map(|one| {
            let method = one["methodName"].as_str().unwrap_or("");
            let arguments = one["params"].as_array().cloned().unwrap_or_default();
            if method == "system.multicall" {
                return json!({"faultCode": fault::BAD_PARAMETERS, "faultString": "system.multicall inside system.multicall"});
            }
            match allowance.dispatch(caller, method, &arguments) {
                Ok(result) => json!([result]),
                Err((code, message)) => json!({"faultCode": code, "faultString": message}),
            }
        })
        .collect();
    Ok(Value::Array(results))
}

fn get_state(_caller: &Call, _key: &Value, _parameters: &[Value]) -> Result<Value, Fault> {
    let all = params::served();
    let mut modules: Vec<&str> = all.iter().map(|entry| entry.param.module).collect();
    modules.dedup();
    let (revision, _) = params::since_served(u64::MAX);
    Ok(json!({"Control": crate::control(), "Modules": modules.len(), "Parameters": all.len(), "Clients": events::count(), "Rev": revision}))
}

fn get_modules(_caller: &Call, _key: &Value, _parameters: &[Value]) -> Result<Value, Fault> {
    let mut modules: Vec<(&'static str, usize)> = Vec::new();
    for entry in params::served() {
        match modules.iter_mut().find(|module| module.0 == entry.param.module) {
            Some(module) => module.1 += 1,
            None => modules.push((entry.param.module, 1)),
        }
    }
    Ok(json!({"Modules": modules.iter().map(|(name, count)| json!({"Name": name, "Parameters": count})).collect::<Vec<_>>()}))
}

fn get_object_list(_caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let module = parameters.get(1).and_then(Value::as_str).unwrap_or("");
    let list: Vec<String> = params::served().into_iter().filter(|entry| module.is_empty() || entry.param.module == module).map(|entry| entry.param.path).collect();
    Ok(json!({"Objects": list}))
}

fn get_object_property(_caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let found = entry(text(parameters, 1, "a parameter's path")?)?;
    Ok(json!({"Object": describe(&found.param, &found.value, found.rev)}))
}

fn get_value(_caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    params::want();
    let found = entry(text(parameters, 1, "a parameter's path")?)?;
    Ok(json!({"Path": found.param.path, "Value": found.value, "Rev": found.rev}))
}

fn get_values(_caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    params::want();
    let mut values = Map::new();
    match argument(parameters, 1, "an array of paths, or a module's name")? {
        Value::Array(paths) => {
            for path in paths {
                let path = path.as_str().ok_or_else(|| bad("a path is text"))?;
                values.insert(path.to_string(), entry(path)?.value);
            }
        }
        Value::String(module) => {
            for found in params::served().into_iter().filter(|entry| module.is_empty() || entry.param.module == module.as_str()) {
                values.insert(found.param.path, found.value);
            }
        }
        _ => return Err(bad("param 2 is an array of paths, or a module's name")),
    }
    Ok(json!({"Values": values}))
}

fn get_changes(_caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    params::want();
    let since = parameters.get(1).and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as u64;
    // 0: every parameter, also those not read yet
    let (revision, list) = if since == 0 { (params::since_served(u64::MAX).0, params::served()) } else { params::since_served(since) };
    let values: Map<String, Value> = list.into_iter().map(|entry| (entry.param.path, entry.value)).collect();
    Ok(json!({"Rev": revision, "Values": values}))
}

fn set_value(caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let path = text(parameters, 1, "a parameter's path")?;
    let now = set(caller, path, argument(parameters, 2, "the value")?)?;
    Ok(json!({"Path": path, "Value": now}))
}

fn set_values(caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let wanted = argument(parameters, 1, "a struct {path: value}")?.as_object().ok_or_else(|| bad("param 2 is a struct {path: value}"))?;
    let mut values = Map::new();
    let mut errors = Map::new();
    for (path, value) in wanted {
        match set(caller, path, value) {
            Ok(now) => {
                values.insert(path.clone(), now);
            }
            Err((code, message)) if code == fault::CONTROL_OFF => return Err((code, message)),
            Err((_, message)) => {
                errors.insert(path.clone(), json!(message));
            }
        }
    }
    Ok(json!({"Values": values, "Errors": errors}))
}

fn fire_action(caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let path = text(parameters, 1, "an action's path")?;
    fire(caller, path)?;
    Ok(json!({"Path": path}))
}

/// The port and the path that a client gives to register or unregister.
fn client_port_and_path(parameters: &[Value]) -> Result<(u16, &str), Fault> {
    let port = argument(parameters, 1, "the client's port")?.as_f64().filter(|port| *port >= 1.0 && *port <= 65535.0).ok_or_else(|| bad("param 2 is the client's port"))? as u16;
    let path = parameters.get(2).and_then(Value::as_str).filter(|path| !path.is_empty()).unwrap_or("/");
    Ok((port, path))
}

/// The host of a client: parameter `host_at`, else the caller. It must be the caller's own address.
fn client_host(caller: &Call, parameters: &[Value], host_at: usize) -> Result<String, Fault> {
    let host = parameters.get(host_at).and_then(Value::as_str).filter(|host| !host.is_empty()).map(String::from).unwrap_or_else(|| caller.from.clone());
    if !own_host(&caller.from, &host) {
        return Err(bad(format!("host {host} is not your own address ({}): a client registers only itself", caller.from)));
    }
    Ok(host)
}

/// Registers a client for the changes that `filter` lets through (None: all).
fn add_client(host: &str, port: u16, path: &str, key: &Value, filter: Option<Vec<String>>) -> Result<Value, Fault> {
    let client = events::add(host, port, path, key.clone(), filter)
        .ok_or_else(|| (fault::CLIENTS_FULL, format!("{} clients are registered, the most there can be: unregister one first", events::MOST_CLIENTS)))?;
    Ok(json!({"Client": client}))
}

fn register_for_all_events(caller: &Call, key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let (port, path) = client_port_and_path(parameters)?;
    let host = client_host(caller, parameters, 3)?;
    add_client(&host, port, path, key, None)
}

fn register_for_events(caller: &Call, key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let (port, path) = client_port_and_path(parameters)?;
    let prefixes: Vec<String> = argument(parameters, 3, "an array of paths or prefixes")?
        .as_array()
        .ok_or_else(|| bad("param 4 is an array of paths or prefixes"))?
        .iter()
        .filter_map(|prefix| prefix.as_str().map(String::from))
        .collect();
    let host = client_host(caller, parameters, 4)?;
    add_client(&host, port, path, key, Some(prefixes))
}

fn unregister_for_all_events(caller: &Call, _key: &Value, parameters: &[Value]) -> Result<Value, Fault> {
    let (port, path) = client_port_and_path(parameters)?;
    let host = client_host(caller, parameters, 3)?;
    Ok(json!({"Removed": events::remove(&host, port, path)}))
}

/// A parameter's own procedure: Get…, Set… or Fire….
fn parameter_procedure(caller: &Call, name: &str, parameters: &[Value]) -> Outcome {
    let (found, verb) = by_name(name).ok_or_else(|| (fault::NO_METHOD, format!("no procedure {name} (system.listMethods lists them)")))?;
    let key = trans_key(parameters)?;
    let path = found.param.path.clone();
    let members = match verb {
        "Get" => {
            params::want();
            json!({"Value": found.value, "Rev": found.rev})
        }
        "Set" => json!({"Value": set(caller, &path, argument(parameters, 1, "the value")?)?}),
        _ => {
            fire(caller, &path)?;
            json!({"Fired": true})
        }
    };
    Ok(answer(key, members))
}
