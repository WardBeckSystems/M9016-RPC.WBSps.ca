// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! RPC (Remote Procedure Call) plugs in /api/rpc (the face's), /api/rpc/methods (every procedure) and starts its server on :9016.

use wbs_plugin::reply::loads_object;
use wbs_plugin::{json_reply, Plugin, RouteResult};

struct Rpc;

impl Plugin for Rpc {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "rpc"
    }
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }
    fn start(&self) {
        crate::start();
    }
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        match path {
            "/api/rpc" => Some(Ok(json_reply(&crate::status()))),
            "/api/rpc/methods" => Some(Ok(json_reply(&serde_json::json!({"methods": crate::methods::list()})))),
            _ => None,
        }
    }
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/rpc").then(|| loads_object(body).and_then(|body| crate::post(&body)).map(|reply| json_reply(&reply)))
    }
}

/// Plug RPC into the host.
pub fn plug() {
    wbs_plugin::register(&Rpc);
    wbs_plugin::params::declare(params());
}

/// Its own parameter: CONTROL (read here; set only from the face or /api/rpc, never over RPC itself while it is off).
pub fn params() -> Vec<wbs_plugin::params::Parameter> {
    use wbs_plugin::params::Parameter;
    vec![Parameter::boolean("rpc", "rpc/control", "RPC · CONTROL").read("/api/rpc", "/control")]
}
