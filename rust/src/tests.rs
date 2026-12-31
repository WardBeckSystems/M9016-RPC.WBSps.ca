// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The procedures end to end: a test module with parameters in the registry, called over XML-RPC (eXtensible Markup
//! Language Remote Procedure Call) and JSON-RPC (JavaScript Object Notation Remote Procedure Call), gets and sets through its own POST, CONTROL, faults, and a registered client called back.

use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Once;
use wbs_plugin::params::Parameter;
use wbs_plugin::{json_reply, Plugin, RouteResult};

static MODULE: Mutex<(f64, bool, String, u32)> = Mutex::new((-10.0, false, String::new(), 0));
/// CONTROL is one for the whole process: the tests that turn it take turns
static TURNS: Mutex<()> = Mutex::new(());

struct TestModule;

impl Plugin for TestModule {
    fn name(&self) -> &'static str {
        "rpctest"
    }
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        let module = lock(&MODULE);
        (path == "/api/rpctest").then(|| Ok(json_reply(&json!({"level": module.0, "on": module.1, "mode": if module.2.is_empty() { "A" } else { &module.2 }, "resets": module.3, "temp": 41.5}))))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        if path != "/api/rpctest" {
            return None;
        }
        let posted: Value = serde_json::from_str(body).unwrap();
        let mut module = lock(&MODULE);
        if let Some(level) = posted["level"].as_f64() {
            module.0 = level;
        }
        if let Some(on) = posted["on"].as_bool() {
            module.1 = on;
        }
        if let Some(mode) = posted["mode"].as_str() {
            module.2 = mode.into();
        }
        if posted["reset"].as_bool() == Some(true) {
            module.3 += 1;
        }
        Some(Ok(json_reply(&json!({"ok": true}))))
    }
}

fn setup() {
    static SET_UP: Once = Once::new();
    SET_UP.call_once(|| {
        std::env::set_var("WBS_RPC_FILE", std::env::temp_dir().join(format!("wbs-rpc-test-{}.json", std::process::id())));
        wbs_plugin::register(&TestModule);
        wbs_plugin::params::declare(vec![
            Parameter::number("rpctest", "rpctest/level", "RPCTEST · LEVEL", -60.0, 12.0, "dB", 0.5).read("/api/rpctest", "/level").write("/api/rpctest", r#"{"level": $v}"#),
            Parameter::boolean("rpctest", "rpctest/on", "RPCTEST · ON").read("/api/rpctest", "/on").write("/api/rpctest", r#"{"on": $v}"#),
            Parameter::options("rpctest", "rpctest/mode", "RPCTEST · MODE", &["A", "B"]).read("/api/rpctest", "/mode").write("/api/rpctest", r#"{"mode": $v}"#),
            Parameter::action("rpctest", "rpctest/reset", "RPCTEST · RESET").write("/api/rpctest", r#"{"reset": true}"#),
            Parameter::number("rpctest", "rpctest/temp", "RPCTEST · TEMP", 0.0, 100.0, "C", 0.1).read("/api/rpctest", "/temp"),
        ]);
        wbs_plugin::params::refresh(None);
    });
}

fn call(name: &str, parameters: &[Value]) -> methods::Outcome {
    methods::dispatch(&Call { from: "127.0.0.1".into(), may_write: true }, name, parameters)
}

#[test]
fn every_parameter_has_its_own_procedures() {
    setup();
    assert_eq!(methods::camel("coms/stn/3/talk-back"), "ComsStn3TalkBack");
    let names: Vec<String> = methods::list().iter().map(|procedure| procedure["name"].as_str().unwrap().to_string()).collect();
    for name in ["GetRpctestLevel", "SetRpctestLevel", "GetRpctestOn", "SetRpctestMode", "FireRpctestReset", "GetRpctestTemp", "GetValue", "system.multicall"] {
        assert!(names.contains(&name.to_string()), "{name} listed");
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
    let answer = call("GetRpctestTemp", &[json!("C0123456789")]).unwrap();
    assert_eq!(answer, json!({"TransKey": "C0123456789", "Value": 41.5, "Rev": answer["Rev"]}));
    assert_eq!(answer.as_object().unwrap().keys().next().unwrap(), "TransKey");
    let property = call("GetObjectProperty", &[json!("K"), json!("rpctest/level")]).unwrap();
    assert_eq!((property["Object"]["Type"].clone(), property["Object"]["Set"].clone(), property["Object"]["Unit"].clone()), (json!("double"), json!("SetRpctestLevel"), json!("dB")));
    let objects = call("GetObjectList", &[json!("K"), json!("rpctest")]).unwrap();
    assert_eq!(objects["Objects"].as_array().unwrap().len(), 5);
    let values = call("GetValues", &[json!("K"), json!(["rpctest/temp", "rpctest/mode"])]).unwrap();
    assert_eq!(values["Values"], json!({"rpctest/temp": 41.5, "rpctest/mode": "A"}));
    assert!(call("GetChanges", &[json!("K"), json!(0)]).unwrap()["Values"]["rpctest/temp"] == json!(41.5));
}

#[test]
fn faults_say_what_is_wrong() {
    setup();
    assert_eq!(call("GetRpctestTemp", &[]).unwrap_err().0, methods::fault::BAD_PARAMETERS);
    assert_eq!(call("NoSuchThing", &[json!("K")]).unwrap_err().0, methods::fault::NO_METHOD);
    assert_eq!(call("GetValue", &[json!("K"), json!("nope/nope")]).unwrap_err().0, methods::fault::NO_OBJECT);
    assert_eq!(call("SetRpctestTemp", &[json!("K"), json!(3)]).unwrap_err().0, methods::fault::NO_METHOD);
}

#[test]
fn sets_only_under_control_and_through_the_module() {
    setup();
    let _turn = lock(&TURNS);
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
    let answer = call("SetValues", &[json!("K"), json!({"rpctest/on": true, "rpctest/mode": "Z", "rpctest/level": -20})]).unwrap();
    assert_eq!(answer["Values"], json!({"rpctest/on": true, "rpctest/level": -20.0}));
    assert!(answer["Errors"]["rpctest/mode"].as_str().unwrap().contains("one of A, B"));
    let before = lock(&MODULE).3;
    assert_eq!(call("FireRpctestReset", &[json!("K")]).unwrap()["Fired"], json!(true));
    assert_eq!(lock(&MODULE).3, before + 1);
    assert_eq!(call("Fire", &[json!("K"), json!("rpctest/reset")]).unwrap()["Path"], json!("rpctest/reset"));
    assert_eq!(lock(&MODULE).3, before + 2);
    set_control(false);
}

#[test]
fn xml_rpc_and_json_rpc_on_the_wire() {
    setup();
    let (content_type, written) = server::answer("10.0.0.9", None, &xml::call("GetRpctestTemp", &[json!("T1")]));
    assert_eq!(content_type, "text/xml");
    assert_eq!(xml::parse_response(&written).unwrap().unwrap()["Value"], json!(41.5));
    let (_, written) = server::answer("10.0.0.9", None, "<methodCall><methodName>GetValue</methodName><params><param><value>T</value></param></params></methodCall>");
    assert_eq!(xml::parse_response(&written).unwrap().unwrap_err().0, methods::fault::BAD_PARAMETERS);
    let (_, written) = server::answer("10.0.0.9", None, "<oops>");
    assert_eq!(xml::parse_response(&written).unwrap().unwrap_err().0, methods::fault::PARSE);
    let (content_type, written) = server::answer("10.0.0.9", None, r#"[{"jsonrpc":"2.0","id":1,"method":"GetRpctestTemp","params":["J1"]},{"jsonrpc":"2.0","method":"GetAlive","params":["N"]},{"jsonrpc":"2.0","id":2,"method":"Nope","params":["J2"]}]"#);
    assert_eq!(content_type, "application/json");
    let answers: Value = serde_json::from_str(&written).unwrap();
    assert_eq!(answers.as_array().unwrap().len(), 2, "the notification has no answer");
    assert_eq!(answers[0]["result"]["TransKey"], json!("J1"));
    assert_eq!(answers[1]["error"]["code"], json!(methods::fault::NO_METHOD));
    let results = call("system.multicall", &[json!([{"methodName": "GetAlive", "params": ["a"]}, {"methodName": "Nope", "params": ["b"]}])]).unwrap();
    assert_eq!(results[0][0]["Alive"], json!(true));
    assert_eq!(results[1]["faultCode"], json!(methods::fault::NO_METHOD));
}

/// A client's XML-RPC server: every methodCall it gets, sent on.
fn fake_client() -> (u16, std::sync::mpsc::Receiver<(String, Vec<Value>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let sender = sender.clone();
            std::thread::spawn(move || {
                let mut writer = stream.try_clone().unwrap();
                let mut reader = BufReader::new(stream);
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 {
                        return;
                    }
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let _ = sender.send(xml::parse_call(&String::from_utf8_lossy(&body)).unwrap());
                let body = xml::response(&json!(["ok"]));
                let _ = write!(writer, "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    (port, receiver)
}

#[test]
fn a_registered_client_is_called_back() {
    setup();
    let _turn = lock(&TURNS);
    let (port, receiver) = fake_client();
    let answer = call("RegisterForEvents", &[json!("EV1"), json!(port), json!("/rrcs"), json!(["rpctest/"]), json!("127.0.0.1")]).unwrap();
    let id = answer["Client"].as_u64().unwrap();
    std::thread::sleep(Duration::from_millis(250));
    set_control(true);
    call("SetValue", &[json!("K"), json!("rpctest/level"), json!(-7)]).unwrap();
    set_control(false);
    let mut got = Vec::new();
    let until = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < until && !(got.iter().any(|(method, _): &(String, Vec<Value>)| method == "ParameterChange") && got.iter().any(|(method, _)| method == "ControlChange")) {
        if let Ok(received) = receiver.recv_timeout(Duration::from_millis(100)) {
            got.push(received);
        }
    }
    let parameter_change = got.iter().find(|(method, _)| method == "ParameterChange").expect("ParameterChange called");
    assert_eq!(parameter_change.1[0], json!("EV1"));
    assert!(parameter_change.1[1].as_array().unwrap().iter().any(|change| change["Path"] == "rpctest/level" && change["Value"] == json!(-7.0)));
    assert!(got.iter().any(|(method, _)| method == "ControlChange"));
    assert_eq!(call("UnregisterForAllEvents", &[json!("EV1"), json!(port), json!("/rrcs"), json!("127.0.0.1")]).unwrap()["Removed"], json!(1));
    assert!(!events::drop_id(id));
}

#[test]
fn a_client_registers_only_itself() {
    setup();
    let _turn = lock(&TURNS);
    let register = |from: &str, host: &str| {
        let outcome = methods::dispatch(&Call { from: from.into(), may_write: true }, "RegisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!(host)]);
        if outcome.is_ok() {
            methods::dispatch(&Call { from: from.into(), may_write: true }, "UnregisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!(host)]).unwrap();
        }
        outcome.map(|_| ()).map_err(|fault| fault.0)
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
        assert_eq!(register(from, host), Err(methods::fault::BAD_PARAMETERS), "{host} from {from}");
        assert_eq!(events::count(), before, "no client, so no thread");
    }
    for (from, host) in [("10.0.0.9", "10.0.0.9"), ("10.0.0.9", ""), ("127.0.0.1", "localhost"), ("127.0.0.1", "127.0.0.1"), ("::1", "127.0.0.1")] {
        assert_eq!(register(from, host), Ok(()), "{host} from {from}");
    }
    // RegisterForEvents takes the host one place later (after its paths): another's address is a fault there too
    assert_eq!(call("RegisterForEvents", &[json!("H"), json!(9), json!("/own"), json!(["rpctest/"]), json!("10.0.0.9")]).unwrap_err().0, methods::fault::BAD_PARAMETERS);
    assert_eq!(events::count(), before, "no client, so no thread");
    // the same for another's events: they are not stopped
    assert_eq!(call("UnregisterForAllEvents", &[json!("H"), json!(9), json!("/own"), json!("10.0.0.9")]).unwrap_err().0, methods::fault::BAD_PARAMETERS);
}

#[test]
fn sixteen_clients_and_no_more() {
    setup();
    let _turn = lock(&TURNS);
    let register = |number: usize| call("RegisterForAllEvents", &[json!("F"), json!(9), json!(format!("/full/{number}"))]);
    assert_eq!(events::count(), 0);
    for number in 0..events::MOST_CLIENTS {
        register(number).unwrap();
    }
    let fault = register(events::MOST_CLIENTS).unwrap_err();
    assert_eq!(fault.0, methods::fault::CLIENTS_FULL);
    assert!(fault.1.contains("16 clients"), "{}", fault.1);
    assert_eq!(events::count(), 16);
    register(3).expect("a client that is there registers again");
    for number in 0..events::MOST_CLIENTS {
        call("UnregisterForAllEvents", &[json!("F"), json!(9), json!(format!("/full/{number}"))]).unwrap();
    }
    assert_eq!(events::count(), 0);
}

#[test]
fn the_server_answers_over_http() {
    setup();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(listener));
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    // two calls on one connection (kept alive)
    for trans_key in ["H1", "H2"] {
        let body = xml::call("GetAlive", &[json!(trans_key)]);
        write!(stream, "POST /RPC2 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).unwrap();
            if header.trim().is_empty() {
                break;
            }
            if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(xml::parse_response(&String::from_utf8_lossy(&body)).unwrap().unwrap()["TransKey"], json!(trans_key));
    }
}

/// One request on its own line to a server: its whole answer, the headers in lower case.
fn http(port: u16, head: &str) -> String {
    let body = xml::call("GetAlive", &[json!("W")]);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(stream, "POST / HTTP/1.1\r\n{head}Connection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer.to_ascii_lowercase()
}

#[test]
fn only_ward_beck_pages_may_call_and_programs_are_answered() {
    setup();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(listener));
    for (what, head) in [
        ("another page", "Host: 127.0.0.1\r\nOrigin: https://evil.example\r\n"),
        ("a page on a rebound name", "Host: evil.example\r\nOrigin: http://evil.example\r\n"),
        ("a Ward-Beck page under a rebound name", "Host: evil.example\r\nOrigin: https://xtm.wbsps.ca\r\n"),
    ] {
        let answer = http(port, head);
        assert!(answer.starts_with("http/1.1 403") && !answer.contains("access-control") && !answer.contains("alive"), "{what}: {answer}");
    }
    let answer = http(port, "Host: 127.0.0.1\r\nOrigin: https://xtm.wbsps.ca\r\n");
    assert!(answer.starts_with("http/1.1 200") && answer.contains("access-control-allow-origin: https://xtm.wbsps.ca\r\n"), "{answer}");
    for head in [format!("Host: 127.0.0.1:{port}\r\n"), "Host: localhost\r\n".into(), String::new()] {
        let answer = http(port, &head);
        assert!(answer.starts_with("http/1.1 200") && answer.contains("alive") && !answer.contains("access-control"), "no Origin: {answer}");
    }
    // DNS (Domain Name System) rebinding with no Origin, and a LAN (local area network) address that is not the one
    // the caller reached (Tap #72)
    for head in ["Host: rebound.example\r\n", "Host: 192.168.1.5:9016\r\n"] {
        let answer = http(port, head);
        assert!(answer.starts_with("http/1.1 403") && !answer.contains("alive"), "{head}: {answer}");
    }
}

/// A 1 mebibyte header line gets 431 or a close, and the server still answers after it (Tap #76).
#[test]
fn a_huge_head_is_refused() {
    setup();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || server::serve(listener));
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut big = b"GET / HTTP/1.1\r\nX-Big: ".to_vec();
    big.extend(std::iter::repeat_n(b'a', 1 << 20));
    let _ = stream.write_all(&big);
    let mut received = Vec::new();
    let _ = stream.read_to_end(&mut received);
    let answer = String::from_utf8_lossy(&received);
    assert!(answer.is_empty() || answer.starts_with("HTTP/1.1 431"), "{answer}");
    assert!(http(port, "Host: 127.0.0.1\r\n").starts_with("http/1.1 200"));
}

/// A port taken at the start serves soon after it is freed (Tap #74).
#[test]
fn a_taken_port_serves_when_freed() {
    setup();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let binding = listen(port, true, Duration::from_millis(50));
    assert!(!binding.serving() && binding.port_taken());
    drop(held);
    let started = std::time::Instant::now();
    while !binding.serving() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(binding.served(), Some((port, true)));
    assert!(http(port, "Host: 127.0.0.1\r\n").starts_with("http/1.1 200"));
}

/// With WBS_CONTROL_PEERS set, a Set or a Fire from an address that is not listed is refused, on each way to write; a
/// read still answers (issue: LAN (local area network) control had no authentication).
#[test]
fn an_unlisted_address_reads_and_does_not_write() {
    setup();
    let _turn = lock(&TURNS);
    set_control(true);
    wbs_common::guard::set_control_peers(Some("192.0.2.10"));
    let call = |from: &str, body: String| server::answer(from, None, &body).1;
    for body in [
        r#"{"jsonrpc":"2.0","id":1,"method":"SetRpctestLevel","params":["T",-9]}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"SetValue","params":["T","rpctest/level",-9]}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"SetValues","params":["T",{"rpctest/level":-9}]}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":"Fire","params":["T","rpctest/reset"]}"#,
    ] {
        let refused = call("192.0.2.99", body.to_string());
        assert!(refused.contains("WBS_CONTROL_PEERS"), "{body}: {refused}");
        for allowed_address in ["192.0.2.10", "127.0.0.1"] {
            let answered = call(allowed_address, body.to_string());
            assert!(!answered.contains("WBS_CONTROL_PEERS"), "{allowed_address} {body}: {answered}");
        }
    }
    let read = call("192.0.2.99", r#"{"jsonrpc":"2.0","id":1,"method":"GetRpctestTemp","params":["T"]}"#.to_string());
    assert!(read.contains("\"Value\""), "{read}");
    wbs_common::guard::set_control_peers(None);
    set_control(false);
}

#[test]
fn a_flood_of_connections_gets_no_more_than_the_maximum() {
    setup();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || server::serve(listener));
    let held: Vec<TcpStream> = (0..wbs_common::limit::MAXIMUM_CONNECTIONS).map(|_| TcpStream::connect(address).unwrap()).collect();
    let mut over = TcpStream::connect(address).unwrap();
    over.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert!(matches!(over.read(&mut [0u8; 1]), Ok(0)), "the connection over the maximum stayed open");
    let mut first = &held[0];
    first.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
    assert!(first.read(&mut [0u8; 1]).is_err(), "a connection within the maximum was closed");
}

/// What a call reaches, in one line: the members of the answer (their values change from run to run), or the fault.
fn reached(name: &str, parameters: &[Value]) -> String {
    let outcome = match call(name, parameters) {
        Ok(Value::Object(members)) => format!("answer {{{}}}", members.keys().cloned().collect::<Vec<_>>().join(", ")),
        Ok(Value::Array(items)) if name == "system.listMethods" => format!("array, first {}", items[0]),
        Ok(other) => format!("answer {other}"),
        Err((code, message)) => format!("fault {code}: {message}"),
    };
    format!("{name} {} -> {outcome}", Value::Array(parameters.to_vec()))
}

/// Every procedure and the action it reaches, against routes.txt (XTM (Ward-Beck XTM console) issue 302): each one
/// with no parameters, with a TransKey alone and with all it takes. CONTROL is off, so each Set and Fire stops at
/// CONTROL. A meant change: `WBS_GOLDEN_BLESS=1 cargo test every_procedure_reaches_its_action`, then commit the file.
#[test]
fn every_procedure_reaches_its_action() {
    setup();
    let _turn = lock(&TURNS);
    set_control(false);
    let full: &[(&str, Value)] = &[
        ("GetAlive", json!(["K"])),
        ("GetVersion", json!(["K"])),
        ("GetState", json!(["K"])),
        ("IsControlOn", json!(["K"])),
        ("GetModules", json!(["K"])),
        ("GetObjectList", json!(["K", "rpctest"])),
        ("GetObjectProperty", json!(["K", "rpctest/on"])),
        ("GetValue", json!(["K", "rpctest/temp"])),
        ("GetValues", json!(["K", ["rpctest/temp"]])),
        ("GetChanges", json!(["K", 0])),
        ("SetValue", json!(["K", "rpctest/level", 1])),
        ("SetValues", json!(["K", {"rpctest/on": true}])),
        ("Fire", json!(["K", "rpctest/reset"])),
        ("RegisterForAllEvents", json!(["K", 9, "/routes"])),
        ("RegisterForEvents", json!(["K", 9, "/routes", ["rpctest/"]])),
        ("UnregisterForAllEvents", json!(["K", 9, "/routes"])),
        ("system.listMethods", json!([])),
        ("system.methodHelp", json!(["GetAlive"])),
        ("system.methodSignature", json!(["GetAlive"])),
        ("system.multicall", json!([[{"methodName": "GetAlive", "params": ["a"]}, {"methodName": "system.multicall", "params": []}]])),
        ("GetRpctestLevel", json!(["K"])),
        ("SetRpctestLevel", json!(["K", 1])),
        ("FireRpctestReset", json!(["K"])),
        ("SetRpctestTemp", json!(["K", 1])),
        ("NoSuchThing", json!(["K"])),
    ];
    for (name, ..) in methods::GENERIC {
        assert!(full.iter().any(|(listed, _)| listed == name), "{name} is not in the list of this test");
    }
    // the two handler tables hold the names of GENERIC, no more and no fewer
    let mut handled: Vec<&str> = methods::SYSTEM_PROCEDURES.iter().map(|(name, _)| *name).chain(methods::KEYED_PROCEDURES.iter().map(|(name, _)| *name)).collect();
    let mut described: Vec<&str> = methods::GENERIC.iter().map(|(name, ..)| *name).collect();
    handled.sort_unstable();
    described.sort_unstable();
    assert_eq!(handled, described);
    let mut lines = Vec::new();
    for (name, parameters) in full {
        lines.push(reached(name, &[]));
        lines.push(reached(name, &[json!("K")]));
        lines.push(reached(name, parameters.as_array().unwrap()));
    }
    let got = lines.join("\n") + "\n";
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/routes.txt");
    if std::env::var_os("WBS_GOLDEN_BLESS").is_some() {
        std::fs::write(&path, &got).unwrap();
    }
    assert_eq!(got, std::fs::read_to_string(&path).expect("src/routes.txt"));
}

/// Values inside each other have a limit, so that a small document cannot end the Tap.
#[test]
fn values_too_deep_are_refused() {
    let nested = |depth: usize| {
        let (open, close) = ("<value><array><data>".repeat(depth), "</data></array></value>".repeat(depth));
        format!("<methodCall><methodName>GetState</methodName><params><param>{open}<value>1</value>{close}</param></params></methodCall>")
    };
    assert!(xml::parse_call(&nested(60)).is_ok());
    assert!(xml::parse_call(&nested(64)).unwrap_err().contains("inside each other"));
    assert!(xml::parse_call(&nested(1_000)).is_err());
}

/// One request makes a limited number of calls, and its answers have a limited size.
#[test]
fn one_request_has_a_limit_of_calls() {
    setup();
    let calls = vec![json!({"methodName": "system.methodHelp", "params": ["GetState"]}); 3_000];
    let answers = call("system.multicall", &[Value::Array(calls)]).unwrap();
    let answered = answers.as_array().unwrap().iter().filter(|answer| answer.is_array()).count();
    assert_eq!((answered, answers.as_array().unwrap().len()), (1_000, 3_000));
}

/// The CALLS list keeps the start of a long name and a long key only.
#[test]
fn a_long_call_is_cut_in_the_list() {
    let long = "k".repeat(1 << 20);
    crate::log_call("192.0.2.77", "xml", &long, &json!({ "key": long.clone() }), &Err((1, long.clone())), std::time::Duration::ZERO);
    let logged = crate::state().calls.iter().rev().find(|logged| logged["from"] == "192.0.2.77").cloned().unwrap();
    assert!(logged.to_string().len() < 2_000, "{} bytes", logged.to_string().len());
}
