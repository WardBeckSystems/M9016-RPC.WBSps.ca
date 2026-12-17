# M9016 RPC

Remote procedure calls for every NMOS IS-12 parameter of the Ward-Beck Audio Tap: the classic gets and sets, over
XML-RPC and JSON-RPC 2.0. In the XTM: CONTROL → RPC. The number is the
port that the server listens on. The shape follows a Riedel RRCS server (as
[jlommori/riedel_rrcs](https://github.com/jlommori/riedel_rrcs) drives one): every call's first param is a TransKey,
echoed back first; clients register their own XML-RPC server for events and are called back.

## The server (rust/, crate `wbs-rpc`)

`http://<host>:9016/` (`WBS_RPC_PORT`), any path. POST an XML-RPC `methodCall` (`text/xml`), or a JSON-RPC 2.0
request or batch (`application/json`, `params` an array). Served on every interface while the install profile
announces, else on this machine only (`WBS_RPC_LIVE=1`: every interface anyway).

A web page may call only when it is a Ward-Beck page or a page of this machine, under a host name of this machine: the
rule of the Tap port (`utils/common/src/guard.rs` of the Tap; `WBS_ALLOW_ORIGINS` and `WBS_ALLOW_HOSTS` add more).
Another page gets 403 and no CORS headers. A program that sends no `Origin` (a script, a controller) is answered.

**CONTROL** is off by default (kept in `rpc.json` beside the log). While it is off, RPC is read only: Set and Fire
answer fault 4.

### Every parameter's own procedures

A parameter is one object of its module's IS-12 device (the Tap's parameter registry, `GET /api/params`). Its
procedures are named from its path, each word capitalised:

| Parameter | Kind | Procedures |
|---|---|---|
| `faders/3/level` | number | `GetFaders3Level(TransKey)` → `{TransKey, Value, Rev}` · `SetFaders3Level(TransKey, -6.5)` → `{TransKey, Value}` |
| `coms/stn/3/mic` | bool | `GetComsStn3Mic` · `SetComsStn3Mic(TransKey, true)` |
| `coms/talkback/all/off` | action | `FireComsTalkbackAllOff(TransKey)` → `{TransKey, Fired}` |

Get only where the parameter is read, Set only where it is set. A number is clamped to its range; an enum must be one
of its options. `system.listMethods` lists them all; `system.methodHelp` and `system.methodSignature` describe each.

### The generic ones

| Procedure | Answer |
|---|---|
| `GetAlive(TK)` | `{TransKey, Alive}` |
| `GetVersion(TK)` | `{TransKey, Version, Protocol}` |
| `GetState(TK)` | `{TransKey, Control, Modules, Parameters, Clients, Rev}` |
| `IsControlOn(TK)` | `{TransKey, Control}` |
| `GetModules(TK)` | `{TransKey, Modules: [{Name, Parameters}]}` |
| `GetObjectList(TK, module)` | `{TransKey, Objects: [path]}` (`""`: all) |
| `GetObjectProperty(TK, path)` | `{TransKey, Object: {Path, Label, Module, Kind, Type, Min, Max, Unit, Step, Options, OnAir, Get, Set / Fire, Value, Rev}}` |
| `GetValue(TK, path)` | `{TransKey, Path, Value, Rev}` |
| `GetValues(TK, [paths] or module)` | `{TransKey, Values: {path: value}}` |
| `GetChanges(TK, rev)` | `{TransKey, Rev, Values}`: every value changed after `rev` (poll with the Rev it answers) |
| `SetValue(TK, path, value)` | `{TransKey, Path, Value}` |
| `SetValues(TK, {path: value})` | `{TransKey, Values, Errors}` |
| `Fire(TK, path)` | `{TransKey, Path}` |
| `RegisterForAllEvents(TK, port, path, host?)` | `{TransKey, Client}` |
| `RegisterForEvents(TK, port, path, [paths or prefixes], host?)` | `{TransKey, Client}` |
| `UnregisterForAllEvents(TK, port, path, host?)` | `{TransKey, Removed}` |
| `system.listMethods` · `system.methodHelp` · `system.methodSignature` · `system.multicall` | XML-RPC introspection |

### Events

A registered client is an XML-RPC server (`http://host:port/path`; host is the caller). It is called with its
TransKey first. A client registers and unregisters only itself: a `host` that is not the caller's own address is fault 2
(a caller on the Tap's machine may name `localhost` or `127.0.0.1`). There is room for 16 clients (one host may have
several, each with its own port or path); the next one gets fault 8. A redirect in a client's answer is not followed.

* `ParameterChange(TK, [{Path, Value, Rev}])`: values that changed, together in one call
* `ControlChange(TK, Control)`: CONTROL turned on or off
* `ConfigurationChange(TK, Parameters)`: parameters came or went
* `GetAlive(TK)`: every 10 s. After three failed calls in a row, the client is dropped.

### Faults

| Code | |
|---|---|
| 1 | no such procedure |
| 2 | bad params (the TransKey is missing, or a param has the wrong type) |
| 3 | no such parameter |
| 4 | CONTROL is off: read only |
| 5 | the module refused the set (the message says why) |
| 6 | the parameter is read only |
| 7 | not an XML-RPC methodCall |
| 8 | 16 clients are registered for events: no room for another |

JSON-RPC uses the same codes in `error.code`, plus -32600 and -32700.

### Example

```sh
curl -s localhost:9016 -H 'Content-Type: text/xml' -d '<methodCall><methodName>GetFaders3Level</methodName>
  <params><param><value>C0123456789</value></param></params></methodCall>'
curl -s localhost:9016 -d '{"jsonrpc":"2.0","id":1,"method":"SetValue","params":["C1","faders/3/level",-6]}'
```

```python
import xmlrpc.client
rpc = xmlrpc.client.ServerProxy("http://localhost:9016/")
rpc.GetFaders3Level("C0000000001")      # {'TransKey': 'C0000000001', 'Value': -6.0, 'Rev': 412}
```

Without a Tap: `WBS_RPC_PORT=19016 WBS_RPC_LIVE=0 cargo run -p wbs-rpc --example demo` serves one demo module
(`GetDemoLevel`, `SetDemoOn`, `FireDemoReset` …) for trying a client.

### On the Tap (`localhost:8467`)

    GET  /api/rpc          {port, serving, local_only, control, protocol, procedures, parameters, modules,
                            requests, faults, clients, calls, events}
    GET  /api/rpc/methods  {methods: [{name, signature, help, path?, module?, verb?}]}
    POST /api/rpc          {"control": bool} | {"drop": client id}
                           | {"call": {"method", "params": [TransKey, …]}} → {result} or {fault: {code, message}}

## Controls

Six modules make the bucket (web/, CONTROL → RPC). Each one shows M9016; the name at its foot tells them apart.

| Module | What |
|---|---|
| RPC SERVER | the port (green while served), where it is served, CONTROL, the counts |
| MODULES | every module with parameters (its IS-12 device); the picked one green |
| OBJECTS (2 wide) | the picked module's parameters and their values, live; the picked one green |
| GET · SET (2 wide) | the picked parameter: its path, range and procedures, GET, SET (ON / OFF, its options, − SET +, typed), FIRE; the answer with its TransKey, a fault in blinking yellow |
| CLIENTS | the clients registered for events (click one to drop it) |
| CALLS (2 wide) | the last calls: procedure, from, time or fault |

## Files

| File | Job |
|---|---|
| `rust/src/lib.rs` | The state, CONTROL, `/api/rpc` and the start of the server |
| `rust/src/server.rs` | HTTP, XML-RPC and JSON-RPC: one body in, one answer out |
| `rust/src/methods.rs` | Every procedure: the generic ones and those of each parameter |
| `rust/src/events.rs` | The clients registered for events, and their calls back |
| `rust/src/xml.rs` | The XML-RPC codec |
| `rust/examples/use_it.rs` | One call with no Tap and no socket |
| `rust/examples/demo.rs` | The server alone, with one demo module |
| `web/index.ts`, `web/rpc.ts`, `web/rpc.css` | The faces, their client of the Tap, their styles |
| `module.json` | The cards of the six modules, for the board and the README |

## Where it is mounted

* Tap: `modules/RPC.WBSps.ca` (`rust/` is a workspace member; the host plugs it in from its dependencies).
* XTM: `RPC.WBSps.ca/`. `RpcView` mounts in `src/app.ts` on `#rpcStage`; `web/rpc.css` is imported in
  `css/xtm.css`; the footer key is in the CONTROL drop-up.

Tests: [TEST.md](TEST.md).

## Licence

Apache 2.0 (LICENSE, NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
