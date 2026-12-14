import React, { useEffect, useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Button, Checkbox, Input, Pagination, Select } from 'tea-component';
import { useSearchParams } from 'react-router-dom';
import { call, errorMessage } from '../api';
import type { CatalogPage, FacetCount } from '../types';
import { useWizard } from '../store';
import { CategoryIcon, Icon, TransportChip, TrustTag } from '../ui';
import { RecipeDrawer } from '../components/RecipeDrawer';

const PAGE_SIZES = [12, 24, 48];
const TRUST_ORDER = ['official', 'verified', 'community', 'local'];
const TRANSPORT_ORDER = ['stdio', 'http', 'sse'];

export function Market() {
  const [sp, setSp] = useSearchParams();
  const openWizard = useWizard((s) => s.openWizard);
  const [detailId, setDetailId] = useState<string | null>(null);
  const [showAllTags, setShowAllTags] = useState(false);

  const qParam = sp.get('q') || '';
  const [searchText, setSearchText] = useState(qParam);
  useEffect(() => {
    setSearchText(qParam);
  }, [qParam]);

  const args = useMemo(() => {
    const list = (k: string) => {
      const v = sp.get(k);
      return v ? v.split(',').filter(Boolean) : [];
    };
    return {
      q: qParam,
      category: sp.get('category') || undefined,
      tags: list('tags'),
      transports: list('transports'),
      trusts: list('trusts'),
      runnableOnly: sp.get('runnable') === '1',
      distributed: sp.get('distributed') || 'all',
      sort: sp.get('sort') || 'relevance',
      page: Math.max(1, Number(sp.get('page') || 1) || 1),
      pageSize: PAGE_SIZES.includes(Number(sp.get('pageSize'))) ? Number(sp.get('pageSize')) : 12,
    };
  }, [sp, qParam]);

  const q = useQuery({
    queryKey: ['catalog', args],
    queryFn: () => call<CatalogPage>('catalog_query', args),
    placeholderData: (prev) => prev,
  });

  const data = q.data;
  const facets = data?.facets;
  const labels = data?.labels;

  const patch = (p: Record<string, string | null>) => {
    const next = new URLSearchParams(sp);
    for (const [k, v] of Object.entries(p)) {
      if (v === null || v === '') next.delete(k);
      else next.set(k, v);
    }
    if (!('page' in p)) next.delete('page');
    setSp(next, { replace: true });
  };

  const toggleList = (key: string, value: string) => {
    const cur = (sp.get(key) || '').split(',').filter(Boolean);
    const next = cur.includes(value) ? cur.filter((x) => x !== value) : [...cur, value];
    patch({ [key]: next.length ? next.join(',') : null });
  };

  const resetAll = () => {
    setSp(new URLSearchParams(), { replace: true });
  };

  const activeFilterCount =
    (args.category ? 1 : 0) + args.tags.length + args.transports.length + args.trusts.length + (args.runnableOnly ? 1 : 0) + (args.distributed !== 'all' ? 1 : 0);

  const doSearch = () => patch({ q: searchText.trim() || null });

  const sortedTrusts: FacetCount[] = useMemo(() => {
    if (!facets) return [];
    const order = (id: string) => {
      const i = TRUST_ORDER.indexOf(id);
      return i < 0 ? 99 : i;
    };
    return [...facets.trusts].sort((a, b) => order(a.id) - order(b.id));
  }, [facets]);

  const sortedTransports: FacetCount[] = useMemo(() => {
    if (!facets) return [];
    const order = (id: string) => {
      const i = TRANSPORT_ORDER.indexOf(id);
      return i < 0 ? 99 : i;
    };
    return [...facets.transports].sort((a, b) => order(a.id) - order(b.id));
  }, [facets]);

  const visibleTags = facets ? (showAllTags ? facets.tags : facets.tags.slice(0, 18)) : [];

  return (
    <div className="page market">
      <div className="market-top">
        <div className="market-search">
          <Input
            value={searchText}
            onChange={(v) => setSearchText(v)}
            onPressEnter={doSearch}
            placeholder="搜索名称、标签、工具、描述，例如：文件 / 搜索 / github / 数据库…"
            size="l"
          />
          <Button type="primary" onClick={doSearch}>
            搜索
          </Button>
        </div>
        {data && (
          <div className="market-result-meta">
            <span>
              共 <b>{data.total}</b> 个配方
              {args.q ? `（关键词「${args.q}」）` : ''}
            </span>
            {activeFilterCount > 0 && (
              <Button type="link" onClick={resetAll}>
                清除全部筛选（{activeFilterCount}）
              </Button>
            )}
          </div>
        )}
      </div>

      <div className="market-layout">
        <aside className="filter-panel card">
          <div className="filter-head">
            <h3>筛选</h3>
            {activeFilterCount > 0 && (
              <button className="link-btn" onClick={resetAll}>
                重置
              </button>
            )}
          </div>

          <div className="filter-group">
            <div className="filter-title">分类</div>
            <button
              className={`filter-option ${!args.category ? 'active' : ''}`}
              onClick={() => patch({ category: null })}
            >
              <span className="filter-option-text">全部分类</span>
            </button>
            {(facets?.allCategories || []).map((c) => {
              const active = args.category === c.id;
              return (
                <button
                  key={c.id}
                  className={`filter-option ${active ? 'active' : ''} ${c.count === 0 && !active ? 'zero' : ''}`}
                  onClick={() => patch({ category: active ? null : c.id })}
                >
                  <span className="filter-option-text">{labels?.categories?.[c.id] || c.id}</span>
                  <span className="filter-count">{c.count}</span>
                </button>
              );
            })}
          </div>

          <div className="filter-group">
            <div className="filter-title">分发状态</div>
            <div className="dist-options">
              {[
                { id: 'all', text: '全部' },
                { id: 'installed', text: '已分发' },
                { id: 'uninstalled', text: '未分发' },
              ].map((d) => (
                <button
                  key={d.id}
                  className={`seg-btn ${args.distributed === d.id ? 'active' : ''}`}
                  onClick={() => patch({ distributed: d.id === 'all' ? null : d.id })}
                >
                  {d.text}
                </button>
              ))}
            </div>
          </div>

          <div className="filter-group">
            <div className="filter-title">传输方式</div>
            <div className="chip-filter-row">
              {sortedTransports.map((t) => {
                const active = args.transports.includes(t.id);
                return (
                  <button
                    key={t.id}
                    className={`filter-chip ${active ? 'active' : ''}`}
                    onClick={() => toggleList('transports', t.id)}
                  >
                    {t.id.toUpperCase()} <span className="filter-count">{t.count}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div className="filter-group">
            <div className="filter-title">信任等级</div>
            <div className="trust-filter-list">
              {sortedTrusts.map((t) => {
                const active = args.trusts.includes(t.id);
                return (
                  <label key={t.id} className={`check-row ${active ? 'active' : ''}`}>
                    <Checkbox value={active} onChange={() => toggleList('trusts', t.id)}>
                      <span className="trust-filter-name">{labels?.trusts?.[t.id] || t.id}</span>
                    </Checkbox>
                    <span className="filter-count">{t.count}</span>
                  </label>
                );
              })}
            </div>
          </div>

          <div className="filter-group">
            <div className="filter-title">标签</div>
            <div className="tag-filter-cloud">
              {visibleTags.map((t) => {
                const active = args.tags.includes(t.id);
                return (
                  <button
                    key={t.id}
                    className={`filter-chip tag ${active ? 'active' : ''}`}
                    onClick={() => toggleList('tags', t.id)}
                    title={`${t.id}（${t.count}）`}
                  >
                    {t.id} <span className="filter-count">{t.count}</span>
                  </button>
                );
              })}
              {facets && facets.tags.length > 18 && (
                <button className="link-btn" onClick={() => setShowAllTags((v) => !v)}>
                  {showAllTags ? '收起' : `展开全部 ${facets.tags.length} 个`}
                </button>
              )}
            </div>
            {args.tags.length > 1 && (
              <div className="form-hint">
                多个标签之间为「任一匹配」；点击上方已选标签可取消。
              </div>
            )}
          </div>

          <div className="filter-group">
            <label className="check-row">
              <Checkbox value={args.runnableOnly} onChange={(v) => patch({ runnable: v ? '1' : null })}>
                <span className="trust-filter-name">仅显示可直接运行的配方</span>
              </Checkbox>
            </label>
            <div className="form-hint">根据本机已安装的 Node.js / uv / Docker 运行时判断。</div>
          </div>
        </aside>

        <section className="market-results">
          <div className="results-toolbar">
            <div className="active-chips">
              {args.q && (
                <span className="active-chip">
                  关键词：{args.q}
                  <button onClick={() => patch({ q: null })} aria-label="移除关键词">
                    <Icon name="close" size={12} />
                  </button>
                </span>
              )}
              {args.category && (
                <span className="active-chip">
                  {labels?.categories?.[args.category] || args.category}
                  <button onClick={() => patch({ category: null })} aria-label="移除分类">
                    <Icon name="close" size={12} />
                  </button>
                </span>
              )}
              {args.tags.map((t) => (
                <span key={t} className="active-chip">
                  #{t}
                  <button onClick={() => toggleList('tags', t)} aria-label="移除标签">
                    <Icon name="close" size={12} />
                  </button>
                </span>
              ))}
              {args.transports.map((t) => (
                <span key={t} className="active-chip">
                  {t.toUpperCase()}
                  <button onClick={() => toggleList('transports', t)} aria-label="移除传输方式">
                    <Icon name="close" size={12} />
                  </button>
                </span>
              ))}
              {args.trusts.map((t) => (
                <span key={t} className="active-chip">
                  {labels?.trusts?.[t] || t}
                  <button onClick={() => toggleList('trusts', t)} aria-label="移除信任等级">
                    <Icon name="close" size={12} />
                  </button>
                </span>
              ))}
            </div>
            <div className="sort-box">
              <span className="muted small">排序</span>
              <Select
                value={args.sort}
                options={[
                  { value: 'relevance', text: '相关度' },
                  { value: 'popularity', text: '热度' },
                  { value: 'name', text: '名称 A→Z' },
                ]}
                onChange={(v) => patch({ sort: v === 'relevance' ? null : v })}
                size="s"
                matchButtonWidth
              />
            </div>
          </div>

          {q.isError && (
            <div className="alert-box alert-error">
              <Icon name="alert" size={16} />
              <div>加载市场失败：{errorMessage(q.error)}</div>
            </div>
          )}

          {q.isPending && !data && <div className="muted pad">正在加载市场配方…</div>}

          {data && data.items.length === 0 && (
            <div className="empty-state card">
              <div className="empty-icon">
                <Icon name="search" size={28} />
              </div>
              <div className="empty-title">没有匹配的配方</div>
              <div className="muted">试试减少筛选条件，或更换关键词。</div>
              {activeFilterCount > 0 && (
                <Button onClick={resetAll} type="primary">
                  清除全部筛选
                </Button>
              )}
            </div>
          )}

          {data && data.items.length > 0 && (
            <>
              <div className={`recipe-grid ${q.isFetching ? 'fetching' : ''}`}>
                {data.items.map((it) => (
                  <article key={it.id} className="recipe-card" onClick={() => setDetailId(it.id)}>
                    <div className="recipe-card-head">
                      <CategoryIcon name={it.name} seed={it.id} size={42} />
                      <div className="grow min0">
                        <div className="recipe-card-title-row">
                          <span className="recipe-card-title">{it.name}</span>
                          <span className="ver-chip">v{it.version}</span>
                          {it.deprecated && <span className="action-badge badge-error">已弃用</span>}
                        </div>
                        <div className="recipe-card-id">{it.id}</div>
                      </div>
                      <TrustTag trust={it.trust} labels={labels} />
                    </div>

                    <p className="recipe-card-summary">{it.summary}</p>

                    <div className="recipe-card-tags">
                      {(it.categories || []).map((c) => (
                        <span key={c} className="chip chip-cat">
                          {labels?.categories?.[c] || c}
                        </span>
                      ))}
                      {(it.tags || []).slice(0, 5).map((t) => (
                        <span key={t} className="chip chip-tag">
                          #{t}
                        </span>
                      ))}
                      {(it.tags || []).length > 5 && <span className="muted small">+{it.tags.length - 5}</span>}
                    </div>

                    <div className="recipe-card-meta">
                      {(it.transports || []).map((t) => (
                        <TransportChip key={t} transport={t} />
                      ))}
                      <span className="meta-pill">{it.toolsCount} 个工具</span>
                      {it.runnable ? (
                        <span className="meta-pill ok">
                          <Icon name="check" size={12} /> 可直接运行
                        </span>
                      ) : it.platformsOk ? (
                        <span className="meta-pill warn" title={`缺少运行时：${it.missingRuntimes.join('、')}`}>
                          <Icon name="alert" size={12} /> 缺少 {it.missingRuntimes.join('/')}
                        </span>
                      ) : (
                        <span className="meta-pill warn">
                          <Icon name="alert" size={12} /> 不支持当前平台
                        </span>
                      )}
                    </div>

                    {(it.trust.level === 'community' || it.installed || it.risk.length > 0) && (
                      <div className="recipe-card-flags">
                        {it.installed && (
                          <span className="chip chip-installed">
                            <Icon name="check" size={12} /> 已分发到 {it.installedTargets.length} 个目标
                          </span>
                        )}
                        {it.risk.map((r) => (
                          <span key={r} className="chip chip-risk">
                            {labels?.risks?.[r] || r}
                          </span>
                        ))}
                      </div>
                    )}

                    <div className="recipe-card-foot">
                      <Button
                        type="link"
                        onClick={(e) => {
                          e?.stopPropagation();
                          setDetailId(it.id);
                        }}
                      >
                        查看详情
                      </Button>
                      <Button
                        type="primary"
                        onClick={(e) => {
                          e?.stopPropagation();
                          openWizard({ recipeId: it.id });
                        }}
                      >
                        {it.installed ? '更新 / 追加分发' : '分发到 Agent…'}
                      </Button>
                    </div>
                  </article>
                ))}
              </div>

              <div className="market-pagination">
                <Pagination
                  recordCount={data.total}
                  pageIndex={args.page}
                  pageSize={args.pageSize}
                  pageSizeOptions={PAGE_SIZES}
                  onPagingChange={(info) => {
                    const next: Record<string, string | null> = {};
                    if (info.pageIndex && info.pageIndex !== args.page) next.page = String(info.pageIndex);
                    if (info.pageSize && info.pageSize !== args.pageSize) {
                      next.pageSize = String(info.pageSize);
                      next.page = '1';
                    }
                    if (Object.keys(next).length) patch(next);
                  }}
                />
              </div>
            </>
          )}
        </section>
      </div>

      <RecipeDrawer recipeId={detailId} onClose={() => setDetailId(null)} />
    </div>
  );
}
