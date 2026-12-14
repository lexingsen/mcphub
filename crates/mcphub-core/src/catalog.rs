use crate::recipe::{category_label, Recipe, RunnableInfo, Trust, CATEGORIES};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub tags_mode: Option<String>,
    #[serde(default)]
    pub transports: Vec<String>,
    #[serde(default)]
    pub trusts: Vec<String>,
    #[serde(default)]
    pub runnable_only: bool,
    /// all | installed | uninstalled
    #[serde(default)]
    pub distributed: Option<String>,
    /// relevance | name | popularity
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub page: Option<usize>,
    #[serde(default)]
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemSummary {
    pub id: String,
    pub namespace: String,
    pub version: String,
    pub name: String,
    pub summary: String,
    pub icon: Option<String>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub trust: Trust,
    pub risk: Vec<String>,
    pub transports: Vec<String>,
    pub runtimes: Vec<String>,
    pub platforms_ok: bool,
    pub runnable: bool,
    pub missing_runtimes: Vec<String>,
    pub popularity: f64,
    pub tools_count: usize,
    pub installed: bool,
    #[serde(default)]
    pub installed_targets: Vec<String>,
    pub deprecated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FacetCount {
    pub id: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Facets {
    pub categories: Vec<FacetCount>,
    pub tags: Vec<FacetCount>,
    pub transports: Vec<FacetCount>,
    pub trusts: Vec<FacetCount>,
    /// 全部一级分类（含 0 计数），按固定顺序。
    pub all_categories: Vec<FacetCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPage {
    pub items: Vec<CatalogItemSummary>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub facets: Facets,
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
}

fn terms(q: &str) -> Vec<String> {
    normalize(q).split_whitespace().map(|s| s.to_string()).collect()
}

fn trust_rank(level: &str) -> f64 {
    match level {
        "official" => 1.0,
        "verified" => 0.7,
        "community" => 0.4,
        _ => 0.3,
    }
}

struct Entry<'a> {
    recipe: &'a Recipe,
    info: RunnableInfo,
    name_l: String,
    id_l: String,
    tags_l: Vec<String>,
    cats_l: Vec<String>,
    tools_l: Vec<String>,
    summary_l: String,
    desc_l: String,
    author_l: String,
}

impl<'a> Entry<'a> {
    fn new(recipe: &'a Recipe, info: RunnableInfo) -> Self {
        Self {
            recipe,
            info,
            name_l: normalize(&recipe.name),
            id_l: normalize(&recipe.id),
            tags_l: recipe.tags.iter().map(|t| normalize(t)).collect(),
            cats_l: recipe.categories.iter().map(|t| normalize(t)).collect(),
            tools_l: recipe.tools.iter().map(|t| normalize(&format!("{} {}", t.name, t.description))).collect(),
            summary_l: normalize(&recipe.summary),
            desc_l: normalize(&recipe.description),
            author_l: normalize(&recipe.author.name),
        }
    }

    fn text_score(&self, q_terms: &[String]) -> Option<f64> {
        if q_terms.is_empty() {
            return Some(0.0);
        }
        let mut total = 0.0;
        for term in q_terms {
            let mut best: f64 = -1.0;
            if self.name_l == *term {
                best = best.max(100.0);
            } else if self.name_l.starts_with(term.as_str()) {
                best = best.max(80.0);
            } else if self.name_l.contains(term.as_str()) {
                best = best.max(60.0);
            }
            if self.id_l.contains(term.as_str()) {
                best = best.max(55.0);
            }
            if self.tags_l.iter().any(|t| t == term) {
                best = best.max(50.0);
            } else if self.tags_l.iter().any(|t| t.contains(term.as_str())) {
                best = best.max(35.0);
            }
            if self.cats_l.iter().any(|c| c == term) {
                best = best.max(40.0);
            }
            if self.tools_l.iter().any(|t| t.contains(term.as_str())) {
                best = best.max(35.0);
            }
            if self.summary_l.contains(term.as_str()) {
                best = best.max(30.0);
            }
            if self.desc_l.contains(term.as_str()) {
                best = best.max(15.0);
            }
            if self.author_l.contains(term.as_str()) {
                best = best.max(10.0);
            }
            if best < 0.0 {
                return None;
            }
            total += best;
        }
        Some(total)
    }
}

/// 目录搜索引擎：对内存中的条目做过滤、打分、分面计数与分页。
pub struct CatalogIndex {
    recipes: Vec<Recipe>,
}

impl CatalogIndex {
    pub fn new(recipes: Vec<Recipe>) -> Self {
        Self { recipes }
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn get(&self, id: &str) -> Option<&Recipe> {
        self.recipes
            .iter()
            .find(|r| r.id == id || r.canonical_ref() == id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn query(
        &self,
        q: &CatalogQuery,
        os: &str,
        arch: &str,
        available: &BTreeSet<String>,
        installed: &BTreeSet<String>,
    ) -> CatalogPage {
        let entries: Vec<Entry> = self
            .recipes
            .iter()
            .map(|r| Entry::new(r, r.runnable_info(os, arch, available)))
            .collect();
        let q_terms = terms(&q.q);
        let page_size = q.page_size.unwrap_or(24).clamp(1, 200);
        let page = q.page.unwrap_or(1).max(1);

        // 维度匹配（不含某维度时传 None）
        let matches = |e: &Entry, skip: Option<&str>| -> Option<f64> {
            // 基础筛选
            if q.runnable_only && !e.info.runnable {
                return None;
            }
            let dist = q.distributed.as_deref().unwrap_or("all");
            let is_installed = installed.contains(&e.recipe.id);
            match dist {
                "installed" if !is_installed => return None,
                "uninstalled" if is_installed => return None,
                _ => {}
            }
            if skip != Some("category") {
                if let Some(cat) = &q.category {
                    if !e.recipe.categories.iter().any(|c| c == cat) {
                        return None;
                    }
                }
            }
            if skip != Some("tags") && !q.tags.is_empty() {
                let all_mode = q.tags_mode.as_deref() == Some("all");
                let hit = |tag: &String| e.recipe.tags.iter().any(|t| t.eq_ignore_ascii_case(tag));
                let ok = if all_mode {
                    q.tags.iter().all(hit)
                } else {
                    q.tags.iter().any(hit)
                };
                if !ok {
                    return None;
                }
            }
            if skip != Some("transports") && !q.transports.is_empty() {
                if !q.transports.iter().any(|t| e.recipe.variants.iter().any(|v| &v.transport == t)) {
                    return None;
                }
            }
            if skip != Some("trusts") && !q.trusts.is_empty() {
                if !q.trusts.iter().any(|t| t == &e.recipe.trust.level) {
                    return None;
                }
            }
            e.text_score(&q_terms)
        };

        let mut hits: Vec<(usize, f64)> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            if let Some(score) = matches(e, None) {
                let text = if q_terms.is_empty() { 1.0 } else { score };
                let combined = if q_terms.is_empty() {
                    trust_rank(&e.recipe.trust.level) * 100.0 + e.recipe.popularity()
                } else {
                    text * (1.0 + 0.25 * trust_rank(&e.recipe.trust.level)) + e.recipe.popularity() * 0.05
                };
                hits.push((i, combined));
            }
        }

        let sort = q.sort.as_deref().unwrap_or("relevance");
        hits.sort_by(|a, b| {
            let (ea, eb) = (&entries[a.0], &entries[b.0]);
            let ord = match sort {
                "name" => ea.recipe.name.to_lowercase().cmp(&eb.recipe.name.to_lowercase()),
                "popularity" => eb
                    .recipe
                    .popularity()
                    .partial_cmp(&ea.recipe.popularity())
                    .unwrap_or(std::cmp::Ordering::Equal),
                _ => b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal),
            };
            ord.then_with(|| ea.recipe.id.cmp(&eb.recipe.id))
        });

        let total = hits.len();
        let items: Vec<CatalogItemSummary> = hits
            .iter()
            .skip((page - 1) * page_size)
            .take(page_size)
            .map(|(i, _)| summary(&entries[*i], installed.contains(&entries[*i].recipe.id)))
            .collect();

        // 分面计数
        let count = |skip: &str, key: &dyn Fn(&Entry) -> Vec<String>| -> BTreeMap<String, usize> {
            let mut map: BTreeMap<String, usize> = BTreeMap::new();
            for e in &entries {
                if matches(e, Some(skip)).is_some() {
                    for k in key(e) {
                        *map.entry(k).or_insert(0) += 1;
                    }
                }
            }
            map
        };
        let cat_counts = count("category", &|e| e.recipe.categories.clone());
        let tag_counts = count("tags", &|e| e.recipe.tags.clone());
        let tr_counts = count("transports", &|e| e.recipe.transports());
        let trust_counts = count("trusts", &|e| vec![e.recipe.trust.level.clone()]);

        let to_facets = |m: &BTreeMap<String, usize>| -> Vec<FacetCount> {
            let mut v: Vec<FacetCount> = m.iter().map(|(id, count)| FacetCount { id: id.clone(), count: *count }).collect();
            v.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
            v
        };

        let all_categories: Vec<FacetCount> = CATEGORIES
            .iter()
            .map(|(id, _)| FacetCount {
                id: (*id).into(),
                count: *cat_counts.get(*id).unwrap_or(&0),
            })
            .chain(
                cat_counts
                    .iter()
                    .filter(|(k, _)| !CATEGORIES.iter().any(|(c, _)| c == k))
                    .map(|(k, c)| FacetCount { id: k.clone(), count: *c }),
            )
            .collect();

        let mut facets = Facets {
            categories: to_facets(&cat_counts),
            tags: to_facets(&tag_counts),
            transports: to_facets(&tr_counts),
            trusts: to_facets(&trust_counts),
            all_categories,
        };
        facets.tags.truncate(40);
        let _ = category_label("files");

        CatalogPage { items, total, page, page_size, facets }
    }
}

fn summary(e: &Entry, installed: bool) -> CatalogItemSummary {
    let r = e.recipe;
    CatalogItemSummary {
        id: r.id.clone(),
        namespace: r.namespace.clone(),
        version: r.version.clone(),
        name: r.name.clone(),
        summary: r.summary.clone(),
        icon: r.icon.clone(),
        categories: r.categories.clone(),
        tags: r.tags.clone(),
        trust: r.trust.clone(),
        risk: r.risk.clone(),
        transports: e.info.transports.clone(),
        runtimes: e.info.runtimes.clone(),
        platforms_ok: e.info.platforms_ok,
        runnable: e.info.runnable,
        missing_runtimes: e.info.missing_runtimes.clone(),
        popularity: r.popularity(),
        tools_count: r.tools.len(),
        installed,
        installed_targets: vec![],
        deprecated: r.deprecated.is_some(),
    }
}
