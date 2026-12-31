# M9016 RPC

<!-- made:blocks -->
## Block diagrams

Solid lines: audio or data. Dotted lines: side chain or control. What each block does: [BLOCKS.md](BLOCKS.md).

### M9016 RPC Server, Modules, Objects, Get and Set, Clients, Calls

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

<!-- /made:blocks -->

<!-- made:top -->
| Module | What it does | Live module | Archive document | Core code |
|---|---|---|---|---|
| **M9016 RPC Server** | XML-RPC AND JSON-RPC FOR EVERY PARAMETER | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
| **M9016 RPC Modules** | THE MODULES THAT CLIENTS CAN REACH | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
| **M9016 RPC Objects** | THE PARAMETERS OF ONE MODULE | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
| **M9016 RPC Get and Set** | ONE PARAMETER, READ AND SET BY CALL | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
| **M9016 RPC Clients** | THE CLIENTS THAT GET EVENTS | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
| **M9016 RPC Calls** | THE LAST CALLS AND THEIR TIMES | [#rpc](https://xtm.wbsps.ca/#rpc) | new module | [wbs-rpc](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src) |
<!-- /made:top -->

Remote procedure calls for every NMOS IS-12 parameter of the Ward-Beck Audio Tap: the classic gets and sets, over
XML-RPC and JSON-RPC 2.0. In the XTM: NMOS → RPC. The number is the
port that the server listens on. The shape follows a Riedel RRCS server (as
[jlommori/riedel_rrcs](https://github.com/jlommori/riedel_rrcs) drives one): every call's first param is a TransKey,
echoed back first; clients register their own XML-RPC server for events and are called back.

## Manual

<!-- made:manual -->
The same manual is in the console: put the pointer on the module and press **?**.

- M9016 RPC Server
- M9016 RPC Modules
- M9016 RPC Objects
- M9016 RPC Get and Set
- M9016 RPC Clients
- M9016 RPC Calls

### M9016 RPC Server

#### What it is for

This module lets a program read and set each parameter of the Audio Tap with a call. RPC (Remote Procedure Call) is easy to use from a script or an automation system. The server speaks XML-RPC and JSON-RPC 2.0.

#### How it works

The Audio Tap listens at http://\<computer>:9016/, on any path. Each parameter has its own procedures, named from its path: faders/3/level has GetFaders3Level and SetFaders3Level. The first value of each call is a TransKey, a text of your choice. The answer gives it back, so that your program knows which call it belongs to.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **PORT** | Shows the port in green while the server runs. The line below shows ALL NETS, or THIS PC when only this computer can call. PORT BUSY means that another program has the port. |
| 2 | **CONTROL** | Permits clients to set values and fire actions. When it is off, they can only read. It starts on. |
| 3 | **COUNT** | PROCS is the number of procedures. PARAMS and MODULES count what can be reached. CALLS and FAULTS count the traffic. CLIENTS counts the programs that get events. |
| 4 | **PROTOCOL** | Shows the two protocols of the server. |

#### How to connect a program to the console

1. Read PORT.
2. Set http://\<computer>:9016/ as the server in your program.
3. Push CONTROL until it lights, if the program must change values.
4. Call GetAlive with a TransKey, such as C1.
5. Look at CALLS.

**Result:** CALLS counts up, and the call shows in LAST CALLS.

#### How to get a list of all procedures

1. Call system.listMethods from your program.
2. Pick a procedure from the answer.
3. Call system.methodHelp with its name.

**Result:** You know the name of the procedure and the values that it takes.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The PORT screen shows NO TAP. | The Audio Tap does not run on this computer. | Start the Ward-Beck Audio Tap on this computer. If you do not have it, push the NO TAP screen to download it. |
| The screen shows PORT BUSY. | Another program on this computer uses port 9016. | Stop that program. The Tap tries the port again every 30 s. |
| The program gets fault 4. | CONTROL is off, so the server is read only. | Push CONTROL until it lights. |
| The screen shows THIS PC, and another computer cannot call. | The install profile of the Tap does not serve the network. | Install the Tap again with a profile that announces. |

### M9016 RPC Modules

#### What it is for

This module lists the parts of the Audio Tap that have parameters. Start here to find the parameter that your program needs.

#### How it works

Each line is one Tap module, which is also one IS-12 device. The line that you pick is green, and its parameters show in OBJECTS.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **IS-12 DEVICES** | Lists 16 modules. Push a line to pick that module. The mouse wheel moves the list. |
| 2 | **UP** | Shows the 16 lines before. |
| 3 | **DOWN** | Shows the next 16 lines. |

#### How to find the parameters of a module

1. Push DOWN until you see the module.
2. Push its line.
3. Look at OBJECTS beside it.

**Result:** The line is green, and OBJECTS has the name of the module as its title.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The list is empty. | The Audio Tap does not run. | Look at the PORT screen of RPC SERVER. |
| A module of the console is not in the list. | That module has no parameters in this Tap. | Look for the function under another name. Most console functions belong to a larger Tap module. |

### M9016 RPC Objects

#### What it is for

This wide module lists the parameters of one Tap module with their live values. Use it to find the parameter that you want to call.

#### How it works

The list follows the module that you pick in IS-12 DEVICES. It reads the values twice a second. A line is green when it is picked or when its value is ON. The picked parameter shows in GET · SET.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **Parameter list** | Shows 16 parameters with their value. FIRE means that the parameter is an action. -- means that there is no value yet. Push a line to pick it. Hold the pointer on a line to read its path. |
| 2 | **UP** | Shows the 16 lines before. |
| 3 | **DOWN** | Shows the next 16 lines. |

#### How to find the path of a control

1. Move the control on the console.
2. Look for the line with the value that changes.
3. Push that line.
4. Read the path in GET · SET.

**Result:** You have the path, such as faders/3/level, for your program.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The list is empty. | No module is picked, or the Tap does not run. | Push a line in IS-12 DEVICES. |
| The value of a line stays at --. | The device of that parameter has not given a value yet. | Set the module in operation on the console, and look again. |
| A name is cut. | The screen has room for 13 characters. | Hold the pointer on the line to read the full name. |

### M9016 RPC Get and Set

#### What it is for

This wide module calls the procedures of one parameter, exactly as an outside program does. Use it to learn the name of a call and to try it.

#### How it works

The keys make real calls to the server with their own TransKey. The keys at SET depend on the kind of parameter. ANSWER shows what the server said, and the call also shows in LAST CALLS.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **OBJECT** | Shows the name, the path and the range of the picked parameter. It shows PICK ONE when none is picked. |
| 2 | **VALUE** | Shows the value now. |
| 3 | **GET** | Shows the name of the read procedure. The key calls it. |
| 4 | **SET** | Shows the name of the set procedure. A number has −, SET and +: one step down, a typed value and one step up. An on or off value has ON and OFF. A list has its options, or PICK. READ ONLY means that it cannot be set. |
| 5 | **FIRE** | In place of SET, for an action. Starts the action. |
| 6 | **ANSWER** | Shows the TransKey, the procedure and the result. A fault moves over the screen. |

#### How to read a value by call

1. Push the parameter in OBJECTS.
2. Push GET.
3. Read ANSWER.

**Result:** ANSWER shows the value, and the name at GET is the call for your program.

#### How to set a number by call

1. Make sure that CONTROL is lit in RPC SERVER.
2. Push the parameter in OBJECTS.
3. Read the range at OBJECT.
4. Push SET, type the value and confirm it.
5. Read ANSWER.

**Result:** VALUE shows the new number, and the console follows.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The keys at SET do not operate. | CONTROL is off, or the parameter is read only. | Push CONTROL in RPC SERVER until it lights. When SET shows READ ONLY, pick another parameter. |
| ANSWER shows a fault. | The value is not one that the parameter takes, or the module refused it. | Read the text of the fault. Then compare your value with the range at OBJECT. |
| The value that you typed changes to another one. | The server keeps a number inside the range of the parameter. | Type a value inside the range at OBJECT. |

### M9016 RPC Clients

#### What it is for

This module lists the programs that get events from the console. Use it to see if your program is registered, and to remove an old one.

#### How it works

A program registers with RegisterForAllEvents or RegisterForEvents, and gives the port and path of its own XML-RPC server. The Audio Tap then calls it at each change. It also calls GetAlive every 10 s, and drops the client after three calls with no answer.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **EVENTS TO** | Shows 8 clients. The first line of each is its address: green, or yellow while it does not answer. The second line is its port and the number of events sent. Push a client to open its menu. |
| 2 | **KEEP IT and DROP CLIENT** | In the menu of a client. Close the menu, or stop the events to that client. |

#### How to register a program for events

1. Start an XML-RPC server in your program.
2. Call RegisterForAllEvents with a TransKey, its port and its path.
3. Look at EVENTS TO.
4. Move a fader.

**Result:** The client shows in green, and its number of events counts up.

#### How to remove a client

1. Push the line of the client.
2. Push DROP CLIENT in the menu.

**Result:** Its line goes away, and it gets no more events.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The screen shows NO CLIENTS. | No program is registered. | Register the program. A program that only reads and sets does not show here. |
| A client is yellow and then goes away. | It did not answer three calls in a row. | Make sure that its XML-RPC server runs and that the firewall lets the call in. Then register again. |
| The program gets fault 8. | 16 clients are registered, and there is no more room. | Drop a client that you do not need. |
| The program gets fault 2 when it registers. | It gave the address of another computer. A client can register only itself. | Leave the host out of the call. |

### M9016 RPC Calls

#### What it is for

This wide module shows the last calls to the server. Use it to see if the calls of your program arrive and what goes wrong.

#### How it works

The Audio Tap writes down each call from an outside program and from GET · SET. The newest call is at the top. A correct call is green and ends with its time. A fault is yellow and ends with its number.

#### On the face

| No. | Control | What it does |
|---|---|---|
| 1 | **LAST CALLS** | Shows 17 calls. Each line has the procedure, the last number of the address of the caller, and the time in MS or a fault, such as F4. XTM is this console. Hold the pointer on a line to read the full call. |

#### How to find out why a call of a program fails

1. Start the call in your program.
2. Look for its line at the top. A yellow line is a fault.
3. Hold the pointer on the line and read the message.
4. Correct the call and start it again.

**Result:** The line of the new call is green and ends with a time.

#### If something is wrong

| What you see or hear | Why | What to do |
|---|---|---|
| The call does not show. | It did not reach the server. | Compare the address and port in your program with RPC SERVER. Then test the firewall. |
| A line ends with F1. | The server has no procedure with that name. | Read the correct name in GET · SET. Capitals and small letters must be the same. |
| A line ends with F2. | The TransKey is missing, or a value has the wrong type. | Put a TransKey as the first value of the call. |
| A line ends with F4. | CONTROL is off. | Push CONTROL in RPC SERVER until it lights. |
<!-- /made:manual -->

## Front

<!-- made:front -->
<img src="docs/front.png" alt="The front of the M9016 RPC Server" height="420">
<img src="docs/front-m9016-modules.png" alt="The front of the M9016 RPC Modules" height="420">
<img src="docs/front-m9016-objects.png" alt="The front of the M9016 RPC Objects" height="420">
<img src="docs/front-m9016-get-set.png" alt="The front of the M9016 RPC Get and Set" height="420">
<img src="docs/front-m9016-clients.png" alt="The front of the M9016 RPC Clients" height="420">
<img src="docs/front-m9016-calls.png" alt="The front of the M9016 RPC Calls" height="420">
<!-- /made:front -->

## In its bucket

<!-- made:bucket -->
<img src="docs/bucket.png" alt="The whole bucket: RPC in the XTM" width="100%">
<!-- /made:bucket -->

## Its board

<!-- made:board -->
Hold the model number M9016 for 0.6 s: the board opens.

<img src="docs/pcb.png" alt="The board: IN, GUIDE, CIRCUIT, SETTINGS, OUT" width="100%">
<!-- /made:board -->

## How to use

<!-- made:use -->
Open the XTM at [#rpc](https://xtm.wbsps.ca/#rpc). The [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap) must run on the same computer.

**M9016 RPC Server**

1. WATCH PORT. Clients call this port.
2. WATCH CONTROL: lit lets clients set.
3. WATCH CALLS count up when a client calls.

**M9016 RPC Modules**

1. PICK a module in IS-12 DEVICES.
2. PUSH DOWN to see more modules.
3. WATCH its line turn green.

**M9016 RPC Objects**

1. PICK a parameter in the list.
2. PUSH DOWN to see more parameters.
3. WATCH its line turn green. The value follows.

**M9016 RPC Get and Set**

1. PICK a parameter in the list beside it.
2. PUSH GET to read it.
3. WATCH CONTROL lit at RPC SERVER.
4. PUSH SET, or ON, or OFF.
5. WATCH ANSWER show what the server said.

**M9016 RPC Clients**

1. WATCH EVENTS TO. Each line is one client.
2. PUSH a line to open its menu.
3. PICK DROP CLIENT to stop its events.
4. WATCH its line go away.

**M9016 RPC Calls**

1. PICK a module at IS-12 DEVICES.
2. PICK a parameter at PARAMETERS.
3. PUSH GET at the GET · SET module.
4. WATCH LAST CALLS. The new call is first.
5. WATCH the line end: time, or fault number.
<!-- /made:use -->

## Controls

Six modules make the bucket (web/, NMOS → RPC). Each one shows M9016; the name at its foot tells them apart.

| Module | What |
|---|---|
| RPC SERVER | the port (green while served), where it is served, CONTROL, the counts |
| MODULES | every module with parameters (its IS-12 device); the picked one green |
| OBJECTS (2 wide) | the picked module's parameters and their values, live; the picked one green |
| GET · SET (2 wide) | the picked parameter: its path, range and procedures, GET, SET (ON / OFF, its options, − SET +, typed), FIRE; the answer with its TransKey, a fault in blinking yellow |
| CLIENTS | the clients registered for events (click one to drop it) |
| CALLS (2 wide) | the last calls: procedure, from, time or fault |

## Ins and outs

<!-- made:io -->
In: data only, no audio; out: data only, no audio.

Control by a protocol: each line of [Parameters](#parameters) has the same path in NMOS IS-12, NMOS IS-07 (a tally), Ember+ and SMPTE ST 2138. By RPC, `rpc/control` is `GetRpcControl`; by OSC, the address `/rpc/control`.
<!-- /made:io -->

## API

<!-- made:api -->
The Tap answers on `http://localhost:8467`. The answers below are from a Tap with no settings, cut where "…" stands. Send a body with `curl -s localhost:8467/<route> -d '<body>'`.

**`GET /api/rpc`**

```json
{
  "port": 9016,
  "serving": true,
  "local_only": true,
  "control": false,
  "protocol": "WBS RPC 1.0",
  "procedures": 21905,
  "parameters": 11073,
  "modules": 29,
  "requests": 0,
  "faults": 0,
  "clients": [],
  "calls": [],
  "events": []
}
```

**`POST /api/rpc`**. The answer is the new state, as `GET` gives it.

```jsonc
{"control":true}
{"call":{"method":"GetAlive","params":["C1"]}}
   → { "result": { "TransKey": "C1", "Alive": true } }
```

**`GET /api/rpc/methods`**

```json
{
  "methods": [
    {
      "name": "GetAlive",
      "signature": "struct string",
      "help": "Is the server there: {TransKey, Alive: true}."
    },
    "… 21868 more"
  ]
}
```
<!-- /made:api -->

## Parameters

<!-- made:params -->
| Path | Label | Kind | Range | Unit | Step |  |
|---|---|---|---|---|---|---|
| `rpc/control` | RPC · CONTROL | bool | true, false | – | – | get |

All of them, with their values now: `GET /api/params`.
<!-- /made:params -->

## Hooks and handles

<!-- made:hooks -->
### DSP and engine

Crate [`wbs-rpc`](https://github.com/WardBeckSystems/M9016-RPC.WBSps.ca/tree/main/rust/src)

<details>
<summary>37 public items</summary>

| Public item | What it does |
|---|---|
| `const MOST_CLIENTS: usize = 16` (`events`) | Most clients at one time. |
| `struct Client` (`events`) | A client registered for events: an XML-RPC server that is called back. |
| `fn url(&self) -> String` (`events`, `Client`) | The address that the events go to. |
| `fn count() -> usize` (`events`) | How many clients are registered. |
| `fn add(host: &str, port: u16, path: &str, trans_key: Value, filter: Option<Vec<String>>) -> Option<u64>` (`events`) | A client registered (the same host, port and path again: its TransKey and filter replaced). |
| `fn remove(host: &str, port: u16, path: &str) -> usize` (`events`) | Clients at host:port path stopped (path "" = any). |
| `fn drop_id(id: u64) -> bool` (`events`) | A client stopped by its identifier (the face's DROP). |
| `fn list() -> Vec<Value>` (`events`) | Every client as JSON (JavaScript Object Notation), for GET /api/rpc (the TransKey under "tk", as on the wire). |
| `type Outcome = Result<Value, (i64, String)>` (`methods`) | What a procedure gives: its answer, or a fault as (code, message). |
| `fn camel(path: &str) -> String` (`methods`) | A path as a procedure's name: its words and numbers, each word capitalised ("faders/3/level" → "Faders3Level"). |
| `fn names(parameter: &Param) -> (Option<String>, Option<String>)` (`methods`) | What the parameter's own procedures are: (Get…, Set…) or (None, Fire…) for an action. |
| `fn describe(parameter: &Param, value: &Value, revision: u64) -> Value` (`methods`) | A parameter described (GetObjectProperty, the face's browser). |
| `const GENERIC: &[(&str, &str, &str)]` (`methods`) | The generic procedures: name, signature (return then parameters, XML-RPC introspection), help. |
| `fn list() -> Vec<Value>` (`methods`) | Every procedure: the generic ones, then each parameter's. |
| `fn dispatch(caller: &Call, name: &str, parameters: &[Value]) -> Outcome` (`methods`) | One call, answered. |
| `fn plug()` | Plug RPC into the host. |
| `fn answer(from: &str, body: &str) -> (&'static str, String)` (`server`) | One body answered: (content type, body). |
| `fn serve(listener: TcpListener)` (`server`) | Serve forever on `listener`. |
| `type ParseResult<Parsed> = Result<Parsed, String>` (`xml`) | A parse error, said plainly. |
| `fn escape(text: &str) -> String` (`xml`) | A text made safe for XML (& &lt; > "). |
| `fn parse_call(text: &str) -> ParseResult<(String, Vec<Value>)>` (`xml`) | A &lt;methodCall>: its method name and parameters. |
| `fn parse_response(text: &str) -> ParseResult<Result<Value, (i64, String)>>` (`xml`) | A &lt;methodResponse>: its one value, or its fault as (code, string). |
| `fn value_xml(value: &Value) -> String` (`xml`) | A JSON value as an XML-RPC &lt;value>. |
| `fn response(value: &Value) -> String` (`xml`) | A &lt;methodResponse> with one value. |
| `fn fault(code: i64, message: &str) -> String` (`xml`) | A &lt;methodResponse> with a fault. |
| `fn call(method: &str, parameters: &[Value]) -> String` (`xml`) | A &lt;methodCall>: the procedure and its parameters (the TransKey first). |
| `const PROTOCOL: &str = "WBS RPC 1.0"` | This protocol's name and version (GetVersion). |
| `struct Call` | Who called (an IP (Internet Protocol) address, or "XTM" for the face's own calls). |
| `fn port() -> u16` | The port that the server listens on: WBS_RPC_PORT, else 9016. |
| `fn quiet() -> bool` | Serve this machine only: the install profile announces nothing, or a dry run (WBS_RPC_LIVE=1: every interface). |
| `fn control() -> bool` | CONTROL: Set and Fire work only while it is on. |
| `fn serving() -> Option<(u16, bool)>` | (port, this machine only) while served. |
| `fn port_taken() -> bool` | True while the port is taken by another program (the face says PORT TAKEN). |
| `fn start()` | Binds the port and serves on a thread of its own. |
| `fn devices() -> Vec<wbs_plugin::Device>` | Its device for GET /api/plugins: the server. |
| `fn status() -> Value` | GET /api/rpc |
| `fn post(body: &Map<String, Value>) -> Result<Value, String>` | POST /api/rpc |

</details>

### Face

| Export | File | What it is |
|---|---|---|
| `class RpcView` | [web/index.ts](web/index.ts) | – |
| `const rpc` | [web/rpc.ts](web/rpc.ts) | – |

`data-*` handles (the code looks for them): `data-rpc`, `data-rpc-answer`, `data-rpc-client`, `data-rpc-down`, `data-rpc-get`, `data-rpc-mod`, `data-rpc-obj`, `data-rpc-part`, `data-rpc-scroll`, `data-rpc-set`, `data-rpc-up`, `data-v`.

`data-*` marks (the face writes them; the XTM's shell or CSS reads them): `data-rack-units`, `data-title`.
<!-- /made:hooks -->

## Build with it

<!-- made:build -->
The crate `wbs-rpc` is a member of the workspace of the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap), where this repo is `modules/RPC.WBSps.ca`. It builds there, not alone. Another crate of the workspace uses it with:

```toml
[dependencies]
wbs-rpc = { path = "../../RPC.WBSps.ca/rust" }
```

The example [rust/examples/use_it.rs](rust/examples/use_it.rs):

```rust
//! One call through the RPC (Remote Procedure Call) server, with no Tap and no socket: XML-RPC (eXtensible Markup
//! Language RPC) text in, XML-RPC text out.

use serde_json::json;
use wbs_rpc::{server, xml};

fn main() {
    // The first parameter of every call is the client's TransKey. The answer gives it back.
    let call = xml::call("GetVersion", &[json!("C0000000001")]);
    let (_type, answer) = server::answer("127.0.0.1", &call);
    let version = xml::parse_response(&answer).unwrap().unwrap();
    assert_eq!(version["TransKey"], "C0000000001");
    println!("{version}");
}
```

Build and test:

```sh
git clone --recurse-submodules https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap && cd Ward-Beck-Audio-Tap
cargo test -p wbs-rpc
cargo run -p wbs-rpc --example use_it

# the face, in the XTM
git clone --recurse-submodules https://github.com/WardBeckSystems/XTM.WBSps.ca && cd XTM.WBSps.ca
npm install && npx vite
```
<!-- /made:build -->

## Reuse it

<!-- made:reuse -->
- **As a Tap plugin**: `wbs-rpc` plugs into the Audio Tap. Put it in the dependencies of `host/`; the host finds its `plug()`. Leave it out, and the Tap runs without it.
- **As a face**: the XTM mounts this repo as `RPC.WBSps.ca/`. The face imports the parts that it shares (the module shell, the dot screens) from the `src/` of the XTM, so it runs inside the XTM or a page with that folder. The XTM uses it so (`src/app.ts`):

  ```ts
  mountLazy(rpcStageElement, () => import('../RPC.WBSps.ca/web'), (loaded, element) => new loaded.RpcView(element).build());
  ```
- **Licence**: Apache 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)). Keep the notices. Ward-Beck Systems is a trademark; the licence does not cover the name.
<!-- /made:reuse -->

## Test

<!-- made:test -->
The tests and the procedure by hand: [TEST.md](TEST.md). From the XTM's folder:

```sh
node tools/module-test.mjs RPC.WBSps.ca
```
<!-- /made:test -->

## The server (rust/, crate `wbs-rpc`)

`http://<host>:9016/` (`WBS_RPC_PORT`), any path. POST an XML-RPC `methodCall` (`text/xml`), or a JSON-RPC 2.0
request or batch (`application/json`, `params` an array). Served on every interface while the install profile
announces, else on this machine only (`WBS_RPC_LIVE=1`: every interface anyway).

At most 32 connections at a time; the next is closed. A connection that is silent for 30 s is closed.

A web page may call only when it is a Ward-Beck page or a page of this machine, under a host name of this machine: the
rule of the Tap port (`utils/common/src/guard.rs` of the Tap; `WBS_ALLOW_ORIGINS` and `WBS_ALLOW_HOSTS` add more).
Another page gets 403 and no CORS headers. A program that sends no `Origin` (a script, a controller) is answered.

**CONTROL** is on by default; a choice saved in `rpc.json` beside the log wins (off stays off). While it is off, RPC is read only: Set and Fire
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

    GET  /api/rpc          {port, serving, port_taken, local_only, control, protocol, procedures, parameters,
                            modules, requests, faults, clients, calls, events}
    GET  /api/rpc/methods  {methods: [{name, signature, help, path?, module?, verb?}]}
    POST /api/rpc          {"control": bool} | {"drop": client id}
                           | {"call": {"method", "params": [TransKey, …]}} → {result} or {fault: {code, message}}

`control` is `true` on a new install. The captured `GET` example in [API](#api) is older and shows `false`.
When port 9016 is taken, `port_taken` is `true` and the Tap tries the port again each 30 s.
A `GET` on `:9016` answers a short text that describes the server.

## Files

| File | Job |
|---|---|
| `rust/src/lib.rs` | The state, CONTROL, `/api/rpc` and the start of the server |
| `rust/src/server.rs` | HTTP, XML-RPC and JSON-RPC: one body in, one answer out |
| `rust/src/methods.rs` | Every procedure: the generic ones and those of each parameter |
| `rust/src/events.rs` | The clients registered for events, and their calls back |
| `rust/src/xml.rs` | The XML-RPC codec |
| `rust/src/plugin.rs` | The Tap plugin: the routes, the device and the CONTROL parameter |
| `rust/src/tests.rs` | The tests |
| `rust/build.rs` | Writes the endpoint catalogue |
| `rust/examples/use_it.rs` | One call with no Tap and no socket |
| `rust/examples/demo.rs` | The server alone, with one demo module |
| `web/index.ts`, `web/rpc.ts`, `web/rpc.css` | The faces, their client of the Tap, their styles |
| `module.json` | The cards of the six modules, for the board and the README |

## Where it is mounted

* Tap: `modules/RPC.WBSps.ca` (`rust/` is a workspace member; the host plugs it in from its dependencies).
* XTM: `RPC.WBSps.ca/`. `RpcView` mounts in `src/app.ts` on `#rpcStage`; `web/rpc.css` is imported in
  `css/xtm.css`; the footer key is in the NMOS drop-up.

## Install and deploy

1. Install the [Ward-Beck Audio Tap](https://github.com/WardBeckSystems/Ward-Beck-Audio-Tap). On Linux, run `bash install.sh` from its download (see its README for the other systems).
2. The server is built into the Tap. It starts with the Tap on port 9016 (`WBS_RPC_PORT`).
3. The face is part of the XTM (Ward-Beck XTM console) build. There is no separate install for it.
4. To deploy a change, push this repository. Then move the submodule pointer in the XTM and the dependency in the Audio Tap, and build them again.
The Linux install profile `full` opens TCP (Transmission Control Protocol) port 9016 in the firewall.

## MIDI (Musical Instrument Digital Interface) 2.0 profile

See [midi/README.md](midi/README.md) and [midi/profile.json](midi/profile.json). It lists one parameter, `rpc/control`.
The profile is a draft under the development manufacturer identifier 7D. It is not registered with the MIDI Association.
The XTM tool `tools/midi2_profiles.py` writes these files. Do not edit them by hand.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```

## Licence

Apache 2.0 (LICENSE, NOTICE). © 2016 Tony Kuzub, contributor and maintainer.
