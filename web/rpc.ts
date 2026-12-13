/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * RPC, kept by the Ward-Beck Audio Tap (this repo's rust/, /api/rpc): the server, its clients and calls; the
 * parameters (/api/params, the module picked) and every procedure (/api/rpc/methods, read again when the count moves).
 * Polled twice a second while the rack shows. The face's own GET / SET go through the same procedures (POST /api/rpc
 * {call}), each with its TransKey, and show in CALLS as from XTM.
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
export interface RpcParam { path: string; label: string; module: string; kind: 'bool' | 'number' | 'enum' | 'text' | 'action'; min?: number; max?: number; unit?: string; step?: number; options?: string[]; get?: unknown; set?: unknown; on_air: boolean; value: unknown; rev: number }
export interface RpcMethod { name: string; signature: string; help: string; path?: string; module?: string; verb?: 'Get' | 'Set' | 'Fire' }
export interface RpcAnswer { tk: string; method: string; result?: Record<string, unknown>; fault?: { code: number; message: string } }

class RpcState {
  s: RpcStatus | null = null;
  online = false;
  modules: string[] = [];
  params: RpcParam[] = [];
  methods: RpcMethod[] = [];
  module = '';
  answer: RpcAnswer | null = null;
  private n = 0;
  private ticks = 0;
  private busy = false;
  private count = -1;
  private listeners = new Set<() => void>();
  private timer = new ShownTimer(500, () => void this.poll());

  onChange(cb: () => void): void { this.listeners.add(cb); }
  emit(): void { this.listeners.forEach((cb) => cb()); }
  watch(el: Element): void { this.timer.watch(el); }

  /** a TransKey, as RRCS writes them: a letter and ten digits */
  nextKey(): string { this.n++; return `X${String(this.n).padStart(10, '0')}`; }

  private async j(path: string): Promise<any> {
    return (await fetch(`${DAEMON}${path}`, { cache: 'no-store' })).json();
  }

  async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      if (!this.online || this.ticks++ % 2 === 0) {
        this.s = await this.j('/api/rpc');
        this.online = true;
        if (this.s && this.s.parameters !== this.count) {
          this.count = this.s.parameters;
          this.methods = (await this.j('/api/rpc/methods')).methods ?? [];
          const all: RpcParam[] = (await this.j('/api/params')).params ?? [];
          this.modules = [...new Set(all.map((p) => p.module))];
          if (!this.module || !this.modules.includes(this.module)) this.module = this.modules[0] ?? '';
        }
      }
      if (this.module) this.params = (await this.j(`/api/params?module=${encodeURIComponent(this.module)}`)).params ?? [];
      this.emit();
    } catch {
      if (this.online) { this.online = false; this.s = null; this.count = -1; this.emit(); }
    } finally { this.busy = false; }
  }

  pick(module: string): void {
    if (module === this.module) return;
    this.module = module;
    this.params = [];
    this.emit();
    void this.poll();
  }

  /** the procedures a parameter has: Get…, Set… or Fire… */
  procs(path: string): { get?: string; set?: string; fire?: string } {
    const o: { get?: string; set?: string; fire?: string } = {};
    for (const m of this.methods) if (m.path === path) o[m.verb === 'Get' ? 'get' : m.verb === 'Set' ? 'set' : 'fire'] = m.name;
    return o;
  }

  async post(body: Record<string, unknown>): Promise<any> {
    if (!this.online) return null;
    try {
      const r = await fetch(`${DAEMON}/api/rpc`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
      return r.ok ? r.json() : null;
    } catch { return null; }
  }

  /** a procedure called through the Tap, as any client calls it; its answer kept for the GET · SET module */
  async call(method: string, ...args: unknown[]): Promise<void> {
    const tk = this.nextKey();
    const r = await this.post({ call: { method, params: [tk, ...args] } });
    this.answer = r ? { tk, method, ...r } : { tk, method, fault: { code: 0, message: 'NO TAP: the Ward-Beck Audio Tap did not answer' } };
    this.ticks = 0;
    await this.poll();
  }

  async control(on: boolean): Promise<void> {
    const s = await this.post({ control: on });
    if (s) { this.s = s; this.emit(); }
  }

  async drop(id: number): Promise<void> {
    const s = await this.post({ drop: id });
    if (s) { this.s = s; this.emit(); }
  }
}

export const rpc = new RpcState();
