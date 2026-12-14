import React, { useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Modal, Pagination, TabPanel, Tabs } from 'tea-component';
import { useNavigate } from 'react-router-dom';
import { call, errorMessage } from '../api';
import type { AuditEvent, SnapshotDiff, SnapshotMeta } from '../types';
import { AUDIT_KIND_LABELS, ConfirmModal, DiffView, Icon, REASON_LABELS, fmtBytes, fmtTime, fmtTimeShort, shortPath } from '../ui';
import { toast, toastError } from '../store';
import { useWizard } from '../store';

export function History() {
  const [tab, setTab] = useState('snapshots');
  return (
    <div className="page history">
      <div className="card history-card">
        <Tabs
          tabs={[
            { id: 'snapshots', label: '快照备份' },
            { id: 'audit', label: '审计日志' },
          ]}
          activeId={tab}
          onActive={(t) => setTab(t.id)}
        >
          <TabPanel id="snapshots">
            <SnapshotsTab />
          </TabPanel>
          <TabPanel id="audit">
            <AuditTab />
          </TabPanel>
        </Tabs>
      </div>
    </div>
  );
}

// ---------- 快照 ----------

function SnapshotsTab() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const openWizard = useWizard((s) => s.openWizard);
  const [diff, setDiff] = useState<SnapshotDiff | null>(null);
  const [diffLoading, setDiffLoading] = useState<string | null>(null);
  const [restoreTarget, setRestoreTarget] = useState<SnapshotMeta | null>(null);
  const [restoring, setRestoring] = useState(false);

  const snapQ = useQuery({
    queryKey: ['snapshots'],
    queryFn: () => call<{ items: SnapshotMeta[]; total: number }>('snapshots_list'),
  });
  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<{ app: { home: string } }>('bootstrap'),
  });
  const home = boot.data?.app.home;

  const openDiff = async (id: string) => {
    setDiffLoading(id);
    try {
      const d = await call<SnapshotDiff>('snapshots_diff', { id });
      setDiff(d);
    } catch (e) {
      toastError(e, '读取快照差异失败');
    } finally {
      setDiffLoading(null);
    }
  };

  const doRestore = async () => {
    if (!restoreTarget) return;
    setRestoring(true);
    try {
      const r = await call<{ id: string; path: string; restored: boolean; preRestoreSnapshotId?: string | null }>('snapshots_restore', {
        id: restoreTarget.id,
      });
      toast('success', `已恢复快照到 ${r.path}`);
      setRestoreTarget(null);
      qc.invalidateQueries();
    } catch (e) {
      toastError(e, '恢复快照失败');
    } finally {
      setRestoring(false);
    }
  };

  const items = snapQ.data?.items || [];

  return (
    <div className="snapshots-tab">
      <div className="tab-intro">
        <div>
          <div className="tab-intro-title">每次写入 Agent 配置文件前，MCPhub 都会自动保存一份原文件快照。</div>
          <div className="muted small">
            快照保存在本地数据目录；可以对比当前文件与快照的差异，或一键恢复（恢复前会再次备份当前文件）。最多保留最近 200 份。
          </div>
        </div>
      </div>

      {snapQ.isLoading && <div className="muted pad">正在加载快照…</div>}
      {snapQ.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载快照失败：{errorMessage(snapQ.error)}</div>
        </div>
      )}
      {snapQ.data && items.length === 0 && (
        <div className="empty-state">
          <div className="empty-icon">
            <Icon name="history" size={28} />
          </div>
          <div className="empty-title">还没有快照</div>
          <div className="muted">分发、移除、禁用或处理漂移时，会在此处留下可恢复的备份。</div>
          <Button type="primary" onClick={() => navigate('/market')}>
            去市场分发
          </Button>
        </div>
      )}

      {items.length > 0 && (
        <div className="table-scroll">
          <table className="simple-table snapshots-table">
            <thead>
              <tr>
                <th style={{ width: 150 }}>时间</th>
                <th style={{ width: 110 }}>原因</th>
                <th>目标</th>
                <th>配置文件</th>
                <th style={{ width: 120 }}>原文件状态</th>
                <th style={{ width: 90 }}>大小</th>
                <th style={{ width: 150 }}>操作</th>
              </tr>
            </thead>
            <tbody>
              {items.map((s) => (
                <tr key={s.id} className={s.available === false ? 'row-muted' : ''}>
                  <td>
                    <div className="nowrap">{fmtTime(s.createdAt)}</div>
                    <code className="muted small">{s.id.slice(0, 8)}</code>
                  </td>
                  <td>
                    <span className="chip chip-kind">{REASON_LABELS[s.reason] || s.reason}</span>
                  </td>
                  <td>
                    <div className="target-name-sm">{s.label || s.agentName || s.agentId}</div>
                    <div className="muted small">
                      {s.scope === 'project' && s.workspace ? s.workspace.split(/[\\/]/).filter(Boolean).pop() : s.scope === 'user' ? '用户级' : ''}
                    </div>
                  </td>
                  <td>
                    <div className="snap-path" title={s.path}>
                      <code>{shortPath(s.path, home, 42)}</code>
                    </div>
                  </td>
                  <td>
                    {s.existedBefore ? (
                      <span className="meta-pill">文件已存在</span>
                    ) : (
                      <span className="meta-pill muted">写入前不存在</span>
                    )}
                  </td>
                  <td className="nowrap">{fmtBytes(s.size)}</td>
                  <td>
                    <div className="row gap6">
                      <Button type="link" loading={diffLoading === s.id} disabled={s.available === false} onClick={() => openDiff(s.id)}>
                        差异
                      </Button>
                      <Button type="link" disabled={s.available === false} onClick={() => setRestoreTarget(s)}>
                        恢复
                      </Button>
                      {s.instanceId && (
                        <Button
                          type="link"
                          title="基于此快照对应的实例重新打开分发向导"
                          onClick={() => openWizard({ instanceId: s.instanceId! })}
                        >
                          重新分发
                        </Button>
                      )}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {diff && (
        <Modal visible caption={`快照差异 · ${fmtTime(diff.meta.createdAt)}`} size="l" onClose={() => setDiff(null)}>
          <Modal.Body>
            <div className="diff-modal">
              <div className="kv-list">
                <div className="kv-row">
                  <span className="kv-k">目标文件</span>
                  <span className="kv-v">
                    <code>{diff.path}</code>
                    {!diff.currentExists && <span className="chip chip-warn" style={{ marginLeft: 8 }}>当前文件不存在</span>}
                  </span>
                </div>
                <div className="kv-row">
                  <span className="kv-k">快照信息</span>
                  <span className="kv-v">
                    {REASON_LABELS[diff.meta.reason] || diff.meta.reason} · {fmtTime(diff.meta.createdAt)} ·{' '}
                    {diff.meta.existedBefore ? `${fmtBytes(diff.meta.size)}` : '写入前文件不存在'}
                  </span>
                </div>
              </div>
              <div className="diff-legend">
                <span>
                  <span className="diff-chip diff-chip-add">+</span> 恢复到该快照后会新增的行
                </span>
                <span>
                  <span className="diff-chip diff-chip-del">-</span> 恢复后会移除的行
                </span>
                <span className="muted">（差异方向：当前文件 → 快照内容）</span>
              </div>
              {diff.identical ? (
                <div className="diff-empty">当前文件与该快照完全一致，无需恢复。</div>
              ) : (
                <DiffView lines={diff.diff} emptyText="无差异" />
              )}
            </div>
          </Modal.Body>
          <Modal.Footer>
            <div className="row gap8 end">
              <Button onClick={() => setDiff(null)}>关闭</Button>
              <Button
                type="primary"
                disabled={diff.identical}
                onClick={() => {
                  const meta = diff.meta;
                  setDiff(null);
                  setRestoreTarget(meta);
                }}
              >
                恢复到此快照…
              </Button>
            </div>
          </Modal.Footer>
        </Modal>
      )}

      <ConfirmModal
        visible={restoreTarget !== null}
        title="恢复快照？"
        confirmText="确认恢复"
        loading={restoring}
        message={
          restoreTarget && (
            <div>
              <p>
                将把 <code>{restoreTarget.path}</code> 恢复为 {fmtTime(restoreTarget.createdAt)} 的快照内容。
              </p>
              <p className="muted small">
                恢复前会先把当前文件另存为「恢复前备份」快照；若当前文件不存在则直接写入。恢复后相关绑定状态会重新计算，可能需要重新分发。
              </p>
            </div>
          )
        }
        onClose={() => setRestoreTarget(null)}
        onConfirm={doRestore}
      />
    </div>
  );
}

// ---------- 审计日志 ----------

const PAGE_SIZE = 20;

function AuditTab() {
  const [page, setPage] = useState(1);
  const q = useQuery({
    queryKey: ['audit', 'page', page],
    queryFn: () => call<{ items: AuditEvent[]; total: number }>('audit_list', { limit: PAGE_SIZE, offset: (page - 1) * PAGE_SIZE }),
  });

  const items = q.data?.items || [];
  const total = q.data?.total || 0;

  return (
    <div className="audit-tab">
      <div className="tab-intro">
        <div>
          <div className="tab-intro-title">所有通过 MCPhub 执行的分发、移除、漂移处理、恢复与配置变更都会记录在此。</div>
          <div className="muted small">最多保留最近 500 条，仅保存在本地数据目录。</div>
        </div>
      </div>

      {q.isLoading && <div className="muted pad">正在加载审计日志…</div>}
      {q.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载审计日志失败：{errorMessage(q.error)}</div>
        </div>
      )}
      {q.data && items.length === 0 && <div className="empty-inline">还没有审计记录。</div>}

      {items.length > 0 && (
        <div className="table-scroll">
          <table className="simple-table audit-table">
            <thead>
              <tr>
                <th style={{ width: 150 }}>时间</th>
                <th style={{ width: 96 }}>类型</th>
                <th>事件</th>
                <th>详情</th>
                <th style={{ width: 70 }}>结果</th>
              </tr>
            </thead>
            <tbody>
              {items.map((e) => (
                <tr key={e.id} className={!e.ok ? 'row-error' : ''}>
                  <td className="nowrap">{fmtTime(e.ts)}</td>
                  <td>
                    <span className="chip chip-kind">{AUDIT_KIND_LABELS[e.kind] || e.kind}</span>
                  </td>
                  <td>
                    <div className="audit-ev-title">{e.title}</div>
                    {e.path && (
                      <code className="muted small" title={e.path}>
                        {e.path}
                      </code>
                    )}
                  </td>
                  <td>
                    <span className="muted">{e.detail || '—'}</span>
                  </td>
                  <td>
                    {e.ok ? <span className="ok-text">成功</span> : <span className="bad-text">失败</span>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {total > PAGE_SIZE && (
        <div className="history-pagination">
          <Pagination
            recordCount={total}
            pageIndex={page}
            pageSize={PAGE_SIZE}
            pageSizeVisible={false}
            pageSizeOptions={[PAGE_SIZE]}
            onPagingChange={(info) => {
              if (info.pageIndex) setPage(info.pageIndex);
            }}
          />
        </div>
      )}
    </div>
  );
}
