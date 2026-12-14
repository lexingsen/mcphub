import React, { useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Checkbox, Input } from 'tea-component';
import { call, errorMessage } from '../api';
import type { AgentInfo, Bootstrap } from '../types';
import { toast, toastError, useServer } from '../store';
import { ConfirmModal, Icon, PathPicker, fmtTime, shortPath } from '../ui';

export function SettingsPage() {
  const qc = useQueryClient();
  const setStopped = useServer((s) => s.setStopped);

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
  });

  const settings = boot.data?.settings;
  const app = boot.data?.app;

  // ---------- 通用设置 ----------
  const [healthTimeout, setHealthTimeout] = useState('15');
  const [defaultPath, setDefaultPath] = useState('');
  const [autoCheck, setAutoCheck] = useState(true);
  const [savingGeneral, setSavingGeneral] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);

  useEffect(() => {
    if (settings) {
      setHealthTimeout(String(settings.healthTimeoutSec));
      setDefaultPath(settings.defaultProjectPath || '');
      setAutoCheck(settings.autoCheckUpdates);
    }
  }, [settings?.healthTimeoutSec, settings?.defaultProjectPath, settings?.autoCheckUpdates]);

  const saveGeneral = async () => {
    const t = Number(healthTimeout);
    if (!Number.isInteger(t) || t < 3 || t > 120) {
      toast('error', '健康检查超时需为 3–120 之间的整数（秒）');
      return;
    }
    setSavingGeneral(true);
    try {
      await call('settings_update', {
        healthTimeoutSec: t,
        defaultProjectPath: defaultPath.trim() || null,
        autoCheckUpdates: autoCheck,
      });
      toast('success', '通用设置已保存');
      qc.invalidateQueries({ queryKey: ['bootstrap'] });
    } catch (e) {
      toastError(e, '保存失败');
    } finally {
      setSavingGeneral(false);
    }
  };

  const checkUpdate = async () => {
    try {
      const r = await call<{ current: string; latest: string; updateAvailable: boolean; note?: string }>('update_check', {});
      toast('info', r.note || (r.updateAvailable ? `发现新版本 ${r.latest}` : '当前已是最新版本'));
    } catch (e) {
      toastError(e);
    }
  };

  return (
    <div className="page settings">
      {boot.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载设置失败：{errorMessage(boot.error)}</div>
        </div>
      )}

      {/* 通用 */}
      <section className="card settings-card">
        <div className="card-head">
          <h3>通用设置</h3>
        </div>
        <div className="settings-grid">
          <div className="form-row">
            <label className="form-label">健康检查超时（秒）</label>
            <Input value={healthTimeout} onChange={(v) => setHealthTimeout(v.replace(/[^\d]/g, ''))} placeholder="3 – 120" />
            <div className="form-hint">对单个 MCP 服务器执行启动 / 连接与工具列表请求的最长等待时间，取值范围 3–120。</div>
          </div>

          <div className="form-row">
            <label className="form-label">默认项目目录</label>
            <div className="row gap8">
              <div className="grow">
                <Input
                  value={defaultPath}
                  onChange={(v) => setDefaultPath(v)}
                  placeholder="可选：项目级分发时默认填入的工作区目录"
                />
              </div>
              <Button onClick={() => setPickerOpen(true)}>浏览…</Button>
              {defaultPath && <Button onClick={() => setDefaultPath('')}>清除</Button>}
            </div>
            <div className="form-hint">用于「分发向导」中项目级目标的默认值，以及目录浏览器（<code>fs_list_dirs</code>）的初始位置。</div>
          </div>

          <div className="form-row">
            <label className="form-label">外观主题</label>
            <div className="theme-fixed">
              <span className="theme-swatch" />
              <span>浅色主题</span>
              <span className="muted small">当前版本仅提供浅色主题（深色主题将在后续版本提供）。</span>
            </div>
          </div>

          <div className="form-row">
            <label className="form-label">更新检查</label>
            <div className="row gap10 wrap">
              <Checkbox value={autoCheck} onChange={(v) => setAutoCheck(v)}>
                启动时自动检查更新
              </Checkbox>
              <Button onClick={checkUpdate}>立即检查</Button>
            </div>
            <div className="form-hint">当前为本地构建版本，未接入更新通道；该选项仅为后续版本预留。</div>
          </div>
        </div>
        <div className="settings-foot">
          <Button type="primary" loading={savingGeneral} onClick={saveGeneral}>
            保存通用设置
          </Button>
        </div>
      </section>

      {/* Agent 配置路径 */}
      {boot.data && <AgentPathsCard agents={boot.data.agents} home={app?.home} />}

      {/* 本地服务 */}
      <section className="card settings-card">
        <div className="card-head">
          <h3>本地服务</h3>
          <span className="chip chip-ok">运行中</span>
        </div>
        <div className="kv-list settings-kv">
          <div className="kv-row">
            <span className="kv-k">访问地址</span>
            <span className="kv-v">
              <code>{window.location.origin}</code>
              <span className="muted small" style={{ marginLeft: 8 }}>仅监听本机回环地址，不对外网开放</span>
            </span>
          </div>
          <div className="kv-row">
            <span className="kv-k">版本</span>
            <span className="kv-v">
              {app?.name} v{app?.version}
            </span>
          </div>
          <div className="kv-row">
            <span className="kv-k">系统 / 架构</span>
            <span className="kv-v">
              {app?.os} / {app?.arch}
            </span>
          </div>
          <div className="kv-row">
            <span className="kv-k">数据目录</span>
            <span className="kv-v">
              <code>{app?.dataDir}</code>
            </span>
          </div>
          <div className="kv-row">
            <span className="kv-k">Agent 主目录</span>
            <span className="kv-v">
              <code>{app?.home}</code>
            </span>
          </div>
          <div className="kv-row">
            <span className="kv-k">启动时间</span>
            <span className="kv-v">{app ? fmtTime(Math.floor(app.startedAt / 1000)) : '—'}</span>
          </div>
          <div className="kv-row">
            <span className="kv-k">访问令牌</span>
            <span className="kv-v">
              每次启动随机生成，仅显示在启动终端中；浏览器通过 HttpOnly Cookie 保持会话，写操作需要 CSRF 令牌。
            </span>
          </div>
        </div>
        <div className="settings-foot">
          <StopServerButton onStopped={() => setStopped(true)} />
        </div>
      </section>

      {/* 关于 */}
      <section className="card settings-card">
        <div className="card-head">
          <h3>关于 MCPhub</h3>
          <span className="muted small">v{app?.version}</span>
        </div>
        <p className="about-lead">
          MCPhub 是一个本地优先的 MCP 市场与多 Code Agent 分发中心：用统一的配方描述 MCP 服务器，一次预览、确认后安全写入各 Agent 的配置文件，并持续检测漂移、备份与恢复。
        </p>
        <div className="about-list">
          <div className="about-item">
            <b>市场目录</b>：内置 15 个精选配方并打包进单一可执行文件，可离线使用；可通过环境变量 <code>MCPHUB_CATALOG_DIR</code> 指向本地目录加载自定义配方。
          </div>
          <div className="about-item">
            <b>数据存储</b>：当前版本使用本地数据目录下的 <code>state.json</code>（原子写入）保存实例、绑定、快照索引与审计日志；配方密钥也保存在该文件中，请限制对该目录的访问。后续版本计划迁移到 SQLite 并接入系统密钥链。
          </div>
          <div className="about-item">
            <b>格式保留</b>：JSON / JSONC 配置采用保留注释、未知字段、缩进与换行的定点编辑；Codex 的 TOML 配置使用格式保留编辑器写入。Codex 目前仅支持 stdio 变体。
          </div>
          <div className="about-item">
            <b>能力差异</b>：Cline 与 OpenCode 支持就地启用 / 禁用；Claude Code 支持 <code>{'${VAR}'}</code> 引用语法，Cursor 支持 <code>{'${env:VAR}'}</code>，其余 Agent 会展开为实际值或提示无法分发。
          </div>
          <div className="about-item">
            <b>体检</b>：真实执行 MCP 握手（initialize → tools/list），stdio 启动进程、HTTP 使用 Streamable HTTP；不会修改任何 Agent 配置文件。
          </div>
        </div>
        <div className="settings-foot">
          <Button onClick={checkUpdate}>检查更新</Button>
        </div>
      </section>

      <PathPicker
        visible={pickerOpen}
        initialPath={defaultPath || null}
        title="选择默认项目目录"
        onClose={() => setPickerOpen(false)}
        onPick={(p) => {
          setDefaultPath(p);
          setPickerOpen(false);
        }}
      />
    </div>
  );
}

function StopServerButton({ onStopped }: { onStopped: () => void }) {
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);

  const stop = async () => {
    setBusy(true);
    try {
      await call('server_shutdown', {});
      setConfirm(false);
      toast('info', '本地服务已停止');
      onStopped();
    } catch (e) {
      toastError(e, '停止服务失败');
      setBusy(false);
    }
  };

  return (
    <>
      <Button type="error" onClick={() => setConfirm(true)}>
        停止本地服务
      </Button>
      <ConfirmModal
        visible={confirm}
        title="停止本地服务？"
        danger
        confirmText="停止服务"
        loading={busy}
        message={
          <div>
            <p>停止后当前页面将无法继续操作，需要重新在终端运行 <code>mcphub</code> 并打开新的访问链接。</p>
            <p className="muted small">已写入的 Agent 配置与本地数据不受影响。</p>
          </div>
        }
        onClose={() => setConfirm(false)}
        onConfirm={stop}
      />
    </>
  );
}

function AgentPathsCard({ agents, home }: { agents: AgentInfo[]; home?: string }) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState<string | null>(null);
  const [draft, setDraft] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const [rescanning, setRescanning] = useState(false);

  const refresh = () => qc.invalidateQueries({ queryKey: ['bootstrap'] });

  const rescan = async () => {
    setRescanning(true);
    try {
      await call('agents_rescan', {});
      await refresh();
      toast('success', '已重新扫描 Agent 配置');
    } catch (e) {
      toastError(e);
    } finally {
      setRescanning(false);
    }
  };

  const savePath = async (a: AgentInfo, path: string | null) => {
    setBusy(a.id);
    try {
      await call('agents_set_path', { agentId: a.id, scope: 'user', path });
      toast('success', path ? `已更新 ${a.name} 的用户级配置路径` : `已恢复 ${a.name} 的默认路径`);
      setEditing(null);
      await refresh();
    } catch (e) {
      toastError(e, '保存路径失败');
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className="card settings-card">
      <div className="card-head">
        <h3>Agent 配置路径</h3>
        <Button loading={rescanning} onClick={rescan}>
          重新扫描
        </Button>
      </div>
      <div className="muted small" style={{ marginBottom: 12 }}>
        MCPhub 默认使用各 Agent 的标准用户级配置路径，并支持为每个 Agent 单独覆盖（例如配置目录被迁移到自定义位置时）。项目级配置文件固定写入工作区目录，路径不可覆盖。
      </div>
      <div className="agent-path-list">
        {agents.map((a) => {
          const isEditing = editing === a.id;
          return (
            <div key={a.id} className="agent-path-row">
              <div className="agent-path-main">
                <div className="agent-path-head">
                  <span className="target-name">{a.name}</span>
                  <span className="muted small">{a.vendor}</span>
                  <span className="chip chip-format">{a.format.toUpperCase()}</span>
                  {a.detected ? (
                    <span className="chip chip-detected">已检测到</span>
                  ) : (
                    <span className="chip chip-muted">未检测到</span>
                  )}
                  {a.supportsDisable && <span className="chip chip-kind">支持禁用</span>}
                  {a.envRefSyntax && (
                    <span className="chip chip-kind" title="支持在配置中写入环境变量引用，而不是展开后的值">
                      环境变量引用
                    </span>
                  )}
                  {a.userPathOverride && <span className="chip chip-warn">已自定义路径</span>}
                </div>
                <div className="agent-path-scopes">
                  <span className="muted small">
                    作用域：{a.supportsUserScope ? '用户级' : ''}
                    {a.supportsUserScope && a.supportsProjectScope ? ' + ' : ''}
                    {a.supportsProjectScope ? '项目级' : ''} · 配置提示：{a.configHint}
                  </span>
                </div>

                {isEditing ? (
                  <div className="agent-path-edit">
                    <Input
                      value={draft}
                      onChange={(v) => setDraft(v)}
                      placeholder="请输入绝对路径（文件位置），留空恢复默认"
                      onPressEnter={() => savePath(a, draft.trim() || null)}
                    />
                    <div className="row gap8">
                      <Button type="primary" loading={busy === a.id} onClick={() => savePath(a, draft.trim() || null)}>
                        保存
                      </Button>
                      <Button onClick={() => setEditing(null)}>取消</Button>
                      {a.userPathOverride && (
                        <Button loading={busy === a.id} onClick={() => savePath(a, null)}>
                          恢复默认
                        </Button>
                      )}
                    </div>
                    <div className="form-hint">必须是绝对路径；上级目录需已存在。留空保存等同于恢复默认路径。</div>
                  </div>
                ) : (
                  <div className="agent-path-current">
                    <code title={a.userPath || ''}>{shortPath(a.userPath, home, 72) || '—'}</code>
                    <div className="row gap6">
                      <Button
                        type="link"
                        onClick={() => {
                          setEditing(a.id);
                          setDraft(a.userPathOverride || a.userPath || '');
                        }}
                      >
                        修改路径
                      </Button>
                      {a.userPathOverride && (
                        <Button type="link" loading={busy === a.id} onClick={() => savePath(a, null)}>
                          恢复默认
                        </Button>
                      )}
                    </div>
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
