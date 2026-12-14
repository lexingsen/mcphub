//! mcphub-core：纯领域逻辑（配方、IR、解析、差异、搜索、错误码），无 IO 与框架依赖。

pub mod catalog;
pub mod diff;
pub mod error;
pub mod model;
pub mod recipe;
pub mod resolve;

pub use catalog::{CatalogIndex, CatalogItemSummary, CatalogPage, CatalogQuery, FacetCount, Facets};
pub use diff::{compact_diff, line_diff, DiffLine};
pub use error::{Action, ApiError, ApiResult, ErrorCode};
pub use model::{now_ms, now_ts, HostEnv, InputMode, InputValue, InputView, ServerSpec};
pub use recipe::{Recipe, RunnableInfo, Variant, CATEGORIES, RISK_LABELS, TRUST_LEVELS};
pub use resolve::{expand, mask_spec, redact, resolve_for_target, select_variant, ResolveCtx, Resolved};
