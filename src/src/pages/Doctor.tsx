import React, { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button } from 'tea-component';
import { useNavigate } from 'react-router-dom';
import { call, errorMessage } from '../api';
import type { Bootstrap, HealthResult, InstanceView } from '../types';
import { CategoryIcon, Icon, TransportChip, fmtTimeShort } from '../ui';
import { toast, toastError } from '../store';

function estimateTokens(r: HealthResult): number {
  let chars = 0;
  for (const t of r.tools) chars += t.name.length + (t.description || '').length + 16;
  return Math.ceil(chars / 4);
}

export function Doctor() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const [results, setResults] = useState<Record<string, HealthResult>>({});
  const [checkingOne, setCheckingOne] = useState<string | null>(null);
  const [checkingAll, setCheckingAll] = useState(false);
  const [checkedAt, setCheckedAt] = useState<number | null>(null);
  const [rescans, setRescans] = useState(false);

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
  });
  const instQ = useQuery({
    queryKey: ['instances'],
    queryFn: () => call<{ items: InstanceView[]; total: number }>('instances_list'),
  });

  const instances = instQ.data?.items || [];
  const runtimes = boot.data?.runtimes || [];
  const missingRuntimes = runtimes.filter((r) => !r.available);

  const summary = useMemo(() => {
    const list = instances.map((i) => results[i.id]).filter(Boolean) as HealthResult[];
    const ok = list.filter((r) => r.status === 'ok').length;
    const error = list.length - ok;
    const tokens = list.reduce((n, r) => n + (r.status === 'ok' ? estimateTokens(r) : 0), 0);
    return { checked: list.length, ok, error, tokens };
  }, [instances, results]);

  const runAll = async () => {
    if (instances.length === 0) return;
    setCheckingAll(true);
    try {
      const r = await call<{ results: HealthResult[]; checkedAt: number }>('health_check_all', {});
      setResults((prev) => {
        const next = { ...prev };
        r.results.forEach((x) => (next[x.instanceId] = x));
        return next;
      });
      setCheckedAt(r.checkedAt);
      const ok = r.results.filter((x) => x.status === 'ok').length;
      const fail = r.results.length - ok;
      if (fail === 0) toast('success', `体检完成：${ok} 个实例全部正常`);
      else toast('warning', `体检完成：${ok} 个正常，${fail} 个失败`);
    } catch (e) {
      toastError(e, '体检失败');
    } finally {
      setCheckingAll(false);
    }
  };

  const runOne = async (id: string) => {
    setCheckingOne(id);
    try {
      const r = await call<HealthResult>('health_check', { instanceId: id });
      setResults((prev) => ({ ...prev, [id]: r }));
      setCheckedAt(Math.floor(Date.now() / 1000));
      if (r.status === 'ok') toast('success', `体检通过，发现 ${r.tools.length} 个工具`);
      else toast('error', `体检失败：${r.error || '未知错误'}`);
    } catch (e) {
      toastError(e, '体检失败');
    } finally {
      setCheckingOne(null);
    }
  };

  const rescan = async () => {
    setRescans(true);
    try {
      await call('agents_rescan', {});
      await qc.invalidateQueries({ queryKey: ['bootstrap'] });
      toast('info', '已重新检测运行时与 Agent');
    } catch (e) {
      toastError(e);
    } finally {
      setRescans(false);
    }
  };

  return (
    <div className="page doctor">
      <div className="page-actions card">
        <div className="page-actions-info">
          <div>
            <div className="doctor-lead">真实握手每个实例配置的 MCP 服务器，检查进程 / 网络连通性、协议版本与工具列表。</div>
            <div className="muted small">每次体检使用保存的凭据启动或连接服务器，不会修改任何 Agent 配置文件。超时时间可在「设置」中调整。</div>
          </div>
        </div>
        <div className="row gap8">
          <Button loading={rescans} onClick={rescan}>
            重新检测运行时
          </Button>
          <Button type="primary" loading={checkingAll} disabled={instances.length === 0} onClick={runAll}>
            运行全部体检{instances.length > 0 ? `（${instances.length}）` : ''}
          </Button>
        </div>
      </div>

      {boot.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>无法加载运行时信息：{errorMessage(boot.error)}</div>
        </div>
      )}

      <section className="card">
        <div className="card-head">
          <h3>运行时环境</h3>
          <span className="muted small">
            {boot.data?.app.os} / {boot.data?.app.arch}
          </span>
        </div>
        <div className="runtime-grid doctor-runtimes">
          {runtimes.map((r) => (
            <div key={r.name} className={`runtime-tile ${r.available ? 'ok' : 'missing'}`}>
              <div className="runtime-tile-head">
                <span className={`runtime-dot ${r.available ? 'ok' : 'bad'}`} />
                <span className="runtime-label">{r.label}</span>
                <span className={`chip ${r.available ? 'chip-ok' : 'chip-warn'}`}>{r.available ? '可用' : '未检测到'}</span>
              </div>
              {r.available ? (
                <code className="runtime-path-line" title={r.path || ''}>
                  {r.path}
                </code>
              ) : (
                <div className="muted small">{r.hint}</div>
              )}
            </div>
          ))}
        </div>
        {missingRuntimes.length > 0 && (
          <div className="alert-box alert-warning" style={{ marginTop: 14, marginBottom: 0 }}>
            <Icon name="alert" size={16} />
            <div>
              缺少运行时：{missingRuntimes.map((r) => r.label).join('、')}。依赖它们的实例体检会失败，请参考上方提示安装后点击「重新检测运行时」。
            </div>
          </div>
        )}
      </section>

      {summary.checked > 0 && (
        <section className="health-summary card">
          <div className="health-sum-item">
            <span className="health-sum-num">{summary.checked}</span>
            <span className="muted small">已体检实例</span>
          </div>
          <div className="health-sum-item">
            <span className="health-sum-num ok">{summary.ok}</span>
            <span className="muted small">通过</span>
          </div>
          <div className="health-sum-item">
            <span className={`health-sum-num ${summary.error > 0 ? 'bad' : ''}`}>{summary.error}</span>
            <span className="muted small">失败</span>
          </div>
          <div className="health-sum-item wide">
            <span className="health-sum-num">≈ {summary.tokens.toLocaleString()}</span>
            <span className="muted small">工具定义约占上下文 tokens（粗略估算，仅统计工具名称与描述）</span>
          </div>
          {checkedAt && <span className="muted small nowrap">最近体检：{fmtTimeShort(checkedAt)}</span>}
        </section>
      )}

      {instQ.isLoading && <div className="muted pad">正在加载实例…</div>}
      {instQ.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载实例失败：{errorMessage(instQ.error)}</div>
        </div>
      )}

      {instQ.data && instances.length === 0 && (
        <div className="empty-state card">
          <div className="empty-icon">
            <Icon name="doctor" size={28} />
          </div>
          <div className="empty-title">还没有可体检的实例</div>
          <div className="muted">先到「MCP 市场」分发一个 MCP 服务器，然后回到这里验证它能否正常启动并暴露工具。</div>
          <Button type="primary" onClick={() => navigate('/market')}>
            浏览 MCP 市场
          </Button>
        </div>
      )}

      <div className="health-cards">
        {instances.map((inst) => {
          const r = results[inst.id];
          const checking = checkingOne === inst.id || checkingAll;
          const tokens = r && r.status === 'ok' ? estimateTokens(r) : 0;
          return (
            <section key={inst.id} className={`card health-card ${r ? (r.status === 'ok' ? 'is-ok' : 'is-error') : ''}`}>
              <div className="health-head">
                <CategoryIcon name={inst.recipe?.name || inst.name} seed={inst.recipeId || inst.serverKey} size={42} />
                <div className="grow min0">
                  <div className="health-title-row">
                    <span className="health-name">{inst.name}</span>
                    <code className="key-code">{inst.serverKey}</code>
                    {inst.origin === 'adopted' ? (
                      <span className="chip chip-local">本地纳管</span>
                    ) : (
                      <span className="chip chip-ver">v{inst.recipeVersion}</span>
                    )}
                    {inst.recipe?.trust && <span className="chip chip-kind">{boot.data?.labels.trusts[inst.recipe.trust.level] || inst.recipe.trust.level}</span>}
                  </div>
                  <div className="muted small">
                    {inst.recipe?.summary || inst.customSpecSummary || '本地纳管条目'} · 已分发到 {inst.bindingCount} 个目标
                  </div>
                </div>
                <div className="health-head-actions">
                  {r && (
                    <span className={`state-badge tone-${r.status === 'ok' ? 'ok' : 'bad'}`}>
                      <Icon name={r.status === 'ok' ? 'check' : 'alert'} size={13} />
                      {r.status === 'ok' ? '体检通过' : '体检失败'}
                    </span>
                  )}
                  <Button loading={checking} onClick={() => runOne(inst.id)}>
                    {r ? '重新体检' : '开始体检'}
                  </Button>
                </div>
              </div>

              {!r && !checking && <div className="health-idle muted">尚未体检。点击「开始体检」验证该实例能否启动并完成 MCP 握手。</div>}
              {checking && !r && (
                <div className="health-idle">
                  <span className="spinner" /> <span className="muted">正在启动 / 连接服务器并进行 MCP 握手…</span>
                </div>
              )}

              {r && (
                <div className="health-result">
                  {r.status === 'ok' ? (
                    <>
                      <div className="health-metrics">
                        <div className="metric">
                          <span className="metric-k">服务器</span>
                          <span className="metric-v">
                            {r.serverInfo?.name || '—'}
                            {r.serverInfo?.version ? ` @ ${r.serverInfo.version}` : ''}
                          </span>
                        </div>
                        <div className="metric">
                          <span className="metric-k">延迟</span>
                          <span className="metric-v">{r.latencyMs} ms</span>
                        </div>
                        <div className="metric">
                          <span className="metric-k">协议版本</span>
                          <span className="metric-v">
                            <code>{r.protocolVersion || '—'}</code>
                          </span>
                        </div>
                        <div className="metric">
                          <span className="metric-k">工具数量</span>
                          <span className="metric-v">{r.tools.length}</span>
                        </div>
                        <div className="metric">
                          <span className="metric-k">上下文估算</span>
                          <span className="metric-v">≈ {tokens.toLocaleString()} tokens</span>
                        </div>
                        <div className="metric">
                          <span className="metric-k">体检时间</span>
                          <span className="metric-v">{fmtTimeShort(Math.floor(r.checkedAt / 1000))}</span>
                        </div>
                      </div>
                      {r.warning && (
                        <div className="alert-box alert-warning" style={{ marginBottom: 10 }}>
                          <Icon name="alert" size={16} />
                          <div>{r.warning}</div>
                        </div>
                      )}
                      {r.tools.length === 0 ? (
                        <div className="muted small">服务器握手成功，但没有返回任何工具。</div>
                      ) : (
                        <details className="tools-details" open={r.tools.length <= 10}>
                          <summary>查看暴露的工具（{r.tools.length}）</summary>
                          <div className="tool-chips">
                            {r.tools.map((t) => (
                              <div key={t.name} className="tool-chip" title={t.description}>
                                <code>{t.name}</code>
                                <span className="muted small">{t.description || '（无描述）'}</span>
                              </div>
                            ))}
                          </div>
                        </details>
                      )}
                    </>
                  ) : (
                    <div className="alert-box alert-error" style={{ marginBottom: 0 }}>
                      <Icon name="alert" size={16} />
                      <div>
                        <div>
                          <b>体检失败：</b>
                          {r.error}
                        </div>
                        <div className="muted small" style={{ marginTop: 4 }}>
                          检查运行时是否已安装、命令 / 地址是否正确、凭据是否有效；本地纳管条目使用的环境变量引用会在体检时从当前进程环境展开。
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
