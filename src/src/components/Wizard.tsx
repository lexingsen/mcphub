import React, { useEffect, useMemo, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Button, Checkbox, Drawer, Input, Select, Stepper } from 'tea-component';
import { useNavigate } from 'react-router-dom';
import { ApiError, call, errorCode, errorMessage } from '../api';
import { toast, useWizard } from '../store';
import type {
  AgentInfo,
  ApplyResult,
  Bootstrap,
  CatalogDetail,
  InputDecl,
  InputMode,
  InstanceView,
  Matrix,
  PreviewResult,
  Scope,
} from '../types';
import { ActionBadge, ConfirmModal, DiffView, Icon, JsonBlock, PathPicker, TransportChip, basename, shortPath } from '../ui';

type Stage = 'config' | 'targets' | 'preview' | 'result';

interface InputState {
  mode: InputMode;
  value: string;
}

interface ProjectTarget {
  agentId: string;
  workspace: string;
}

const KEY_RE = /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/;

const MODE_OPTIONS = [
  { value: 'plain', text: '直接填写' },
  { value: 'secret', text: '密钥（仅保存在本地数据目录）' },
  { value: 'from_env', text: '引用系统环境变量' },
];

export function Wizard() {
  const { open, seq, opts, closeWizard } = useWizard();
  const qc = useQueryClient();
  const navigate = useNavigate();

  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
    enabled: open,
  });
  const instQ = useQuery({
    queryKey: ['instances'],
    queryFn: () => call<{ items: InstanceView[]; total: number }>('instances_list'),
    enabled: open,
  });
  const matrixQ = useQuery({
    queryKey: ['matrix'],
    queryFn: () => call<Matrix>('bindings_refresh'),
    enabled: open,
  });

  const instForInit = opts.instanceId ? instQ.data?.items.find((i) => i.id === opts.instanceId) : undefined;
  const isAdopted = !!instForInit && instForInit.origin === 'adopted';
  const recipeId = isAdopted ? '' : opts.recipeId || instForInit?.recipeId || '';

  const detailQ = useQuery({
    queryKey: ['catalog', 'get', recipeId],
    queryFn: () => call<CatalogDetail>('catalog_get', { id: recipeId }),
    enabled: open && !!recipeId,
  });

  const [stage, setStage] = useState<Stage>('config');
  const [name, setName] = useState('');
  const [serverKey, setServerKey] = useState('');
  const [variantId, setVariantId] = useState('');
  const [inputs, setInputs] = useState<Record<string, InputState>>({});
  const [savedSecrets, setSavedSecrets] = useState<Record<string, boolean>>({});
  const [userAgents, setUserAgents] = useState<Set<string>>(new Set());
  const [projectTargets, setProjectTargets] = useState<ProjectTarget[]>([]);
  const [configError, setConfigError] = useState('');
  const [targetError, setTargetError] = useState('');

  const [preview, setPreview] = useState<PreviewResult | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState<unknown>(null);
  const [previewNonce, setPreviewNonce] = useState(0);
  const [applying, setApplying] = useState(false);
  const [applyError, setApplyError] = useState<unknown>(null);
  const [result, setResult] = useState<ApplyResult | null>(null);

  const [pickerAgent, setPickerAgent] = useState<string | null>(null);
  const [closeConfirm, setCloseConfirm] = useState(false);

  const initSeq = useRef(-1);

  const agents: AgentInfo[] = boot.data?.agents || [];
  const recentWorkspaces = useMemo(() => {
    const s = new Set<string>();
    matrixQ.data?.columns.forEach((c) => {
      if (c.scope === 'project' && c.workspace) s.add(c.workspace);
    });
    return Array.from(s);
  }, [matrixQ.data]);

  const defaultWorkspace = () => recentWorkspaces[0] || boot.data?.settings.defaultProjectPath || '';

  // 每次打开重新初始化表单
  useEffect(() => {
    if (!open) {
      initSeq.current = -1;
      return;
    }
    if (initSeq.current === seq) return;
    if (!boot.data) return;
    if (opts.instanceId && !instQ.data) return;
    if (recipeId && !detailQ.data && !detailQ.isError) return;

    const inst = opts.instanceId ? instQ.data?.items.find((i) => i.id === opts.instanceId) : undefined;
    if (opts.instanceId && !inst) return;

    const recipe = detailQ.data?.recipe;
    const adopted = !!inst && inst.origin === 'adopted';

    // 名称与键名
    setName(inst?.name ?? recipe?.name ?? '');
    setServerKey(inst?.serverKey ?? recipe?.id ?? '');

    // 变体
    if (adopted) {
      setVariantId('');
    } else if (inst?.variantId) {
      setVariantId(inst.variantId);
    } else if (detailQ.data) {
      const vs = detailQ.data.variants;
      const pick = vs.find((v) => v.runnable) || vs.find((v) => v.platformOk) || vs[0];
      setVariantId(pick?.id || '');
    } else {
      setVariantId('');
    }

    // 输入项
    const nextInputs: Record<string, InputState> = {};
    const nextSaved: Record<string, boolean> = {};
    if (!adopted && recipe) {
      for (const decl of recipe.inputs) {
        const existing = inst?.inputs.find((iv) => iv.key === decl.key);
        if (existing) {
          if (existing.mode === 'secret') {
            nextInputs[decl.key] = { mode: 'secret', value: '' };
            nextSaved[decl.key] = existing.hasValue;
          } else {
            nextInputs[decl.key] = { mode: existing.mode, value: existing.display || '' };
          }
        } else {
          const defaultMode: InputMode = decl.type === 'secret' ? 'secret' : 'plain';
          nextInputs[decl.key] = { mode: defaultMode, value: decl.default ?? '' };
        }
      }
    } else if (inst && adopted) {
      // 纳管实例没有配方输入
    }
    setInputs(nextInputs);
    setSavedSecrets(nextSaved);

    // 目标：已有实例沿用现有绑定 + 预设目标
    const users = new Set<string>();
    const projects: ProjectTarget[] = [];
    if (inst && matrixQ.data) {
      const row = matrixQ.data.rows.find((r) => r.instance.id === inst.id);
      row?.cells.forEach((cell) => {
        if (!cell.bindingId) return;
        const col = matrixQ.data!.columns.find((c) => c.id === cell.columnId);
        if (!col) return;
        if (col.scope === 'user') users.add(col.agentId);
        else if (col.scope === 'project' && col.workspace && !projects.some((p) => p.agentId === col.agentId && p.workspace === col.workspace)) {
          projects.push({ agentId: col.agentId, workspace: col.workspace });
        }
      });
    }
    if (opts.presetTarget) {
      const pt = opts.presetTarget;
      if (pt.scope === 'user') users.add(pt.agentId);
      else {
        const ws = pt.workspace || boot.data.settings.defaultProjectPath || '';
        if (!projects.some((p) => p.agentId === pt.agentId && p.workspace === ws)) projects.push({ agentId: pt.agentId, workspace: ws });
      }
    }
    setUserAgents(users);
    setProjectTargets(projects);

    setStage('config');
    setConfigError('');
    setTargetError('');
    setPreview(null);
    setPreviewError(null);
    setApplyError(null);
    setResult(null);
    setApplying(false);
    initSeq.current = seq;
  }, [open, seq, opts, boot.data, instQ.data, detailQ.data, detailQ.isError, matrixQ.data, recipeId]);

  const close = () => {
    closeWizard();
    setCloseConfirm(false);
  };

  const requestClose = () => {
    if (!open) return;
    if (stage === 'preview' && preview && !applying && !applyError) {
      setCloseConfirm(true);
      return;
    }
    setCloseConfirm(false);
    closeWizard();
  };

  // ---------- 校验 ----------

  const validateConfig = (): string => {
    if (!name.trim()) return '请填写实例名称。';
    if (!serverKey.trim()) return '请填写服务器键名（Agent 配置文件中的条目名）。';
    if (!KEY_RE.test(serverKey.trim())) return '服务器键名只能包含字母、数字、下划线和连字符，且以字母或数字开头，最长 64 个字符。';
    if (isAdopted) return '';
    if (!detailQ.data) return '配方信息尚未加载完成。';
    if (!variantId) return '请选择运行变体。';
    const v = detailQ.data.variants.find((x) => x.id === variantId);
    if (v && !v.platformOk) return '所选变体不支持当前平台。';
    for (const decl of detailQ.data.recipe.inputs) {
      const st = inputs[decl.key] || { mode: 'plain', value: '' };
      const val = st.value.trim();
      if (!val && !(st.mode === 'secret' && savedSecrets[decl.key])) {
        if (decl.required) return `请填写「${decl.label}」。`;
        continue;
      }
      if (st.mode === 'from_env' && val && !/^[A-Za-z_][A-Za-z0-9_]*$/.test(val)) {
        return `「${decl.label}」的环境变量名不合法，只能包含字母、数字和下划线，且不能以数字开头。`;
      }
      if (st.mode !== 'from_env' && val && decl.pattern) {
        try {
          if (!new RegExp(decl.pattern).test(val)) return `「${decl.label}」的格式不符合要求（${decl.pattern}）。`;
        } catch {
          /* 忽略无效正则 */
        }
      }
    }
    return '';
  };

  const targetList = () => {
    const list: { agentId: string; scope: Scope; workspace?: string }[] = [];
    userAgents.forEach((a) => list.push({ agentId: a, scope: 'user' }));
    projectTargets.forEach((p) => list.push({ agentId: p.agentId, scope: 'project', workspace: p.workspace.trim() }));
    return list;
  };

  const validateTargets = (): string => {
    for (const p of projectTargets) {
      if (!p.workspace.trim()) {
        const a = agents.find((x) => x.id === p.agentId);
        return `请为 ${a?.name || p.agentId} 的项目级目标填写工作区目录。`;
      }
    }
    if (userAgents.size + projectTargets.filter((p) => p.workspace.trim()).length === 0) {
      return '请至少选择一个分发目标。';
    }
    return '';
  };

  const recipeInputsPayload = () => {
    if (isAdopted || !detailQ.data) return undefined;
    return detailQ.data.recipe.inputs.map((decl) => {
      const st = inputs[decl.key] || { mode: decl.type === 'secret' ? 'secret' : 'plain', value: '' };
      return { key: decl.key, mode: st.mode, value: st.mode === 'secret' ? st.value : st.value.trim() };
    });
  };

  const buildPreviewArgs = () => {
    const targets = targetList();
    if (isAdopted) {
      return { instanceId: opts.instanceId, name: name.trim(), serverKey: serverKey.trim(), targets };
    }
    const args: Record<string, any> = {
      recipeId,
      variantId: variantId || undefined,
      name: name.trim(),
      serverKey: serverKey.trim(),
      inputs: recipeInputsPayload(),
      targets,
    };
    if (opts.instanceId) args.instanceId = opts.instanceId;
    return args;
  };

  // 进入预览阶段时请求计划
  useEffect(() => {
    if (!open || stage !== 'preview') return;
    let cancelled = false;
    setPreviewing(true);
    setPreview(null);
    setPreviewError(null);
    setApplyError(null);
    call<PreviewResult>('distribution_preview', buildPreviewArgs())
      .then((r) => {
        if (cancelled) return;
        setPreview(r);
        setPreviewing(false);
      })
      .catch((e) => {
        if (cancelled) return;
        setPreviewError(e);
        setPreviewing(false);
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, stage, previewNonce]);

  const doApply = async () => {
    if (!preview) return;
    setApplying(true);
    setApplyError(null);
    try {
      const res = await call<ApplyResult>('distribution_apply', { planId: preview.planId });
      setResult(res);
      setStage('result');
      qc.invalidateQueries();
      if (res.okCount > 0) {
        toast('success', `分发完成：成功 ${res.okCount} 个目标${res.failCount ? `，失败 ${res.failCount} 个` : ''}`);
      } else if (res.failCount > 0) {
        toast('error', '分发失败，请查看结果详情');
      }
    } catch (e) {
      setApplyError(e);
    } finally {
      setApplying(false);
    }
  };

  // ---------- 交互 ----------

  const goTargets = () => {
    const err = validateConfig();
    if (err) {
      setConfigError(err);
      return;
    }
    setConfigError('');
    setTargetError('');
    setStage('targets');
  };

  const goPreview = () => {
    const err = validateTargets();
    if (err) {
      setTargetError(err);
      return;
    }
    setTargetError('');
    setApplyError(null);
    setStage('preview');
  };

  const toggleUser = (agentId: string, checked: boolean) => {
    setUserAgents((prev) => {
      const n = new Set(prev);
      if (checked) n.add(agentId);
      else n.delete(agentId);
      return n;
    });
  };

  const toggleProject = (agentId: string, checked: boolean) => {
    setProjectTargets((prev) => {
      if (checked) {
        if (prev.some((t) => t.agentId === agentId)) return prev;
        return [...prev, { agentId, workspace: defaultWorkspace() }];
      }
      return prev.filter((t) => t.agentId !== agentId);
    });
  };

  const setProjectWs = (agentId: string, workspace: string) => {
    setProjectTargets((prev) => prev.map((t) => (t.agentId === agentId ? { ...t, workspace } : t)));
  };

  const selectDetected = () => {
    const detected = agents.filter((a) => a.detected);
    const next = new Set(userAgents);
    detected.forEach((a) => {
      if (a.supportsUserScope) next.add(a.id);
    });
    setUserAgents(next);
  };

  const clearAllTargets = () => {
    setUserAgents(new Set());
    setProjectTargets([]);
  };

  // ---------- 渲染辅助 ----------

  const detail = detailQ.data;
  const recipe = detail?.recipe;
  const variant = detail?.variants.find((v) => v.id === variantId);
  const inst = instForInit;

  const subtitle = isAdopted
    ? `本地纳管条目 · ${inst?.serverKey || ''}`
    : recipe
    ? `${recipe.name} · v${recipe.version}${opts.instanceId ? ' · 编辑已有实例' : ''}`
    : '';

  const steps = [
    { id: 'config', label: '配置参数' },
    { id: 'targets', label: '选择目标' },
    { id: 'preview', label: '预览确认' },
    { id: 'result', label: '完成' },
  ];

  const footer = (() => {
    if (stage === 'config') {
      return (
        <div className="wizard-foot">
          <Button onClick={requestClose}>取消</Button>
          <Button type="primary" onClick={goTargets}>
            下一步：选择目标
          </Button>
        </div>
      );
    }
    if (stage === 'targets') {
      return (
        <div className="wizard-foot">
          <Button onClick={() => setStage('config')}>上一步</Button>
          <div className="grow" />
          <Button onClick={requestClose}>取消</Button>
          <Button type="primary" onClick={goPreview}>
            下一步：预览确认
          </Button>
        </div>
      );
    }
    if (stage === 'preview') {
      const actionable = !!preview && preview.targets.some((t) => t.action === 'create' || t.action === 'update');
      return (
        <div className="wizard-foot">
          <Button disabled={applying} onClick={() => setStage('targets')}>
            返回修改
          </Button>
          <div className="grow" />
          <Button onClick={requestClose}>取消</Button>
          <Button type="primary" loading={applying} disabled={!actionable || previewing} onClick={doApply}>
            确认分发{preview && preview.targets.filter((t) => t.action === 'create' || t.action === 'update').length > 0
              ? `（${preview.targets.filter((t) => t.action === 'create' || t.action === 'update').length} 个目标）`
              : ''}
          </Button>
        </div>
      );
    }
    return (
      <div className="wizard-foot">
        <div className="grow" />
        {result && result.okCount > 0 && (
          <Button
            onClick={() => {
              requestClose();
              navigate('/installed');
            }}
          >
            查看已安装
          </Button>
        )}
        <Button type="primary" onClick={requestClose}>
          完成
        </Button>
      </div>
    );
  })();

  return (
    <>
      <Drawer
        visible={open}
        onClose={requestClose}
        title={opts.instanceId ? '编辑并分发' : '分发向导'}
        subtitle={subtitle}
        size="l"
        showMask
        outerClickClosable={false}
        footer={footer}
      >
        <div className="wizard">
          <div className="wizard-steps">
            <Stepper steps={steps} current={stage} />
          </div>

          {stage === 'config' && (
            <div className="wizard-body">
              {detailQ.isError && !isAdopted && (
                <div className="alert-box alert-error">
                  <Icon name="alert" size={16} />
                  <div>无法加载配方信息：{errorMessage(detailQ.error)}</div>
                </div>
              )}
              {detailQ.isLoading && !isAdopted && <div className="muted">正在加载配方…</div>}

              <section className="form-section">
                <h3 className="form-section-title">基本信息</h3>
                <div className="form-row">
                  <label className="form-label">
                    实例名称 <span className="req">*</span>
                  </label>
                  <Input
                    value={name}
                    onChange={(v) => setName(v)}
                    placeholder="用于在「已安装」中显示，例如：文件系统（项目 A）"
                    maxLength={80}
                  />
                </div>
                <div className="form-row">
                  <label className="form-label">
                    服务器键名 <span className="req">*</span>
                  </label>
                  <Input
                    value={serverKey}
                    onChange={(v) => setServerKey(v)}
                    placeholder="写入 Agent 配置文件的条目键名，例如 docs-fs"
                    maxLength={64}
                  />
                  <div className="form-hint">
                    键名在同一目标的配置文件中必须唯一：<code>{serverKey || 'server-key'}</code> 会作为各 Agent 配置里的条目名。
                  </div>
                </div>
              </section>

              {isAdopted ? (
                <section className="form-section">
                  <div className="alert-box alert-info">
                    <Icon name="info" size={16} />
                    <div>
                      这是从现有 Agent 配置中纳管的本地条目，配置内容直接来自原条目（{inst?.customSpecSummary || '—'}）。此向导仅用于调整显示名称、服务器键名与分发目标。
                    </div>
                  </div>
                </section>
              ) : (
                recipe && (
                  <>
                    <section className="form-section">
                      <h3 className="form-section-title">运行变体</h3>
                      {detail!.variants.length > 1 ? (
                        <Select
                          value={variantId}
                          options={detail!.variants.map((v) => ({
                            value: v.id,
                            text: `${v.label} · ${v.transport.toUpperCase()}${v.runnable ? '' : v.platformOk ? '（缺少运行时）' : '（不支持当前平台）'}`,
                            disabled: !v.platformOk,
                          }))}
                          onChange={(v) => setVariantId(v)}
                          matchButtonWidth
                          size="l"
                        />
                      ) : (
                        <div className="variant-single">
                          <span>{variant?.label}</span>
                          {variant && <TransportChip transport={variant.transport} />}
                        </div>
                      )}
                      {variant && (
                        <div className="variant-detail">
                          {variant.launchHint && (
                            <div className="variant-line">
                              <span className="muted">启动：</span>
                              <code>{variant.launchHint}</code>
                            </div>
                          )}
                          {variant.notes && <div className="variant-line muted">{variant.notes}</div>}
                          {!variant.platformOk && (
                            <div className="alert-box alert-error">
                              <Icon name="alert" size={16} />
                              <div>所选变体不支持当前平台（{boot.data?.app.os}/{boot.data?.app.arch}）。</div>
                            </div>
                          )}
                          {variant.platformOk && variant.missingRuntimes.length > 0 && (
                            <div className="alert-box alert-warning">
                              <Icon name="alert" size={16} />
                              <div>
                                未检测到运行时：{variant.missingRuntimes.join('、')}。仍可分发配置，但服务器可能无法启动；安装后可在「体检」页验证。
                              </div>
                            </div>
                          )}
                        </div>
                      )}
                    </section>

                    {recipe.inputs.length > 0 && (
                      <section className="form-section">
                        <h3 className="form-section-title">配方输入</h3>
                        {recipe.inputs.map((decl: InputDecl) => {
                          const st = inputs[decl.key] || { mode: 'plain', value: '' };
                          const saved = savedSecrets[decl.key];
                          return (
                            <div className="input-item" key={decl.key}>
                              <div className="input-item-head">
                                <div>
                                  <span className="input-label">
                                    {decl.label}
                                    {decl.required && <span className="req"> *</span>}
                                  </span>
                                  <code className="input-key">{decl.key}</code>
                                </div>
                                <div className="input-mode">
                                  <Select
                                    value={st.mode}
                                    options={MODE_OPTIONS}
                                    onChange={(v) => {
                                      const mode = v as InputMode;
                                      setInputs((prev) => ({
                                        ...prev,
                                        [decl.key]: { mode, value: prev[decl.key]?.value ?? '' },
                                      }));
                                    }}
                                    matchButtonWidth
                                    size="s"
                                  />
                                </div>
                              </div>
                              {decl.description && <div className="form-hint">{decl.description}</div>}
                              {st.mode === 'secret' ? (
                                <Input
                                  type="password"
                                  value={st.value}
                                  onChange={(v) => setInputs((prev) => ({ ...prev, [decl.key]: { mode: 'secret', value: v } }))}
                                  placeholder={saved ? '已保存，留空保持不变' : decl.placeholder || '粘贴密钥'}
                                />
                              ) : st.mode === 'from_env' ? (
                                <Input
                                  value={st.value}
                                  onChange={(v) => setInputs((prev) => ({ ...prev, [decl.key]: { mode: 'from_env', value: v } }))}
                                  placeholder={`系统环境变量名，例如 ${decl.key}`}
                                />
                              ) : (
                                <Input
                                  value={st.value}
                                  onChange={(v) => setInputs((prev) => ({ ...prev, [decl.key]: { mode: 'plain', value: v } }))}
                                  placeholder={decl.placeholder || decl.example || decl.default || ''}
                                />
                              )}
                              <div className="form-hint">
                                {st.mode === 'secret' && '密钥只保存在 MCPhub 本地数据目录，不会出现在预览差异中；也可以改用「引用系统环境变量」。'}
                                {st.mode === 'from_env' && '支持在配置中写环境变量引用的 Agent 会写入引用（如 ${GITHUB_TOKEN}），其余 Agent 会在分发时展开为实际值。'}
                                {st.mode === 'plain' && decl.type === 'path' && '可使用占位符 ${workspace}（分发时替换为项目目录）或填写绝对路径。'}
                              </div>
                            </div>
                          );
                        })}
                      </section>
                    )}
                  </>
                )
              )}

              {configError && (
                <div className="alert-box alert-error">
                  <Icon name="alert" size={16} />
                  <div>{configError}</div>
                </div>
              )}
            </div>
          )}

          {stage === 'targets' && (
            <div className="wizard-body">
              <div className="target-toolbar">
                <div className="muted">
                  选择要把「{name || serverKey}」写入哪些 Agent 的配置。可同时选择用户级与多个项目级目标。
                </div>
                <div className="row gap8">
                  <Button onClick={selectDetected}>
                    全选已检测到的 Agent
                  </Button>
                  <Button onClick={clearAllTargets}>
                    清空
                  </Button>
                </div>
              </div>

              <section className="form-section">
                <h3 className="form-section-title">用户级配置（全局生效）</h3>
                <div className="target-list">
                  {agents.map((a) => {
                    if (!a.supportsUserScope) return null;
                    const checked = userAgents.has(a.id);
                    return (
                      <div key={a.id} className={`target-row ${checked ? 'selected' : ''}`}>
                        <Checkbox value={checked} onChange={(v) => toggleUser(a.id, v)}>
                          <span className="target-agent">
                            <span className="target-name">{a.name}</span>
                            <span className="muted">{a.vendor}</span>
                            {a.detected && <span className="chip chip-detected">已检测到</span>}
                          </span>
                        </Checkbox>
                        <div className="target-path" title={a.userPath || ''}>
                          <Icon name="file" size={13} />
                          <code>{a.userPath ? shortPath(a.userPath, boot.data?.app.home, 46) : '—'}</code>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </section>

              <section className="form-section">
                <h3 className="form-section-title">项目级配置（仅对所选工作区生效）</h3>
                <div className="muted" style={{ marginBottom: 10 }}>
                  勾选后需要填写项目工作区目录，MCPhub 会在该目录下写入对应 Agent 的项目级配置文件。
                </div>
                <div className="target-list">
                  {agents.map((a) => {
                    if (!a.supportsProjectScope) return null;
                    const pt = projectTargets.find((t) => t.agentId === a.id);
                    const checked = !!pt;
                    return (
                      <div key={a.id} className={`target-row project ${checked ? 'selected' : ''}`}>
                        <div className="target-row-top">
                          <Checkbox value={checked} onChange={(v) => toggleProject(a.id, v)}>
                            <span className="target-agent">
                              <span className="target-name">{a.name}</span>
                              <span className="muted">{a.vendor}</span>
                              {a.detected && <span className="chip chip-detected">已检测到</span>}
                            </span>
                          </Checkbox>
                          <span className="muted target-hint">{a.configHint}</span>
                        </div>
                        {checked && pt && (
                          <div className="ws-row">
                            <Input
                              value={pt.workspace}
                              onChange={(v) => setProjectWs(a.id, v)}
                              placeholder="项目工作区绝对路径，例如 G:\\code\\my-app"
                            />
                            <Button onClick={() => setPickerAgent(a.id)}>浏览…</Button>
                            <div className="ws-chips">
                              {recentWorkspaces.slice(0, 6).map((w) => (
                                <button
                                  key={w}
                                  className={`chip-btn ${pt.workspace === w ? 'active' : ''}`}
                                  title={w}
                                  onClick={() => setProjectWs(a.id, w)}
                                >
                                  {basename(w)}
                                </button>
                              ))}
                              {boot.data?.settings.defaultProjectPath &&
                                !recentWorkspaces.includes(boot.data.settings.defaultProjectPath) && (
                                  <button
                                    className={`chip-btn ${
                                      pt.workspace === boot.data.settings.defaultProjectPath ? 'active' : ''
                                    }`}
                                    title={boot.data.settings.defaultProjectPath}
                                    onClick={() => setProjectWs(a.id, boot.data!.settings.defaultProjectPath!)}
                                  >
                                    默认项目：{basename(boot.data.settings.defaultProjectPath)}
                                  </button>
                                )}
                            </div>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              </section>

              {!isAdopted && variant && variant.platformOk && (
                <div className="alert-box alert-info">
                  <Icon name="info" size={16} />
                  <div>
                    部分 Agent 不支持当前变体的传输方式或环境变量引用语法，预览时会逐个目标标记为「无法分发」，不会影响其他目标。
                  </div>
                </div>
              )}
              {targetError && (
                <div className="alert-box alert-error">
                  <Icon name="alert" size={16} />
                  <div>{targetError}</div>
                </div>
              )}
            </div>
          )}

          {stage === 'preview' && (
            <div className="wizard-body">
              {previewing && (
                <div className="preview-loading">
                  <span className="spinner" />
                  <span>正在生成分发计划与配置差异…</span>
                </div>
              )}

              {!!previewError && !previewing && (
                <PreviewErrorBox
                  error={previewError}
                  onBack={() => setStage('config')}
                  onApplyRename={(v) => {
                    setServerKey(v);
                    setPreviewError(null);
                    setStage('config');
                  }}
                  onRetry={() => setPreviewNonce((n) => n + 1)}
                />
              )}

              {preview && !previewing && (
                <>
                  <div className="preview-summary">
                    <div>
                      <div className="preview-title">{preview.name}</div>
                      <div className="muted preview-meta">
                        键名 <code>{preview.serverKey}</code> ·{' '}
                        {preview.variant.transport ? `${preview.variant.label || preview.variant.id || '本地条目'} · ${preview.variant.transport.toUpperCase()}` : ''}
                        {preview.recipe.name ? ` · ${preview.recipe.name} ${preview.recipe.version}` : ''}
                      </div>
                    </div>
                    <div className="row gap6">
                      {preview.targets.filter((t) => t.action === 'create').length > 0 && (
                        <span className="action-badge badge-create">新建 {preview.targets.filter((t) => t.action === 'create').length}</span>
                      )}
                      {preview.targets.filter((t) => t.action === 'update').length > 0 && (
                        <span className="action-badge badge-update">更新 {preview.targets.filter((t) => t.action === 'update').length}</span>
                      )}
                      {preview.targets.filter((t) => t.action === 'noop').length > 0 && (
                        <span className="action-badge badge-noop">无变化 {preview.targets.filter((t) => t.action === 'noop').length}</span>
                      )}
                      {preview.targets.filter((t) => t.action === 'error').length > 0 && (
                        <span className="action-badge badge-error">无法分发 {preview.targets.filter((t) => t.action === 'error').length}</span>
                      )}
                    </div>
                  </div>

                  {preview.warnings.length > 0 && (
                    <div className="warn-list">
                      {preview.warnings.map((w, i) => (
                        <div key={i} className={`alert-box alert-${w.level === 'warning' ? 'warning' : 'info'}`}>
                          <Icon name="info" size={16} />
                          <div>{w.message}</div>
                        </div>
                      ))}
                    </div>
                  )}

                  <div className="preview-targets">
                    {preview.targets.map((t) => (
                      <div key={t.columnId} className={`preview-target action-${t.action}`}>
                        <div className="preview-target-head">
                          <div className="preview-target-title">
                            <ActionBadge action={t.action} />
                            <span className="target-name">{t.label}</span>
                            <span className="chip chip-transport">{t.agentName}</span>
                          </div>
                          <div className="preview-target-path" title={t.path}>
                            <Icon name="file" size={13} />
                            <code>{shortPath(t.path, boot.data?.app.home, 62)}</code>
                          </div>
                        </div>
                        {t.error && (
                          <div className="alert-box alert-error">
                            <Icon name="alert" size={16} />
                            <div>
                              <div>
                                <b>{t.error.message}</b>
                              </div>
                              {t.error.remediation && t.error.remediation.length > 0 && (
                                <ul className="remediation">
                                  {t.error.remediation.map((r, i) => (
                                    <li key={i}>
                                      {r.value ? `${r.label}：${r.value}` : r.label}
                                    </li>
                                  ))}
                                </ul>
                              )}
                            </div>
                          </div>
                        )}
                        {!t.error && t.action === 'noop' && <div className="muted preview-noop">目标配置中已是最新内容，无需写入。</div>}
                        {!t.error && t.action !== 'noop' && (
                          <>
                            <DiffView lines={t.diff} emptyText="内容无变化" />
                            {t.specPreview && (
                              <details className="spec-details">
                                <summary>查看写入的服务器配置（密钥已脱敏）</summary>
                                <JsonBlock value={t.specPreview} />
                              </details>
                            )}
                          </>
                        )}
                      </div>
                    ))}
                  </div>

                  <details className="spec-details global">
                    <summary>查看完整的脱敏服务器配置（JSON）</summary>
                    <JsonBlock value={preview.maskedSpec} />
                  </details>

                  <div className="muted small">
                    确认分发前，MCPhub 会再次校验目标文件未被其他程序修改，并把原文件保存为快照。计划 10 分钟内有效。
                  </div>

                  {!!applyError && (
                    <div className="alert-box alert-error">
                      <Icon name="alert" size={16} />
                      <div>
                        <div>
                          <b>分发未执行：</b>
                          {errorMessage(applyError)}
                        </div>
                        {(errorCode(applyError) === 'PLAN_EXPIRED' || errorCode(applyError) === 'FILE_CHANGED' || errorCode(applyError) === 'PLAN_NOT_FOUND') && (
                          <div style={{ marginTop: 8 }}>
                            <Button onClick={() => setPreviewNonce((n) => n + 1)}>
                              重新生成预览
                            </Button>
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                </>
              )}
            </div>
          )}

          {stage === 'result' && result && (
            <div className="wizard-body">
              <div className={`result-banner ${result.failCount === 0 ? 'ok' : result.okCount > 0 ? 'partial' : 'fail'}`}>
                <Icon name={result.failCount === 0 ? 'check' : 'alert'} size={22} />
                <div>
                  <div className="result-title">
                    {result.failCount === 0
                      ? result.okCount > 0
                        ? '分发完成'
                        : '没有需要写入的变化'
                      : result.okCount > 0
                      ? '部分目标分发成功'
                      : '分发失败'}
                  </div>
                  <div className="muted">
                    成功 {result.okCount} 个目标{result.failCount > 0 ? `，失败 ${result.failCount} 个` : ''}
                  </div>
                </div>
              </div>

              <div className="result-list">
                {result.results.map((r) => (
                  <div key={r.columnId} className="result-row">
                    <div className="result-row-main">
                      <ActionBadge action={r.status} />
                      <span className="target-name">{r.label}</span>
                      <span className="result-path" title={r.path}>
                        <code>{shortPath(r.path, boot.data?.app.home, 56)}</code>
                      </span>
                    </div>
                    {r.snapshotId && (
                      <div className="muted small">
                        已创建快照 <code>{r.snapshotId.slice(0, 8)}</code>，可在「历史与快照」中对比或恢复。
                      </div>
                    )}
                    {r.error && (
                      <div className="alert-box alert-error">
                        <Icon name="alert" size={16} />
                        <div>
                          <div>{r.error.message}</div>
                          {r.error.remediation && r.error.remediation.length > 0 && (
                            <ul className="remediation">
                              {r.error.remediation.map((x, i) => (
                                <li key={i}>{x.value ? `${x.label}：${x.value}` : x.label}</li>
                              ))}
                            </ul>
                          )}
                        </div>
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </Drawer>

      <PathPicker
        visible={pickerAgent !== null}
        initialPath={pickerAgent ? projectTargets.find((t) => t.agentId === pickerAgent)?.workspace || boot.data?.settings.defaultProjectPath || null : null}
        title={pickerAgent ? `选择 ${agents.find((a) => a.id === pickerAgent)?.name || ''} 的项目工作区` : '选择目录'}
        onClose={() => setPickerAgent(null)}
        onPick={(p) => {
          if (pickerAgent) setProjectWs(pickerAgent, p);
          setPickerAgent(null);
        }}
      />

      <ConfirmModal
        visible={closeConfirm}
        title="关闭分发向导？"
        message="尚未完成分发，关闭后本次填写的内容不会保存。"
        confirmText="关闭"
        onConfirm={close}
        onClose={() => setCloseConfirm(false)}
      />
    </>
  );
}

// ---------- 预览错误提示 ----------

function PreviewErrorBox({
  error,
  onBack,
  onApplyRename,
  onRetry,
}: {
  error: unknown;
  onBack: () => void;
  onApplyRename: (v: string) => void;
  onRetry: () => void;
}) {
  const code = errorCode(error);
  const message = errorMessage(error);
  const remediation = error instanceof ApiError ? error.remediation || [] : [];
  const detail = error instanceof ApiError ? error.detail : null;
  return (
    <div className="alert-box alert-error preview-error">
      <Icon name="alert" size={18} />
      <div className="grow">
        <div className="error-title">无法生成分发计划</div>
        <div>{message}</div>
        {code && <div className="muted small">错误码：{code}</div>}
        {detail && (
          <details className="spec-details">
            <summary>查看错误详情</summary>
            <JsonBlock value={detail} />
          </details>
        )}
        <div className="row gap8 wrap" style={{ marginTop: 10 }}>
          <Button onClick={onBack}>
            返回修改参数
          </Button>
          {remediation.map((r, i) =>
            r.kind === 'rename_key' && r.value ? (
              <Button key={i} type="primary" onClick={() => onApplyRename(r.value!)}>
                {r.label}「{r.value}」
              </Button>
            ) : r.kind === 'open_settings' ? (
              <span key={i} className="muted small">
                {r.label}
              </span>
            ) : null
          )}
          <Button onClick={onRetry}>
            重试
          </Button>
        </div>
      </div>
    </div>
  );
}
