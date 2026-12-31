// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! XML-RPC (XML (eXtensible Markup Language) RPC (Remote Procedure Call), the xmlrpc.com specification) to and from
//! JSON (JavaScript Object Notation) values: a methodCall read, a methodResponse / fault / methodCall written.
//!
//!   the integer tags, <i4> <i8> → number    <double> → number    <boolean> → true or false    <nil/> → null
//!   <string>, bare text → string        <dateTime.iso8601>, <base64> → their text as a string
//!   <array><data>…</data></array> → array                    <struct><member>… → object (member order kept)
//!
//! Written back: null → <nil/>, a whole number in i32 → the integer tag, any other number → <double>,
//! true or false → <boolean>.

use serde_json::{Map, Number, Value};

/// A parse error, said plainly.
pub type ParseResult<Parsed> = Result<Parsed, String>;

/// The reader of a document: the text and how far it has read.
struct Cursor<'text> {
    text: &'text str,
    position: usize,
    /// How many values are open around the one that is read now.
    depth: usize,
}

/// The most values inside each other. Why: each one is a call of `value`, and too many end the whole Tap.
const DEEPEST: usize = 64;

impl<'text> Cursor<'text> {
    fn rest(&self) -> &'text str {
        &self.text[self.position..]
    }
    /// Whitespace, comments and <?…?> / <!…> skipped.
    fn skip(&mut self) {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            self.position += rest.len() - trimmed.len();
            if trimmed.starts_with("<!--") {
                self.position += trimmed.find("-->").map_or(trimmed.len(), |found| found + 3);
            } else if trimmed.starts_with("<?") || trimmed.starts_with("<!") {
                self.position += trimmed.find('>').map_or(trimmed.len(), |found| found + 1);
            } else {
                return;
            }
        }
    }
    /// The next tag's name if it is an opening tag, without moving.
    fn peek_open(&mut self) -> Option<&'text str> {
        self.skip();
        let rest = self.rest();
        let tag = rest.strip_prefix('<').filter(|tag| !tag.starts_with('/'))?;
        let end = tag.find(|character: char| character == '>' || character == '/' || character.is_whitespace())?;
        Some(&tag[..end])
    }
    /// `<name …>` (false) or `<name …/>` (true, empty).
    fn open(&mut self, name: &str) -> ParseResult<bool> {
        match self.peek_open() {
            Some(found) if found == name => {}
            other => return Err(format!("expected <{name}>, found {}", other.map_or_else(|| self.near(), |found| format!("<{found}>")))),
        }
        let rest = self.rest();
        let end = rest.find('>').ok_or_else(|| format!("<{name}> not closed"))?;
        self.position += end + 1;
        Ok(rest[..end].ends_with('/'))
    }
    fn close(&mut self, name: &str) -> ParseResult<()> {
        self.skip();
        let want = format!("</{name}");
        if !self.rest().starts_with(&want) {
            return Err(format!("expected </{name}>, found {}", self.near()));
        }
        let end = self.rest().find('>').ok_or_else(|| format!("</{name}> not closed"))?;
        self.position += end + 1;
        Ok(())
    }
    /// The text up to the next tag, entities decoded.
    fn text(&mut self) -> ParseResult<String> {
        let rest = self.rest();
        let end = rest.find('<').unwrap_or(rest.len());
        self.position += end;
        unescape(&rest[..end])
    }
    fn near(&self) -> String {
        let next: String = self.rest().chars().take(24).collect();
        if next.is_empty() { "the end".into() } else { format!("'{next}'") }
    }
}

/// A text made safe for XML (& < > ").
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn unescape(text: &str) -> ParseResult<String> {
    if !text.contains('&') {
        return Ok(text.to_string());
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(ampersand) = rest.find('&') {
        plain.push_str(&rest[..ampersand]);
        let after = &rest[ampersand + 1..];
        let semicolon = after.find(';').ok_or("an & without its ;")?;
        let entity = &after[..semicolon];
        let character = match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            numeric if numeric.starts_with("#x") || numeric.starts_with("#X") => u32::from_str_radix(&numeric[2..], 16).ok().and_then(char::from_u32).ok_or(format!("&{numeric};"))?,
            numeric if numeric.starts_with('#') => numeric[1..].parse().ok().and_then(char::from_u32).ok_or(format!("&{numeric};"))?,
            unknown => return Err(format!("unknown entity &{unknown};")),
        };
        plain.push(character);
        rest = &after[semicolon + 1..];
    }
    plain.push_str(rest);
    Ok(plain)
}

/// One <value>…</value>, at most DEEPEST inside each other.
fn value(cursor: &mut Cursor) -> ParseResult<Value> {
    if cursor.depth == DEEPEST {
        return Err(format!("more than {DEEPEST} values inside each other"));
    }
    cursor.depth += 1;
    let read = value_at_depth(cursor);
    cursor.depth -= 1;
    read
}

/// The value itself. Why: `value` counts the depth around it.
fn value_at_depth(cursor: &mut Cursor) -> ParseResult<Value> {
    if cursor.open("value")? {
        return Ok(Value::String(String::new()));
    }
    // bare text: a string
    let Some(kind) = cursor.peek_open() else {
        let text = cursor.text()?;
        cursor.close("value")?;
        return Ok(Value::String(text));
    };
    let kind = kind.to_string();
    let empty = cursor.open(&kind)?;
    let read = match kind.as_str() {
        "nil" | "ex:nil" => {
            if !empty {
                cursor.text()?;
                cursor.close(&kind)?;
            }
            Value::Null
        }
        "array" => {
            let mut items = Vec::new();
            if !empty {
                if !cursor.open("data")? {
                    while cursor.peek_open() == Some("value") {
                        items.push(value(cursor)?);
                    }
                    cursor.close("data")?;
                }
                cursor.close("array")?;
            }
            Value::Array(items)
        }
        "struct" => {
            let mut members = Map::new();
            if !empty {
                while cursor.peek_open() == Some("member") {
                    cursor.open("member")?;
                    cursor.open("name")?;
                    let name = cursor.text()?;
                    cursor.close("name")?;
                    let member = value(cursor)?;
                    cursor.close("member")?;
                    members.insert(name, member);
                }
                cursor.close("struct")?;
            }
            Value::Object(members)
        }
        scalar_kind => {
            let text = if empty { String::new() } else { let text = cursor.text()?; cursor.close(scalar_kind)?; text };
            scalar(scalar_kind, &text)?
        }
    };
    cursor.close("value")?;
    Ok(read)
}

fn scalar(kind: &str, text: &str) -> ParseResult<Value> {
    let trimmed = text.trim();
    Ok(match kind {
        "int" | "i4" | "i8" | "ex:i8" => Value::Number(trimmed.parse::<i64>().map_err(|_| format!("<{kind}>{trimmed}: not a whole number"))?.into()),
        "double" => Number::from_f64(trimmed.parse::<f64>().map_err(|_| format!("<double>{trimmed}: not a number"))?).map(Value::Number).unwrap_or(Value::Null),
        "boolean" => match trimmed {
            "1" | "true" => Value::Bool(true),
            "0" | "false" => Value::Bool(false),
            _ => return Err(format!("<boolean>{trimmed}: 0 or 1")),
        },
        "string" | "dateTime.iso8601" | "base64" => Value::String(text.to_string()),
        unknown => return Err(format!("unknown type <{unknown}>")),
    })
}

/// A <methodCall>: its method name and parameters.
pub fn parse_call(text: &str) -> ParseResult<(String, Vec<Value>)> {
    let mut cursor = Cursor { text, position: 0, depth: 0 };
    cursor.open("methodCall")?;
    cursor.open("methodName")?;
    let name = cursor.text()?.trim().to_string();
    cursor.close("methodName")?;
    let mut parameters = Vec::new();
    if cursor.peek_open() == Some("params") && !cursor.open("params")? {
        while cursor.peek_open() == Some("param") {
            cursor.open("param")?;
            parameters.push(value(&mut cursor)?);
            cursor.close("param")?;
        }
        cursor.close("params")?;
    }
    cursor.close("methodCall")?;
    Ok((name, parameters))
}

/// A <methodResponse>: its one value, or its fault as (code, string).
pub fn parse_response(text: &str) -> ParseResult<Result<Value, (i64, String)>> {
    let mut cursor = Cursor { text, position: 0, depth: 0 };
    cursor.open("methodResponse")?;
    if cursor.peek_open() == Some("fault") {
        cursor.open("fault")?;
        let fault = value(&mut cursor)?;
        return Ok(Err((fault["faultCode"].as_i64().unwrap_or(0), fault["faultString"].as_str().unwrap_or("").to_string())));
    }
    cursor.open("params")?;
    cursor.open("param")?;
    let answer = value(&mut cursor)?;
    Ok(Ok(answer))
}

fn write(value: &Value, written: &mut String) {
    written.push_str("<value>");
    match value {
        Value::Null => written.push_str("<nil/>"),
        Value::Bool(on) => written.push_str(if *on { "<boolean>1</boolean>" } else { "<boolean>0</boolean>" }),
        Value::Number(number) => match number.as_i64().filter(|whole| i32::try_from(*whole).is_ok()) {
            Some(whole) => written.push_str(&format!("<int>{whole}</int>")),
            None => written.push_str(&format!("<double>{}</double>", number.as_f64().unwrap_or(0.0))),
        },
        Value::String(text) => {
            written.push_str("<string>");
            written.push_str(&escape(text));
            written.push_str("</string>");
        }
        Value::Array(items) => {
            written.push_str("<array><data>");
            for item in items {
                write(item, written);
            }
            written.push_str("</data></array>");
        }
        Value::Object(members) => {
            written.push_str("<struct>");
            for (name, member) in members {
                written.push_str("<member><name>");
                written.push_str(&escape(name));
                written.push_str("</name>");
                write(member, written);
                written.push_str("</member>");
            }
            written.push_str("</struct>");
        }
    }
    written.push_str("</value>");
}

/// A JSON value as an XML-RPC <value>.
pub fn value_xml(value: &Value) -> String {
    let mut written = String::new();
    write(value, &mut written);
    written
}

/// A <methodResponse> with one value.
pub fn response(value: &Value) -> String {
    format!("<?xml version=\"1.0\"?>\n<methodResponse><params><param>{}</param></params></methodResponse>\n", value_xml(value))
}

/// A <methodResponse> with a fault.
pub fn fault(code: i64, message: &str) -> String {
    let mut members = Map::new();
    members.insert("faultCode".into(), code.into());
    members.insert("faultString".into(), message.into());
    format!("<?xml version=\"1.0\"?>\n<methodResponse><fault>{}</fault></methodResponse>\n", value_xml(&Value::Object(members)))
}

/// A <methodCall>: the procedure and its parameters (the TransKey first).
pub fn call(method: &str, parameters: &[Value]) -> String {
    let mut written = format!("<?xml version=\"1.0\"?>\n<methodCall><methodName>{}</methodName><params>", escape(method));
    for parameter in parameters {
        written.push_str("<param>");
        write(parameter, &mut written);
        written.push_str("</param>");
    }
    written.push_str("</params></methodCall>\n");
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_call_with_every_type_reads() {
        let document = r#"<?xml version="1.0"?>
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
        let (method, parameters) = parse_call(document).unwrap();
        assert_eq!(method, "SetValues");
        assert_eq!(parameters[0], json!("C0123456789"));
        assert_eq!(parameters[1], json!({"faders/3/level": -6.5, "faders/3/on": true, "n": 7, "none": null, "txt": "A & B <C> A", "list": [1, "two"], "empty": []}));
    }

    #[test]
    fn no_parameters_and_empty_values() {
        assert_eq!(parse_call("<methodCall><methodName>system.listMethods</methodName></methodCall>").unwrap(), ("system.listMethods".into(), vec![]));
        let (_, parameters) = parse_call("<methodCall><methodName>x</methodName><params><param><value/></param><param><value><string/></value></param></params></methodCall>").unwrap();
        assert_eq!(parameters, vec![json!(""), json!("")]);
    }

    #[test]
    fn what_is_written_reads_back() {
        let written = json!({"TransKey": "K1", "Value": -6.5, "N": 3, "Big": 5_000_000_000i64, "On": false, "Nil": null, "List": ["a<b", 1]});
        let back = parse_response(&response(&written)).unwrap().unwrap();
        assert_eq!(back["Value"], json!(-6.5));
        assert_eq!(back["N"], json!(3));
        assert_eq!(back["Big"].as_f64(), Some(5e9));
        assert_eq!(back["List"], json!(["a<b", 1]));
        assert_eq!(back["Nil"], Value::Null);
        assert_eq!(parse_response(&fault(4, "CONTROL is off")).unwrap(), Err((4, "CONTROL is off".into())));
        let (method, parameters) = parse_call(&call("ParameterChange", &[json!("K"), json!([{"Path": "a/b", "Value": true}])])).unwrap();
        assert_eq!((method.as_str(), parameters.len()), ("ParameterChange", 2));
    }

    #[test]
    fn bad_xml_is_said_plainly() {
        assert!(parse_call("<methodCall><methodName>x</methodName><params><param><value><int>x</int></value></param></params></methodCall>").unwrap_err().contains("whole number"));
        assert!(parse_call("<nope/>").unwrap_err().contains("expected <methodCall>"));
        assert!(parse_call("<methodCall><methodName>x</methodName><params><param><value><blob>1</blob></value></param></params></methodCall>").unwrap_err().contains("unknown type"));
    }
}
