import { create } from 'zustand';
import type { Scope } from './types';
import { errorMessage } from './api';

export interface PresetTarget {
  agentId: string;
  scope: Scope;
  workspace?: string | null;
}

export interface WizardOptions {
  recipeId?: string;
  instanceId?: string;
  presetTarget?: PresetTarget;
}

interface WizardState {
  open: boolean;
  seq: number;
  opts: WizardOptions;
  openWizard: (opts?: WizardOptions) => void;
  closeWizard: () => void;
}

export const useWizard = create<WizardState>((set) => ({
  open: false,
  seq: 0,
  opts: {},
  openWizard: (opts) => set((s) => ({ open: true, opts: opts || {}, seq: s.seq + 1 })),
  closeWizard: () => set({ open: false }),
}));

export interface ToastItem {
  id: number;
  type: 'info' | 'success' | 'error' | 'warning';
  text: string;
}

interface ToastState {
  items: ToastItem[];
  push: (type: ToastItem['type'], text: string, ttl?: number) => void;
  dismiss: (id: number) => void;
}

let toastSeq = 1;

export const useToasts = create<ToastState>((set, get) => ({
  items: [],
  push: (type, text, ttl = type === 'error' ? 6500 : 3500) => {
    const id = toastSeq++;
    set((s) => ({ items: [...s.items.slice(-4), { id, type, text }] }));
    window.setTimeout(() => get().dismiss(id), ttl);
  },
  dismiss: (id) => set((s) => ({ items: s.items.filter((t) => t.id !== id) })),
}));

export function toast(type: ToastItem['type'], text: string) {
  useToasts.getState().push(type, text);
}

export function toastError(e: unknown, prefix?: string) {
  toast('error', prefix ? `${prefix}：${errorMessage(e)}` : errorMessage(e));
}

export type SseStatus = 'connecting' | 'online' | 'offline';

interface ServerState {
  stopped: boolean;
  sse: SseStatus;
  setStopped: (v: boolean) => void;
  setSse: (v: SseStatus) => void;
}

export const useServer = create<ServerState>((set) => ({
  stopped: false,
  sse: 'connecting',
  setStopped: (stopped) => set({ stopped }),
  setSse: (sse) => set({ sse }),
}));
