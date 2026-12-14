import React, { useCallback, useEffect, useState } from 'react';
import { QueryClient, QueryClientProvider, useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, ThemeProvider } from 'tea-component';
import { BrowserRouter, Navigate, NavLink, Route, Routes, useLocation } from 'react-router-dom';
import { appInfo, call, errorMessage, setUnauthorizedHandler } from './api';
import type { Bootstrap } from './types';
import { toast, useServer } from './store';
import { Icon, ToastHost } from './ui';
import { Wizard } from './components/Wizard';
import { Dashboard } from './pages/Dashboard';
import { Market } from './pages/Market';
import { Installed } from './pages/Installed';
import { Doctor } from './pages/Doctor';
import { History } from './pages/History';
import { SettingsPage } from './pages/Settings';

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      retry: false,
      refetchOnWindowFocus: true,
      staleTime: 3000,
    },
  },
});

export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider mode="light">
        <BrowserRouter>
          <Root />
        </BrowserRouter>
      </ThemeProvider>
    </QueryClientProvider>
  );
}

type AuthState = 'checking' | 'authed' | 'anon' | 'unreachable';

function Root() {
  const [auth, setAuth] = useState<AuthState>('checking');
  const [probeError, setProbeError] = useState('');
  const [appVersion, setAppVersion] = useState('');

  const check = useCallback(async () => {
    setAuth('checking');
    setProbeError('');
    try {
      const info = await appInfo();
      setAppVersion(info.version || '');
      setAuth(info.authenticated ? 'authed' : 'anon');
    } catch (e) {
      setProbeError(errorMessage(e));
      setAuth('unreachable');
    }
  }, []);

  useEffect(() => {
    setUnauthorizedHandler(() => {
      setAuth('anon');
    });
    void check();
    return () => setUnauthorizedHandler(null);
  }, [check]);

  if (auth === 'checking') {
    return (
      <div className="splash">
        <div className="splash-mark">M</div>
        <div className="splash-text">正在连接本地 MCPhub 服务…</div>
      </div>
    );
  }
  if (auth === 'unreachable') {
    return <Unreachable message={probeError} onRetry={() => void check()} />;
  }
  if (auth === 'anon') {
    return <AuthScreen onRetry={() => void check()} version={appVersion} />;
  }
  return <Shell />;
}

function Unreachable({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="auth-page">
      <div className="auth-card">
        <div className="auth-brand">
          <span className="brand-mark">M</span>
          <span className="brand-name">MCPhub</span>
        </div>
        <h1>无法连接本地服务</h1>
        <p className="muted">{message || '请确认 mcphub 进程仍在运行。'}</p>
        <div className="auth-steps">
          <div className="auth-step">
            <span className="step-no">1</span>
            <div>
              在终端中重新运行 <code>mcphub</code>（或你之前使用的启动命令）。
            </div>
          </div>
          <div className="auth-step">
            <span className="step-no">2</span>
            <div>服务启动后点击下方按钮重试，或重新打开终端里打印的「访问链接」。</div>
          </div>
        </div>
        <div className="row gap8" style={{ marginTop: 20 }}>
          <Button type="primary" onClick={onRetry}>
            重新检测
          </Button>
        </div>
      </div>
    </div>
  );
}

function extractToken(input: string): string {
  const raw = input.trim();
  if (!raw) return '';
  // 完整链接：http://127.0.0.1:43110/auth?token=xxxx
  const m = raw.match(/[?&]token=([^&#\s]+)/);
  if (m) {
    try {
      return decodeURIComponent(m[1]);
    } catch {
      return m[1];
    }
  }
  return raw;
}

function AuthScreen({ onRetry, version }: { onRetry: () => void; version: string }) {
  const [text, setText] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);

  const submit = () => {
    const token = extractToken(text);
    if (!token) {
      setErr('请粘贴启动终端中打印的访问链接或访问令牌。');
      return;
    }
    setErr('');
    setBusy(true);
    // 交给本地服务设置 HttpOnly 会话 Cookie 后 302 回到首页
    window.location.href = `/auth?token=${encodeURIComponent(token)}`;
  };

  return (
    <div className="auth-page">
      <div className="auth-card">
        <div className="auth-brand">
          <span className="brand-mark">M</span>
          <span className="brand-name">MCPhub</span>
          {version && <span className="brand-ver">v{version}</span>}
        </div>
        <h1>连接到本地 MCPhub</h1>
        <p className="muted">
          MCPhub 只监听本机回环地址。为防止本机其他网页或程序调用，每次启动都会生成一次性访问令牌，并且只显示在启动它的终端里。
        </p>

        <div className="auth-steps">
          <div className="auth-step">
            <span className="step-no">1</span>
            <div>
              在运行 <code>mcphub</code> 的终端中找到 <b>访问链接</b>（形如 <code>http://127.0.0.1:43110/auth?token=…</code>）。
            </div>
          </div>
          <div className="auth-step">
            <span className="step-no">2</span>
            <div>直接打开该链接，或把它（或仅令牌部分）粘贴到下方。</div>
          </div>
        </div>

        <label className="field-label" htmlFor="auth-input">
          访问链接或令牌
        </label>
        <textarea
          id="auth-input"
          className="auth-textarea"
          value={text}
          spellCheck={false}
          autoFocus
          placeholder="http://127.0.0.1:43110/auth?token=…  或  64 位令牌"
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey || !e.shiftKey)) {
              e.preventDefault();
              submit();
            }
          }}
        />
        {err && <div className="error-text" style={{ marginTop: 8 }}>{err}</div>}
        <div className="row gap8" style={{ marginTop: 16 }}>
          <Button type="primary" loading={busy} onClick={submit}>
            进入控制台
          </Button>
          <Button onClick={onRetry}>重新检测登录状态</Button>
        </div>
        <div className="auth-foot muted">
          会话通过 HttpOnly Cookie 保存在当前浏览器标签页；关闭服务后自动失效。若通过 <code>--no-open</code> 启动，请手动复制终端中的访问链接。
        </div>
      </div>
    </div>
  );
}

// ---------- 主框架 ----------

const NAV: { to: string; label: string; icon: string; end?: boolean; badge?: 'instances' | 'drift' | 'observed' }[] = [
  { to: '/', label: '概览', icon: 'dashboard', end: true },
  { to: '/market', label: 'MCP 市场', icon: 'store' },
  { to: '/installed', label: '已安装', icon: 'grid', badge: 'instances' },
  { to: '/doctor', label: '体检', icon: 'doctor', badge: 'drift' },
  { to: '/history', label: '历史与快照', icon: 'history' },
  { to: '/settings', label: '设置', icon: 'settings' },
];

const PAGE_TITLES: Record<string, { title: string; sub: string }> = {
  '/': { title: '概览', sub: '本机 MCP 分发状态一览' },
  '/market': { title: 'MCP 市场', sub: '发现、筛选并分发 MCP 服务器到各个 Code Agent' },
  '/installed': { title: '已安装', sub: '实例 × Agent 分发矩阵，处理漂移、启停与卸载' },
  '/doctor': { title: '体检', sub: '真实握手每个 MCP 服务器，检查运行时与工具暴露' },
  '/history': { title: '历史与快照', sub: '每次写入前自动备份，可对比与一键恢复' },
  '/settings': { title: '设置', sub: '通用选项、Agent 配置路径与本地服务' },
};

function Shell() {
  const qc = useQueryClient();
  const location = useLocation();
  const sse = useServer((s) => s.sse);
  const stopped = useServer((s) => s.stopped);
  const setSse = useServer((s) => s.setSse);

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
  });

  // SSE：服务端状态变化时自动刷新相关查询
  useEffect(() => {
    let es: EventSource | null = null;
    let retryTimer: number | undefined;
    let debounceTimer: number | undefined;
    let disposed = false;

    const invalidateAll = () => {
      ['bootstrap', 'matrix', 'instances', 'snapshots', 'audit', 'catalog', 'observed', 'health'].forEach((k) =>
        qc.invalidateQueries({ queryKey: [k] })
      );
    };
    const connect = () => {
      if (disposed) return;
      setSse('connecting');
      es = new EventSource('/api/v1/events');
      es.addEventListener('hello', () => {
        setSse('online');
      });
      es.addEventListener('change', (ev) => {
        // 部分变化只需刷新，这里统一防抖失效
        if (debounceTimer) window.clearTimeout(debounceTimer);
        debounceTimer = window.setTimeout(invalidateAll, 120);
      });
      es.onerror = () => {
        if (disposed) return;
        setSse('offline');
        es?.close();
        retryTimer = window.setTimeout(connect, 2500);
      };
    };
    connect();
    return () => {
      disposed = true;
      es?.close();
      if (retryTimer) window.clearTimeout(retryTimer);
      if (debounceTimer) window.clearTimeout(debounceTimer);
    };
  }, [qc, setSse]);

  const pathKey = location.pathname === '/' ? '/' : '/' + location.pathname.split('/')[1];
  const meta = PAGE_TITLES[pathKey] || PAGE_TITLES['/'];
  const stats = boot.data?.stats;

  if (stopped) {
    return (
      <div className="splash">
        <div className="splash-mark">M</div>
        <div className="splash-title">本地服务已停止</div>
        <div className="splash-text">
          可以关闭此页面。需要再次使用时，请在终端重新运行 <code>mcphub</code> 并打开新的访问链接。
        </div>
      </div>
    );
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="sidebar-brand">
          <span className="brand-mark">M</span>
          <div>
            <div className="brand-name">MCPhub</div>
            <div className="brand-tag">本地 MCP 分发中心</div>
          </div>
        </div>
        <nav className="nav">
          {NAV.map((n) => {
            let badge: React.ReactNode = null;
            if (n.badge === 'instances' && stats && stats.instances > 0) badge = <span className="nav-badge">{stats.instances}</span>;
            if (n.badge === 'drift' && stats && stats.drift > 0) badge = <span className="nav-badge nav-badge-warn">{stats.drift}</span>;
            return (
              <NavLink key={n.to} to={n.to} end={n.end} className={({ isActive }) => `nav-item ${isActive ? 'active' : ''}`}>
                <Icon name={n.icon} size={17} />
                <span className="nav-label">{n.label}</span>
                {badge}
              </NavLink>
            );
          })}
        </nav>
        <div className="sidebar-foot">
          {stats && (
            <div className="sidebar-stats">
              <div className="sidebar-stat">
                <span className="sidebar-stat-num">{stats.recipes}</span>
                <span className="sidebar-stat-label">市场配方</span>
              </div>
              <div className="sidebar-stat">
                <span className="sidebar-stat-num">{stats.bindings}</span>
                <span className="sidebar-stat-label">分发绑定</span>
              </div>
            </div>
          )}
          <div className="sidebar-ver">
            <span>MCPhub {boot.data?.app.version ? `v${boot.data.app.version}` : ''}</span>
            <span className={`sse-pill sse-${sse}`} title="与服务端的实时事件连接状态">
              <span className="sse-dot" />
              {sse === 'online' ? '实时同步' : sse === 'connecting' ? '连接中' : '已断开'}
            </span>
          </div>
        </div>
      </aside>
      <div className="main">
        <header className="topbar">
          <div className="topbar-title">
            <h1>{meta.title}</h1>
            <span className="topbar-sub">{meta.sub}</span>
          </div>
          <div className="topbar-right">
            {boot.data && (
              <span className="chip chip-os" title={`运行时环境：${boot.data.app.os} / ${boot.data.app.arch}`}>
                {boot.data.app.os} · {boot.data.app.arch}
              </span>
            )}
            <Button
              type="link"
              onClick={() => {
                qc.invalidateQueries();
                toast('info', '已刷新');
              }}
            >
              刷新数据
            </Button>
          </div>
        </header>
        <main className="content">
          <Routes>
            <Route path="/" element={<Dashboard />} />
            <Route path="/market" element={<Market />} />
            <Route path="/installed" element={<Installed />} />
            <Route path="/doctor" element={<Doctor />} />
            <Route path="/history" element={<History />} />
            <Route path="/settings" element={<SettingsPage />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
        </main>
      </div>
      <Wizard />
      <ToastHost />
    </div>
  );
}
