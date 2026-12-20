/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * M9016, the RPC (Remote Procedure Call) bucket (CONTROL → RPC; user, 2026-12-12: "a control rack created called RPC:
 * the remote procedure calls for all of the IS-12 parameters … the classic gets and sets"). The Tap serves them (this
 * repository's rust/: XML-RPC (eXtensible Markup Language RPC) and JSON-RPC (JavaScript Object Notation RPC) 2.0 on
 * :9016, every call's first parameter a TransKey, as Riedel's RRCS (Riedel Router Control Service)); this rack is the
 * server's face and a client of its own.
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
import { rpc, type RpcParameter } from './rpc';

/** Escapes text for HTML (HyperText Markup Language). */
const escapeHtml = (value: unknown): string =>
  String(value ?? '').replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]!));
/** The model number on every module of this bucket: the port that the server listens on. */
const MODEL = 'M9016';
const MODULE_ROWS = 16;
const OBJECT_ROWS = 16;
const CALL_ROWS = 17;
const CLIENT_ROWS = 8;

/** a value as a screen shows it, at most `characters` characters */
function shown(value: unknown, parameter?: RpcParameter, characters = 8): string {
  if (parameter?.kind === 'action') return 'FIRE';
  if (value === null || value === undefined) return '--';
  if (typeof value === 'boolean') return value ? 'ON' : 'OFF';
  if (typeof value === 'number') {
    const decimals = Math.abs(value) >= 1000 || Number.isInteger(value) ? 0 : Math.abs(value) >= 100 ? 1 : 2;
    return value.toFixed(decimals).slice(0, characters);
  }
  return String(value).toUpperCase().slice(0, characters);
}
/** a name as it is shown: the API (Application Programming Interface) says rack, the console says BUCKET */
const said = (name: string): string => name.toUpperCase().replace(/\bRACK(S?)\b/g, 'BUCKET$1');
/** a parameter's name without its module's ("FADERS 3 · LEVEL" → "3 · LEVEL") */
const short = (parameter: RpcParameter): string => {
  const parts = parameter.label.split(' · ');
  return said(parts.length > 1 ? parts.slice(1).join(' ') : parameter.label);
};
/** how long ago a time in seconds was, as a screen shows it */
const ago = (time: number): string => {
  const seconds = Math.max(0, Date.now() / 1000 - time);
  return seconds < 60 ? `${Math.round(seconds)}S` : seconds < 3600 ? `${Math.round(seconds / 60)}M` : `${Math.round(seconds / 3600)}H`;
};

export class RpcView {
  private path = '';
  private moduleTop = 0;
  private objectTop = 0;
  private parts = new Map<string, string>();

  constructor(private element: HTMLElement) {}

  build(): this {
    this.element.innerHTML = `<div class="wbs-bay ir-bay rpc-bay">
      ${this.shell('server', 1, 'RPC SERVER')}
      ${this.shell('modules', 1, 'MODULES')}
      ${this.shell('objects', 2, 'OBJECTS')}
      ${this.shell('proc', 2, 'GET · SET')}
      ${this.shell('clients', 1, 'CLIENTS')}
      ${this.shell('calls', 2, 'CALLS')}
    </div>`;
    rpc.onChange(() => this.paint());
    this.element.querySelectorAll('.rpc-mod').forEach((module) => rpc.watch(module));
    this.element.addEventListener('click', (event) => this.click(event));
    this.element.addEventListener('wheel', (event) => this.wheel(event), { passive: false });
    this.element.addEventListener('keydown', (event) => { if ((event.key === 'Enter' || event.key === ' ') && (event.target as HTMLElement).matches('[role="button"]')) { event.preventDefault(); this.click(event); } });
    registerApiHover((element) => this.apiOf(element));
    this.paint();
    return this;
  }

  private shell(id: string, units: number, does: string): string {
    return `<section class="wbs-mod ir-mod rpc-mod rpc-${id}" data-rack-units="${units}" style="--rack-units:${units}" aria-label="${MODEL} ${does}">
      <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>${MODEL}</span></div>
      <div class="rpc-body" data-rpc-part="${id}"></div>
      <div class="wbs-mod-does">${does}</div>
    </section>`;
  }

  /** a module's insides, swapped only when they changed (a menu or keyboard open: left alone) */
  private put(id: string, html: string): void {
    if (this.parts.get(id) === html) return;
    const part = this.element.querySelector<HTMLElement>(`[data-rpc-part="${id}"]`);
    if (!part) return;
    this.parts.set(id, html);
    part.innerHTML = html;
  }

  private get parameter(): RpcParameter | undefined { return rpc.parameters.find((parameter) => parameter.path === this.path); }

  private paint(): void {
    if (document.querySelector('.dm-menu, .dm-kbd')) return;
    const idle = rpc.online ? '' : ' ir-idle';
    const status = rpc.status;
    if (!this.parameter && rpc.parameters.length && !rpc.parameters.some((parameter) => parameter.path === this.path)) this.path = rpc.parameters[0].path;

    // SERVER
    const where = !status ? 'NO TAP' : !status.serving ? 'PORT BUSY' : status.local_only ? 'THIS PC' : 'ALL NETS';
    this.put('server', `
      <div class="wbs-mod-grp${idle}" data-title="PORT">${dotName(status ? `:${status.port}` : ':----', 10, '', status?.serving ? 'green' : 'red')}${dotName(where, 10, '', 'red')}</div>
      <div class="wbs-mod-grp${idle}"><div class="wbs-keys" style="--wbs-keys:1">
        <button type="button" class="wbs-key${status?.control ? ' active' : ''}" data-rpc="control" aria-pressed="${!!status?.control}" title="${status?.control ? 'CONTROL on: clients may Set and Fire. Press for read only' : 'CONTROL off: read only. Press to let clients Set and Fire'}">CONTROL</button>
      </div></div>
      <div class="wbs-mod-grp${idle}" data-title="COUNT"><div class="rpc-lines">
        ${[['PROCS', status?.procedures], ['PARAMS', status?.parameters], ['MODULES', status?.modules], ['CALLS', status?.requests], ['FAULTS', status?.faults], ['CLIENTS', status?.clients.length]]
          .map(([label, count]) => dotName(`${String(label).padEnd(7)}${String(count ?? '--').padStart(3)}`, 10, '', label === 'FAULTS' && Number(count) > 0 ? 'yellow' : 'red')).join('')}
      </div></div>
      <div class="wbs-mod-grp${idle}" data-title="PROTOCOL">${dotName('XML-RPC', 10, '', 'red')}${dotName('JSON-RPC 2', 10, '', 'red')}</div>`);

    // MODULES
    this.moduleTop = Math.max(0, Math.min(this.moduleTop, rpc.modules.length - MODULE_ROWS));
    const moduleRows = Array.from({ length: MODULE_ROWS }, (_, row) => {
      const module = rpc.modules[this.moduleTop + row];
      if (!module) return `<div class="rpc-row rpc-empty">${dotName(' ', 10)}</div>`;
      const on = module === rpc.module;
      return `<div class="rpc-row" role="button" tabindex="0" data-rpc-mod="${escapeHtml(module)}" title="${escapeHtml(said(module))}">${dotName(said(module), 10, '', on ? 'green' : 'red')}</div>`;
    }).join('');
    this.put('modules', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="IS-12 DEVICES"><div class="rpc-list" data-rpc-scroll="mod">${moduleRows}</div></div>
      ${this.upDown('mod', this.moduleTop, rpc.modules.length, MODULE_ROWS, idle)}`);

    // OBJECTS
    this.objectTop = Math.max(0, Math.min(this.objectTop, rpc.parameters.length - OBJECT_ROWS));
    const objectRows = Array.from({ length: OBJECT_ROWS }, (_, row) => {
      const parameter = rpc.parameters[this.objectTop + row];
      if (!parameter) return `<div class="rpc-row rpc-empty">${dotName(' ', 20)}</div>`;
      const on = parameter.path === this.path;
      const lit = on || parameter.value === true;
      return `<div class="rpc-row" role="button" tabindex="0" data-rpc-obj="${escapeHtml(parameter.path)}" title="${escapeHtml(`${parameter.label}: ${parameter.path}`)}">${dotName(`${short(parameter).slice(0, 13).padEnd(13)}${shown(parameter.value, parameter, 6).padStart(7)}`, 20, '', lit ? 'green' : 'red')}</div>`;
    }).join('');
    this.put('objects', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="${escapeHtml(said(rpc.module || 'PARAMETERS'))}"><div class="rpc-list" data-rpc-scroll="obj">${objectRows}</div></div>
      ${this.upDown('obj', this.objectTop, rpc.parameters.length, OBJECT_ROWS, idle)}`);

    // GET · SET
    this.put('proc', this.procedureHtml(idle));
    const answerScreen = this.element.querySelector('[data-rpc-answer]');
    const answer = rpc.answer;
    if (answerScreen) { if (answer?.fault) setDotAlarm(answerScreen, answer.fault.message, 20); else clearDotAlarm(answerScreen); }

    // CLIENTS
    const clients = status?.clients ?? [];
    const rows = clients.length
      ? clients.slice(0, CLIENT_ROWS).map((client) => `<div class="rpc-row" role="button" tabindex="0" data-rpc-client="${client.id}" title="${escapeHtml(`${client.url}: ${client.sent} sent${client.filter ? `, only ${client.filter.join(' ')}` : ''}${client.error ? `, ${client.error}` : ''}. Click to drop it`)}">
          ${dotName(`${client.host}`.slice(0, 10), 10, '', client.fails ? 'yellow' : 'green')}${dotName(`:${client.port} ${client.sent}`.slice(0, 10), 10, '', 'red')}</div>`).join('')
      : dotName('NO CLIENTS', 10, '', 'red');
    this.put('clients', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="EVENTS TO"><div class="rpc-list">${rows}</div></div>`);

    // CALLS
    const calls = (status?.calls ?? []).slice(0, CALL_ROWS).map((call) => {
      const who = call.from === 'XTM' ? 'XTM' : call.from.split('.').pop() ?? '';
      const tail = call.ok ? `${call.ms < 10 ? call.ms.toFixed(1) : Math.round(call.ms)}MS` : `F${call.fault?.code ?? ''}`;
      return `<div class="rpc-row" title="${escapeHtml(`${call.method} from ${call.from} (${call.via}) ${ago(call.t)} ago, TransKey ${call.tk ?? ''}${call.fault ? `: ${call.fault.message}` : ''}`)}">${dotName(`${call.method.slice(0, 12).padEnd(12)}${who.slice(0, 3).padStart(4)}${tail.padStart(5)}`.slice(0, 21), 21, '', call.ok ? 'green' : 'yellow')}</div>`;
    }).join('') || dotName('NO CALLS YET', 21, '', 'red');
    this.put('calls', `<div class="wbs-mod-grp rpc-list-grp${idle}" data-title="LAST CALLS"><div class="rpc-list">${calls}</div></div>`);
  }

  private upDown(which: string, top: number, total: number, rows: number, idle: string): string {
    return `<div class="wbs-mod-grp${idle}"><div class="wbs-keys" style="--wbs-keys:2">
      <button type="button" class="wbs-key" data-rpc-up="${which}"${top <= 0 ? ' disabled' : ''} title="Up a screen">UP</button>
      <button type="button" class="wbs-key" data-rpc-down="${which}"${top + rows >= total ? ' disabled' : ''} title="Down a screen">DOWN</button>
    </div></div>`;
  }

  private procedureHtml(idle: string): string {
    const parameter = this.parameter;
    if (!parameter) return `<div class="wbs-mod-grp${idle}" data-title="OBJECT">${dotName('PICK ONE', 20)}</div>`;
    const procedures = rpc.procedures(parameter.path);
    const control = !!rpc.status?.control;
    const range = parameter.kind === 'number' ? `${parameter.min} … ${parameter.max}${parameter.unit ? ` ${parameter.unit}` : ''}` : parameter.kind === 'enum' ? (parameter.options ?? []).join(' ') : parameter.kind.toUpperCase();
    let set = '';
    const off = control ? '' : ' disabled';
    const why = control ? '' : ' (CONTROL is off: read only)';
    if (procedures.fire) {
      set = `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="fire"${off} title="${escapeHtml(`${procedures.fire}${why}`)}">FIRE</button></div>`;
    } else if (procedures.set && parameter.kind === 'bool') {
      set = `<div class="wbs-keys" style="--wbs-keys:2">
        <button type="button" class="wbs-key${parameter.value === true ? ' active' : ''}" data-rpc-set="on"${off} title="${escapeHtml(`${procedures.set} true${why}`)}">ON</button>
        <button type="button" class="wbs-key${parameter.value === false ? ' active' : ''}" data-rpc-set="off"${off} title="${escapeHtml(`${procedures.set} false${why}`)}">OFF</button></div>`;
    } else if (procedures.set && parameter.kind === 'enum') {
      const options = parameter.options ?? [];
      set = options.length <= 4
        ? `<div class="wbs-keys" style="--wbs-keys:${Math.max(1, options.length)}">${options.map((option) => `<button type="button" class="wbs-key${parameter.value === option ? ' active' : ''}" data-rpc-set="opt" data-v="${escapeHtml(option)}"${off} title="${escapeHtml(`${procedures.set} ${option}${why}`)}">${escapeHtml(option.toUpperCase().slice(0, 6))}</button>`).join('')}</div>`
        : `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="menu"${off} title="${escapeHtml(`${procedures.set}: one of ${options.join(', ')}${why}`)}">PICK</button></div>`;
    } else if (procedures.set && parameter.kind === 'number') {
      set = `<div class="wbs-keys" style="--wbs-keys:3">
        <button type="button" class="wbs-key" data-rpc-set="dn"${off} title="${escapeHtml(`${procedures.set} a step (${parameter.step}) down${why}`)}">−</button>
        <button type="button" class="wbs-key" data-rpc-set="type"${off} title="${escapeHtml(`${procedures.set}: type a value, ${range}${why}`)}">SET</button>
        <button type="button" class="wbs-key" data-rpc-set="up"${off} title="${escapeHtml(`${procedures.set} a step (${parameter.step}) up${why}`)}">+</button></div>`;
    } else if (procedures.set) {
      set = `<div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-set="type"${off} title="${escapeHtml(`${procedures.set}: type it${why}`)}">SET</button></div>`;
    }
    const answer = rpc.answer;
    const result = answer && !answer.fault ? answer.result ?? {} : null;
    const shownResult = result ? ('Value' in result ? shown(result.Value, undefined, 10) : 'Fired' in result ? 'FIRED' : 'OK') : '';
    return `
      <div class="wbs-mod-grp${idle}" data-title="OBJECT">${dotName(short(parameter), 20, '', 'green')}${dotName(parameter.path.toUpperCase(), 20)}${dotName(range.toUpperCase(), 20)}</div>
      <div class="wbs-mod-grp${idle}" data-title="VALUE">${dotName(shown(parameter.value, parameter, 10), 10, 'rpc-big', parameter.value === true ? 'green' : 'red')}</div>
      <div class="wbs-mod-grp${idle}" data-title="GET">${dotName(procedures.get ?? 'NO GET', 20, '', procedures.get ? 'green' : 'red')}
        <div class="wbs-keys" style="--wbs-keys:1"><button type="button" class="wbs-key" data-rpc-get${procedures.get ? '' : ' disabled'} title="${escapeHtml(procedures.get ? `${procedures.get}(TransKey)` : 'not read')}">GET</button></div></div>
      <div class="wbs-mod-grp${idle}" data-title="${procedures.fire ? 'FIRE' : 'SET'}">${dotName(procedures.fire ?? procedures.set ?? 'READ ONLY', 20, '', 'yellow')}${set}</div>
      <div class="wbs-mod-grp${idle}" data-title="ANSWER">${dotName(answer ? answer.transKey : 'TRANSKEY', 20, '', 'red')}${dotName(answer ? answer.method : '', 20, '', 'red')}<div data-rpc-answer>${dotName(shownResult, 20, '', 'green')}</div></div>`;
  }

  private wheel(event: WheelEvent): void {
    const list = (event.target as HTMLElement).closest<HTMLElement>('[data-rpc-scroll]');
    if (!list) return;
    event.preventDefault();
    const rows = Math.sign(event.deltaY) * 3;
    if (list.dataset.rpcScroll === 'mod') this.moduleTop += rows; else this.objectTop += rows;
    this.paint();
  }

  private click(event: Event): void {
    const target = event.target as HTMLElement;
    if (!rpc.online) return;
    if (target.closest('[data-rpc="control"]')) { void rpc.control(!rpc.status?.control); return; }
    const upKey = target.closest<HTMLElement>('[data-rpc-up]'), downKey = target.closest<HTMLElement>('[data-rpc-down]');
    if (upKey || downKey) {
      const which = (upKey ?? downKey)!.dataset[upKey ? 'rpcUp' : 'rpcDown'];
      const direction = upKey ? -1 : 1;
      if (which === 'mod') this.moduleTop += direction * MODULE_ROWS; else this.objectTop += direction * OBJECT_ROWS;
      this.paint();
      return;
    }
    const moduleRow = target.closest<HTMLElement>('[data-rpc-mod]');
    if (moduleRow) { this.objectTop = 0; this.path = ''; rpc.pick(moduleRow.dataset.rpcMod!); return; }
    const objectRow = target.closest<HTMLElement>('[data-rpc-obj]');
    if (objectRow) { this.path = objectRow.dataset.rpcObj!; rpc.answer = null; this.paint(); return; }
    const clientRow = target.closest<HTMLElement>('[data-rpc-client]');
    if (clientRow) {
      if (dotMenuOpenFrom(clientRow)) { closeDotMenu(); return; }
      const id = +clientRow.dataset.rpcClient!;
      openDotMenu(clientRow, [{ value: '', label: 'KEEP IT' }, { value: 'drop', label: 'DROP CLIENT' }], '', (choice) => { if (choice === 'drop') void rpc.drop(id); }, undefined, 'the client');
      return;
    }
    const parameter = this.parameter;
    if (!parameter) return;
    const procedures = rpc.procedures(parameter.path);
    if (target.closest('[data-rpc-get]') && procedures.get) { void rpc.call(procedures.get); return; }
    const setKey = target.closest<HTMLElement>('[data-rpc-set]');
    if (!setKey) return;
    const how = setKey.dataset.rpcSet;
    if (how === 'fire' && procedures.fire) { void rpc.call(procedures.fire); return; }
    if (!procedures.set) return;
    if (how === 'on' || how === 'off') { void rpc.call(procedures.set, how === 'on'); return; }
    if (how === 'opt') { void rpc.call(procedures.set, setKey.dataset.v); return; }
    if (how === 'menu') {
      if (dotMenuOpenFrom(setKey)) { closeDotMenu(); return; }
      openDotMenu(setKey, (parameter.options ?? []).map((option) => ({ value: option, label: option.toUpperCase() })), String(parameter.value ?? ''), (option) => void rpc.call(procedures.set!, option), undefined, 'the value it sets');
      return;
    }
    if (how === 'up' || how === 'dn') {
      const now = typeof parameter.value === 'number' ? parameter.value : parameter.min ?? 0;
      const step = parameter.step && parameter.step > 0 ? parameter.step : ((parameter.max ?? 1) - (parameter.min ?? 0)) / 100;
      void rpc.call(procedures.set, Math.min(parameter.max ?? Infinity, Math.max(parameter.min ?? -Infinity, now + (how === 'up' ? step : -step))));
      return;
    }
    if (how === 'type') {
      openDotKeyboard({ title: short(parameter).slice(0, 16), value: parameter.value === null || parameter.value === undefined ? '' : String(parameter.value), max: 16, done: (typed) => {
        if (parameter.kind === 'number') { const number = parseFloat(typed); if (Number.isFinite(number)) void rpc.call(procedures.set!, number); return; }
        void rpc.call(procedures.set!, typed);
      } });
    }
  }

  private apiOf(element: Element): ApiTarget | null {
    if (!this.element.contains(element)) return null;
    const hovered = element as HTMLElement;
    const module = 'RPC', does = 'XML-RPC / JSON-RPC gets and sets of every IS-12 parameter, on :9016';
    if (hovered.closest('[data-rpc="control"]')) return { module, does, control: 'CONTROL', value: rpc.status?.control ? 'ON' : 'OFF', range: 'true / false', method: 'POST', path: '/api/rpc', body: { control: !rpc.status?.control }, read: '/api/rpc → .control' };
    const parameter = this.parameter;
    if (parameter && hovered.closest('[data-rpc-get], [data-rpc-set]')) {
      const procedures = rpc.procedures(parameter.path);
      const name = hovered.closest('[data-rpc-get]') ? procedures.get : procedures.fire ?? procedures.set;
      return { module, does, control: name ?? parameter.path, value: shown(parameter.value, parameter, 12), range: parameter.kind, method: 'POST', path: '/api/rpc', body: { call: { method: name, params: ['X0000000001'] } }, read: `/api/params?module=${parameter.module} → ${parameter.path}` };
    }
    return null;
  }
}
