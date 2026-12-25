// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! One call through the RPC (Remote Procedure Call) server, with no Tap and no socket: XML-RPC (eXtensible Markup
//! Language RPC) text in, XML-RPC text out.

use serde_json::json;
use wbs_rpc::{server, xml};

fn main() {
    // The first parameter of every call is the client's TransKey. The answer gives it back.
    let call = xml::call("GetVersion", &[json!("C0000000001")]);
    let (_type, answer) = server::answer("127.0.0.1", None, &call);
    let version = xml::parse_response(&answer).unwrap().unwrap();
    assert_eq!(version["TransKey"], "C0000000001");
    println!("{version}");
}
