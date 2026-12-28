# Block diagrams: RPC.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## M9016 RPC Server, Modules, Objects, Get and Set, Clients, Calls

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/plugin.rs](rust/src/plugin.rs), [rust/src/server.rs](rust/src/server.rs), [rust/src/xml.rs](rust/src/xml.rs), [rust/src/methods.rs](rust/src/methods.rs), [rust/src/events.rs](rust/src/events.rs)

```mermaid
flowchart LR
    M9016__http(["HTTP 9016"])
    M9016__guard{{"ORIGIN AND HOST"}}
    M9016__decode["XML OR JSON"]
    M9016__face(["XTM CALL"])
    M9016__methods["PROCEDURES"]
    M9016__access{{"CONTROL ACCESS"}}
    M9016__registry[("PARAMETER REGISTRY")]
    M9016__answer(["RESPONSE"])
    M9016__calls>"CALL LIST"]
    M9016__clients[("EVENT CLIENTS")]
    M9016__events(["CALLBACKS"])
    M9016__http --> M9016__guard
    M9016__guard --> M9016__decode
    M9016__decode --> M9016__methods
    M9016__face --> M9016__methods
    M9016__methods --> M9016__access
    M9016__access --> M9016__registry
    M9016__registry --> M9016__methods
    M9016__methods --> M9016__answer
    M9016__methods --> M9016__calls
    M9016__registry --> M9016__events
    M9016__methods -.-> M9016__clients
    M9016__clients -.-> M9016__events
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| HTTP 9016 | input | One thread a connection, limited; 30 s timeouts, head 64 KiB, body 4 MiB; loopback only unless the profile opens the network | – |
| ORIGIN AND HOST | switch | Web pages: only Ward-Beck or local origins; Host must name this machine | – |
| XML OR JSON | processor | A body starting { or [ is JSON-RPC 2.0 (batch), else an XML-RPC methodCall | – |
| XTM CALL | input | POST /api/rpc call: the face's own GET and SET, may always write | – |
| PROCEDURES | processor | GetX, SetX, FireX per parameter, generic calls, introspection, multicall; TransKey echoed | – |
| CONTROL ACCESS | switch | Set and Fire need CONTROL on and a caller WBS_CONTROL_PEERS allows | `rpc/control` |
| PARAMETER REGISTRY | store | The Tap's parameters with a revision for GetChanges | – |
| RESPONSE | output | methodResponse, fault or JSON-RPC result; a notification gets 204 | – |
| CALL LIST | meter | The last 60 calls with their milliseconds | – |
| EVENT CLIENTS | store | At most 16, each registers only its own address | – |
| CALLBACKS | output | ParameterChange (up to 500), ControlChange, ConfigurationChange; 100 ms tick, GetAlive every 10 s, dropped after 3 failures | – |
