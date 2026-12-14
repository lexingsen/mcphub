import React, { useMemo, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Input, Modal } from 'tea-component';
import { useNavigate } from 'react-router-dom';
import { call, errorMessage } from '../api';
import type { AgentInfo, Bootstrap, CellState, InstanceView, Matrix, MatrixCell, MatrixColumn, MatrixRow, ObservedItem } from '../types';
import { toast, toastError, useWizard, type PresetTarget } from '../store';
import {
  ActionBadge,
  CategoryIcon,
  ConfirmModal,
  Icon,
  StateBadge,
  fmtTimeShort,
  shortPath,
  stateMeta,
} from '../ui';

type CellRef = { instanceId: string; columnId: string };

export function Installed() {
  const qc = useQueryClient();
  const navigate = useNavigate();
  const openWizard = useWizard((s) => s.openWizard);

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
  });
  const matrixQ = useQuery({
    queryKey: ['matrix'],
    queryFn: () => call<Matrix>('bindings_refresh'),
  });

  const [cellRef, setCellRef] = useState<CellRef | null>(null);
  const [editInst, setEditInst] = useState<InstanceView | null>(null);
  const [uninstallInst, setUninstallInst] = useState<InstanceView | null>(null);
  const [adoptBusy, setAdoptBusy] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [showObserved, setShowObserved] = useState(true);

  const matrix = matrixQ.data;
  const home = boot.data?.app.home;
  const agents: AgentInfo[] = boot.data?.agents || [];
  const agentById = useMemo(() => {
    const m: Record<string, AgentInfo> = {};
    agents.forEach((a) => (m[a.id] = a));
    return m;
  }, [agents]);

  const refresh = () => {
    ['matrix', 'instances', 'bootstrap', 'snapshots', 'audit'].forEach((k) => qc.invalidateQueries({ queryKey: [k] }));
  };

  const columns = matrix?.columns || [];
  const userCols = columns.filter((c) => c.scope === 'user');
  const projectCols = columns.filter((c) => c.scope === 'project');
  const rows = matrix?.rows || [];
  const observed = matrix?.observed || [];

  const driftCount = rows.reduce(
    (n, r) => n + r.cells.filter((c) => c.state === 'drift' || c.state === 'missing' || c.state === 'error').length,
    0
  );

  // 当前打开的单元格
  const selRow: MatrixRow | undefined = cellRef ? rows.find((r) => r.instance.id === cellRef.instanceId) : undefined;
  const selCol: MatrixColumn | undefined = cellRef ? columns.find((c) => c.id === cellRef.columnId) : undefined;
  const selCell: MatrixCell | undefined = cellRef && selRow ? selRow.cells.find((c) => c.columnId === cellRef.columnId) : undefined;
  const selAgent = selCol ? agentById[selCol.agentId] : undefined;

  const runAction = async (okText: string, fn: () => Promise<any>, after?: () => void) => {
    setBusy(true);
    try {
      const r = await fn();
      toast('success', okText);
      refresh();
      after?.();
      return r;
    } catch (e) {
      toastError(e);
      return null;
    } finally {
      setBusy(false);
    }
  };

  const adopt = async (o: ObservedItem) => {
    const key = `${o.columnId}|${o.key}`;
    setAdoptBusy(key);
    try {
      await call('adopt_observed', { agentId: o.agentId, key: o.key, scope: o.scope, workspace: o.workspace });
      toast('success', `已纳管条目「${o.key}」`);
      refresh();
    } catch (e) {
      toastError(e, '纳管失败');
    } finally {
      setAdoptBusy(null);
    }
  };

  return (
    <div className="page installed">
      <div className="page-actions card">
        <div className="page-actions-info">
          <span className="pill-stat">
            <b>{rows.length}</b> 个实例
          </span>
          <span className="pill-stat">
            <b>{columns.length}</b> 个目标列
          </span>
          <span className={`pill-stat ${driftCount > 0 ? 'warn' : ''}`}>
            <b>{driftCount}</b> 个需处理
          </span>
          {observed.length > 0 && (
            <span className="pill-stat cyan">
              <b>{observed.length}</b> 个未纳管条目
            </span>
          )}
          {matrix && <span className="muted small">更新于 {fmtTimeShort(Math.floor(matrix.generatedAt / 1000))}</span>}
        </div>
        <div className="row gap8">
          <Button
            onClick={() =>
              runAction('已刷新矩阵', async () => {
                await call('agents_rescan', {});
              })
            }
            loading={matrixQ.isFetching}
          >
            重新扫描
          </Button>
          <Button type="primary" onClick={() => navigate('/market')}>
            去市场添加
          </Button>
        </div>
      </div>

      {matrixQ.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载分发矩阵失败：{errorMessage(matrixQ.error)}</div>
        </div>
      )}

      {!matrix && !matrixQ.isError && <div className="muted pad">正在读取各 Agent 配置文件…</div>}

      {matrix && rows.length === 0 && (
        <div className="empty-state card">
          <div className="empty-icon">
            <Icon name="grid" size={28} />
          </div>
          <div className="empty-title">还没有分发任何 MCP 服务器</div>
          <div className="muted">
            到「MCP 市场」挑选配方并分发到 Cursor、Claude Code、VS Code 等 Agent；已有的本地条目也可以在下方纳管。
          </div>
          <Button type="primary" onClick={() => navigate('/market')}>
            浏览 MCP 市场
          </Button>
        </div>
      )}

      {matrix && rows.length > 0 && (
        <div className="card matrix-card">
          <div className="card-head">
            <h3>分发矩阵</h3>
            <span className="muted small">行 = 实例，列 = Agent × 作用域；点击单元格查看详情或处理</span>
          </div>
          <div className="matrix-scroll">
            <table className="matrix-table">
              <thead>
                <tr className="matrix-group-row">
                  <th className="sticky-col" rowSpan={2}>
                    实例
                  </th>
                  {userCols.length > 0 && (
                    <th colSpan={userCols.length} className="group-th group-user">
                      用户级配置（全局生效）
                    </th>
                  )}
                  {projectCols.length > 0 && (
                    <th colSpan={projectCols.length} className="group-th group-project">
                      项目级配置
                    </th>
                  )}
                </tr>
                <tr>
                  {columns.map((c) => (
                    <th key={c.id} className={`matrix-col-th scope-${c.scope}`} title={`${c.label}\n${c.path}`}>
                      <div className="col-agent">{c.agentName}</div>
                      <div className="col-scope">
                        {c.scope === 'user' ? (
                          '用户级'
                        ) : (
                          <span title={c.workspace || ''}>
                            项目 · {c.workspace ? c.workspace.split(/[\\/]/).filter(Boolean).pop() : ''}
                          </span>
                        )}
                      </div>
                      <div className="col-path">
                        <span className={`file-dot ${c.fileExists ? 'exists' : ''}`} title={c.fileExists ? '配置文件已存在' : '配置文件尚未创建'} />
                        <span className="col-path-text">{shortPath(c.path, home, 22)}</span>
                      </div>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {rows.map((row) => {
                  const inst = row.instance;
                  return (
                    <tr key={inst.id}>
                      <td className="sticky-col instance-cell">
                        <div className="inst-head">
                          <CategoryIcon name={inst.recipe?.name || inst.name} seed={inst.recipeId || inst.serverKey} size={34} />
                          <div className="grow min0">
                            <div className="inst-name" title={inst.name}>
                              {inst.name}
                            </div>
                            <div className="inst-sub">
                              <code>{inst.serverKey}</code>
                              {inst.origin === 'adopted' ? (
                                <span className="chip chip-local">本地纳管</span>
                              ) : (
                                <span className="chip chip-ver">v{inst.recipeVersion}</span>
                              )}
                            </div>
                          </div>
                        </div>
                        {inst.inputs.length > 0 && (
                          <div className="inst-inputs">
                            {inst.inputs.map((iv) => (
                              <span key={iv.key} className="input-pill" title={`${iv.key}：${iv.mode === 'secret' ? '已保存的密钥' : iv.display}`}>
                                {iv.key}
                                {iv.mode === 'secret' && ' 🔒'}
                                {iv.mode === 'from_env' && ' ↗'}
                                {iv.hasValue && iv.mode !== 'secret' ? `=${iv.display}` : ''}
                                {!iv.hasValue && '='}
                              </span>
                            ))}
                          </div>
                        )}
                        {inst.notes && (
                          <div className="inst-notes" title={inst.notes}>
                            {inst.notes}
                          </div>
                        )}
                        <div className="inst-actions">
                          <button className="mini-btn" onClick={() => setEditInst(inst)} title="重命名或修改备注">
                            <Icon name="edit" size={13} /> 编辑
                          </button>
                          <button
                            className="mini-btn"
                            onClick={() => openWizard({ instanceId: inst.id })}
                            title="打开分发向导，编辑配置并分发到更多目标"
                          >
                            <Icon name="sparkles" size={13} /> 编辑并分发
                          </button>
                          <button className="mini-btn danger" onClick={() => setUninstallInst(inst)} title="从所有目标移除并删除实例">
                            <Icon name="trash" size={13} /> 卸载
                          </button>
                        </div>
                      </td>
                      {columns.map((col) => {
                        const cell = row.cells.find((c) => c.columnId === col.id) || {
                          columnId: col.id,
                          state: 'none' as CellState,
                          bindingId: null,
                          message: null,
                        };
                        const meta = stateMeta(cell.state);
                        const selected = cellRef && cellRef.instanceId === inst.id && cellRef.columnId === col.id;
                        return (
                          <td key={col.id} className={`matrix-cell-td state-${cell.state}`}>
                            <button
                              type="button"
                              className={`matrix-cell-btn tone-${meta.tone} ${cell.state === 'none' ? 'is-none' : ''} ${selected ? 'selected' : ''}`}
                              onClick={() => setCellRef({ instanceId: inst.id, columnId: col.id })}
                              title={cell.state === 'none' ? '分发到此目标' : meta.label + (cell.message ? `：${cell.message}` : '')}
                            >
                              <Icon name={cell.state === 'none' ? 'plus' : meta.icon} size={14} />
                              <span>{cell.state === 'none' ? '分发' : meta.label}</span>
                            </button>
                          </td>
                        );
                      })}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* 未纳管的本地条目 */}
      {matrix && (
        <div className="card observed-card">
          <div className="card-head">
            <h3>
              未纳管的本地条目
              {observed.length > 0 && <span className="count-badge">{observed.length}</span>}
            </h3>
            <div className="row gap8">
              <Button type="text" onClick={() => setShowObserved((v) => !v)}>
                {showObserved ? '收起' : '展开'}
              </Button>
            </div>
          </div>
          {showObserved && (
            <>
              <div className="muted small" style={{ marginBottom: 12 }}>
                这些 MCP 条目已存在于各 Agent 的配置文件中，但不由 MCPhub 管理。纳管后会创建本地实例与绑定，可参与漂移检测、快照备份与统一分发。
              </div>
              {observed.length === 0 ? (
                <div className="empty-inline">没有发现未纳管的条目（已扫描 {columns.length} 个目标位置）。</div>
              ) : (
                <div className="table-scroll">
                  <table className="simple-table">
                    <thead>
                      <tr>
                        <th>条目键名</th>
                        <th>来源目标</th>
                        <th>传输</th>
                        <th>启动命令 / 地址</th>
                        <th>配置文件</th>
                        <th style={{ width: 90 }}>操作</th>
                      </tr>
                    </thead>
                    <tbody>
                      {observed.map((o) => {
                        const key = `${o.columnId}|${o.key}`;
                        const col = columns.find((c) => c.id === o.columnId);
                        return (
                          <tr key={key}>
                            <td>
                              <code className="key-code">{o.key}</code>
                            </td>
                            <td>
                              <span className="target-name-sm">{col?.agentName || o.agentName}</span>
                              <div className="muted small">
                                {o.scope === 'user' ? '用户级' : `项目 · ${o.workspace ? o.workspace.split(/[\\/]/).filter(Boolean).pop() : ''}`}
                              </div>
                            </td>
                            <td>
                              <span className={`chip chip-transport chip-${o.transport}`}>{o.transport.toUpperCase()}</span>
                            </td>
                            <td>
                              <code className="summary-code" title={o.summary}>
                                {o.summary}
                              </code>
                            </td>
                            <td>
                              <code className="path-code" title={o.path}>
                                {shortPath(o.path, home, 34)}
                              </code>
                            </td>
                            <td>
                              <Button loading={adoptBusy === key} onClick={() => adopt(o)}>
                                纳管
                              </Button>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
        </div>
      )}

      {cellRef && selRow && selCol && selCell && (
        <CellModal
          key={`${cellRef.instanceId}|${cellRef.columnId}`}
          row={selRow}
          col={selCol}
          cell={selCell}
          supportsDisable={selAgent?.supportsDisable ?? false}
          home={home}
          busy={busy}
          onClose={() => setCellRef(null)}
          onEdit={() => {
            const preset: PresetTarget = { agentId: selCol.agentId, scope: selCol.scope, workspace: selCol.workspace };
            setCellRef(null);
            openWizard({ instanceId: selRow.instance.id, presetTarget: preset });
          }}
          onToggle={(enabled) =>
            runAction(enabled ? '已启用该绑定' : '已禁用该绑定', () => call('bindings_set_enabled', { bindingId: selCell.bindingId, enabled }))
          }
          onRemove={() =>
            runAction(
              '已移除绑定',
              async () => {
                const r = await call('bindings_remove', { bindingId: selCell.bindingId });
                if (!r.removed) {
                  const msg = r.result?.error?.message || '从配置文件移除条目失败';
                  throw new Error(msg);
                }
                return r;
              },
              () => setCellRef(null)
            )
          }
          onDrift={(action) =>
            runAction(
              action === 'overwrite' ? '已用 MCPhub 记录的配置覆盖目标文件' : action === 'adopt' ? '已采纳文件中的当前内容' : '已取消纳管（保留文件条目）',
              () => call('drift_resolve', { bindingId: selCell.bindingId, action }),
              () => setCellRef(null)
            )
          }
        />
      )}

      {editInst && (
        <EditInstanceModal
          instance={editInst}
          onClose={() => setEditInst(null)}
          onSaved={() => {
            setEditInst(null);
            refresh();
          }}
        />
      )}

      <ConfirmModal
        visible={uninstallInst !== null}
        title={uninstallInst ? `卸载实例「${uninstallInst.name}」？` : ''}
        danger
        confirmText="确认卸载"
        loading={busy}
        message={
          uninstallInst && (
            <div>
              <p>
                将从 <b>{uninstallInst.bindingCount}</b> 个目标的配置文件中移除条目 <code>{uninstallInst.serverKey}</code>，并删除该实例的 MCPhub 记录。
              </p>
              <p className="muted small">写入前会为每个被修改的配置文件创建快照，可在「历史与快照」中恢复。此操作不会卸载任何 npm / pip / Docker 包。</p>
            </div>
          )
        }
        onClose={() => setUninstallInst(null)}
        onConfirm={async () => {
          if (!uninstallInst) return;
          const target = uninstallInst;
          await runAction(
            '实例已卸载',
            async () => {
              const r = await call('instances_uninstall', { instanceId: target.id });
              if (r.failedCount > 0) {
                throw new Error(`有 ${r.failedCount} 个目标移除失败，实例已保留`);
              }
              return r;
            },
            () => setUninstallInst(null)
          );
        }}
      />
    </div>
  );
}

// ---------- 单元格详情 / 操作弹窗 ----------

function CellModal({
  row,
  col,
  cell,
  supportsDisable,
  home,
  busy,
  onClose,
  onEdit,
  onToggle,
  onRemove,
  onDrift,
}: {
  row: MatrixRow;
  col: MatrixColumn;
  cell: MatrixCell;
  supportsDisable: boolean;
  home?: string;
  busy: boolean;
  onClose: () => void;
  onEdit: () => void;
  onToggle: (enabled: boolean) => void;
  onRemove: () => void;
  onDrift: (action: 'overwrite' | 'adopt' | 'unmanage') => void;
}) {
  const [confirm, setConfirm] = useState<'remove' | 'overwrite' | 'unmanage' | null>(null);
  const inst = row.instance;
  const st = cell.state;

  const stateDesc: Record<CellState, string> = {
    none: '尚未把该实例分发到此目标。可以只向此目标分发，或打开向导同时选择其他目标。',
    synced: '目标配置文件中的条目与 MCPhub 记录的期望内容一致。',
    disabled: '该绑定已禁用：条目仍保留在配置文件中，但 Agent 不会启动它。',
    drift: '目标配置文件中的条目与 MCPhub 记录的期望内容不一致——可能被手动编辑或被其他工具修改。请选择处理方式。',
    missing: 'MCPhub 记录了这个绑定，但目标配置文件中已找不到该条目（可能被手动删除或文件被重建）。',
    error: cell.message ? `读取目标配置文件失败：${cell.message}` : '读取目标配置文件失败。',
  };

  const footer = (
    <div className="row gap8 end">
      <Button onClick={onClose}>关闭</Button>
    </div>
  );

  return (
    <Modal visible caption={`${inst.name} → ${col.label}`} size="auto" onClose={onClose}>
      <Modal.Body>
        <div className="cell-modal">
          <div className="cell-modal-state">
            <StateBadge state={st} />
            {cell.bindingId && <span className="muted small">绑定 ID：{cell.bindingId.slice(0, 8)}</span>}
          </div>
          <div className="cell-modal-desc">{stateDesc[st]}</div>

          <div className="kv-list">
            <div className="kv-row">
              <span className="kv-k">Agent</span>
              <span className="kv-v">
                {col.agentName} · {col.scope === 'user' ? '用户级' : `项目级（${col.workspace}）`}
              </span>
            </div>
            <div className="kv-row">
              <span className="kv-k">配置文件</span>
              <span className="kv-v">
                <code>{col.path}</code>
              </span>
            </div>
            <div className="kv-row">
              <span className="kv-k">服务器键名</span>
              <span className="kv-v">
                <code>{inst.serverKey}</code>
              </span>
            </div>
          </div>

          {st === 'none' && (
            <div className="cell-actions">
              <Button type="primary" onClick={onEdit}>
                分发到此目标
              </Button>
              <span className="muted small">将打开分发向导并预设此目标。</span>
            </div>
          )}

          {st === 'synced' && (
            <div className="cell-actions col">
              <div className="row gap8 wrap">
                <Button type="primary" onClick={onEdit}>
                  编辑并重新分发
                </Button>
                {supportsDisable ? (
                  <Button disabled={busy} onClick={() => onToggle(false)}>
                    禁用（保留条目）
                  </Button>
                ) : (
                  <span className="muted small self-center">该 Agent 不支持在配置中禁用服务器</span>
                )}
              </div>
              <div className="danger-zone">
                <Button type="text" disabled={busy} onClick={() => setConfirm('remove')}>
                  移除绑定…
                </Button>
              </div>
            </div>
          )}

          {st === 'disabled' && (
            <div className="cell-actions col">
              <div className="row gap8 wrap">
                <Button type="primary" disabled={busy} onClick={() => onToggle(true)}>
                  启用
                </Button>
                <Button onClick={onEdit}>编辑并重新分发</Button>
              </div>
              <div className="danger-zone">
                <Button type="text" disabled={busy} onClick={() => setConfirm('remove')}>
                  移除绑定…
                </Button>
              </div>
            </div>
          )}

          {(st === 'drift' || st === 'missing' || st === 'error') && (
            <div className="cell-actions col">
              {st === 'drift' && (
                <>
                  <div className="drift-options">
                    <div className="drift-option">
                      <div>
                        <div className="drift-title">覆盖为 MCPhub 记录的配置</div>
                        <div className="muted small">用期望内容重写该条目（写入前自动创建快照），适合手动改动并非有意的情况。</div>
                      </div>
                      <Button type="primary" disabled={busy} onClick={() => setConfirm('overwrite')}>
                        覆盖
                      </Button>
                    </div>
                    <div className="drift-option">
                      <div>
                        <div className="drift-title">采纳文件中的当前内容</div>
                        <div className="muted small">把文件里的条目作为新的期望配置，后续以它为准检测漂移。</div>
                      </div>
                      <Button disabled={busy} onClick={() => onDrift('adopt')}>
                        采纳
                      </Button>
                    </div>
                    <div className="drift-option">
                      <div>
                        <div className="drift-title">取消纳管</div>
                        <div className="muted small">删除 MCPhub 的绑定记录，配置文件中的条目保持不变。</div>
                      </div>
                      <Button disabled={busy} onClick={() => setConfirm('unmanage')}>
                        取消纳管
                      </Button>
                    </div>
                  </div>
                </>
              )}
              {st !== 'drift' && (
                <div className="row gap8 wrap">
                  <Button type="primary" onClick={onEdit}>
                    重新分发到该目标
                  </Button>
                </div>
              )}
              {cell.bindingId && (
                <div className="danger-zone">
                  <span className="muted small">
                    {st === 'missing' ? '找不到配置文件中的条目，移除绑定只会清理 MCPhub 记录。' : '也可以放弃该绑定：'}
                  </span>
                  <Button type="text" disabled={busy} onClick={() => setConfirm('remove')}>
                    移除绑定…
                  </Button>
                </div>
              )}
            </div>
          )}

          {confirm && (
            <div className="inline-confirm">
              <div className="inline-confirm-title">
                {confirm === 'remove'
                  ? '确认移除绑定？'
                  : confirm === 'overwrite'
                  ? '确认覆盖目标文件中的条目？'
                  : '确认取消纳管？'}
              </div>
              <div className="muted small">
                {confirm === 'remove'
                  ? 'MCPhub 会从目标配置文件中移除该条目，并删除绑定记录；原文件会先保存为快照。'
                  : confirm === 'overwrite'
                  ? '目标文件中的当前条目内容将被 MCPhub 记录的内容替换，原文件会先保存为快照。'
                  : '仅删除 MCPhub 的绑定记录，配置文件中的条目保持原样，之后会出现在「未纳管的本地条目」中。'}
              </div>
              <div className="row gap8" style={{ marginTop: 10 }}>
                <Button
                  type={confirm === 'unmanage' ? 'primary' : 'error'}
                  loading={busy}
                  onClick={() => {
                    if (confirm === 'remove') onRemove();
                    else if (confirm === 'overwrite') onDrift('overwrite');
                    else onDrift('unmanage');
                  }}
                >
                  确认
                </Button>
                <Button onClick={() => setConfirm(null)}>取消</Button>
              </div>
            </div>
          )}
        </div>
      </Modal.Body>
      <Modal.Footer>{footer}</Modal.Footer>
    </Modal>
  );
}

// ---------- 编辑实例名称 / 备注 ----------

function EditInstanceModal({
  instance,
  onClose,
  onSaved,
}: {
  instance: InstanceView;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [name, setName] = useState(instance.name);
  const [notes, setNotes] = useState(instance.notes || '');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (!name.trim()) {
      setErr('名称不能为空。');
      return;
    }
    setBusy(true);
    setErr('');
    try {
      await call('instances_save', { instanceId: instance.id, name: name.trim(), notes });
      toast('success', '已保存实例信息');
      onSaved();
    } catch (e) {
      setErr(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal visible caption="编辑实例信息" size="s" onClose={onClose}>
      <Modal.Body>
        <div className="form-section">
          <div className="form-row">
            <label className="form-label">
              显示名称 <span className="req">*</span>
            </label>
            <Input value={name} onChange={(v) => setName(v)} maxLength={80} />
          </div>
          <div className="form-row">
            <label className="form-label">备注</label>
            <Input.TextArea value={notes} onChange={(v) => setNotes(v)} rows={3} placeholder="可选：记录用途、负责人或凭据说明" />
          </div>
          <div className="form-hint">
            服务器键名 <code>{instance.serverKey}</code> 与配方输入不在此处修改；如需调整请使用「编辑并分发」。
          </div>
          {err && <div className="error-text">{err}</div>}
        </div>
      </Modal.Body>
      <Modal.Footer>
        <div className="row gap8 end">
          <Button onClick={onClose}>取消</Button>
          <Button type="primary" loading={busy} onClick={save}>
            保存
          </Button>
        </div>
      </Modal.Footer>
    </Modal>
  );
}
