// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The RPC (Remote Procedure Call) server alone, with one demo module (DEMO · LEVEL, ON, MODE, RESET and the
//! temperature), to try a client against without a Tap: `WBS_RPC_PORT=19016 WBS_RPC_LIVE=0 cargo run -p wbs-rpc --example demo` (CONTROL from WBS_RPC_FILE, or
//! `{"control": true}` in it).

use serde_json::{json, Value};
use std::sync::Mutex;
use wbs_plugin::params::Parameter;
use wbs_plugin::{json_reply, Plugin, RouteResult};

static DEMO: Mutex<(f64, bool, String, u32)> = Mutex::new((-10.0, false, String::new(), 0));

struct Demo;

impl Plugin for Demo {
    fn name(&self) -> &'static str {
        "demo"
    }
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        let module = DEMO.lock().unwrap();
        (path == "/api/demo").then(|| Ok(json_reply(&json!({"level": module.0, "on": module.1, "mode": if module.2.is_empty() { "A" } else { &module.2 }, "resets": module.3, "temp": 41.5}))))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        if path != "/api/demo" {
            return None;
        }
        let posted: Value = serde_json::from_str(body).ok()?;
        let mut module = DEMO.lock().unwrap();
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

fn main() {
    wbs_plugin::register(&Demo);
    wbs_plugin::params::declare(vec![
        Parameter::number("demo", "demo/level", "DEMO · LEVEL", -60.0, 12.0, "dB", 0.5).read("/api/demo", "/level").write("/api/demo", r#"{"level": $v}"#),
        Parameter::boolean("demo", "demo/on", "DEMO · ON").read("/api/demo", "/on").write("/api/demo", r#"{"on": $v}"#),
        Parameter::options("demo", "demo/mode", "DEMO · MODE", &["A", "B"]).read("/api/demo", "/mode").write("/api/demo", r#"{"mode": $v}"#),
        Parameter::action("demo", "demo/reset", "DEMO · RESET").write("/api/demo", r#"{"reset": true}"#),
        Parameter::number("demo", "demo/temp", "DEMO · TEMP", 0.0, 100.0, "C", 0.1).read("/api/demo", "/temp"),
    ]);
    wbs_rpc::plug();
    wbs_plugin::params::refresh(None);
    wbs_rpc::start();
    let seconds: u64 = std::env::var("WBS_RPC_DEMO_SECS").ok().and_then(|text| text.parse().ok()).unwrap_or(600);
    for _ in 0..seconds * 4 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        wbs_plugin::params::refresh(None);
    }
}
