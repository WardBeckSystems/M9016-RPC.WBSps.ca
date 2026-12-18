// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The procedures end to end: a test module with parameters in the registry, called over XML-RPC and JSON-RPC, gets
//! and sets through its own POST, CONTROL, faults, and a registered client called back.

use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Once;
use wbs_plugin::params::Param;
use wbs_plugin::{json_reply, Plugin, RouteResult};

static MODULE: Mutex<(f64, bool, String, u32)> = Mutex::new((-10.0, false, String::new(), 0));
/// CONTROL is one for the whole process: the tests that turn it take turns
static TURNS: Mutex<()> = Mutex::new(());

struct TestModule;

impl Plugin for TestModule {
    fn name(&self) -> &'static str {
        "rpctest"
    }
    fn get(&self, path: &str, _q: &str) -> Option<RouteResult> {
        let g = lock(&MODULE);
        (path == "/api/rpctest").then(|| Ok(json_reply(&json!({"level": g.0, "on": g.1, "mode": if g.2.is_empty() { "A" } else { &g.2 }, "resets": g.3, "temp": 41.5}))))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        if path != "/api/rpctest" {
            return None;
        }
        let v: Value = serde_json::from_str(body).unwrap();
        let mut g = lock(&MODULE);
        if let Some(x) = v["level"].as_f64() {
            g.0 = x;
        }
        if let Some(x) = v["on"].as_bool() {
            g.1 = x;
        }
        if let Some(x) = v["mode"].as_str() {
            g.2 = x.into();
        }
        if v["reset"].as_bool() == Some(true) {
            g.3 += 1;
        }
        Some(Ok(json_reply(&json!({"ok": true}))))
    }
}

fn setup() {
    static S: Once = Once::new();
    S.call_once(|| {
        std::env::set_var("WBS_RPC_FILE", std::env::temp_dir().join(format!("wbs-rpc-test-{}.json", std::process::id())));
        wbs_plugin::register(&TestModule);
        wbs_plugin::params::declare(vec![
            Param::number("rpctest", "rpctest/level", "RPCTEST · LEVEL", -60.0, 12.0, "dB", 0.5).read("/api/rpctest", "/level").write("/api/rpctest", r#"{"level": $v}"#),
            Param::boolean("rpctest", "rpctest/on", "RPCTEST · ON").read("/api/rpctest", "/on").write("/api/rpctest", r#"{"on": $v}"#),
            Param::options("rpctest", "rpctest/mode", "RPCTEST · MODE", &["A", "B"]).read("/api/rpctest", "/mode").write("/api/rpctest", r#"{"mode": $v}"#),
            Param::action("rpctest", "rpctest/reset", "RPCTEST · RESET").write("/api/rpctest", r#"{"reset": true}"#),
            Param::number("rpctest", "rpctest/temp", "RPCTEST · TEMP", 0.0, 100.0, "C", 0.1).read("/api/rpctest", "/temp"),
        ]);
        wbs_plugin::params::refresh(None);
    });
}

fn call(name: &str, p: &[Value]) -> methods::Out {
    methods::dispatch(&Call { from: "127.0.0.1".into() }, name, p)
}

#[test]
fn every_parameter_has_its_own_procedures() {
    setup();
    assert_eq!(methods::camel("coms/stn/3/talk-back"), "ComsStn3TalkBack");
    let names: Vec<String> = methods::list().iter().map(|m| m["name"].as_str().unwrap().to_string()).collect();
    for n in ["GetRpctestLevel", "SetRpctestLevel", "GetRpctestOn", "SetRpctestMode", "FireRpctestReset", "GetRpctestTemp", "GetValue", "system.multicall"] {
        assert!(names.contains(&n.to_string()), "{n} listed");
    }
    assert!(!names.contains(&"SetRpctestTemp".to_string()), "read only: no Set");
    assert!(!names.contains(&"GetRpctestReset".to_string()), "an action: no Get");
    let help = call("system.methodHelp", &[json!("SetRpctestLevel")]).unwrap();
    assert!(help.as_str().unwrap().contains("-60 … 12 dB"), "{help}");
    assert_eq!(call("system.methodSignature", &[json!("SetRpctestLevel")]).unwrap(), json!([["struct", "string", "double"]]));
}

#[test]
fn gets_read_and_the_transkey_comes_back() {
    setup();
    let r = call("GetRpctestTemp", &[json!("C0123456789")]).unwrap();
    assert_eq!(r, json!({"TransKey": "C0123456789", "Value": 41.5, "Rev": r["Rev"]}));
    assert_eq!(r.as_object().unwrap().keys().next().unwrap(), "TransKey");
    let o = call("GetObjectProperty", &[json!("K"), json!("rpctest/level")]).unwrap();
    assert_eq!((o["Object"]["Type"].clone(), o["Object"]["Set"].clone(), o["Object"]["Unit"].clone()), (json!("double"), json!("SetRpctestLevel"), json!("dB")));
    let l = call("GetObjectList", &[json!("K"), json!("rpctest")]).unwrap();
    assert_eq!(l["Objects"].as_array().unwrap().len(), 5);
    let v = call("GetValues", &[json!("K"), json!(["rpctest/temp", "rpctest/mode"])]).unwrap();
    assert_eq!(v["Values"], json!({"rpctest/temp": 41.5, "rpctest/mode": "A"}));
    assert!(call("GetChanges", &[json!("K"), json!(0)]).unwrap()["Values"]["rpctest/temp"] == json!(41.5));
}

#[test]
fn faults_say_what_is_wrong() {
    setup();
    assert_eq!(call("GetRpctestTemp", &[]).unwrap_err().0, methods::fault::BAD_PARAMS);
    assert_eq!(call("NoSuchThing", &[json!("K")]).unwrap_err().0, methods::fault::NO_METHOD);
    assert_eq!(call("GetValue", &[json!("K"), json!("nope/nope")]).unwrap_err().0, methods::fault::NO_OBJECT);
    assert_eq!(call("SetRpctestTemp", &[json!("K"), json!(3)]).unwrap_err().0, methods::fault::NO_METHOD);
}

#[test]
fn sets_only_under_control_and_through_the_module() {
    setup();
    let _t = lock(&TURNS);
    set_control(false);
    assert_eq!(call("SetRpctestLevel", &[json!("K"), json!(-3)]).unwrap_err().0, methods::fault::CONTROL_OFF);
    assert_eq!(call("FireRpctestReset", &[json!("K")]).unwrap_err().0, methods::fault::CONTROL_OFF);
    set_control(true);
    assert_eq!(call("SetRpctestLevel", &[json!("K"), json!(-3.5)]).unwrap()["Value"], json!(-3.5));
    assert_eq!(lock(&MODULE).0, -3.5);
    // clamped to the range
    assert_eq!(call("SetValue", &[json!("K"), json!("rpctest/level"), json!(99)]).unwrap()["Value"], json!(12.0));
    assert_eq!(call("SetValue", &[json!("K"), json!("rpctest/temp"), json!(1)]).unwrap_err().0, methods::fault::READ_ONLY);
    assert_eq!(call("SetValue", &[json!("K"), json!("rpctest/mode"), json!("Z")]).unwrap_err().0, methods::fault::SET_FAILED);
    let r = call("SetValues", &[json!("K"), json!({"rpctest/on": true, "rpctest/mode": "Z", "rpctest/level": -20})]).unwrap();
    assert_eq!(r["Values"], json!({"rpctest/on": true, "rpctest/level": -20.0}));
    assert!(r["Errors"]["rpctest/mode"].as_str().unwrap().contains("one of A, B"));
    let before = lock(&MODULE).3;
    assert_eq!(call("FireRpctestReset", &[json!("K")]).unwrap()["Fired"], json!(true));
    assert_eq!(lock(&MODULE).3, before + 1);
    set_control(false);
}

#[test]
fn xml_rpc_and_json_rpc_on_the_wire() {
    setup();
    let (ct, x) = server::answer("10.0.0.9", &xml::call("GetRpctestTemp", &[json!("T1")]));
    assert_eq!(ct, "text/xml");
    assert_eq!(xml::parse_response(&x).unwrap().unwrap()["Value"], json!(41.5));
    let (_, x) = server::answer("10.0.0.9", "<methodCall><methodName>GetValue</methodName><params><param><value>T</value></param></params></methodCall>");
    assert_eq!(xml::parse_response(&x).unwrap().unwrap_err().0, methods::fault::BAD_PARAMS);
    let (_, x) = server::answer("10.0.0.9", "<oops>");
    assert_eq!(xml::parse_response(&x).unwrap().unwrap_err().0, methods::fault::PARSE);
    let (ct, j) = server::answer("10.0.0.9", r#"[{"jsonrpc":"2.0","id":1,"method":"GetRpctestTemp","params":["J1"]},{"jsonrpc":"2.0","method":"GetAlive","params":["N"]},{"jsonrpc":"2.0","id":2,"method":"Nope","params":["J2"]}]"#);
    assert_eq!(ct, "application/json");
    let j: Value = serde_json::from_str(&j).unwrap();
    assert_eq!(j.as_array().unwrap().len(), 2, "the notification has no answer");
    assert_eq!(j[0]["result"]["TransKey"], json!("J1"));
    assert_eq!(j[1]["error"]["code"], json!(methods::fault::NO_METHOD));
    let m = call("system.multicall", &[json!([{"methodName": "GetAlive", "params": ["a"]}, {"methodName": "Nope", "params": ["b"]}])]).unwrap();
    assert_eq!(m[0][0]["Alive"], json!(true));
    assert_eq!(m[1]["faultCode"], json!(methods::fault::NO_METHOD));
}

/// A client's XML-RPC server: every methodCall it gets, sent on.
fn fake_client() -> (u16, std::sync::mpsc::Receiver<(String, Vec<Value>)>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut w = s.try_clone().unwrap();
                let mut r = BufReader::new(s);
                let mut len = 0;
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) == 0 {
                        return;
                    }
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                let _ = tx.send(xml::parse_call(&String::from_utf8_lossy(&b)).unwrap());
                let body = xml::response(&json!(["ok"]));
                let _ = write!(w, "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    (port, rx)
}

#[test]
fn a_registered_client_is_called_back() {
    setup();
    let _t = lock(&TURNS);
    let (port, rx) = fake_client();
    let r = call("RegisterForEvents", &[json!("EV1"), json!(port), json!("/rrcs"), json!(["rpctest/"]), json!("127.0.0.1")]).unwrap();
    let id = r["Client"].as_u64().unwrap();
    std::thread::sleep(Duration::from_millis(250));
    set_control(true);
    call("SetValue", &[json!("K"), json!("rpctest/level"), json!(-7)]).unwrap();
    set_control(false);
    let mut got = Vec::new();
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < until && !(got.iter().any(|(m, _): &(String, Vec<Value>)| m == "ParameterChange") && got.iter().any(|(m, _)| m == "ControlChange")) {
        if let Ok(c) = rx.recv_timeout(Duration::from_millis(100)) {
            got.push(c);
        }
    }
    let pc = got.iter().find(|(m, _)| m == "ParameterChange").expect("ParameterChange called");
    assert_eq!(pc.1[0], json!("EV1"));
    assert!(pc.1[1].as_array().unwrap().iter().any(|c| c["Path"] == "rpctest/level" && c["Value"] == json!(-7.0)));
    assert!(got.iter().any(|(m, _)| m == "ControlChange"));
    assert_eq!(call("UnregisterForAllEvents", &[json!("EV1"), json!(port), json!("/rrcs"), json!("127.0.0.1")]).unwrap()["Removed"], json!(1));
    assert!(!events::drop_id(id));
}

#[test]
fn a_client_registers_only_itself() {
    setup();
    let _t = lock(&TURNS);
    let reg = |from: &str, host: &str| {
        let r = methods::dispatch(&Call { from: from.into() }, "RegisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!(host)]);
        if r.is_ok() {
            methods::dispatch(&Call { from: from.into() }, "UnregisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!(host)]).unwrap();
        }
        r.map(|_| ()).map_err(|e| e.0)
    };
    let before = events::count();
    for (from, host) in [
        ("10.0.0.9", "10.0.0.5"),
        ("10.0.0.9", "127.0.0.1"),
        ("10.0.0.9", "localhost"),
        ("127.0.0.1", "10.0.0.5"),
        ("127.0.0.1", "plant.example"),
        ("127.0.0.1", "127.0.0.1@plant.example"),
        ("XTM", ""),
        ("XTM", "127.0.0.1"),
    ] {
        assert_eq!(reg(from, host), Err(methods::fault::BAD_PARAMS), "{host} from {from}");
        assert_eq!(events::count(), before, "no client, so no thread");
    }
    for (from, host) in [("10.0.0.9", "10.0.0.9"), ("10.0.0.9", ""), ("127.0.0.1", "localhost"), ("127.0.0.1", "127.0.0.1"), ("::1", "127.0.0.1")] {
        assert_eq!(reg(from, host), Ok(()), "{host} from {from}");
    }
    // the same for another's events: they are not stopped
    assert_eq!(call("UnregisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!("10.0.0.9")]).unwrap_err().0, methods::fault::BAD_PARAMS);
}

#[test]
fn sixteen_clients_and_no_more() {
    setup();
    let _t = lock(&TURNS);
    let reg = |n: usize| call("RegisterForAllEvents", &[json!("F"), json!(9), json!(format!("/full/{n}"))]);
    assert_eq!(events::count(), 0);
    for n in 0..events::MAX {
        reg(n).unwrap();
    }
    let e = reg(events::MAX).unwrap_err();
    assert_eq!(e.0, methods::fault::CLIENTS_FULL);
    assert!(e.1.contains("16 clients"), "{}", e.1);
    assert_eq!(events::count(), 16);
    reg(3).expect("a client that is there registers again");
    for n in 0..events::MAX {
        call("UnregisterForAllEvents", &[json!("F"), json!(9), json!(format!("/full/{n}"))]).unwrap();
    }
    assert_eq!(events::count(), 0);
}

#[test]
fn the_server_answers_over_http() {
    setup();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(l));
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // two calls on one connection (kept alive)
    for tk in ["H1", "H2"] {
        let body = xml::call("GetAlive", &[json!(tk)]);
        write!(s, "POST /RPC2 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut len = 0;
        loop {
            let mut h = String::new();
            r.read_line(&mut h).unwrap();
            if h.trim().is_empty() {
                break;
            }
            if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
        }
        let mut b = vec![0; len];
        r.read_exact(&mut b).unwrap();
        assert_eq!(xml::parse_response(&String::from_utf8_lossy(&b)).unwrap().unwrap()["TransKey"], json!(tk));
    }
}

/// One request on its own line to a server: its whole answer, the headers in lower case.
fn http(port: u16, head: &str) -> String {
    let body = xml::call("GetAlive", &[json!("W")]);
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST / HTTP/1.1\r\n{head}Connection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out.to_ascii_lowercase()
}

#[test]
fn only_ward_beck_pages_may_call_and_programs_are_answered() {
    setup();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(l));
    for (what, head) in [
        ("another page", "Host: 127.0.0.1\r\nOrigin: https://evil.example\r\n"),
        ("a page on a rebound name", "Host: evil.example\r\nOrigin: http://evil.example\r\n"),
        ("a Ward-Beck page under a rebound name", "Host: evil.example\r\nOrigin: https://xtm.wbsps.ca\r\n"),
    ] {
        let a = http(port, head);
        assert!(a.starts_with("http/1.1 403") && !a.contains("access-control") && !a.contains("alive"), "{what}: {a}");
    }
    let a = http(port, "Host: 127.0.0.1\r\nOrigin: https://xtm.wbsps.ca\r\n");
    assert!(a.starts_with("http/1.1 200") && a.contains("access-control-allow-origin: https://xtm.wbsps.ca\r\n"), "{a}");
    for head in [format!("Host: 127.0.0.1:{port}\r\n"), "Host: localhost\r\n".into(), String::new()] {
        let a = http(port, &head);
        assert!(a.starts_with("http/1.1 200") && a.contains("alive") && !a.contains("access-control"), "no Origin: {a}");
    }
    // DNS rebinding with no Origin, and a LAN address that is not the one the caller reached (Tap #72)
    for head in ["Host: rebound.example\r\n", "Host: 192.168.1.5:9016\r\n"] {
        let a = http(port, head);
        assert!(a.starts_with("http/1.1 403") && !a.contains("alive"), "{head}: {a}");
    }
}

/// A 1 MiB header line gets 431 or a close, and the server still answers after it (Tap #76).
#[test]
fn a_huge_head_is_refused() {
    setup();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(l));
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut big = b"GET / HTTP/1.1\r\nX-Big: ".to_vec();
    big.extend(std::iter::repeat_n(b'a', 1 << 20));
    let _ = s.write_all(&big);
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    let a = String::from_utf8_lossy(&out);
    assert!(a.is_empty() || a.starts_with("HTTP/1.1 431"), "{a}");
    assert!(http(port, "Host: 127.0.0.1\r\n").starts_with("http/1.1 200"));
}

/// A port taken at the start serves soon after it is freed (Tap #74).
#[test]
fn a_taken_port_serves_when_freed() {
    setup();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let p = held.local_addr().unwrap().port();
    let b = listen(p, true, Duration::from_millis(50));
    assert!(!b.serving() && b.port_taken());
    drop(held);
    let t = std::time::Instant::now();
    while !b.serving() && t.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(b.served(), Some((p, true)));
    assert!(http(p, "Host: 127.0.0.1\r\n").starts_with("http/1.1 200"));
}
