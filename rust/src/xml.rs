// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! XML-RPC (xmlrpc.com spec) to and from JSON values: a methodCall read, a methodResponse / fault / methodCall written.
//!
//!   <int> <i4> <i8>  → number          <double> → number         <boolean> → bool       <nil/> → null
//!   <string>, bare text → string        <dateTime.iso8601>, <base64> → their text as a string
//!   <array><data>…</data></array> → array                    <struct><member>… → object (member order kept)
//!
//! Written back: null → <nil/>, a whole number in i32 → <int>, any other number → <double>, bool → <boolean>.

use serde_json::{Map, Number, Value};

/// A parse error, said plainly.
pub type Res<T> = Result<T, String>;

struct Cur<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Cur<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }
    /// Whitespace, comments and <?…?> / <!…> skipped.
    fn skip(&mut self) {
        loop {
            let r = self.rest();
            let t = r.trim_start();
            self.i += r.len() - t.len();
            if t.starts_with("<!--") {
                self.i += t.find("-->").map_or(t.len(), |n| n + 3);
            } else if t.starts_with("<?") || t.starts_with("<!") {
                self.i += t.find('>').map_or(t.len(), |n| n + 1);
            } else {
                return;
            }
        }
    }
    /// The next tag's name if it is an opening tag, without moving.
    fn peek_open(&mut self) -> Option<&'a str> {
        self.skip();
        let r = self.rest();
        let t = r.strip_prefix('<').filter(|t| !t.starts_with('/'))?;
        let end = t.find(|c: char| c == '>' || c == '/' || c.is_whitespace())?;
        Some(&t[..end])
    }
    /// `<name …>` (false) or `<name …/>` (true, empty).
    fn open(&mut self, name: &str) -> Res<bool> {
        match self.peek_open() {
            Some(n) if n == name => {}
            other => return Err(format!("expected <{name}>, found {}", other.map_or_else(|| self.near(), |n| format!("<{n}>")))),
        }
        let r = self.rest();
        let end = r.find('>').ok_or_else(|| format!("<{name}> not closed"))?;
        self.i += end + 1;
        Ok(r[..end].ends_with('/'))
    }
    fn close(&mut self, name: &str) -> Res<()> {
        self.skip();
        let want = format!("</{name}");
        if !self.rest().starts_with(&want) {
            return Err(format!("expected </{name}>, found {}", self.near()));
        }
        let end = self.rest().find('>').ok_or_else(|| format!("</{name}> not closed"))?;
        self.i += end + 1;
        Ok(())
    }
    /// The text up to the next tag, entities decoded.
    fn text(&mut self) -> Res<String> {
        let r = self.rest();
        let end = r.find('<').unwrap_or(r.len());
        self.i += end;
        unescape(&r[..end])
    }
    fn near(&self) -> String {
        let r: String = self.rest().chars().take(24).collect();
        if r.is_empty() { "the end".into() } else { format!("'{r}'") }
    }
}

/// A text made safe for XML (& < > ").
pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

fn unescape(s: &str) -> Res<String> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let mut o = String::with_capacity(s.len());
    let mut r = s;
    while let Some(a) = r.find('&') {
        o.push_str(&r[..a]);
        let t = &r[a + 1..];
        let e = t.find(';').ok_or("an & without its ;")?;
        let ent = &t[..e];
        let c = match ent {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32).ok_or(format!("&{n};"))?,
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32).ok_or(format!("&{n};"))?,
            n => return Err(format!("unknown entity &{n};")),
        };
        o.push(c);
        r = &t[e + 1..];
    }
    o.push_str(r);
    Ok(o)
}

/// One <value>…</value>.
fn value(c: &mut Cur) -> Res<Value> {
    if c.open("value")? {
        return Ok(Value::String(String::new()));
    }
    // bare text: a string
    let Some(kind) = c.peek_open() else {
        let t = c.text()?;
        c.close("value")?;
        return Ok(Value::String(t));
    };
    let kind = kind.to_string();
    let empty = c.open(&kind)?;
    let v = match kind.as_str() {
        "nil" | "ex:nil" => {
            if !empty {
                c.text()?;
                c.close(&kind)?;
            }
            Value::Null
        }
        "array" => {
            let mut a = Vec::new();
            if !empty {
                if !c.open("data")? {
                    while c.peek_open() == Some("value") {
                        a.push(value(c)?);
                    }
                    c.close("data")?;
                }
                c.close("array")?;
            }
            Value::Array(a)
        }
        "struct" => {
            let mut m = Map::new();
            if !empty {
                while c.peek_open() == Some("member") {
                    c.open("member")?;
                    c.open("name")?;
                    let n = c.text()?;
                    c.close("name")?;
                    let v = value(c)?;
                    c.close("member")?;
                    m.insert(n, v);
                }
                c.close("struct")?;
            }
            Value::Object(m)
        }
        k => {
            let t = if empty { String::new() } else { let t = c.text()?; c.close(k)?; t };
            scalar(k, &t)?
        }
    };
    c.close("value")?;
    Ok(v)
}

fn scalar(kind: &str, t: &str) -> Res<Value> {
    let tt = t.trim();
    Ok(match kind {
        "int" | "i4" | "i8" | "ex:i8" => Value::Number(tt.parse::<i64>().map_err(|_| format!("<{kind}>{tt}: not a whole number"))?.into()),
        "double" => Number::from_f64(tt.parse::<f64>().map_err(|_| format!("<double>{tt}: not a number"))?).map(Value::Number).unwrap_or(Value::Null),
        "boolean" => match tt {
            "1" | "true" => Value::Bool(true),
            "0" | "false" => Value::Bool(false),
            _ => return Err(format!("<boolean>{tt}: 0 or 1")),
        },
        "string" | "dateTime.iso8601" | "base64" => Value::String(t.to_string()),
        k => return Err(format!("unknown type <{k}>")),
    })
}

/// A <methodCall>: its method name and params.
pub fn parse_call(s: &str) -> Res<(String, Vec<Value>)> {
    let mut c = Cur { s, i: 0 };
    c.open("methodCall")?;
    c.open("methodName")?;
    let name = c.text()?.trim().to_string();
    c.close("methodName")?;
    let mut params = Vec::new();
    if c.peek_open() == Some("params") && !c.open("params")? {
        while c.peek_open() == Some("param") {
            c.open("param")?;
            params.push(value(&mut c)?);
            c.close("param")?;
        }
        c.close("params")?;
    }
    c.close("methodCall")?;
    Ok((name, params))
}

/// A <methodResponse>: its one value, or its fault as (code, string).
pub fn parse_response(s: &str) -> Res<Result<Value, (i64, String)>> {
    let mut c = Cur { s, i: 0 };
    c.open("methodResponse")?;
    if c.peek_open() == Some("fault") {
        c.open("fault")?;
        let f = value(&mut c)?;
        return Ok(Err((f["faultCode"].as_i64().unwrap_or(0), f["faultString"].as_str().unwrap_or("").to_string())));
    }
    c.open("params")?;
    c.open("param")?;
    let v = value(&mut c)?;
    Ok(Ok(v))
}

fn write(v: &Value, o: &mut String) {
    o.push_str("<value>");
    match v {
        Value::Null => o.push_str("<nil/>"),
        Value::Bool(b) => o.push_str(if *b { "<boolean>1</boolean>" } else { "<boolean>0</boolean>" }),
        Value::Number(n) => match n.as_i64().filter(|i| i32::try_from(*i).is_ok()) {
            Some(i) => o.push_str(&format!("<int>{i}</int>")),
            None => o.push_str(&format!("<double>{}</double>", n.as_f64().unwrap_or(0.0))),
        },
        Value::String(s) => {
            o.push_str("<string>");
            o.push_str(&escape(s));
            o.push_str("</string>");
        }
        Value::Array(a) => {
            o.push_str("<array><data>");
            for x in a {
                write(x, o);
            }
            o.push_str("</data></array>");
        }
        Value::Object(m) => {
            o.push_str("<struct>");
            for (k, x) in m {
                o.push_str("<member><name>");
                o.push_str(&escape(k));
                o.push_str("</name>");
                write(x, o);
                o.push_str("</member>");
            }
            o.push_str("</struct>");
        }
    }
    o.push_str("</value>");
}

/// A JSON value as an XML-RPC <value>.
pub fn value_xml(v: &Value) -> String {
    let mut o = String::new();
    write(v, &mut o);
    o
}

/// A <methodResponse> with one value.
pub fn response(v: &Value) -> String {
    format!("<?xml version=\"1.0\"?>\n<methodResponse><params><param>{}</param></params></methodResponse>\n", value_xml(v))
}

/// A <methodResponse> with a fault.
pub fn fault(code: i64, msg: &str) -> String {
    let mut m = Map::new();
    m.insert("faultCode".into(), code.into());
    m.insert("faultString".into(), msg.into());
    format!("<?xml version=\"1.0\"?>\n<methodResponse><fault>{}</fault></methodResponse>\n", value_xml(&Value::Object(m)))
}

/// A <methodCall>: the procedure and its params (the TransKey first).
pub fn call(method: &str, params: &[Value]) -> String {
    let mut o = format!("<?xml version=\"1.0\"?>\n<methodCall><methodName>{}</methodName><params>", escape(method));
    for p in params {
        o.push_str("<param>");
        write(p, &mut o);
        o.push_str("</param>");
    }
    o.push_str("</params></methodCall>\n");
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_with_every_type_reads() {
        let x = r#"<?xml version="1.0"?>
<!-- a comment -->
<methodCall><methodName>SetValues</methodName><params>
  <param><value>C0123456789</value></param>
  <param><value><struct>
    <member><name>faders/3/level</name><value><double>-6.5</double></value></member>
    <member><name>faders/3/on</name><value><boolean>1</boolean></value></member>
    <member><name>n</name><value><i4>7</i4></value></member>
    <member><name>none</name><value><nil/></value></member>
    <member><name>txt</name><value><string>A &amp; B &lt;C&gt; &#65;</string></value></member>
    <member><name>list</name><value><array><data><value><int>1</int></value><value>two</value></data></array></value></member>
    <member><name>empty</name><value><array><data/></array></value></member>
  </struct></value></param>
</params></methodCall>"#;
        let (m, p) = parse_call(x).unwrap();
        assert_eq!(m, "SetValues");
        assert_eq!(p[0], json!("C0123456789"));
        assert_eq!(p[1], json!({"faders/3/level": -6.5, "faders/3/on": true, "n": 7, "none": null, "txt": "A & B <C> A", "list": [1, "two"], "empty": []}));
    }

    #[test]
    fn no_params_and_empty_values() {
        assert_eq!(parse_call("<methodCall><methodName>system.listMethods</methodName></methodCall>").unwrap(), ("system.listMethods".into(), vec![]));
        let (_, p) = parse_call("<methodCall><methodName>x</methodName><params><param><value/></param><param><value><string/></value></param></params></methodCall>").unwrap();
        assert_eq!(p, vec![json!(""), json!("")]);
    }

    #[test]
    fn what_is_written_reads_back() {
        let v = json!({"TransKey": "K1", "Value": -6.5, "N": 3, "Big": 5_000_000_000i64, "On": false, "Nil": null, "List": ["a<b", 1]});
        let back = parse_response(&response(&v)).unwrap().unwrap();
        assert_eq!(back["Value"], json!(-6.5));
        assert_eq!(back["N"], json!(3));
        assert_eq!(back["Big"].as_f64(), Some(5e9));
        assert_eq!(back["List"], json!(["a<b", 1]));
        assert_eq!(back["Nil"], Value::Null);
        assert_eq!(parse_response(&fault(4, "CONTROL is off")).unwrap(), Err((4, "CONTROL is off".into())));
        let (m, p) = parse_call(&call("ParameterChange", &[json!("K"), json!([{"Path": "a/b", "Value": true}])])).unwrap();
        assert_eq!((m.as_str(), p.len()), ("ParameterChange", 2));
    }

    #[test]
    fn bad_xml_is_said_plainly() {
        assert!(parse_call("<methodCall><methodName>x</methodName><params><param><value><int>x</int></value></param></params></methodCall>").unwrap_err().contains("whole number"));
        assert!(parse_call("<nope/>").unwrap_err().contains("expected <methodCall>"));
        assert!(parse_call("<methodCall><methodName>x</methodName><params><param><value><blob>1</blob></value></param></params></methodCall>").unwrap_err().contains("unknown type"));
    }
}
