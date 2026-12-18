// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The RPC server: HTTP/1.1 on :9016, one connection a thread, kept alive.
//!
//!   POST (any path)  an XML-RPC <methodCall> (text/xml) → <methodResponse>
//!                    a JSON-RPC 2.0 request or batch (a body starting { or [) → its response(s)
//!   GET  /           what this is, in a line or two (text/plain)
//!   OPTIONS          the CORS preflight
//!
//! Web pages: the rule of the Tap port (wbs_common::guard, Tap #53). A request with an `Origin` is answered only for a
//! Ward-Beck page or a page of this machine; else 403 with no CORS headers. Every request, with an `Origin` or not, must
//! name this machine as its `Host` (an address of it, `<hostname>.local`, WBS_ALLOW_HOSTS), so that a page on a
//! rebound name reads nothing (guard::check_at, Tap #72). The head is at most 64 KiB (Tap #76).

use crate::{methods, xml, Call};
use serde_json::{json, Value};
use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use wbs_common::guard::{self, Verdict};
use wbs_common::request::{self, HeadError};

const MAX_BODY: usize = 4 << 20;

/// One body answered: (content type, body). Each call is logged with how long it took.
pub fn answer(from: &str, body: &str) -> (&'static str, String) {
    let t = body.trim_start();
    if t.starts_with('{') || t.starts_with('[') {
        return ("application/json", json_rpc(from, t));
    }
    let c = Call { from: from.to_string() };
    match xml::parse_call(body) {
        Ok((name, params)) => {
            let at = Instant::now();
            let tk = params.first().cloned().unwrap_or(Value::Null);
            let r = methods::dispatch(&c, &name, &params);
            crate::log_call(from, "xml", &name, &tk, &r, at.elapsed());
            match r {
                Ok(v) => ("text/xml", xml::response(&v)),
                Err((code, s)) => ("text/xml", xml::fault(code, &s)),
            }
        }
        Err(e) => {
            crate::log_call(from, "xml", "?", &Value::Null, &Err((methods::fault::PARSE, e.clone())), Duration::ZERO);
            ("text/xml", xml::fault(methods::fault::PARSE, &format!("not an XML-RPC methodCall: {e}")))
        }
    }
}

/// JSON-RPC 2.0: params an array (as XML-RPC's: the TransKey first); a request without an id is a notification.
fn json_rpc(from: &str, body: &str) -> String {
    let c = Call { from: from.to_string() };
    let one = |req: &Value| -> Option<Value> {
        let id = req.get("id").cloned();
        let Some(name) = req["method"].as_str() else {
            return Some(json!({"jsonrpc": "2.0", "id": id.unwrap_or(Value::Null), "error": {"code": -32600, "message": "a request has a method"}}));
        };
        let params = match &req["params"] {
            Value::Array(a) => a.clone(),
            Value::Null => vec![],
            v => vec![v.clone()],
        };
        let at = Instant::now();
        let r = methods::dispatch(&c, name, &params);
        crate::log_call(from, "json", name, params.first().unwrap_or(&Value::Null), &r, at.elapsed());
        let id = id?;
        Some(match r {
            Ok(v) => json!({"jsonrpc": "2.0", "id": id, "result": v}),
            Err((code, s)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": s}}),
        })
    };
    match serde_json::from_str::<Value>(body) {
        Ok(Value::Array(a)) if !a.is_empty() => {
            let out: Vec<Value> = a.iter().filter_map(one).collect();
            if out.is_empty() { String::new() } else { Value::Array(out).to_string() }
        }
        Ok(v @ Value::Object(_)) => one(&v).map(|v| v.to_string()).unwrap_or_default(),
        Ok(_) => json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32600, "message": "a request is an object (or a batch, an array of them)"}}).to_string(),
        Err(e) => json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("not JSON: {e}")}}).to_string(),
    }
}

fn reason(s: u16) -> &'static str {
    match s {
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

fn write(s: &mut TcpStream, cors: &[(String, String)], status: u16, ctype: &str, body: &str, keep: bool) -> bool {
    let cors: String = cors.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
    let head = format!(
        "HTTP/1.1 {status} {}\r\n{cors}Content-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nServer: WBS-RPC/{}\r\nConnection: {}\r\n\r\n",
        reason(status),
        body.len(),
        env!("CARGO_PKG_VERSION"),
        if keep { "keep-alive" } else { "close" }
    );
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).and_then(|_| s.flush()).is_ok()
}

fn conn(s: TcpStream) {
    let from = s.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let local = s.local_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(mut w) = s.try_clone() else { return };
    let mut r = BufReader::new(s);
    loop {
        // the head, at most 64 KiB (Tap #76)
        let head = match request::read_head(&mut r) {
            Ok(h) => h,
            Err(HeadError::TooLarge) => return request::refuse_too_large(&mut w),
            Err(HeadError::Closed) => return,
        };
        let (method, path) = (head.method.as_str(), head.target.as_str());
        let (origin, host, keep, len) = (head.header("origin"), head.header("host"), head.keep_alive(), head.content_length());
        let cors = match verdict(method, origin, host, &local) {
            Verdict::Allow(h) => h,
            Verdict::Preflight => {
                write(&mut w, &[], 204, "text/plain", "", false);
                return;
            }
            Verdict::Refuse(why) => {
                guard::log_refusal(&why, method, &format!("{path} on the RPC port"), &from);
                // the body is read first: a close with bytes unread resets the line, and the 403 is lost
                let _ = std::io::copy(&mut r.by_ref().take(len.min(MAX_BODY) as u64), &mut std::io::sink());
                write(&mut w, &[], 403, "text/plain", "only Ward-Beck pages, and pages of this machine, may call\n", false);
                return;
            }
        };
        if len > MAX_BODY {
            write(&mut w, &cors, 413, "text/plain", "too big\n", false);
            return;
        }
        let mut body = vec![0u8; len];
        if r.read_exact(&mut body).is_err() {
            return;
        }
        let ok = match method {
            "POST" => {
                let (ctype, out) = answer(&from, &String::from_utf8_lossy(&body));
                if out.is_empty() { write(&mut w, &cors, 204, ctype, "", keep) } else { write(&mut w, &cors, 200, ctype, &out, keep) }
            }
            "OPTIONS" => write(&mut w, &cors, 204, "text/plain", "", keep),
            "GET" | "HEAD" => {
                let text = format!(
                    "WBS RPC ({}) on {path}: POST an XML-RPC methodCall or a JSON-RPC 2.0 request. {} procedures (system.listMethods); \
                     every call's first param is a TransKey. CONTROL is {}.\n",
                    crate::PROTOCOL,
                    methods::list().len(),
                    if crate::control() { "on" } else { "off (read only)" }
                );
                write(&mut w, &cors, 200, "text/plain", if method == "HEAD" { "" } else { &text }, keep)
            }
            _ => write(&mut w, &cors, 405, "text/plain", "POST, GET or OPTIONS\n", false),
        };
        if !ok || !keep {
            return;
        }
    }
}

/// Serve forever on `l`.
pub fn serve(l: TcpListener) {
    for c in l.incoming().flatten() {
        std::thread::Builder::new().name("rpc-conn".into()).spawn(move || conn(c)).ok();
    }
}
