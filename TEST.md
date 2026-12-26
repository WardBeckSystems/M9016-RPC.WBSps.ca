# Test: M9016 RPC

## Automated

From a clone of this repository alone: `node test/run.mjs` (it fetches the shell that
[module-interface.json](module-interface.json) names and writes `test/results/`; the guide is "Test a module" in the XTM's
[docs/SDK.md](https://github.com/WardBeckSystems/XTM.WBSps.ca/blob/main/docs/SDK.md#test-a-module)).

From the XTM ([XTM.WBSps.ca](https://github.com/WardBeckSystems/XTM.WBSps.ca)):

```sh
node tools/module-test.mjs RPC.WBSps.ca
```

It runs [test/module-test.json](test/module-test.json): `cargo test -p wbs-rpc` (the XML-RPC codec, every procedure
against a test module, CONTROL, the faults, JSON-RPC batches, a client registered and called back, HTTP kept alive), the
XTM headless on NMOS → RPC, and `GET /api/rpc` when the Tap answers.

## By hand

1. NMOS → RPC, each module M9016: RPC SERVER, MODULES, OBJECTS, GET · SET, CLIENTS, CALLS. RPC SERVER shows `:9016` in green.
2. Click a module, then a parameter: GET · SET shows its procedures (`GetFaders3Level`, `SetFaders3Level`). GET: the
   answer shows the TransKey and the value; CALLS shows the call from XTM.
3. CONTROL off: SET is greyed out. Over the wire, a Set answers fault 4. Turn CONTROL on, SET a value, and the
   parameter's own control in the XTM follows.
4. From another machine (with an install profile that announces):
   `python3 -c 'import xmlrpc.client as x; print(x.ServerProxy("http://<tap>:9016/").system.listMethods()[:20])'`
5. Events: run a small XML-RPC server (`python3 -m xmlrpc.server` style) on port 3000, call
   `RegisterForAllEvents("C1", 3000, "/")`, then move a fader. The server gets `ParameterChange`, CLIENTS lists it,
   and clicking it lets you drop it.

## Test this repository alone

A clone of this repository is enough: the shared crates come from git.

```sh
cargo test --locked --manifest-path rust/Cargo.toml
```
