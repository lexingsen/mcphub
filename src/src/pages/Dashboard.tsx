import React, { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Button } from 'tea-component';
import { Link, useNavigate } from 'react-router-dom';
import { call, errorMessage } from '../api';
import type { AuditEvent, Bootstrap, CatalogPage } from '../types';
import { useWizard } from '../store';
import { AUDIT_KIND_LABELS, CategoryIcon, Icon, TrustTag, fmtTimeShort } from '../ui';
import { RecipeDrawer } from '../components/RecipeDrawer';

export function Dashboard() {
  const navigate = useNavigate();
  const openWizard = useWizard((s) => s.openWizard);
  const [detailId, setDetailId] = useState<string | null>(null);

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
  });
  const recQ = useQuery({
    queryKey: ['catalog', { sort: 'popularity', page: 1, pageSize: 6 }],
    queryFn: () => call<CatalogPage>('catalog_query', { sort: 'popularity', page: 1, pageSize: 6 }),
  });
  const auditQ = useQuery({
    queryKey: ['audit', 8],
    queryFn: () => call<{ items: AuditEvent[]; total: number }>('audit_list', { limit: 8 }),
  });

  const b = boot.data;
  const stats = b?.stats;
  const runtimes = b?.runtimes || [];
  const missingRuntimes = runtimes.filter((r) => !r.available);

  return (
    <div className="page dashboard">
      <section className="hero">
        <div className="hero-content">
          <div className="hero-eyebrow">LOCAL-FIRST · MULTI-AGENT</div>
          <h2>一次配置，分发到所有 Code Agent</h2>
          <p>
            在本地市场发现 MCP 服务器，通过「预览 → 确认」安全写入 Cursor、Claude Code、VS Code、Codex、Gemini CLI、Windsurf、Cline 与 OpenCode
            的配置文件，并持续检测漂移、支持快照恢复。
          </p>
          <div className="hero-actions">
            <Button type="primary" onClick={() => navigate('/market')}>
              浏览 MCP 市场
            </Button>
            <Button onClick={() => navigate('/doctor')}>运行体检</Button>
            <Button onClick={() => navigate('/installed')}>查看分发矩阵</Button>
          </div>
        </div>
        <div className="hero-art" aria-hidden="true">
          <svg viewBox="0 0 220 150" width="220" height="150">
            <defs>
              <linearGradient id="hg" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stopColor="#6366f1" />
                <stop offset="1" stopColor="#22d3ee" />
              </linearGradient>
            </defs>
            <rect x="12" y="46" width="62" height="58" rx="14" fill="url(#hg)" opacity="0.92" />
            <path d="M27 84V66l16 12 16-12v18" fill="none" stroke="#fff" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
            {[0, 1, 2, 3].map((i) => (
              <g key={i}>
                <path
                  d={`M74 62 C 110 62, 120 ${20 + i * 36}, 156 ${20 + i * 36}`}
                  fill="none"
                  stroke="#c7d2fe"
                  strokeWidth="2"
                  strokeDasharray="4 5"
                />
                <rect x="156" y={8 + i * 36} width="54" height="24" rx="7" fill="#fff" stroke="#e2e8f0" />
                <circle cx="170" cy={20 + i * 36} r="5" fill={['#8b5cf6', '#f59e0b', '#10b981', '#3b82f6'][i]} />
                <rect x="180" y={16 + i * 36} width="22" height="4" rx="2" fill="#cbd5e1" />
                <rect x="180" y={23 + i * 36} width="14" height="3" rx="1.5" fill="#e2e8f0" />
              </g>
            ))}
          </svg>
        </div>
      </section>

      {boot.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>无法加载基础信息：{errorMessage(boot.error)}</div>
        </div>
      )}

      {stats && (
        <section className="stat-grid">
          <StatCard icon="package" tone="indigo" label="已安装实例" value={stats.instances} hint="来自市场或本地纳管" onClick={() => navigate('/installed')} />
          <StatCard icon="grid" tone="blue" label="分发绑定" value={stats.bindings} hint="实例 × Agent × 作用域" onClick={() => navigate('/installed')} />
          <StatCard icon="terminal" tone="violet" label="已检测到的 Agent" value={stats.agentsDetected} hint="共支持 8 种 Code Agent" onClick={() => navigate('/settings')} />
          <StatCard
            icon="alert"
            tone={stats.drift > 0 ? 'amber' : 'slate'}
            label="已漂移绑定"
            value={stats.drift}
            hint={stats.drift > 0 ? '配置文件被外部修改，需处理' : '所有绑定与记录一致'}
            onClick={() => navigate('/installed')}
          />
          <StatCard
            icon="file"
            tone={stats.observed > 0 ? 'cyan' : 'slate'}
            label="未纳管条目"
            value={stats.observed}
            hint="Agent 配置中已存在但不由 MCPhub 管理"
            onClick={() => navigate('/installed')}
          />
          <StatCard icon="store" tone="emerald" label="市场配方" value={stats.recipes} hint="内置离线目录，可本地扩展" onClick={() => navigate('/market')} />
        </section>
      )}

      {(stats && (stats.drift > 0 || stats.observed > 0)) && (
        <div className="alert-box alert-warning">
          <Icon name="alert" size={16} />
          <div className="grow">
            {stats.drift > 0 && <span>有 {stats.drift} 个绑定检测到配置漂移（Agent 配置文件被其他操作修改）。</span>}
            {stats.observed > 0 && <span>检测到 {stats.observed} 个未纳管的 MCP 条目，可到「已安装」页查看并纳管。</span>}
          </div>
          <Button onClick={() => navigate('/installed')}>去处理</Button>
        </div>
      )}

      <div className="dash-cols">
        <section className="card">
          <div className="card-head">
            <h3>运行时环境</h3>
            <span className="muted small">
              {b?.app.os} · {b?.app.arch}
            </span>
          </div>
          <div className="runtime-grid">
            {runtimes.map((r) => (
              <div key={r.name} className={`runtime-item ${r.available ? 'ok' : 'missing'}`}>
                <span className={`runtime-dot ${r.available ? 'ok' : 'bad'}`} />
                <div className="grow">
                  <div className="runtime-name">
                    {r.label}
                    {r.available ? <span className="ok-text small"> 已检测到</span> : <span className="warn-text small"> 未检测到</span>}
                  </div>
                  {r.available ? (
                    <div className="runtime-path" title={r.path || ''}>
                      <code>{r.path}</code>
                    </div>
                  ) : (
                    <div className="muted small">{r.hint}</div>
                  )}
                </div>
              </div>
            ))}
          </div>
          {missingRuntimes.length > 0 && (
            <div className="form-hint" style={{ marginTop: 12 }}>
              缺少运行时的配方仍可分发配置，但对应 MCP 服务器在安装这些工具前无法启动。
            </div>
          )}
        </section>

        <section className="card">
          <div className="card-head">
            <h3>最近动态</h3>
            <Link to="/history" className="link-more">
              全部记录 <Icon name="chevronRight" size={13} />
            </Link>
          </div>
          {auditQ.data?.items.length === 0 && <div className="empty-inline">还没有分发或变更记录。从「MCP 市场」分发第一个服务器吧。</div>}
          <div className="audit-list">
            {auditQ.data?.items.map((e) => (
              <div key={e.id} className="audit-item">
                <span className={`audit-dot ${e.ok ? 'ok' : 'bad'}`} />
                <div className="grow">
                  <div className="audit-title">
                    <span className="chip chip-kind">{AUDIT_KIND_LABELS[e.kind] || e.kind}</span>
                    {e.title}
                  </div>
                  {e.detail && <div className="muted small audit-detail">{e.detail}</div>}
                </div>
                <span className="muted small nowrap">{fmtTimeShort(e.ts)}</span>
              </div>
            ))}
          </div>
        </section>
      </div>

      <section className="card">
        <div className="card-head">
          <h3>市场推荐</h3>
          <Link to="/market" className="link-more">
            浏览全部 {stats?.recipes ?? ''} 个配方 <Icon name="chevronRight" size={13} />
          </Link>
        </div>
        {recQ.isError && <div className="error-text">加载失败：{errorMessage(recQ.error)}</div>}
        <div className="rec-grid">
          {recQ.data?.items.map((it) => (
            <div key={it.id} className={`rec-card ${it.installed ? 'installed' : ''}`} onClick={() => setDetailId(it.id)}>
              <div className="rec-head">
                <CategoryIcon name={it.name} seed={it.id} size={38} />
                <div className="grow">
                  <div className="rec-name">{it.name}</div>
                  <div className="rec-sub">
                    v{it.version} · {it.toolsCount} 个工具
                  </div>
                </div>
                <TrustTag trust={it.trust} labels={recQ.data?.labels} />
              </div>
              <div className="rec-summary">{it.summary}</div>
              <div className="rec-foot">
                <div className="row gap6 wrap">
                  {(it.categories || []).slice(0, 2).map((c) => (
                    <span key={c} className="chip chip-cat">
                      {recQ.data?.labels.categories?.[c] || c}
                    </span>
                  ))}
                  {it.installed && <span className="chip chip-installed">已分发 · {it.installedTargets.length} 个目标</span>}
                  {!it.runnable && it.platformsOk && <span className="chip chip-warn">缺少运行时</span>}
                </div>
                <Button
                  type="text"
                  onClick={(e) => {
                    e?.stopPropagation();
                    openWizard({ recipeId: it.id });
                  }}
                >
                  {it.installed ? '追加分发' : '分发'}
                </Button>
              </div>
            </div>
          ))}
        </div>
      </section>

      <RecipeDrawer recipeId={detailId} onClose={() => setDetailId(null)} />
    </div>
  );
}

function StatCard({
  icon,
  tone,
  label,
  value,
  hint,
  onClick,
}: {
  icon: string;
  tone: string;
  label: string;
  value: number;
  hint: string;
  onClick?: () => void;
}) {
  return (
    <button type="button" className={`stat-card tone-${tone}`} onClick={onClick}>
      <div className="stat-icon">
        <Icon name={icon} size={20} />
      </div>
      <div className="stat-body">
        <div className="stat-label">{label}</div>
        <div className="stat-value">{value}</div>
        <div className="stat-hint">{hint}</div>
      </div>
    </button>
  );
}
