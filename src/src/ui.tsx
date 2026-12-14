import React, { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Button, Input, Modal } from 'tea-component';
import { call, errorMessage } from './api';
import { toast, useToasts } from './store';
import type { CellState, DiffLine, DirListing, Labels, Trust } from './types';

// ---------- 图标（内联 SVG，避免依赖图标字体） ----------

const ICONS: Record<string, React.ReactNode> = {
  dashboard: (
    <>
      <rect x="3" y="3" width="7" height="9" rx="1.6" />
      <rect x="14" y="3" width="7" height="5" rx="1.6" />
      <rect x="14" y="12" width="7" height="9" rx="1.6" />
      <rect x="3" y="16" width="7" height="5" rx="1.6" />
    </>
  ),
  store: (
    <>
      <path d="M4 9l1.6-5h12.8L20 9" />
      <path d="M4 9v11h16V9" />
      <path d="M9 20v-6h6v6" />
    </>
  ),
  grid: (
    <>
      <rect x="3" y="3" width="18" height="18" rx="3" />
      <path d="M3 9h18M3 15h18M9 3v18M15 3v18" />
    </>
  ),
  doctor: <path d="M3 12h4l2.2-5.5 4 11 2-5.5H21" />,
  history: (
    <>
      <path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1" />
      <path d="M3 4.5V9h4.5" />
      <path d="M12 8v4.3l2.8 1.7" />
    </>
  ),
  settings: (
    <>
      <circle cx="12" cy="12" r="3.2" />
      <path d="M12 2.8v2.6M12 18.6v2.6M4.5 6.2l2 1.3M17.5 16.5l2 1.3M2.8 12h2.6M18.6 12h2.6M4.5 17.8l2-1.3M17.5 7.5l2-1.3" />
    </>
  ),
  refresh: (
    <>
      <path d="M20 11a8 8 0 0 0-14.3-4.3L4 8.5" />
      <path d="M4 4v4.5h4.5" />
      <path d="M4 13a8 8 0 0 0 14.3 4.3L20 15.5" />
      <path d="M20 20v-4.5h-4.5" />
    </>
  ),
  search: (
    <>
      <circle cx="11" cy="11" r="7" />
      <path d="M20 20l-3.6-3.6" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  check: <path d="M4.5 12.5l5 5L19.5 7" />,
  play: <path d="M7 4.5v15l12-7.5z" />,
  stop: <rect x="6" y="6" width="12" height="12" rx="2" />,
  trash: (
    <>
      <path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13" />
      <path d="M10 11v5M14 11v5" />
    </>
  ),
  edit: (
    <>
      <path d="M4 20h4l11-11-4-4L4 16z" />
      <path d="M13.5 6.5l4 4" />
    </>
  ),
  folder: <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.8l2 2.2h8.2A1.5 1.5 0 0 1 21 8.7v9.8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 18.5z" />,
  external: (
    <>
      <path d="M13 5h6v6" />
      <path d="M19 5l-8 8" />
      <path d="M19 14v4.5a1.5 1.5 0 0 1-1.5 1.5h-12A1.5 1.5 0 0 1 4 18.5v-12A1.5 1.5 0 0 1 5.5 5H10" />
    </>
  ),
  shield: <path d="M12 3l7.5 3v5.5c0 4.6-3 8-7.5 9.5-4.5-1.5-7.5-4.9-7.5-9.5V6z" />,
  clock: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7.5V12l3 1.8" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2" />
      <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
    </>
  ),
  terminal: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="2.5" />
      <path d="M7 9l3.5 3L7 15M12.5 15H17" />
    </>
  ),
  sparkles: <path d="M12 3l1.8 4.7L18.5 9.5l-4.7 1.8L12 16l-1.8-4.7L5.5 9.5l4.7-1.8zM18.5 15l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z" />,
  restore: (
    <>
      <path d="M4 12a8 8 0 1 0 2.4-5.7" />
      <path d="M4 5v4.5h4.5" />
    </>
  ),
  file: (
    <>
      <path d="M6 3h8l4 4v14H6z" />
      <path d="M14 3v4h4" />
    </>
  ),
  chevronRight: <path d="M9 5l7 7-7 7" />,
  chevronDown: <path d="M5 9l7 7 7-7" />,
  arrowLeft: <path d="M19 12H5M11 6l-6 6 6 6" />,
  arrowUp: <path d="M12 19V5M6 11l6-6 6 6" />,
  info: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5M12 7.6v.4" />
    </>
  ),
  alert: (
    <>
      <path d="M12 3.5l9.5 16.5h-19z" />
      <path d="M12 9.5v4.5M12 17v.4" />
    </>
  ),
  link: (
    <>
      <path d="M10 14a4 4 0 0 0 5.7 0l3-3A4 4 0 0 0 13 5.3l-1.2 1.2" />
      <path d="M14 10a4 4 0 0 0-5.7 0l-3 3A4 4 0 0 0 11 18.7l1.2-1.2" />
    </>
  ),
  zap: <path d="M13 2.5L5 13.5h5.5L10 21.5l8-11h-5.5z" />,
  package: (
    <>
      <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z" />
      <path d="M4 7.5l8 4.5 8-4.5M12 12v9" />
    </>
  ),
};

export function Icon({ name, size = 16, className = '' }: { name: string; size?: number; className?: string }) {
  return (
    <svg
      className={`icon ${className}`}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {ICONS[name] || ICONS.info}
    </svg>
  );
}

// ---------- 基础展示组件 ----------

export function CategoryIcon({ name, seed, size = 40 }: { name: string; seed?: string; size?: number }) {
  const key = seed || name;
  let h = 0;
  for (let i = 0; i < key.length; i++) h = (h * 31 + key.charCodeAt(i)) % 360;
  const letter = (name || '?').trim().charAt(0).toUpperCase();
  return (
    <span
      className="cat-icon"
      style={{
        width: size,
        height: size,
        fontSize: size * 0.44,
        background: `linear-gradient(135deg, hsl(${h} 68% 54%), hsl(${(h + 46) % 360} 72% 43%))`,
      }}
    >
      {letter}
    </span>
  );
}

const TRUST_THEME: Record<string, 'success' | 'primary' | 'default' | 'warning'> = {
  official: 'success',
  verified: 'primary',
  community: 'default',
  local: 'warning',
};

export function TrustTag({ trust, labels }: { trust: Trust; labels?: Labels }) {
  const text = labels?.trusts?.[trust.level] || trust.level;
  return (
    <span className={`trust-chip trust-${trust.level}`} title={trust.publisher || undefined}>
      {text}
    </span>
  );
}

export function TransportChip({ transport }: { transport: string }) {
  return <span className={`chip chip-transport chip-${transport}`}>{transport.toUpperCase()}</span>;
}

const STATE_META: Record<CellState, { label: string; tone: string; icon: string }> = {
  none: { label: '未分发', tone: 'muted', icon: 'plus' },
  synced: { label: '已同步', tone: 'ok', icon: 'check' },
  disabled: { label: '已禁用', tone: 'muted', icon: 'stop' },
  drift: { label: '已漂移', tone: 'warn', icon: 'alert' },
  missing: { label: '条目缺失', tone: 'bad', icon: 'close' },
  error: { label: '配置错误', tone: 'bad', icon: 'alert' },
};

export function stateMeta(state: CellState) {
  return STATE_META[state] || STATE_META.none;
}

export function StateBadge({ state, compact = false }: { state: CellState; compact?: boolean }) {
  const m = stateMeta(state);
  return (
    <span className={`state-badge tone-${m.tone} ${compact ? 'compact' : ''}`}>
      <Icon name={m.icon} size={compact ? 12 : 13} />
      {!compact && <span>{m.label}</span>}
    </span>
  );
}

export function ActionBadge({ action }: { action: string }) {
  const map: Record<string, { label: string; cls: string }> = {
    create: { label: '新建', cls: 'badge-create' },
    update: { label: '更新', cls: 'badge-update' },
    noop: { label: '无变化', cls: 'badge-noop' },
    error: { label: '无法分发', cls: 'badge-error' },
    created: { label: '已创建', cls: 'badge-create' },
    updated: { label: '已更新', cls: 'badge-update' },
    removed: { label: '已移除', cls: 'badge-update' },
    disabled: { label: '已禁用', cls: 'badge-noop' },
  };
  const m = map[action] || { label: action, cls: 'badge-noop' };
  return <span className={`action-badge ${m.cls}`}>{m.label}</span>;
}

export function DiffView({ lines, emptyText = '无差异' }: { lines: DiffLine[]; emptyText?: string }) {
  if (!lines.length) return <div className="diff-empty">{emptyText}</div>;
  return (
    <div className="diff-view" role="figure" aria-label="配置差异">
      {lines.map((l, i) => (
        <div key={i} className={`diff-line diff-${l.kind}`}>
          <span className="diff-sign">{l.kind === 'add' ? '+' : l.kind === 'del' ? '-' : ' '}</span>
          <span className="diff-text">{l.text || ' '}</span>
        </div>
      ))}
    </div>
  );
}

export function JsonBlock({ value }: { value: any }) {
  return <pre className="json-block">{value === null || value === undefined ? '—' : JSON.stringify(value, null, 2)}</pre>;
}

export function CopyButton({ text, label = '复制', small = false }: { text: string; label?: string; small?: boolean }) {
  return (
    <Button
      type="link"
      className={small ? 'btn-tight' : ''}
      onClick={async () => {
        try {
          await navigator.clipboard.writeText(text);
          toast('success', '已复制到剪贴板');
        } catch {
          toast('warning', '浏览器不允许访问剪贴板，请手动复制');
        }
      }}
    >
      {label}
    </Button>
  );
}

// ---------- 工具函数 ----------

export function fmtTime(sec: number): string {
  if (!sec) return '—';
  const d = new Date(sec * 1000);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function fmtTimeShort(sec: number): string {
  if (!sec) return '—';
  const d = new Date(sec * 1000);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

export function basename(p: string | null | undefined): string {
  if (!p) return '';
  const parts = p.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || p;
}

export function shortPath(p: string | null | undefined, home: string | null | undefined, max = 48): string {
  if (!p) return '';
  let s = p;
  if (home) {
    const h = home.replace(/[\\/]+$/, '');
    if (s.toLowerCase().startsWith(h.toLowerCase())) {
      s = '~' + s.slice(h.length);
    }
  }
  if (s.length > max) s = '…' + s.slice(s.length - max + 1);
  return s;
}

export const REASON_LABELS: Record<string, string> = {
  apply: '分发写入',
  uninstall: '卸载移除',
  drift_resolve: '漂移覆盖',
  restore: '恢复前备份',
  toggle: '启用/禁用',
};

export const AUDIT_KIND_LABELS: Record<string, string> = {
  apply: '分发',
  remove: '移除绑定',
  uninstall: '卸载',
  drift: '漂移处理',
  restore: '恢复快照',
  toggle: '启用/禁用',
  adopt_observed: '纳管条目',
  agent_path: '修改路径',
};

// ---------- 目录选择器 ----------

export function PathPicker({
  visible,
  initialPath,
  onClose,
  onPick,
  title = '选择目录',
}: {
  visible: boolean;
  initialPath?: string | null;
  onClose: () => void;
  onPick: (path: string) => void;
  title?: string;
}) {
  const [path, setPath] = useState<string | undefined>(initialPath || undefined);
  const [input, setInput] = useState('');
  useEffect(() => {
    if (visible) {
      setPath(initialPath || undefined);
      setInput(initialPath || '');
    }
  }, [visible, initialPath]);

  const q = useQuery({
    queryKey: ['fs_list_dirs', path || ''],
    queryFn: () => call<DirListing>('fs_list_dirs', path ? { path } : {}),
    enabled: visible,
    retry: false,
  });

  const data = q.data;
  useEffect(() => {
    if (data) setInput(data.path);
  }, [data]);

  return (
    <Modal visible={visible} caption={title} size="l" onClose={onClose}>
      <div className="picker">
        <div className="picker-bar">
          <Button
            disabled={!data?.parent}
            onClick={() => data?.parent && setPath(data.parent)}
            aria-label="上级目录"
          >
            上级
          </Button>
          <Input
            value={input}
            onChange={(v) => setInput(v)}
            placeholder="输入绝对路径后回车"
            onPressEnter={() => setPath(input.trim())}
          />
          <Button onClick={() => setPath(input.trim())}>前往</Button>
        </div>
        {data && data.roots.length > 0 && (
          <div className="picker-roots">
            {data.roots.map((r) => (
              <button key={r} className="chip-btn" onClick={() => setPath(r)}>
                {r}
              </button>
            ))}
          </div>
        )}
        <div className="picker-list">
          {q.isLoading && <div className="muted pad">读取目录中…</div>}
          {q.isError && <div className="error-text pad">{errorMessage(q.error)}</div>}
          {data && data.dirs.length === 0 && <div className="muted pad">此目录下没有子目录</div>}
          {data &&
            data.dirs.map((d) => (
              <button key={d.path} className="picker-item" onClick={() => setPath(d.path)} title={d.path}>
                <Icon name="folder" size={16} />
                <span>{d.name}</span>
              </button>
            ))}
        </div>
        <div className="picker-foot">
          <span className="muted">当前：{data?.path || '—'}</span>
          <div className="row gap8">
            <Button onClick={onClose}>取消</Button>
            <Button
              type="primary"
              disabled={!data?.path}
              onClick={() => {
                if (data?.path) onPick(data.path);
              }}
            >
              选择此目录
            </Button>
          </div>
        </div>
      </div>
    </Modal>
  );
}

// ---------- 确认对话框 ----------

export function ConfirmModal({
  visible,
  title,
  message,
  confirmText = '确认',
  danger = false,
  loading = false,
  onConfirm,
  onClose,
}: {
  visible: boolean;
  title: string;
  message: React.ReactNode;
  confirmText?: string;
  danger?: boolean;
  loading?: boolean;
  onConfirm: () => void;
  onClose: () => void;
}) {
  return (
    <Modal visible={visible} caption={title} size="s" onClose={onClose}>
      <Modal.Body>
        <div className="confirm-body">{message}</div>
      </Modal.Body>
      <Modal.Footer>
        <div className="row gap8 end">
          <Button onClick={onClose}>取消</Button>
          <Button type={danger ? 'error' : 'primary'} loading={loading} onClick={onConfirm}>
            {confirmText}
          </Button>
        </div>
      </Modal.Footer>
    </Modal>
  );
}

// ---------- 全局 Toast ----------

export function ToastHost() {
  const items = useToasts((s) => s.items);
  const dismiss = useToasts((s) => s.dismiss);
  if (!items.length) return null;
  return (
    <div className="toast-host" role="status" aria-live="polite">
      {items.map((t) => (
        <div key={t.id} className={`toast toast-${t.type}`} onClick={() => dismiss(t.id)}>
          <Icon name={t.type === 'error' ? 'alert' : t.type === 'success' ? 'check' : t.type === 'warning' ? 'alert' : 'info'} size={16} />
          <span>{t.text}</span>
        </div>
      ))}
    </div>
  );
}
