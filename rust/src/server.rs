// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The RPC (Remote Procedure Call) server: HTTP (HyperText Transfer Protocol) 1.1 on :9016, one connection a thread,
//! kept alive.
//!
//!   POST (any path)  an XML-RPC (eXtensible Markup Language RPC) <methodCall> (text/xml) → <methodResponse>
//!                    a JSON-RPC (JavaScript Object Notation RPC) 2.0 request or batch (a body starting { or [) → its response(s)
//!   GET  /           what this is, in a line or two (text/plain)
//!   OPTIONS          the CORS (Cross-Origin Resource Sharing) preflight
//!
//! Web pages: the rule of the Tap port (wbs_common::guard, Tap #53). A request with an `Origin` is answered only for a
//! Ward-Beck page or a page of this machine; else 403 with no CORS headers. Every request, with an `Origin` or not, must
//! name this machine as its `Host` (an address of it, `<hostname>.local`, WBS_ALLOW_HOSTS), so that a page on a
//! rebound name reads nothing (guard::check_at, Tap #72). The head is at most 64 kibibytes (Tap #76).
//! Set and Fire: only from a caller that `WBS_CONTROL_PEERS` allows, when it is set (guard::control_write_allowed).

use crate::{methods, xml, Call};
use serde_json::{json, Value};
use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use wbs_common::guard::{self, Verdict};
use wbs_common::limit::{ConnectionLimit, MAXIMUM_CONNECTIONS};
use wbs_common::request::{self, HeadError};

/// The longest body read, bytes (4 mebibytes).
const LONGEST_BODY: usize = 4 << 20;

/// One body answered: (content type, body). Each call is logged with how long it took.
pub fn answer(from: &str, authorization: Option<&str>, body: &str) -> (&'static str, String) {
    let may_write = guard::control_write_allowed(from.parse().ok(), authorization);
    let trimmed = body.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return ("application/json", json_rpc(from, may_write, trimmed));
    }
    let caller = Call { from: from.to_string(), may_write };
    match xml::parse_call(body) {
        Ok((name, parameters)) => {
            let at = Instant::now();
            let trans_key = parameters.first().cloned().unwrap_or(Value::Null);
            let outcome = methods::dispatch(&caller, &name, &parameters);
            crate::log_call(from, "xml", &name, &trans_key, &outcome, at.elapsed());
            match outcome {
                Ok(result) => ("text/xml", xml::response(&result)),
                Err((code, message)) => ("text/xml", xml::fault(code, &message)),
            }
        }
        Err(parse_error) => {
            crate::log_call(from, "xml", "?", &Value::Null, &Err((methods::fault::PARSE, parse_error.clone())), Duration::ZERO);
            ("text/xml", xml::fault(methods::fault::PARSE, &format!("not an XML-RPC methodCall: {parse_error}")))
        }
    }
}

/// JSON-RPC 2.0: the parameters an array (as XML-RPC's: the TransKey first); a request without an identifier is a
/// notification.
fn json_rpc(from: &str, may_write: bool, body: &str) -> String {
    let caller = Call { from: from.to_string(), may_write };
    let one = |request: &Value| -> Option<Value> {
        let id = request.get("id").cloned();
        let Some(name) = request["method"].as_str() else {
            return Some(json!({"jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "error": {"code": -32600, "message": "a request has a method"}}));
        };
        let parameters = match &request["params"] {
            Value::Array(items) => items.clone(),
            Value::Null => vec![],
            single => vec![single.clone()],
        };
        let at = Instant::now();
        let outcome = methods::dispatch(&caller, name, &parameters);
        crate::log_call(from, "json", name, parameters.first().unwrap_or(&Value::Null), &outcome, at.elapsed());
        let id = id?;
        Some(match outcome {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        })
    };
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Array(batch)) if !batch.is_empty() => {
            let answers: Vec<Value> = batch.iter().filter_map(one).collect();
            if answers.is_empty() { String::new() } else { Value::Array(answers).to_string() }
        }
        Ok(request @ Value::Object(_)) => one(&request).map(|answer| answer.to_string()).unwrap_or_default(),
        Ok(_) => json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32600, "message": "a request is an object (or a batch, an array of them)"}}).to_string(),
        Err(parse_error) => json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("not JSON: {parse_error}")}}).to_string(),
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    }
}

/// The guard's answer for one request. `local` is the address the caller reached: one of this machine's, so a Ward-Beck
/// page, or a program, may name it. The Host is checked with or without an Origin (Tap #72).
fn verdict(method: &str, origin: Option<&str>, host: Option<&str>, local: &str) -> Verdict {
    guard::check_at(method, origin, host, local)
}

fn write(stream: &mut TcpStream, cors: &[(String, String)], status: u16, content_type: &str, body: &str, keep: bool) -> bool {
    let cors: String = cors.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    let head = format!(
        "HTTP/1.1 {status} {}\r\n{cors}Content-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nServer: WBS-RPC/{}\r\nConnection: {}\r\n\r\n",
        reason(status),
        body.len(),
        env!("CARGO_PKG_VERSION"),
        if keep { "keep-alive" } else { "close" }
    );
    stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(body.as_bytes())).and_then(|_| stream.flush()).is_ok()
}

fn connection(stream: TcpStream) {
    let from = stream.peer_addr().map(|address| address.ip().to_string()).unwrap_or_default();
    let local = stream.local_addr().map(|address| address.ip().to_string()).unwrap_or_default();
    // a caller that sends nothing, or reads nothing, for this long is closed: it must not hold its place
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Ok(mut writer) = stream.try_clone() else { return };
    let mut reader = BufReader::new(stream);
    loop {
        // the head, at most 64 kibibytes (Tap #76)
        let head = match request::read_head(&mut reader) {
            Ok(head) => head,
            Err(HeadError::TooLarge) => return request::refuse_too_large(&mut writer),
            Err(HeadError::Closed) => return,
        };
        let (method, path) = (head.method.as_str(), head.target.as_str());
        let (origin, host, keep, length) = (head.header("origin"), head.header("host"), head.keep_alive(), head.content_length());
        let cors = match verdict(method, origin, host, &local) {
            Verdict::Allow(headers) => headers,
            Verdict::Preflight => {
                write(&mut writer, &[], 204, "text/plain", "", false);
                return;
            }
            Verdict::Refuse(why) => {
                guard::log_refusal(&why, method, &format!("{path} on the RPC port"), &from);
                // the body is read first: a close with bytes unread resets the line, and the 403 is lost
                let _ = std::io::copy(&mut reader.by_ref().take(length.min(LONGEST_BODY) as u64), &mut std::io::sink());
                write(&mut writer, &[], 403, "text/plain", "only Ward-Beck pages, and pages of this machine, may call\n", false);
                return;
            }
        };
        if length > LONGEST_BODY {
            write(&mut writer, &cors, 413, "text/plain", "too big\n", false);
            return;
        }
        let mut body = vec![0u8; length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let ok = match method {
            "POST" => {
                let (content_type, answered) = answer(&from, head.header("authorization"), &String::from_utf8_lossy(&body));
                if answered.is_empty() { write(&mut writer, &cors, 204, content_type, "", keep) } else { write(&mut writer, &cors, 200, content_type, &answered, keep) }
            }
            "OPTIONS" => write(&mut writer, &cors, 204, "text/plain", "", keep),
            "GET" | "HEAD" => {
                let text = format!(
                    "WBS RPC ({}) on {path}: POST an XML-RPC methodCall or a JSON-RPC 2.0 request. {} procedures (system.listMethods); \
                     every call's first param is a TransKey. CONTROL is {}.\n",
                    crate::PROTOCOL,
                    methods::list().len(),
                    if crate::control() { "on" } else { "off (read only)" }
                );
                write(&mut writer, &cors, 200, "text/plain", if method == "HEAD" { "" } else { &text }, keep)
            }
            _ => write(&mut writer, &cors, 405, "text/plain", "POST, GET or OPTIONS\n", false),
        };
        if !ok || !keep {
            return;
        }
    }
}

/// Serve forever on `listener`: a thread a connection, at most MAXIMUM_CONNECTIONS.
pub fn serve(listener: TcpListener) {
    let limit = ConnectionLimit::new("RPC", MAXIMUM_CONNECTIONS);
    for stream in listener.incoming().flatten() {
        limit.spawn("rpc-conn", move || connection(stream));
    }
}
