import React from 'react';
import { useQuery } from '@tanstack/react-query';
import { Button, Drawer } from 'tea-component';
import { call, errorMessage } from '../api';
import { useWizard } from '../store';
import type { Bootstrap, CatalogDetail } from '../types';
import { CategoryIcon, Icon, TransportChip, TrustTag } from '../ui';

export function RecipeDrawer({ recipeId, onClose }: { recipeId: string | null; onClose: () => void }) {
  const openWizard = useWizard((s) => s.openWizard);
  const boot = useQuery({
    queryKey: ['bootstrap'],
    queryFn: () => call<Bootstrap>('bootstrap'),
    enabled: !!recipeId,
  });
  const q = useQuery({
    queryKey: ['catalog', 'get', recipeId],
    queryFn: () => call<CatalogDetail>('catalog_get', { id: recipeId! }),
    enabled: !!recipeId,
  });

  const detail = q.data;
  const recipe = detail?.recipe;
  const labels = detail?.labels || boot.data?.labels;
  const installed = detail?.installed;

  const footer = (
    <div className="drawer-foot">
      <Button onClick={onClose}>关闭</Button>
      <div className="grow" />
      <Button
        type="primary"
        disabled={!recipe || !detail || !detail.runnableInfo.platformsOk}
        onClick={() => {
          if (!recipeId) return;
          onClose();
          openWizard({ recipeId });
        }}
      >
        {installed ? '更新 / 追加分发…' : '分发到 Agent…'}
      </Button>
    </div>
  );

  return (
    <Drawer
      visible={recipeId !== null}
      onClose={onClose}
      title={recipe ? recipe.name : '配方详情'}
      subtitle={recipe ? `${recipe.id} · v${recipe.version}` : undefined}
      size="l"
      showMask
      footer={footer}
    >
      {q.isLoading && <div className="muted pad">正在加载配方详情…</div>}
      {q.isError && (
        <div className="alert-box alert-error">
          <Icon name="alert" size={16} />
          <div>加载失败：{errorMessage(q.error)}</div>
        </div>
      )}
      {detail && recipe && (
        <div className="recipe-detail">
          <div className="recipe-hero">
            <CategoryIcon name={recipe.name} seed={recipe.id} size={52} />
            <div className="grow">
              <div className="recipe-hero-title">
                {recipe.name}
                <span className="ver-chip">v{recipe.version}</span>
                {recipe.deprecated && <span className="action-badge badge-error">已弃用</span>}
              </div>
              <div className="recipe-hero-sub">{recipe.summary}</div>
              <div className="recipe-hero-tags">
                <TrustTag trust={recipe.trust} labels={labels} />
                {recipe.trust.publisher && <span className="muted small">发布者：{recipe.trust.publisher}</span>}
                {(recipe.categories || []).map((c) => (
                  <span key={c} className="chip chip-cat">
                    {labels?.categories?.[c] || c}
                  </span>
                ))}
              </div>
            </div>
          </div>

          {recipe.deprecated && (
            <div className="alert-box alert-warning">
              <Icon name="alert" size={16} />
              <div>
                该配方已标记为弃用：{typeof recipe.deprecated === 'string' ? recipe.deprecated : recipe.deprecated?.message || '请谨慎分发。'}
              </div>
            </div>
          )}

          {!detail.runnableInfo.platformsOk && (
            <div className="alert-box alert-error">
              <Icon name="alert" size={16} />
              <div>该配方没有支持当前平台（{boot.data?.app.os}/{boot.data?.app.arch}）的变体。</div>
            </div>
          )}
          {detail.runnableInfo.platformsOk && detail.runnableInfo.missingRuntimes.length > 0 && (
            <div className="alert-box alert-warning">
              <Icon name="alert" size={16} />
              <div>
                缺少运行时：{detail.runnableInfo.missingRuntimes.join('、')}。仍可分发生成配置，但在安装对应工具前服务器无法启动。
                {boot.data && (
                  <div className="runtimes-inline">
                    {boot.data.runtimes
                      .filter((r) => detail.runnableInfo.missingRuntimes.includes(r.name))
                      .map((r) => (
                        <span key={r.name} className="muted small">
                          {r.label}：{r.hint}
                        </span>
                      ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {recipe.description && (
            <section className="detail-section">
              <h3 className="detail-title">说明</h3>
              <div className="recipe-desc">{recipe.description}</div>
            </section>
          )}

          <section className="detail-section">
            <h3 className="detail-title">元数据</h3>
            <div className="meta-grid">
              <div className="meta-item">
                <span className="meta-k">信任等级</span>
                <span className="meta-v">
                  {labels?.trusts?.[recipe.trust.level] || recipe.trust.level}
                  {recipe.trust.publisher ? ` · ${recipe.trust.publisher}` : ''}
                </span>
              </div>
              <div className="meta-item">
                <span className="meta-k">风险提示</span>
                <span className="meta-v">
                  {recipe.risk && recipe.risk.length > 0
                    ? recipe.risk.map((r) => (
                        <span key={r} className="chip chip-risk">
                          {labels?.risks?.[r] || r}
                        </span>
                      ))
                    : '无'}
                </span>
              </div>
              <div className="meta-item">
                <span className="meta-k">作者</span>
                <span className="meta-v">{recipe.author?.name || '—'}</span>
              </div>
              <div className="meta-item">
                <span className="meta-k">许可证</span>
                <span className="meta-v">{recipe.license || '—'}</span>
              </div>
              <div className="meta-item">
                <span className="meta-k">传输方式</span>
                <span className="meta-v">
                  {detail.runnableInfo.transports.map((t) => (
                    <TransportChip key={t} transport={t} />
                  ))}
                </span>
              </div>
              <div className="meta-item">
                <span className="meta-k">分发状态</span>
                <span className="meta-v">
                  {installed ? (
                    <span className="ok-text">已分发（{detail.installedTargets.length} 个目标）</span>
                  ) : (
                    <span className="muted">尚未分发</span>
                  )}
                </span>
              </div>
              {recipe.repository && (
                <div className="meta-item wide">
                  <span className="meta-k">仓库</span>
                  <span className="meta-v">
                    <a href={recipe.repository} target="_blank" rel="noreferrer noopener" className="ext-link">
                      {recipe.repository} <Icon name="external" size={12} />
                    </a>
                  </span>
                </div>
              )}
              {recipe.trust.publisher && recipe.trust.signer && (
                <div className="meta-item wide">
                  <span className="meta-k">签名者</span>
                  <span className="meta-v">
                    <code>{recipe.trust.signer}</code>
                  </span>
                </div>
              )}
            </div>
            {recipe.tags && recipe.tags.length > 0 && (
              <div className="tag-row">
                {recipe.tags.map((t) => (
                  <span key={t} className="chip chip-tag">
                    #{t}
                  </span>
                ))}
              </div>
            )}
          </section>

          <section className="detail-section">
            <h3 className="detail-title">运行变体（{detail.variants.length}）</h3>
            <div className="variant-cards">
              {detail.variants.map((v) => (
                <div key={v.id} className={`variant-card ${v.runnable ? '' : 'unrunnable'}`}>
                  <div className="variant-card-head">
                    <span className="variant-label">{v.label}</span>
                    <TransportChip transport={v.transport} />
                    {v.runnable ? (
                      <span className="state-badge tone-ok compact">
                        <Icon name="check" size={12} /> 可用
                      </span>
                    ) : (
                      <span className="state-badge tone-warn compact">
                        <Icon name="alert" size={12} /> 不可用
                      </span>
                    )}
                  </div>
                  {v.launchHint && <code className="variant-cmd">{v.launchHint}</code>}
                  {v.requires && v.requires.length > 0 && (
                    <div className="variant-req">
                      依赖：
                      {v.requires.map((r, i) => (
                        <span key={i} className="chip chip-req">
                          {r.kind || 'require'}:{r.name || r.version || ''}
                        </span>
                      ))}
                    </div>
                  )}
                  {v.notes && <div className="muted small">{v.notes}</div>}
                  {v.missingRuntimes.length > 0 && (
                    <div className="warn-text small">缺少运行时：{v.missingRuntimes.join('、')}</div>
                  )}
                  {!v.platformOk && <div className="warn-text small">不支持当前平台</div>}
                </div>
              ))}
            </div>
          </section>

          {recipe.inputs && recipe.inputs.length > 0 && (
            <section className="detail-section">
              <h3 className="detail-title">输入项（{recipe.inputs.length}）</h3>
              <div className="input-decls">
                {recipe.inputs.map((d) => (
                  <div key={d.key} className="input-decl">
                    <div className="input-decl-head">
                      <span className="input-label">{d.label}</span>
                      <code className="input-key">{d.key}</code>
                      {d.required && <span className="chip chip-req">必填</span>}
                      <span className="chip chip-tag">{d.type}</span>
                      {d.type === 'secret' && <span className="chip chip-risk">敏感</span>}
                    </div>
                    {d.description && <div className="form-hint">{d.description}</div>}
                    {d.default && (
                      <div className="form-hint">
                        默认值：<code>{d.default}</code>
                      </div>
                    )}
                    {d.placeholder && (
                      <div className="form-hint">
                        示例：<code>{d.placeholder}</code>
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </section>
          )}

          {recipe.tools && recipe.tools.length > 0 && (
            <section className="detail-section">
              <h3 className="detail-title">暴露的工具（{recipe.tools.length}）</h3>
              <div className="tool-list">
                {recipe.tools.map((t) => (
                  <div key={t.name} className="tool-item">
                    <code className="tool-name">{t.name}</code>
                    <span className="muted small">{t.description}</span>
                  </div>
                ))}
              </div>
            </section>
          )}
        </div>
      )}
    </Drawer>
  );
}
