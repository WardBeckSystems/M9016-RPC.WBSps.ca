/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * M9016, the RPC bucket (CONTROL → RPC; user, 2026-12-12: "a control rack created called RPC: the remote procedure calls for
 * all of the IS-12 parameters … the classic gets and sets"). The Tap serves them (this repo's rust/: XML-RPC and
 * JSON-RPC 2.0 on :9016, every call's first param a TransKey, as Riedel's RRCS); this rack is the server's face and a
 * client of its own.
 *
 *   RPC SERVER  the port, CONTROL (Set and Fire only while on), counts
 *   MODULES     every module with parameters (its IS-12 device); the one picked green
 *   OBJECTS     the picked module's parameters, their values live; the one picked green
 *   GET · SET   the picked parameter's procedures (GetX, SetX or FireX), GET, SET (ON / OFF, its options, a number
 *               or text typed, − / + a step), FIRE; the answer with its TransKey, a fault in yellow
 *   CLIENTS     clients registered for events (RegisterForAllEvents), called back; click one to drop it
 *   CALLS       the last calls: procedure, from, fault or time
 */

import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { dotName, setDotAlarm, clearDotAlarm } from '../../src/views/xtm/lib/dot-name';
import { openDotMenu, dotMenuOpenFrom, closeDotMenu } from '../../src/views/xtm/lib/dot-select';
import { openDotKeyboard } from '../../src/views/xtm/lib/dot-keyboard';
import { rpc, type RpcParam } from './rpc';

const esc = (v: unknown): string =>
  String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));
/** The model number on every module of this bucket: the port that the server listens on. */
const MODEL = 'M9016';
const MOD_ROWS = 16;
const OBJ_ROWS = 18;
const CALL_ROWS = 22;
const CLIENT_ROWS = 8;

/** a value as a screen shows it, at most `n` characters */
function shown(v: unknown, p?: RpcParam, n = 8): string {
  if (p?.kind === 'action') return 'FIRE';
  if (v === null || v === undefined) return '--';
  if (typeof v === 'boolean') return v ? 'ON' : 'OFF';
  if (typeof v === 'number') {
    const d = Math.abs(v) >= 1000 || Number.isInteger(v) ? 0 : Math.abs(v) >= 100 ? 1 : 2;
    return v.toFixed(d).slice(0, n);
  }
  return String(v).toUpperCase().slice(0, n);
}
/** a name as it is shown: the API says rack, the console says BUCKET */
const said = (s: string): string => s.toUpperCase().replace(/\bRACK(S?)\b/g, 'BUCKET$1');
/** a parameter's name without its module's ("FADERS 3 · LEVEL" → "3 · LEVEL") */
const short = (p: RpcParam): string => {
  const parts = p.label.split(' · ');
  return said(parts.length > 1 ? parts.slice(1).join(' ') : p.label);
};
const ago = (t: number): string => {
  const s = Math.max(0, Date.now() / 1000 - t);
  return s < 60 ? `${Math.round(s)}S` : s < 3600 ? `${Math.round(s / 60)}M` : `${Math.round(s / 3600)}H`;
};

export class RpcView {
  private path = '';
  private modTop = 0;
  private objTop = 0;
  private parts = new Map<string, string>();

  constructor(private el: HTMLElement) {}

  build(): this {
    this.el.innerHTML = `<div class="wbs-bay ir-bay rpc-bay">
      ${this.shell('server', 1, 'RPC SERVER')}
      ${this.shell('modules', 1, 'MODULES')}
      ${this.shell('objects', 2, 'OBJECTS')}
      ${this.shell('proc', 2, 'GET · SET')}
      ${this.shell('clients', 1, 'CLIENTS')}
      ${this.shell('calls', 2, 'CALLS')}
    </div>`;
    rpc.onChange(() => this.paint());
    this.el.querySelectorAll('.rpc-mod').forEach((m) => rpc.watch(m));
    this.el.addEventListener('click', (e) => this.click(e));
    this.el.addEventListener('wheel', (e) => this.wheel(e), { passive: false });
    this.el.addEventListener('keydown', (e) => { if ((e.key === 'Enter' || e.key === ' ') && (e.target as HTMLElement).matches('[role="button"]')) { e.preventDefault(); this.click(e); } });
    registerApiHover((el) => this.apiOf(el));
    this.paint();
    return this;
  }

  private shell(id: string, w: number, does: string): string {
    return `<section class="wbs-mod ir-mod rpc-mod rpc-${id}" data-rack-units="${w}" style="--rack-units:${w}" aria-label="${MODEL} ${does}">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${MODEL}</span></div>
      <div class="rpc-body" data-rpc-part="${id}"></div>
      <div class="wbs-mod-does">${does}</div>
    </section>`;
  }

  /** a module's insides, swapped only when they changed (a menu or keyboard open: left alone) */
  private put(id: string, html: string): void {
    if (this.parts.get(id) === html) return;
    const el = this.el.querySelector<HTMLElement>(`[data-rpc-part="${id}"]`);
    if (!el) return;
    this.parts.set(id, html);
    el.innerHTML = html;
  }

  private get param(): RpcParam | undefined { return rpc.params.find((p) => p.path === this.path); }

  private paint(): void {
    if (document.querySelector('.dm-menu, .dm-kbd')) return;
    const idle = rpc.online ? '' : ' ir-idle';
    const s = rpc.s;
    if (!this.param && rpc.params.length && !rpc.params.some((p) => p.path === this.path)) this.path = rpc.params[0].path;

    // SERVER
    const where = !s ? 'NO TAP' : !s.serving ? 'PORT BUSY' : s.local_only ? 'THIS PC' : 'ALL NETS';
    this.put('server', `
      <div class="wbs-mod-grp${idle}" data-title="PORT">${dotName(s ? `:${s.port}` : ':----', 10, '', s?.serving ? 'green' : 'red')}${dotName(where, 10, '', 'red')}</div>
      <div class="wbs-mod-grp${idle}"><div class="wbs-keys" style="--wbs-keys:1">
        <button type="button" class="wbs-key${s?.control ? ' active' : ''}" data-rpc="control" aria-pressed="${!!s?.control}" title="${s?.control ? 'CONTROL on: clients may Set and Fire. Press for read only' : 'CONTROL off: read only. Press to let clients Set and Fire'}">CONTROL</button>
      </div></div>
      <div class="wbs-mod-grp${idle}" data-title="COUNT"><div class="rpc-lines">
        ${[['PROCS', s?.procedures], ['PARAMS', s?.parameters], ['MODULES', s?.modules], ['CALLS', s?.requests], ['FAULTS', s?.faults], ['CLIENTS', s?.clients.length]]
          .map(([k, v]) => dotName(`${String(k).padEnd(7)}${String(v ?? '--').padStart(3)}`, 10, '', k === 'FAULTS' && Number(v) > 0 ? 'yellow' : 'red')).join('')}
      </div></div>
      <div class="wbs-mod-grp${idle}" data-title="PROTOCOL">${dotName('XML-RPC', 10, '', 'red')}${dotName('JSON-RPC 2', 10, '', 'red')}</div>`);

    // MODULES
    this.modTop = Math.max(0, Math.min(this.modTop, rpc.modules.length - MOD_ROWS));
    const mods = Array.from({ length: MOD_ROWS }, (_, i) => {
      const m = rpc.modules[this.modTop + i];
      if (!m) return `<div class="rpc-row rpc-empty">${dotName(' ', 10)}</div>`;
      const on = m === rpc.module;
      return `<div class="rpc-row" role="button" tabindex="0" data-rpc-mod="${esc(m)}" title="${esc(said(m))}">${dotName(said(m), 10, '', on ? 'green' : 'red')}</div>`;
    }).join('');
    this.put('modules', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="IS-12 DEVICES"><div class="rpc-list" data-rpc-scroll="mod">${mods}</div></div>
      ${this.upDown('mod', this.modTop, rpc.modules.length, MOD_ROWS, idle)}`);

    // OBJECTS
    this.objTop = Math.max(0, Math.min(this.objTop, rpc.params.length - OBJ_ROWS));
    const objs = Array.from({ length: OBJ_ROWS }, (_, i) => {
      const p = rpc.params[this.objTop + i];
      if (!p) return `<div class="rpc-row rpc-empty">${dotName(' ', 20)}</div>`;
      const on = p.path === this.path;
      const lit = on || p.value === true;
      return `<div class="rpc-row" role="button" tabindex="0" data-rpc-obj="${esc(p.path)}" title="${esc(`${p.label}: ${p.path}`)}">${dotName(`${short(p).slice(0, 13).padEnd(13)}${shown(p.value, p, 6).padStart(7)}`, 20, '', lit ? 'green' : 'red')}</div>`;
    }).join('');
    this.put('objects', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="${esc(said(rpc.module || 'PARAMETERS'))}"><div class="rpc-list" data-rpc-scroll="obj">${objs}</div></div>
      ${this.upDown('obj', this.objTop, rpc.params.length, OBJ_ROWS, idle)}`);

    // GET · SET
    this.put('proc', this.procHtml(idle));
    const ans = this.el.querySelector('[data-rpc-answer]');
    const a = rpc.answer;
    if (ans) { if (a?.fault) setDotAlarm(ans, a.fault.message, 20); else clearDotAlarm(ans); }

    // CLIENTS
    const cl = s?.clients ?? [];
    const rows = cl.length
      ? cl.slice(0, CLIENT_ROWS).map((c) => `<div class="rpc-row" role="button" tabindex="0" data-rpc-client="${c.id}" title="${esc(`${c.url}: ${c.sent} sent${c.filter ? `, only ${c.filter.join(' ')}` : ''}${c.error ? `, ${c.error}` : ''}. Click to drop it`)}">
          ${dotName(`${c.host}`.slice(0, 10), 10, '', c.fails ? 'yellow' : 'green')}${dotName(`:${c.port} ${c.sent}`.slice(0, 10), 10, '', 'red')}</div>`).join('')
      : dotName('NO CLIENTS', 10, '', 'red');
    this.put('clients', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="EVENTS TO"><div class="rpc-list">${rows}</div></div>`);

    // CALLS
    const calls = (s?.calls ?? []).slice(0, CALL_ROWS).map((c) => {
      const who = c.from === 'XTM' ? 'XTM' : c.from.split('.').pop() ?? '';
      const tail = c.ok ? `${c.ms < 10 ? c.ms.toFixed(1) : Math.round(c.ms)}MS` : `F${c.fault?.code ?? ''}`;
      return `<div class="rpc-row" title="${esc(`${c.method} from ${c.from} (${c.via}) ${ago(c.t)} ago, TransKey ${c.tk ?? ''}${c.fault ? `: ${c.fault.message}` : ''}`)}">${dotName(`${c.method.slice(0, 12).padEnd(12)}${who.slice(0, 3).padStart(4)}${tail.padStart(5)}`.slice(0, 21), 21, '', c.ok ? 'green' : 'yellow')}</div>`;
    }).join('') || dotName('NO CALLS YET', 21, '', 'red');
    this.put('calls', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="LAST CALLS"><div class="rpc-list">${calls}</div></div>`);
  }

  private upDown(which: string, top: number, n: number, rows: number, idle: string): string {
    return `<div class="wbs-mod-grp${idle}"><div class="wbs-keys" style="--wbs-keys:2">
      <button type="button" class="wbs-key" data-rpc-up="${which}"${top <= 0 ? ' disabled' : ''} title="Up a screen">UP</button>
      <button type="button" class="wbs-key" data-rpc-down="${which}"${top + rows >= n ? ' disabled' : ''} title="Down a screen">DOWN</button>
    </div></div>`;
  }

  private procHtml(idle: string): string {
    const p = this.param;
    if (!p) return `<div class="wbs-mod-grp${idle}" data-title="OBJECT">${dotName('PICK ONE', 20)}</div>`;
    const pr = rpc.procs(p.path);
    const ctl = !!rpc.s?.control;
    const range = p.kind === 'number' ? `${p.min} … ${p.max}${p.unit ? ` ${p.unit}` : ''}` : p.kind === 'enum' ? (p.options ?? []).join(' ') : p.kind.toUpperCase();
    let set = '';
    const off = ctl ? '' : ' disabled';
    const why = ctl ? '' : ' (CONTROL is off: read only)';
    if (pr.fire) {
      set = `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="fire"${off} title="${esc(`${pr.fire}${why}`)}">FIRE</button></div>`;
    } else if (pr.set && p.kind === 'bool') {
      set = `<div class="wbs-keys" style="--wbs-keys:2">
        <button type="button" class="wbs-key${p.value === true ? ' active' : ''}" data-rpc-set="on"${off} title="${esc(`${pr.set} true${why}`)}">ON</button>
        <button type="button" class="wbs-key${p.value === false ? ' active' : ''}" data-rpc-set="off"${off} title="${esc(`${pr.set} false${why}`)}">OFF</button></div>`;
    } else if (pr.set && p.kind === 'enum') {
      const o = p.options ?? [];
      set = o.length <= 4
        ? `<div class="wbs-keys" style="--wbs-keys:${Math.max(1, o.length)}">${o.map((x) => `<button type="button" class="wbs-key${p.value === x ? ' active' : ''}" data-rpc-set="opt" data-v="${esc(x)}"${off} title="${esc(`${pr.set} ${x}${why}`)}">${esc(x.toUpperCase().slice(0, 6))}</button>`).join('')}</div>`
        : `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="menu"${off} title="${esc(`${pr.set}: one of ${o.join(', ')}${why}`)}">PICK</button></div>`;
    } else if (pr.set && p.kind === 'number') {
      set = `<div class="wbs-keys" style="--wbs-keys:3">
        <button type="button" class="wbs-key" data-rpc-set="dn"${off} title="${esc(`${pr.set} a step (${p.step}) down${why}`)}">−</button>
        <button type="button" class="wbs-key" data-rpc-set="type"${off} title="${esc(`${pr.set}: type a value, ${range}${why}`)}">SET</button>
        <button type="button" class="wbs-key" data-rpc-set="up"${off} title="${esc(`${pr.set} a step (${p.step}) up${why}`)}">+</button></div>`;
    } else if (pr.set) {
      set = `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="type"${off} title="${esc(`${pr.set}: type it${why}`)}">SET</button></div>`;
    }
    const a = rpc.answer;
    const res = a && !a.fault ? a.result ?? {} : null;
    const val = res ? ('Value' in res ? shown(res.Value, undefined, 10) : 'Fired' in res ? 'FIRED' : 'OK') : '';
    return `
      <div class="wbs-mod-grp${idle}" data-title="OBJECT">${dotName(short(p), 20, '', 'green')}${dotName(p.path.toUpperCase(), 20)}${dotName(range.toUpperCase(), 20)}</div>
      <div class="wbs-mod-grp${idle}" data-title="VALUE">${dotName(shown(p.value, p, 10), 10, 'rpc-big', p.value === true ? 'green' : 'red')}</div>
      <div class="wbs-mod-grp${idle}" data-title="GET">${dotName(pr.get ?? 'NO GET', 20, '', pr.get ? 'green' : 'red')}
        <div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-get${pr.get ? '' : ' disabled'} title="${esc(pr.get ? `${pr.get}(TransKey)` : 'not read')}">GET</button></div></div>
      <div class="wbs-mod-grp${idle}" data-title="${pr.fire ? 'FIRE' : 'SET'}">${dotName(pr.fire ?? pr.set ?? 'READ ONLY', 20, '', 'yellow')}${set}</div>
      <div class="wbs-mod-grp${idle}" data-title="ANSWER">${dotName(a ? a.tk : 'TRANSKEY', 20, '', 'red')}${dotName(a ? a.method : '', 20, '', 'red')}<div data-rpc-answer>${dotName(val, 20, '', 'green')}</div></div>`;
  }

  private wheel(e: WheelEvent): void {
    const l = (e.target as HTMLElement).closest<HTMLElement>('[data-rpc-scroll]');
    if (!l) return;
    e.preventDefault();
    const d = Math.sign(e.deltaY) * 3;
    if (l.dataset.rpcScroll === 'mod') this.modTop += d; else this.objTop += d;
    this.paint();
  }

  private click(e: Event): void {
    const t = e.target as HTMLElement;
    if (!rpc.online) return;
    if (t.closest('[data-rpc="control"]')) { void rpc.control(!rpc.s?.control); return; }
    const up = t.closest<HTMLElement>('[data-rpc-up]'), dn = t.closest<HTMLElement>('[data-rpc-down]');
    if (up || dn) {
      const which = (up ?? dn)!.dataset[up ? 'rpcUp' : 'rpcDown'];
      const d = up ? -1 : 1;
      if (which === 'mod') this.modTop += d * MOD_ROWS; else this.objTop += d * OBJ_ROWS;
      this.paint();
      return;
    }
    const m = t.closest<HTMLElement>('[data-rpc-mod]');
    if (m) { this.objTop = 0; this.path = ''; rpc.pick(m.dataset.rpcMod!); return; }
    const o = t.closest<HTMLElement>('[data-rpc-obj]');
    if (o) { this.path = o.dataset.rpcObj!; rpc.answer = null; this.paint(); return; }
    const c = t.closest<HTMLElement>('[data-rpc-client]');
    if (c) {
      if (dotMenuOpenFrom(c)) { closeDotMenu(); return; }
      const id = +c.dataset.rpcClient!;
      openDotMenu(c, [{ value: '', label: 'KEEP IT' }, { value: 'drop', label: 'DROP CLIENT' }], '', (v) => { if (v === 'drop') void rpc.drop(id); }, undefined, 'the client');
      return;
    }
    const p = this.param;
    if (!p) return;
    const pr = rpc.procs(p.path);
    if (t.closest('[data-rpc-get]') && pr.get) { void rpc.call(pr.get); return; }
    const b = t.closest<HTMLElement>('[data-rpc-set]');
    if (!b) return;
    const how = b.dataset.rpcSet;
    if (how === 'fire' && pr.fire) { void rpc.call(pr.fire); return; }
    if (!pr.set) return;
    if (how === 'on' || how === 'off') { void rpc.call(pr.set, how === 'on'); return; }
    if (how === 'opt') { void rpc.call(pr.set, b.dataset.v); return; }
    if (how === 'menu') {
      if (dotMenuOpenFrom(b)) { closeDotMenu(); return; }
      openDotMenu(b, (p.options ?? []).map((x) => ({ value: x, label: x.toUpperCase() })), String(p.value ?? ''), (v) => void rpc.call(pr.set!, v), undefined, 'the value it sets');
      return;
    }
    if (how === 'up' || how === 'dn') {
      const now = typeof p.value === 'number' ? p.value : p.min ?? 0;
      const step = p.step && p.step > 0 ? p.step : ((p.max ?? 1) - (p.min ?? 0)) / 100;
      void rpc.call(pr.set, Math.min(p.max ?? Infinity, Math.max(p.min ?? -Infinity, now + (how === 'up' ? step : -step))));
      return;
    }
    if (how === 'type') {
      openDotKeyboard({ title: short(p).slice(0, 16), value: p.value === null || p.value === undefined ? '' : String(p.value), max: 16, done: (v) => {
        if (p.kind === 'number') { const n = parseFloat(v); if (Number.isFinite(n)) void rpc.call(pr.set!, n); return; }
        void rpc.call(pr.set!, v);
      } });
    }
  }

  private apiOf(el: Element): ApiTarget | null {
    if (!this.el.contains(el)) return null;
    const h = el as HTMLElement;
    const module = 'RPC', does = 'XML-RPC / JSON-RPC gets and sets of every IS-12 parameter, on :9016';
    if (h.closest('[data-rpc="control"]')) return { module, does, control: 'CONTROL', value: rpc.s?.control ? 'ON' : 'OFF', range: 'true / false', method: 'POST', path: '/api/rpc', body: { control: !rpc.s?.control }, read: '/api/rpc → .control' };
    const p = this.param;
    if (p && h.closest('[data-rpc-get], [data-rpc-set]')) {
      const pr = rpc.procs(p.path);
      const name = h.closest('[data-rpc-get]') ? pr.get : pr.fire ?? pr.set;
      return { module, does, control: name ?? p.path, value: shown(p.value, p, 12), range: p.kind, method: 'POST', path: '/api/rpc', body: { call: { method: name, params: ['X0000000001'] } }, read: `/api/params?module=${p.module} → ${p.path}` };
    }
    return null;
  }
}
