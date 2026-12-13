// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The RPC server alone, with one demo module (DEMO · LEVEL, ON, MODE, RESET, TEMP), to try a client against without a
//! Tap: `WBS_RPC_PORT=19016 WBS_RPC_LIVE=0 cargo run -p wbs-rpc --example demo` (CONTROL from WBS_RPC_FILE, or
//! `{"control": true}` in it).

use serde_json::{json, Value};
use std::sync::Mutex;
use wbs_plugin::params::Param;
use wbs_plugin::{json_reply, Plugin, RouteResult};

static DEMO: Mutex<(f64, bool, String, u32)> = Mutex::new((-10.0, false, String::new(), 0));

struct Demo;

impl Plugin for Demo {
    fn name(&self) -> &'static str {
        "demo"
    }
    fn get(&self, path: &str, _q: &str) -> Option<RouteResult> {
        let g = DEMO.lock().unwrap();
        (path == "/api/demo").then(|| Ok(json_reply(&json!({"level": g.0, "on": g.1, "mode": if g.2.is_empty() { "A" } else { &g.2 }, "resets": g.3, "temp": 41.5}))))
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        if path != "/api/demo" {
            return None;
        }
        let v: Value = serde_json::from_str(body).ok()?;
        let mut g = DEMO.lock().unwrap();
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

fn main() {
    wbs_plugin::register(&Demo);
    wbs_plugin::params::declare(vec![
        Param::number("demo", "demo/level", "DEMO · LEVEL", -60.0, 12.0, "dB", 0.5).read("/api/demo", "/level").write("/api/demo", r#"{"level": $v}"#),
        Param::boolean("demo", "demo/on", "DEMO · ON").read("/api/demo", "/on").write("/api/demo", r#"{"on": $v}"#),
        Param::options("demo", "demo/mode", "DEMO · MODE", &["A", "B"]).read("/api/demo", "/mode").write("/api/demo", r#"{"mode": $v}"#),
        Param::action("demo", "demo/reset", "DEMO · RESET").write("/api/demo", r#"{"reset": true}"#),
        Param::number("demo", "demo/temp", "DEMO · TEMP", 0.0, 100.0, "C", 0.1).read("/api/demo", "/temp"),
    ]);
    wbs_rpc::plug();
    wbs_plugin::params::refresh(None);
    wbs_rpc::start();
    let secs: u64 = std::env::var("WBS_RPC_DEMO_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    for _ in 0..secs * 4 {
        std::thread::sleep(std::time::Duration::from_millis(250));
        wbs_plugin::params::refresh(None);
    }
}
