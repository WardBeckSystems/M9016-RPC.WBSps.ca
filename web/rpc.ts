/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * RPC (Remote Procedure Call), kept by the Ward-Beck Audio Tap (this repository's rust/, /api/rpc): the server, its
 * clients and calls; the parameters (/api/params, the module picked) and every procedure (/api/rpc/methods, read again
 * when the count moves). Polled twice a second while the rack shows. The face's own GET / SET go through the same
 * procedures (POST /api/rpc {call}), each with its TransKey, and show in CALLS as from the XTM (Ward-Beck XTM console).
 *
 * The field names of the replies are the Tap's, on the wire: `tk` a TransKey, `t` a time in seconds, `ms` a call's
 * time in milliseconds, `msg` an event's text.
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { tapBase } from '../../src/core/tap-base';

const DAEMON = tapBase();

export interface RpcClient { id: number; url: string; host: string; port: number; path: string; tk: unknown; filter: string[] | null; sent: number; fails: number; ago: number | null; error: string }
export interface RpcCall { t: number; from: string; via: string; method: string; tk: unknown; ms: number; ok: boolean; fault?: { code: number; message: string } }
export interface RpcStatus {
  port: number; serving: boolean; local_only: boolean | null; control: boolean; protocol: string; procedures: number; parameters: number;
  modules: number; requests: number; faults: number; clients: RpcClient[]; calls: RpcCall[]; events: { t: number; msg: string }[];
}
export interface RpcParameter { path: string; label: string; module: string; kind: 'bool' | 'number' | 'enum' | 'text' | 'action'; min?: number; max?: number; unit?: string; step?: number; options?: string[]; get?: unknown; set?: unknown; on_air: boolean; value: unknown; rev: number }
export interface RpcMethod { name: string; signature: string; help: string; path?: string; module?: string; verb?: 'Get' | 'Set' | 'Fire' }
export interface RpcAnswer { transKey: string; method: string; result?: Record<string, unknown>; fault?: { code: number; message: string } }

class RpcState {
  status: RpcStatus | null = null;
  online = false;
  modules: string[] = [];
  parameters: RpcParameter[] = [];
  methods: RpcMethod[] = [];
  module = '';
  answer: RpcAnswer | null = null;
  private keysMade = 0;
  private ticks = 0;
  private busy = false;
  private count = -1;
  private listeners = new Set<() => void>();
  private timer = new ShownTimer(500, () => void this.poll());

  onChange(listener: () => void): void { this.listeners.add(listener); }
  emit(): void { this.listeners.forEach((listener) => listener()); }
  watch(element: Element): void { this.timer.watch(element); }

  /** a TransKey, as RRCS (Riedel Router Control Service) writes them: a letter and ten digits */
  nextKey(): string { this.keysMade++; return `X${String(this.keysMade).padStart(10, '0')}`; }

  private async getJson(path: string): Promise<any> {
    return (await fetch(`${DAEMON}${path}`, { cache: 'no-store' })).json();
  }

  async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      if (!this.online || this.ticks++ % 2 === 0) {
        this.status = await this.getJson('/api/rpc');
        this.online = true;
        if (this.status && this.status.parameters !== this.count) {
          this.count = this.status.parameters;
          this.methods = (await this.getJson('/api/rpc/methods')).methods ?? [];
          const all: RpcParameter[] = (await this.getJson('/api/params')).params ?? [];
          this.modules = [...new Set(all.map((parameter) => parameter.module))];
          if (!this.module || !this.modules.includes(this.module)) this.module = this.modules[0] ?? '';
        }
      }
      if (this.module) this.parameters = (await this.getJson(`/api/params?module=${encodeURIComponent(this.module)}`)).params ?? [];
      this.emit();
    } catch {
      if (this.online) { this.online = false; this.status = null; this.count = -1; this.emit(); }
    } finally { this.busy = false; }
  }

  pick(module: string): void {
    if (module === this.module) return;
    this.module = module;
    this.parameters = [];
    this.emit();
    void this.poll();
  }

  /** the procedures a parameter has: Get…, Set… or Fire… */
  procedures(path: string): { get?: string; set?: string; fire?: string } {
    const found: { get?: string; set?: string; fire?: string } = {};
    for (const method of this.methods) if (method.path === path) found[method.verb === 'Get' ? 'get' : method.verb === 'Set' ? 'set' : 'fire'] = method.name;
    return found;
  }

  async post(body: Record<string, unknown>): Promise<any> {
    if (!this.online) return null;
    try {
      const response = await fetch(`${DAEMON}/api/rpc`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
      return response.ok ? response.json() : null;
    } catch { return null; }
  }

  /** a procedure called through the Tap, as any client calls it; its answer kept for the GET · SET module */
  async call(method: string, ...callArguments: unknown[]): Promise<void> {
    const transKey = this.nextKey();
    const reply = await this.post({ call: { method, params: [transKey, ...callArguments] } });
    this.answer = reply ? { transKey, method, ...reply } : { transKey, method, fault: { code: 0, message: 'NO TAP: the Ward-Beck Audio Tap did not answer' } };
    this.ticks = 0;
    await this.poll();
  }

  async control(on: boolean): Promise<void> {
    const status = await this.post({ control: on });
    if (status) { this.status = status; this.emit(); }
  }

  async drop(id: number): Promise<void> {
    const status = await this.post({ drop: id });
    if (status) { this.status = status; this.emit(); }
  }
}

export const rpc = new RpcState();
