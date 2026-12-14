# MCPhub 技术架构设计

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0.2 Draft · 2026-12-14（v0.2：形态由桌面应用调整为**本地 Web 应用**，移除 Tauri） |
| 关联文档 | [PRD](./PRD.md) · [市场条目与适配器规范](./catalog-spec.md) |
| 约束 | 后端 Rust；前端 React + TEA 组件库（`tea-component`）的 **Web 页面**；macOS / Linux / Windows；arm64 + x86_64 |

---

## 1. 架构目标与约束

| 目标 | 设计含义 |
| --- | --- |
| 写配置零事故 | 规划与执行分离（Plan → Apply）；写前快照；文件锁 + 原始哈希校验；临时文件 + 原子替换；保格式编辑；全程可回滚 |
| 跨 Agent 收敛差异 | 所有逻辑围绕规范 IR（`ServerSpec`）与 `AgentAdapter` trait；Agent 差异不泄漏到业务层与前端 |
| 本地优先、离线可用 | 目录、SQLite、快照都在本机；前端静态资源内嵌在二进制里、不依赖任何 CDN；网络仅用于可选同步且可关闭 |
| Web 形态、无桌面壳 | 单个 Rust 二进制（`mcphub`）在本机回环地址启动 HTTP 服务并托管前端；浏览器访问页面；**不使用 Tauri / Electron / 系统 WebView** |
| Web 与 CLI 同一内核 | 业务逻辑放在纯 Rust crate（`mcphub-core` 等）；HTTP 处理器与 `mcphub` CLI 都是薄封装，避免两套行为 |
| 全平台目标可交付 | 不绑定任何 GUI 工具链；每个平台/架构只需编译同一份 Rust 代码并为前端资源做一次 `npm run build`；进程树管理、路径、锁、权限抽象为平台模块并在 CI 中逐目标运行测试 |
| 本机服务安全 | 仅监听回环地址；安装级随机令牌换取 HttpOnly 会话 Cookie；校验 Host/Origin/CSRF；默认无 CORS；不提供公网访问模式 |

**非目标（MVP）**：多用户远程访问与账号体系、桌面托盘与登录自启（P1 作为可选常驻服务提供）、本地网关代理、云同步；其中常驻服务、自更新、网关可在同一内核上增量构建（§16）。

---

## 2. 系统总览

```
┌───────────────────────────── 浏览器（Chrome / Edge / Firefox / Safari）─────────────────────────────┐
│  http://127.0.0.1:43110/  →  React + TypeScript + tea-component 单页应用（SPA）                    │
│  市场 · 已安装(矩阵) · 体检 · 套装 · 项目 · 历史 · 设置                                              │
│        │ fetch /api/v1/*（Cookie + CSRF 头 + JSON）      │ EventSource /api/v1/events（SSE）        │
└────────┼──────────────────────────────────────────────────┼─────────────────────────────────────────┘
         │ 回环 HTTP（127.0.0.1）                            │
┌────────▼──────────────────────── `mcphub` 单二进制（Rust，tokio）──────────────────────────────────┐
│ mcphub-server（axum）：静态资源（rust-embed，内嵌前端 dist）· /auth 令牌换 Cookie · API 路由       │
│        · SSE 事件中心 · 鉴权/CSRF/Host 中间件 · CSP 安全头 · 目录浏览 fs_list_dirs · open_path     │
│ 应用服务 mcphub-app：CatalogService · DistributionService · BindingService · HealthService        │
│        AgentService · SnapshotService · SourceService · PresetService · DoctorService · UpdateSvc  │
│ 领域内核 mcphub-core：Recipe · ServerSpec(IR) · Resolver · Planner · Diff · DriftDetector ·        │
│        SearchIndex · PolicyEvaluator · ErrorCode                                                   │
│ 适配器 mcphub-adapters：claude-code · cursor · vscode · codex · gemini-cli · windsurf · cline ·    │
│        opencode · (P1: roo-code, continue, zed …)                                                  │
│ 基础设施：Store(SQLite) · Secrets(Keychain) · FsSafe(lock/atomic/snapshot) · ProcessMan(进程树)    │
│        · McpProbe · RuntimeProbe · CatalogSync · Watcher(notify) · RuntimeFile(pid/port)           │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
        ▲ 同一二进制的 CLI 子命令：mcphub open / apply / check / doctor / import / update …
        ▼
  各 Agent 配置文件（只读写其中的 MCP 段落）
  ~/.claude.json / .mcp.json · ~/.cursor/mcp.json · .vscode/mcp.json · ~/.codex/config.toml …
```

**为什么是「单二进制 + 浏览器」**

- 用户形态就是一个 Web 页面：无需安装桌面框架、无需分发不同内核的 WebView，浏览器即客户端。
- 前端资源在构建时 `npm run build` 产出静态文件，通过 `rust-embed` 编进 `mcphub` 二进制；发布物只有按平台/架构区分的压缩包（§12）。
- Rust 后端负责所有系统级操作（读配置、探测进程、钥匙串、浏览器无法获得的本地目录选择），浏览器只做展示与交互。
- 天然支持无桌面环境：服务器、容器、WSL 里运行 `mcphub --no-open`，通过 SSH 端口转发在本机浏览器访问同一套 UI。
- 代价：浏览器安全模型成为产品的一部分（§10.2 与 §15），必须认真处理令牌、Cookie、Host/Origin/CSRF、CSP。

**进程模型**

- 正常使用：终端运行 `mcphub`（等价 `mcphub start`）→ 启动 HTTP 服务（默认 `127.0.0.1:43110`）→ 自动打开浏览器 → 前台运行直到 `Ctrl+C`。
- 单实例：数据目录下的建议锁 + `runtime.json`（`pid`、`port`、`started_at`、`schema`，权限 0600，**不存令牌明文**）。再次运行 `mcphub` 时若检测到存活实例，则直接用现有端口打开浏览器（`mcphub --no-open` 则只打印访问说明）后退出；若为残留文件则清理后重新启动。
- 端口：默认 `43110`；被其他程序占用时自动尝试后续端口（最多 20 个），实际端口写入 `runtime.json` 并用于 Host 校验；全部占用则报错并提示 `--port`。
- 并发访问：Web 服务与 CLI 子命令（如 `mcphub apply`）可能同时访问数据库与配置文件 → SQLite 使用 WAL 模式且写事务短小；启动迁移前自动备份数据库文件；配置文件写入一律先拿**跨进程建议锁**（`fs4`，锁文件放在数据目录 `locks/<sha256(规范路径)>.lock`，不在用户配置目录留垃圾），锁内重读并校验原始哈希。
- 文件监听（`notify`）：让页面在 CLI 或用户手工改动后即时刷新；页面同时监听 `visibilitychange`/`focus` 事件触发一次刷新兜底。
- 服务停止后：已打开的页面 API 与 SSE 请求失败，前端显示全局「本地服务已停止/正在重连」横幅；服务恢复后（同一端口与令牌）自动重连。

---

## 3. 仓库与 Crate 划分

```
mcphub/
├─ crates/
│  ├─ mcphub-core/          # 纯领域逻辑：配方、IR、变量解析、规划/差异、漂移、搜索、策略；无 IO/框架依赖（可单测）
│  ├─ mcphub-adapters/      # AgentAdapter 实现 + 注册表 + 格式编辑（jsonc/toml/yaml）+ fixtures
│  ├─ mcphub-store/         # SQLite 仓储、迁移、快照与审计
│  ├─ mcphub-secrets/       # keyring 封装、会话令牌生成/校验、脱敏工具
│  ├─ mcphub-fs/            # 锁、原子写、权限、路径规范化、快照文件层（FsSafe）
│  ├─ mcphub-mcp/           # MCP 客户端探针（stdio/http/sse 握手、tools/list、进程树管理、token 估算）
│  ├─ mcphub-catalog/       # 目录源同步、签名校验、内置目录打包
│  ├─ mcphub-runtime/       # 运行时探测（node/uv/docker/...）
│  ├─ mcphub-app/           # 应用服务层（编排 core + 各基础设施），HTTP 层与 CLI 共用
│  ├─ mcphub-server/        # axum：静态资源内嵌、/auth、API 路由、SSE、安全中间件、单实例/端口管理
│  └─ mcphub-cli/           # `mcphub` 二进制入口（clap）：默认启动服务；open/apply/check/doctor/import/update 子命令
├─ src/                     # React 前端（Vite + TypeScript + tea-component，见 §11）
├─ catalog/                 # 内置精选目录（配方 JSON + 索引 + 签名公钥）
└─ docs/                    # PRD、架构、规范
```

依赖方向：`mcphub-core` ← 所有其他 crate；`mcphub-adapters` 依赖 `mcphub-core` + `mcphub-fs`；`mcphub-app` 依赖全部基础设施；`mcphub-server` 与 `mcphub-cli` 依赖 `mcphub-app`（`mcphub-cli` 的默认路径调用 `mcphub-server`）。**禁止** `mcphub-core` 依赖 `axum`、`tokio`（除 `tokio` 的取消原语可由上层传入外）或任何 HTTP/UI 概念。

**关键依赖选型（Rust）**

| 用途 | 选型 | 说明 |
| --- | --- | --- |
| 异步运行时 | `tokio` | 探针子进程、HTTP 服务、文件监听、并发控制 |
| Web 服务 | `axum` + `tower` / `tower-http` | 路由、中间件、静态资源、SSE、CORS/安全头（默认不启用 CORS） |
| 静态资源内嵌 | `rust-embed` | 将 `src/dist` 编入二进制；发布物无额外文件 |
| 序列化 | `serde` / `serde_json`（`preserve_order`） | JSON 保持键顺序 |
| JSONC | `jsonc-parser` | 保留注释与格式的最小编辑（VS Code、Cline 等） |
| TOML | `toml_edit` | 保格式、保注释地增删 `[mcp_servers.x]` |
| YAML | `yamlpatch`（或等价的块级编辑） | Continue 等 YAML 配置；无法保格式时适配器显式声明降级策略 |
| SQLite | `rusqlite`（`bundled`） + `r2d2` | 单机嵌入式，事务简单 |
| 密钥 | `keyring` | macOS Keychain / Windows Credential Manager / Linux Secret Service |
| 令牌/会话 | `rand` + `hmac` + `sha2` + `subtle` | 256 位随机令牌、常量时间比较、HMAC 签名会话值 |
| 文件监听 | `notify` | 漂移检测与外部变更刷新，防抖 300ms |
| 文件锁 | `fs4` | 跨进程建议锁、单实例锁 |
| 原子写 | `tempfile` + `persist` / `ReplaceFileW` | 同目录临时文件 → fsync → 替换 |
| HTTP 客户端 | `reqwest`（rustls） | 目录同步、远程探针、显式检查更新；不依赖系统 OpenSSL，利于交叉编译 |
| 进程管理 | `tokio::process` + `nix`（Unix）/ `windows`（Job Object） | 结束整个进程树，避免孤儿 `npx`/`docker` 子进程 |
| 签名 | `ed25519-dalek` | 目录源、更新清单签名（公钥编入应用） |
| 日志 | `tracing` + `tracing-subscriber` | 终端 + 本地滚动文件；脱敏层 |
| CLI | `clap` v4 | `mcphub` 子命令 |
| 类型导出 | `ts-rs` | Rust DTO → TS 类型，CI 校验无漂移 |

**前端产物进入二进制的时机**：`mcphub-server/build.rs` 在 release 构建时要求 `src/dist/index.html` 已存在（由 CI 先执行 `npm ci && npm run build`）；开发模式下通过环境变量 `MCPHUB_WEB_DIR` 指向 Vite 开发服务器，或直接使用 `npm run dev` 的反向代理（§11.5）。

---

## 4. 领域模型与核心类型

```rust
// mcphub-core::model
pub type ServerKey = String; // 写入 Agent 配置的条目名，如 "github"

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
pub enum Transport {
    Stdio {
        command: String,
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>, // 仅部分 Agent 支持
    },
    Http { url: String, headers: BTreeMap<String, String> },
    Sse  { url: String, headers: BTreeMap<String, String> },
}

/// 规范化 IR：所有适配器只围绕它读写
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSpec {
    #[serde(flatten)]
    pub transport: Transport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,   // None = Agent 不支持禁用标记，或由默认值决定
}

/// 语义哈希：忽略纯格式差异，用于漂移判定
pub fn semantic_hash(spec: &ServerSpec) -> String {
    let canonical = serde_json::to_string(spec).expect("spec serializes");
    sha256_hex(canonical.as_bytes())
}
```

`ServerSpec` 的字段顺序固定、`BTreeMap` 保证顺序，因此同一语义总是得到同一哈希。**未识别的 Agent 私有字段**不进入 `ServerSpec`，而由适配器在更新已有条目时保留（见 §5.3），并在漂移判定时忽略——否则 Agent 自己写入的元数据会导致误报漂移。

**领域对象与存储对象的映射**

| 领域概念 | 运行时结构 | 存储（§7） |
| --- | --- | --- |
| Recipe | `Recipe { id, version, meta, transport, variants, inputs, risk, trust, … }` | `catalog_items`（原文 JSON） |
| Instance | `Instance { id, recipe_id, version, server_key, spec, custom: bool }` + 输入 | `instances` / `instance_inputs`（密钥仅存 keyring 引用） |
| Binding | `Binding { id, instance_id, agent_id, scope, project_path, enabled, managed, applied_semantic_hash }` + 运行时派生状态 | `bindings` |
| Observed | 无独立存储 | 读取时由适配器实时解析 Agent 配置得出 |
| Snapshot | `Snapshot { id, reason, actor, files[] }`（`actor` 为 `web` 或 `cli`） | `snapshots` / `snapshot_files` |
| Plan | `DistributionPlan { id, created_at, targets[] }` | 仅内存 `PlanStore`（TTL 10 分钟），避免执行与预览不一致 |

---

## 5. 适配器框架

### 5.1 Trait 定义

```rust
// mcphub-adapters
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> &'static str;                 // "claude-code", "cursor", …
    fn meta(&self) -> AdapterMeta;                // 展示名、图标、适配器版本、文档链接
    fn capabilities(&self) -> &Capabilities;

    /// 轻量探测：可执行文件/应用目录 + 版本号（不读配置）
    fn detect(&self, host: &HostEnv) -> Vec<AgentInstallation>;

    /// 某安装 + 作用域对应的物理配置文件（可能不存在）
    fn targets(&self, inst: &AgentInstallation, scope: &Scope) -> Vec<ConfigTarget>;

    /// 读取 MCP 段落 → 原始条目（宽松：未知字段保留；解析失败返回带行列号的错误）
    fn read(&self, target: &ConfigTarget) -> Result<BTreeMap<ServerKey, RawEntry>, ReadError>;

    /// 纯函数：给定当前文件内容与操作集合，产出 WritePlan（不触碰磁盘）
    fn plan(&self, target: &ConfigTarget, current: Option<&FileSnapshot>, ops: &[EntryOp])
        -> Result<WritePlan, PlanError>;

    /// 实际写入；默认走通用 FsSafe（个别 Agent 如 Claude Code 用户级可走官方 CLI）
    fn apply(&self, plan: &WritePlan, fs: &dyn FsSafe) -> Result<ApplyOutcome, ApplyError>;
}

pub struct Capabilities {
    pub format: ConfigFormat,                      // Json | Jsonc | Toml | Yaml
    pub transports: TransportMask,                 // Stdio | Http | Sse
    pub scopes: ScopeMask,                         // User | Project
    pub supports_disabled_flag: bool,
    pub env_interpolation: Option<EnvInterpolation>, // 支持在配置文件中写 "${env:NAME}" 等引用
    pub per_target_key: KeyPolicy,                 // 命名规则与长度/字符限制
    pub max_servers: Option<usize>,
    pub write_via: WriteVia,                       // DirectFile | Cli(…)
}

pub enum EntryOp {
    Upsert { key: ServerKey, spec: ServerSpec },
    Remove { key: ServerKey },
    SetEnabled { key: ServerKey, enabled: bool },
}
```

`plan` 必须是**纯函数**（同样的输入永远得到同样的输出，不读系统时间、不读环境），这样它才能：

1. 在向导中直接用于预览；
2. 在 `Apply` 前针对磁盘最新内容重算一次并与已确认的 `new_content` 比对，不一致即中止（防止预览与落盘之间发生外部修改）；
3. 被 `mcphub check --dry-run` 在 CI 中复用。

### 5.2 写入方式：直写文件 vs 官方 CLI

| Agent | 写入方式 | 理由 |
| --- | --- | --- |
| 大多数 Agent | 直写配置文件（保格式编辑） | 路径与结构明确，可精确 diff 与原子替换 |
| Claude Code 用户级 | 优先调用 `claude mcp add/remove -s user …`（若 CLI 可用）；否则回退到直写并标注风险 | 用户级条目存放在 `~/.claude.json` 中，结构复杂且有内部状态，官方 CLI 更稳妥 |
| 其他提供官方管理命令的 Agent | 适配器可声明 `Cli` 写入（P1 逐步评估） | 以官方行为为准，降低格式变更风险 |

无论哪种方式，快照、回滚（CLI 写入的回滚是在恢复快照前用同一 CLI 恢复或整体恢复文件）与写入后的回读校验都一致执行。

### 5.3 保格式编辑策略

| 格式 | 解析/编辑 | 新建文件 | 注意点 |
| --- | --- | --- | --- |
| JSON（严格） | `serde_json` + `preserve_order` | 2 空格缩进，带换行 | Cursor `mcp.json` 等；若文件实际含注释导致解析失败，回退用 JSONC 解析器读取，写回仍保留注释 |
| JSONC | `jsonc-parser` 做 AST 最小编辑 | 写干净 JSON（JSONC 是合法超集） | VS Code `mcp.json`、Cline 设置等；**注释与无关键必须原样保留** |
| TOML | `toml_edit::DocumentMut` 增删 `[mcp_servers.<key>]` 表及其子键 | 最小合法 TOML | Codex `config.toml`；保留其他表、注释与键顺序 |
| YAML | 块级/YAML Patch 编辑（`yamlpatch`） | 最小合法 YAML | Continue 等；若文档结构无法安全定位，返回 `PlanError::UnsupportedLayout` 并建议手动编辑，不整篇重排 |

通用规则：

- 检测并保留原文件的编码标记（UTF-8 BOM）、换行风格（CRLF/LF）与末尾换行。
- 权限：已有文件保持原 mode；新建文件若含密钥，Unix 写 `0600`；Windows 用继承的受保护 ACL（不额外放宽）。
- 目标是符号链接时：先 `canonicalize`，必须仍落在该 Agent 允许的配置根内，否则拒绝写入（防路径逃逸）。
- 更新已存在条目时，保留 Hub 不认识的条目内私有字段（如 Agent 自己写入的 `disabledTools`），仅覆盖 Hub 管理的字段；若因此导致语义哈希与期望不一致，在 plan 中附带提示但不视为失败。
- 文件过大（> 5 MB）或疑似非文本 → `PlanError::TooLarge` / `UnsupportedEncoding`，不尝试写入。

### 5.4 适配器知识库与版本化

- 每个适配器带 `adapter_version`（semver），随应用发布；变更记录写在 `mcphub-adapters/CHANGELOG.md`。
- 检测与能力表是数据驱动的（路径模板、环境变量、App 数据目录由 `HostEnv` 解析），例如 VS Code 的全局存储目录需按 OS 解析（`%APPDATA%/Code/User/globalStorage/...`、`~/Library/Application Support/Code/User/globalStorage/...`、`~/.config/Code/User/globalStorage/...`），Insiders 视为另一 Agent 条目。
- 每次发布前在 CI 中运行全部 fixture 测试（§13）。适配器失败时降级为**只读观察**：仍能展示条目，但不允许写入，并在 Agent 卡片上说明「当前版本暂不支持写入」。

---

## 6. 分发事务管线

### 6.1 时序

```
浏览器                   mcphub-server / DistributionService       FsSafe / Store / Adapters          Agent 文件 / MCP 进程
 │ POST distribution_preview ─▶ │
 │                          │ 1 解析绑定意图（复用/新建实例 Spec）
 │                          │ 2 能力校验（传输/作用域/变量/策略/冲突）
 │                          │ 3 对每个目标：加锁→读当前文件→adapter.plan(纯函数)
 │                          │ 4 汇总 warnings（明文密钥、首次风险条目…）
 │ ◀─── DistributionPlan ───│ 5 存入 PlanStore(id, TTL 10min)，返回 diff
 │  [用户确认]
 │ POST distribution_apply ─▶ │
 │                          │ 6 取出 Plan（过期→要求重新预览）
 │                          │ 7 逐目标：
 │                          │    a 快照相关文件（含"将新建"标记）──────────────▶ snapshots
 │                          │    b 文件锁 → 重读 → 原始哈希 == plan.base？否→该目标中止
 │                          │    c 重跑 adapter.plan 校验 new_content 未漂移
 │                          │    d 原子写（temp + fsync + replace）────────────▶ 写入成功
 │                          │    e 回读校验（解析 + 语义哈希 == 期望）
 │                          │    f 更新 binding(applied_hash) ─────────────────▶ DB
 │                          │    g 若立即体检 → tokio::spawn 探针 ─────────────▶ 握手 + tools/list
 │ ◀─── ApplyReport ────────│ 8 汇总逐目标结果；健康结果经 SSE 异步推送
```

### 6.2 安全写入原语（`mcphub-fs::FsSafe`）

```rust
pub trait FsSafe {
    fn lock(&self, canonical_path: &Path) -> Result<FileLock>;              // 跨进程建议锁（数据目录 locks/）
    fn atomic_write(&self, path: &Path, bytes: &[u8], mode: WriteMode) -> Result<()>;
    fn snapshot(&self, paths: &[PathBuf], reason: SnapshotReason) -> Result<SnapshotId>;
}
```

- **原子写**：在目标同目录创建临时文件（同卷才能原子 rename）→ 写入 → `fsync`（Unix）或 `FlushFileBuffers`（Windows）→ 替换目标。Unix 用 `rename`；Windows 优先 `ReplaceFileW`，目标不存在时用 `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`，被占用（共享冲突）时返回可读错误「文件正被其他程序占用，请关闭后重试」。
- **新建文件**：先写临时文件再 `rename` 到目标；若目标目录不存在则创建（仅限适配器声明的配置目录）。
- **锁粒度**：以规范路径为单位；锁文件放数据目录避免污染用户目录；锁在进程崩溃时由操作系统自动释放（建议锁）。
- **快照**：内容去重存储（zlib 压缩 + sha256），`existed=false` 用于回滚时删除新建文件；保留策略在 `SnapshotService` 中执行（每文件最近 20 份且 ≤ 30 天，置顶除外）。

### 6.3 漂移检测

- `BindingState`：`Synced | Drifted | Missing | Error { message } | Unsupported | AgentMissing`（`SyncState` 为运行时派生值，不入库）。
- 语义比较来源：`adapter.read()` 得到 `RawEntry` → 适配器转换为 `ServerSpec` → `semantic_hash` 与 `binding.applied_semantic_hash` 比较；条目的启用/禁用状态单独参与判定。
- 触发：文件监听事件（防抖 300ms）、页面 `visibilitychange`/`focus` 时前端调用 `bindings_refresh`、手动刷新按钮、健康检查完成时。变更文件若不在任何绑定/观察路径内则忽略。
- 漂移解析：
  - `OverwriteFromHub`：生成一次普通的单目标分发计划（同样快照/锁/校验）；
  - `AdoptFromFile`：将文件当前 IR 写回实例的 `custom_spec`（标记 `customized=true`，此后分发以它为准），更新 `applied_semantic_hash`；
  - `Unmanage`：删除绑定，文件不动；条目转为观察对象。
- 优化：一次编辑事件可能影响同一文件中多个绑定，批量重新评估并只发一次 `binding://state` 事件。

---

## 7. 存储与密钥

### 7.1 路径

| 用途 | macOS | Windows | Linux |
| --- | --- | --- | --- |
| 应用数据 | `~/Library/Application Support/MCPHub/` | `%APPDATA%\MCPHub\` | `~/.local/share/mcphub/` |
| 缓存（目录临时文件） | `~/Library/Caches/MCPHub/` | `%LOCALAPPDATA%\MCPHub\cache\` | `~/.cache/mcphub/` |
| 日志 | `~/Library/Logs/MCPHub/` | `%LOCALAPPDATA%\MCPHub\logs\` | `~/.local/state/mcphub/logs/` |

数据目录（`--data-dir` 或 `MCPHUB_HOME` 可覆盖，E2E 测试与便携模式使用）内：`mcphub.db`（SQLite WAL）、`auth.token`（0600，安装级访问令牌）、`runtime.json`（0600，存活实例的 pid/port）、`locks/`、`backups/db-<version>-<ts>.sqlite`、`blobs/`（快照压缩内容）、`logs/`。

### 7.2 SQLite 模式（迁移脚本随版本发布）

```sql
CREATE TABLE sources (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL,          -- builtin | local_file | local_dir | remote | git
  name TEXT NOT NULL, location TEXT, enabled INTEGER NOT NULL DEFAULT 1,
  priority INTEGER NOT NULL DEFAULT 100, signature_status TEXT, -- valid | unsigned | invalid
  last_synced_at INTEGER, last_error TEXT
);

CREATE TABLE catalog_items (
  item_id TEXT NOT NULL, source_id TEXT NOT NULL, version TEXT NOT NULL,
  name TEXT NOT NULL, summary TEXT, categories_json TEXT, tags_json TEXT,
  transport TEXT, trust_level TEXT, risk_json TEXT, runtime_json TEXT,
  platforms_json TEXT, popularity REAL, updated_at TEXT, manifest_json TEXT NOT NULL,
  PRIMARY KEY (item_id, source_id, version)
);
CREATE TABLE catalog_latest (                        -- 每个源每个条目的最新可解析版本（物化）
  item_id TEXT NOT NULL, source_id TEXT NOT NULL, latest_version TEXT NOT NULL,
  search_text TEXT NOT NULL,                         -- 小写归一化的 name/id/tags/summary/author/tools
  PRIMARY KEY (item_id, source_id)
);

CREATE TABLE instances (
  id TEXT PRIMARY KEY, recipe_id TEXT, recipe_source TEXT, version TEXT NOT NULL,
  server_key TEXT NOT NULL, spec_json TEXT NOT NULL, custom INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE instance_inputs (
  instance_id TEXT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
  key TEXT NOT NULL, kind TEXT NOT NULL,              -- plain | secret_ref | from_env
  value TEXT,                                        -- 明文非密钥 / keyring 账户名 / 系统环境变量名
  PRIMARY KEY (instance_id, key)
);
CREATE TABLE bindings (
  id TEXT PRIMARY KEY,
  instance_id TEXT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
  agent_id TEXT NOT NULL, scope TEXT NOT NULL,       -- user | project
  project_path TEXT,                                 -- 规范化后的项目根；user 级为 NULL
  agent_server_key TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1,
  applied_semantic_hash TEXT, applied_raw_hash TEXT, last_error TEXT,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
  UNIQUE (agent_id, scope, project_path, agent_server_key)
);

CREATE TABLE snapshots (
  id TEXT PRIMARY KEY, reason TEXT NOT NULL, actor TEXT NOT NULL,   -- web | cli
  note TEXT, pinned INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL
);
CREATE TABLE snapshot_files (
  snapshot_id TEXT NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
  path TEXT NOT NULL, existed INTEGER NOT NULL, sha256 TEXT, blob_path TEXT, mode INTEGER,
  agent_id TEXT, binding_id TEXT
);
CREATE TABLE events (                                  -- 审计日志
  id INTEGER PRIMARY KEY AUTOINCREMENT, ts INTEGER NOT NULL, kind TEXT NOT NULL,
  actor TEXT NOT NULL, payload_json TEXT NOT NULL      -- 写库前经脱敏器处理
);
CREATE TABLE presets (id TEXT PRIMARY KEY, name TEXT, description TEXT, body_json TEXT, builtin INTEGER);
CREATE TABLE settings (key TEXT PRIMARY KEY, value_json TEXT NOT NULL);
-- 说明：BindingState（Synced / Drifted / Missing / Error …）是运行时由「文件当前内容 + applied_semantic_hash」
-- 派生出的值，不单独入库，避免与真实文件状态不一致。
```

**密钥**：`secret_ref` 的 `value` 为 keyring 账户名，如 `instance/{instance_id}/GITHUB_TOKEN`，服务名为 `com.mcphub.app`（稳定反向域名）。Linux 若 Secret Service 不可用：不落明文，提示用户改用「引用系统环境变量」模式。密钥值只在以下时刻进入内存：分发解析、健康检查、用户显式点击「显示」。所有 `tracing` 输出与错误信息经过脱敏层（收集到的所有密钥值逐一替换为 `••••`，并额外过滤常见 Token 形态）。

---

## 8. 市场目录与搜索

### 8.1 目录源同步

```rust
pub trait CatalogSource {
    fn sync(&self, ctx: &SyncCtx) -> Result<SourceSnapshot, SyncError>;
}
```

- `BuiltinSource`：随二进制嵌入（`include_dir` 或编译期生成）的 `index.json` + 条目签名；启动时若库内无内置源则灌入。在线更新使用同一索引格式，下载后校验 `ed25519` 签名与 `generatedAt` 单调递增，失败则丢弃并保留旧版。
- `LocalFileSource` / `LocalDirSource`：读取本机索引或目录（路径通过页面「目录浏览」弹窗或手动输入指定）；仅做结构校验，标为 `unsigned`。
- `RemoteIndexSource`：HTTPS GET，限制大小（≤ 5 MB）与超时；若索引带签名且签名有效标 `valid`，否则 `unsigned`（UI 展示）。
- 同步是「替换该源的物化视图」：事务内删除旧 `catalog_latest`、写入新条目、重建内存搜索索引；失败不动旧数据。
- 版本选择：同一 `(item, source)` 下按 semver 取最高且在支持 schema 范围内的版本；配方 `schemaVersion` 高于本应用支持的版本时忽略该条目并记录警告（向前兼容）。

### 8.2 搜索与过滤

目录规模预估：内置 100～300，加上自定义源通常 < 5,000。因此不引入全文检索引擎的复杂度：

- `SearchIndex` 将 `catalog_latest` 加载进内存（5,000 条 × 约 2 KB ≈ 10 MB），提供纯函数 `query(&self, CatalogQuery) -> CatalogPage`，可在单元测试中穷举边界。
- 文本匹配：小写 + Unicode NFKC 归一化后的**子串匹配**，天然支持中文与 `mcp-server-filesystem` 这类标识符；多关键词 AND。
- 打分（每个关键词取最佳命中字段，求和）：

| 字段 | 命中方式 | 分值 |
| --- | --- | --- |
| name | 完全相同 / 前缀 / 包含 | 100 / 80 / 60 |
| id | 包含 | 55 |
| tags | 任一标签完全等于 / 包含 | 50 / 35 |
| category | 完全等于 | 40 |
| tools | 工具名或描述包含 | 35 |
| summary | 包含 | 30 |
| description | 包含 | 15 |
| author | 包含 | 10 |

- 最终分 = 文本分 × 精选权重 + `popularity` 归一化加分；无关键词时按「精选权重 + popularity」排序（对应「综合」）。
- 过滤：平台可运行性（按当前 OS/arch 是否存在变体 + 运行时是否就绪）、传输、信任等级、分发状态；不同维度 AND，同维度多选 OR；标签可切换为 AND 模式。
- 分面计数：对每个维度，用「去掉该维度条件后的其他条件」过滤后的结果集计数。
- 超过 20,000 条时再启用 SQLite FTS5 trigram 作为前置召回（接口不变，仅替换 `SearchIndex` 实现）。

### 8.3 配方探测数据

「提供的工具」来自目录构建流水线（§12.4 离线任务）：在隔离容器中对每个条目执行与用户端相同的 `McpProbe`，把 `tools/list` 摘要（名称、描述、Schema 大小）写入索引；用户端不做任何联网探测来补全工具列表。若某条目从未被探测，详情页如实显示「暂无工具信息」。

---

## 9. 健康检查与进程管理

### 9.1 探针（`mcphub-mcp`）

```rust
pub struct ProbeRequest {
    pub spec: ServerSpec,          // 已解析的 IR（密钥仅存在于本次内存）
    pub cwd: Option<PathBuf>,      // 项目级绑定传项目根
    pub timeout: Duration,         // 默认 10s，配方可声明 5–60s
}
pub struct ProbeReport {
    pub status: HealthStatus,      // Healthy | Unhealthy { class: ErrorClass, hint: String }
    pub latency_ms: u64,
    pub protocol_version: Option<String>,
    pub server_info: Option<ServerInfo>,
    pub tools: Vec<ToolSummary>,   // 名称、描述、schema_json_bytes
    pub stderr_excerpt: Option<String>, // 末尾 4KB，已脱敏
    pub checked_at: i64,
}
```

**stdio**：`tokio::process::Command` 启动；stdin/stdout 按 MCP stdio 规范换行分隔 JSON-RPC；stderr 由独立任务环形缓冲读取；流程 `initialize` → `notifications/initialized` → `tools/list`（循环 `nextCursor`，上限 20 页防失控）→ 关闭 stdin 并终止进程树。`initialize` 中 `protocolVersion` 取应用支持的列表，以服务端协商返回为准；`clientInfo` 标识为 `mcphub/<version>`。

**Streamable HTTP**：`POST` JSON-RPC，`Accept: application/json, text/event-stream`；响应可能是单个 JSON 或 SSE 流（逐事件解析直到拿到对应 `id` 的响应）；记录响应头 `Mcp-Session-Id` 并在后续请求携带；结束时 `DELETE` 释放会话（失败忽略）。**旧版 SSE**：`GET` 建立流，等待 `endpoint` 事件得到消息 POST 地址，后续同上。

**超时与取消**：整体超时 + 单步超时；`CancellationToken` 取消时立即终止子进程并返回 `Cancelled`（不记入错误分类）。服务层用信号量限制并发 3。

**错误分类**：按 PRD §7.5 的枚举归类；判定顺序：启动失败（`NotFound`/`PermissionDenied` → `runtime_missing`/`spawn_failed`）→ 超时 → 协议握手错误（非 JSON、版本不符）→ HTTP 401/403 或 stderr/错误消息含鉴权关键词 → 其余 `unknown`。每次分类都附带可执行的 `hint` 与 `suggested_actions`。

### 9.2 进程树终止

- Unix：子进程放入独立进程组（`process_group(0)`），终止时向进程组发 `SIGTERM`，2 秒后 `SIGKILL`。
- Windows：创建即放入 Job Object（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），终止时 `TerminateJobObject`；同时设置 `CREATE_NO_WINDOW` 避免闪出控制台窗口。
- 目的：`npx` → `node` → 孙进程、`docker run` 客户端等不会成为孤儿进程；服务退出时清理所有未结束的探针。

### 9.3 上下文估算

```rust
pub fn estimate_tokens(tools: &[ToolSummary]) -> u32 {
    // 仅对 tools/list 的 JSON 负载做字节/4 启发式，四舍五入；UI 必须标注「估算」
    let bytes: usize = tools.iter().map(|t| t.schema_json_bytes + t.name.len() + t.description.len()).sum();
    ((bytes as f64) / 4.0).round() as u32
}
```

按 Agent 汇总「已启用且健康（或未知但已启用）的绑定」的估算和；健康检查后缓存于内存 `HealthCache`，矩阵行列合计直接读取缓存。

---

## 10. 本地 Web 服务与 API 契约

### 10.1 服务启动与浏览器接入

```
$ mcphub
MCPhub v1.0.0 · 数据目录 ~/.local/share/mcphub
本地服务已启动：http://127.0.0.1:43110
正在打开浏览器…（如未自动打开，请复制下方带令牌的链接）
  http://127.0.0.1:43110/auth?token=<64-hex>
按 Ctrl+C 停止服务
```

- 浏览器打开 `/auth?token=<token>`：服务端用**常量时间比较**校验令牌 → 成功则 `Set-Cookie: mcphub_session=<HMAC 签名值>; HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000` → `302` 跳转到 `/`。令牌不出现在跳转后的页面 URL 与浏览器历史中，前端**不接触也不存储令牌**。
- 会话 Cookie 值 = `v1.<issued_at>.<HMAC-SHA256(派生密钥, "v1." + issued_at)>`；派生密钥由 `auth.token` 经 HKDF 得到。服务重启后令牌不变 → 已建立的会话仍有效；`mcphub reset-token` 轮换令牌使所有会话立即失效。
- 未认证访问 `/`：仍返回 SPA 壳（不含数据），页面调用 `/api/v1/app_info` 得到 `401` 后展示「需要从启动器打开」引导页（提示运行 `mcphub open`，或粘贴启动终端中带令牌的链接）。粘贴链接会在浏览器请求 `/auth`，完成换 Cookie。
- 自动打开浏览器：macOS `open`、Linux `xdg-open`、Windows `cmd /c start`（不经过 shell 拼接，直接 `Command::new` 传参）；失败或 `--no-open` 时仅打印 URL。服务运行在 WSL/容器/远程主机时使用 `--no-open` + 端口转发（`ssh -L 43110:127.0.0.1:43110 host`），把带令牌的 URL 在本机浏览器打开即可。
- 单实例与退出：再次执行 `mcphub` 时若 `runtime.json` 指向的进程存活，则读取端口并打开浏览器（不改令牌）；`mcphub stop` 向存活实例发送带令牌的 `POST /api/v1/server_shutdown`，或由用户在终端 `Ctrl+C`。

### 10.2 本地 Web 安全模型（必须实现，不可选）

| 风险 | 措施 |
| --- | --- |
| 恶意网页在用户浏览器中访问 `127.0.0.1` 发起操作（CSRF） | 无有效会话 Cookie 一律 `401`；Cookie `SameSite=Strict` + `HttpOnly`；所有**变更类**请求必须携带自定义头 `X-MCPhub-CSRF: 1` 且 `Content-Type: application/json`（跨站表单无法设置）；`Origin` 存在时必须等于本服务源 |
| DNS 重绑定（攻击者域名解析到 127.0.0.1 以绕过同源策略） | 校验 `Host` 头：主机名必须是 `127.0.0.1`、`localhost` 或 `[::1]`，端口必须等于本次监听端口（仅开发模式可通过 `--dev-origins` 放行 Vite 端口）；不满足返回 `403` |
| 跨站读取响应 | 不输出任何 `Access-Control-Allow-Origin` 头；`OPTIONS` 不返回放行 |
| 局域网其他机器访问 | 默认且仅监听回环地址；**不提供** `--host 0.0.0.0` 选项（多用户远程模式为 P2，需单独设计鉴权与 TLS） |
| 点击劫持 | 响应头 `X-Frame-Options: DENY` 与 CSP `frame-ancestors 'none'` |
| 令牌泄露 | `auth.token` 权限 0600；不进日志、不进 `runtime.json`、不进遥测；`mcphub reset-token` 可轮换；错误页不回显请求 URL 中的查询串 |
| XSS 升级为本地 API 滥用 | CSP（见下）；Markdown 描述经白名单过滤且禁用原始 HTML；React 默认转义；依赖审计 |
| 脚本/自动化访问 | 仅 `Authorization: Bearer <auth.token>` 可绕过 Cookie+CSRF（供未来 CLI/脚本调用 API）；日志不记录该头 |

**安全响应头**（静态资源与 API 响应统一添加）：

```
Content-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline';
  img-src 'self' data: https:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none';
  base-uri 'none'; form-action 'self'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
X-Frame-Options: DENY
Cache-Control: no-store   （仅 API 与 index.html；带哈希的静态资源为 public, max-age=31536000, immutable）
```

`style-src 'unsafe-inline'` 是因为 `tea-component` 等组件库运行时注入样式需要；脚本保持严格 `'self'`。所有前端资源本地打包，无 CDN、无外部脚本、无内联事件处理器。

### 10.3 路由与传输

| 路由 | 方法 | 说明 |
| --- | --- | --- |
| `/auth?token=…` | GET | 换取会话 Cookie 后 302 到 `/` |
| `/api/v1/app_info` | POST | 免登录可调用的探测（只返回 `{auth: "ok"\|"required", version}`），用于未授权引导页 |
| `/api/v1/commands/<name>` | POST | 所有业务命令统一入口：请求体 `{ "args": {…} }`，响应 `{ "ok": true, "result": … }` 或 `{ "ok": false, "error": ApiError }` |
| `/api/v1/events` | GET (SSE) | 事件流：`event: binding://state\ndata: {…}\n\n`；每 15s 发送注释心跳；服务关闭时发送 `event: server://shutdown` |
| `/api/v1/files/dirs` | GET | 目录浏览（服务端本机目录选择器，见 §10.5） |
| `/api/v1/download/…` | POST | 生成并下载导出物（诊断包、脱敏审计、分享包），响应 `Content-Disposition: attachment` |
| `/api/v1/healthz` | GET | 存活探测（无业务数据，供 `mcphub open` 判断实例是否存活；仍需正确 Host） |
| 其余 GET（非 `/api`、非 `/auth`） | GET | SPA 回退：返回 `index.html`（不缓存） |

`POST /api/v1/commands/<name>` 统一入口的好处：鉴权、CSRF、请求大小限制（1 MB，导出/导入另设 10 MB）、统一错误结构只需在一个中间件里实现；命令名是一等枚举，未知命令返回 `404 UNKNOWN_COMMAND`。SSE 由服务端 `broadcast::channel` 驱动，连接时先发送 `event: hello`（含服务实例 id）。

```ts
// 前端 API 客户端（src/shared/api/client.ts）
export async function call<K extends keyof Commands>(
  name: K, args: Commands[K]["args"],
): Promise<Commands[K]["result"]> {
  const res = await fetch(`/api/v1/commands/${name}`, {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json", "X-MCPhub-CSRF": "1" },
    body: JSON.stringify({ args }),
  });
  if (res.status === 401) throw new UnauthorizedError();
  const body = await res.json();
  if (!body.ok) throw new ApiError(body.error);
  return body.result;
}
```

### 10.4 命令清单（P0）

| 命令 | 参数 → 返回 | 说明 |
| --- | --- | --- |
| `bootstrap` | `()` → `BootstrapInfo` | 平台/架构、版本、Agent、运行时、计数、首次运行标记；首屏一次拿全 |
| `agents_rescan` | `()` → `AgentView[]` | 重新探测并刷新缓存 |
| `agents_set_path` | `{agentId, path}` → `AgentView` | 手动指定安装/配置路径 |
| `servers_observe` | `{agentId, scope, projectPath?}` → `ObservedEntry[]` | 读取该目标的 MCP 段落（已托管/观察） |
| `adopt_observed` | `{agentId, scope, projectPath?, key}` → `Binding` | 接管观察对象 |
| `catalog_query` | `CatalogQuery` → `CatalogPage` | 搜索/过滤/排序/分页 + 分面 |
| `catalog_get` | `{itemId, version?}` → `RecipeDetail` | 详情（含工具、输入声明、风险、兼容性） |
| `sources_list` / `sources_add` / `sources_remove` / `sources_sync` | … | 市场源管理 |
| `instances_list` | `()` → `InstanceView[]` | 实例 + 绑定 + 健康摘要（矩阵数据源） |
| `instances_save` | `{draft}` → `InstanceView` | 「仅安装」：创建/更新实例（不写任何 Agent 文件） |
| `distribution_preview` | `DistributionRequest` → `DistributionPlan` | 核心：生成逐目标 diff、警告、planId |
| `distribution_apply` | `{planId}` → `ApplyReport` | 执行已确认的计划 |
| `bindings_refresh` | `{projectPath?}` → `BindingState[]` | 重新评估漂移/缺失状态（页面聚焦时调用） |
| `bindings_set_enabled` | `{bindingId, enabled}` → `Binding` | 矩阵启停 |
| `bindings_remove` | `{bindingId}` → `ApplyReport` | 从此 Agent 移除 |
| `instances_uninstall` | `{instanceId}` → `ApplyReport[]` | 从所有 Agent 移除并删除实例/密钥 |
| `drift_resolve` | `{bindingId, action: "overwrite" \| "adopt" \| "unmanage"}` → `Binding` | 漂移三选一 |
| `health_check` | `{target: instance \| binding}` → `ProbeReport` | 单次体检（结果同时经 SSE 广播） |
| `health_check_all` | `()` → `{jobId}` | 批量体检（并发 3，可 `health_cancel`） |
| `snapshots_list` | `{filter, page}` → `SnapshotPage` | 历史 |
| `snapshots_diff` | `{snapshotId, path}` → `UnifiedDiff` | 与当前文件对比 |
| `snapshots_restore` | `{snapshotId}` → `ApplyReport` | 恢复前自动再快照 |
| `fs_list_dirs` | `{path?}` → `DirListing` | 服务端目录浏览（见 §10.5） |
| `open_path` | `{path, reveal?}` → `()` | 用系统默认程序打开已登记的配置/日志/快照文件 |
| `settings_get` / `settings_update` | … | 设置 |
| `update_check` | `()` → `UpdateInfo` | 仅在用户点击时联网查询新版本（可关闭） |
| `server_shutdown` | `()` → `()` | 停止本地服务（需弹窗二次确认） |

事件（SSE）：`binding://state`、`drift://changed`、`health://updated`、`agents://changed`、`catalog://synced`、`job://progress`、`server://shutdown`。前端收到事件后只做 Query 失效或局部 patch。

### 10.5 浏览器缺失能力的后端替代

Web 页面不能直接获得本机绝对路径、不能启动本地程序，由后端在同一回环鉴权之下提供：

| 浏览器能力缺口 | 方案 |
| --- | --- |
| 选择项目目录 / 本地市场源目录 | `fs_list_dirs`：返回父目录、子目录列表（仅名称与是否隐藏，**不返回文件内容**）、Windows 盘符根；前端用弹窗目录树/面包屑展示，仍允许手动粘贴路径。默认从用户主目录开始。 |
| 打开配置文件 / 日志目录 / 快照文件 | `open_path`：仅允许打开「已登记的 Agent 配置路径、数据目录内的日志与快照文件、项目目录」；用 `open` / `xdg-open` / `explorer`（或 `open` 的 reveal 变体）调用系统默认程序，路径经规范化校验，不执行任意命令 |
| 深链唤起安装/导入 | 不再有自定义协议。分享 = 下载 `.mcphub.json` 或复制 JSON 文本；导入 = 页面上传文件 / 拖拽 / 粘贴文本，或 `mcphub import <file|url>` 由 CLI 打开浏览器到预填的导入预览页（仍只生成预览，不自动写入） |
| 系统托盘 / 后台通知 | 不提供。长任务进度在页面内展示；页面标签标题反映进行中任务数 |
| 服务退出 | 设置页「停止本地服务」按钮（二次确认）或终端 `Ctrl+C` / `mcphub stop` |

### 10.6 错误模型

```rust
#[derive(Serialize)]
pub struct ApiError {
    pub code: ErrorCode,        // 稳定枚举，如 FILE_LOCKED、CONFIG_PARSE_ERROR、PLAN_EXPIRED、FILE_CHANGED、RUNTIME_MISSING
    pub message: String,        // 英文兜底；前端优先按 code 映射 i18n
    pub detail: Option<serde_json::Value>, // 路径、行列号、目标 agentId 等结构化信息
    pub remediation: Vec<Action>,          // 可执行按钮：OpenFile / CopyCommand / Retry …
}
```

前端按 `code` 决定交互（例如 `FILE_CHANGED` 自动触发重新预览），按 `remediation` 渲染修复按钮，不解析 `message` 文本。错误码完整列表见 [catalog-spec.md §6](./catalog-spec.md#6-错误码稳定枚举)。

---

## 11. 前端架构（React + tea-component Web SPA）

### 11.1 技术栈与原则

| 项 | 选择 | 说明 |
| --- | --- | --- |
| 构建 | Vite + TypeScript（strict） | 产物 `src/dist` 静态文件，由 `mcphub-server` 内嵌托管 |
| 路由 | React Router（`BrowserRouter`） | 服务端对非 `/api` GET 回退 `index.html`；市场过滤/分页等状态写入 URL 查询串，可收藏、可后退 |
| 服务端状态 | TanStack Query | 缓存、失效（由 SSE 事件驱动）；乐观更新仅用于矩阵启停开关 |
| 界面状态 | Zustand + URL search params | 临时 UI 状态（抽屉、向导草稿、目录选择器） |
| 组件库 | **tea-component**（M0 验证与 React 版本匹配后锁定） | 布局、导航、表格、表单、抽屉、弹窗、标签、步骤条、提示等全部使用 TEA 组件 |
| 图标 | TEA 自带图标集 + Agent 图标（品牌规范允许的识别用途）+ 自绘信任/风险图标 | 信任徽标/风险图标必须带文字 |
| 测试 | Vitest + Testing Library；Playwright 对真实 `mcphub` 服务做 E2E（Chromium / Firefox / WebKit 三引擎） | fixture HOME，不依赖真实 Agent |
| 浏览器支持 | Chrome / Edge、Firefox、Safari 最近两个大版本；推荐桌面视口 ≥ 1280×720（1024×768 可用）；不支持移动端 | 启动时检测关键 API 缺失则提示升级浏览器 |

### 11.2 目录结构

```
src/
├─ app/            # 入口、路由、Providers（Query、Theme、I18n）、错误边界、SSE 连接管理
├─ shared/
│  ├─ api/         # client.ts（call/SSE）、types.gen.ts、queries/、events.ts、UnauthorizedError
│  ├─ ui/          # 对 tea-component 的二次封装：PageHeader、DataTable、Drawer、StatusCell、
│  │               # TrustBadge、RiskTag、AgentAvatar、EmptyState、ConfirmDialog、DiffView、
│  │               # DirPickerModal（目录选择）、CopyButton、ConnectionBanner
│  ├─ lib/         # 格式化、i18n、脱敏显示、快捷键、下载工具
│  └─ theme/       # TEA 主题 token 覆盖（浅色/深色、紧凑/舒适密度）
└─ features/
   ├─ auth/        # 未授权引导页（粘贴带令牌链接 / 运行 mcphub open 指引）
   ├─ dashboard/   ├─ market/      ├─ installed/ (矩阵 + 列表)
   ├─ distribute/  # 向导状态机 + 预览
   ├─ doctor/      ├─ history/     ├─ settings/
   └─ presets/ (P1)  projects/ (P1)
```

**约定**：页面只负责编排；所有 tea-component 的直接使用都收敛在 `shared/ui` 或 feature 内，以便主题升级与统一交互。表格类页面使用 TEA `Table` 的分页（默认 50/页），卡片页分页 60/页；不引入虚拟滚动直到有数据证明必要。

### 11.3 关键前端设计

- **鉴权与连接状态**：应用启动调用 `bootstrap`；`401` → 渲染未授权引导页（不渲染任何业务路由）。SSE 断开时 `ConnectionBanner` 显示「正在重新连接本地服务…」并指数退避重连（EventSource 自带重连；收到 `server://shutdown` 后提示「服务已停止，请在终端重新运行 mcphub」并停止重试弹窗）。页面 `visibilitychange`（变为可见）时调用 `bindings_refresh` 并失效关键 Query。
- **分发向导状态机**（`features/distribute/machine.ts`）：`Configure → Targets → Preview → Applying → Result`；草稿保存在 Zustand；进入 Preview 调 `distribution_preview` 得到 `planId`；若 Apply 返回 `PLAN_EXPIRED` / `FILE_CHANGED` 则回到 Preview 自动重算并高亮变化的差异；Applying 时路由锁定（`beforeunload` 提示），但写入是逐目标事务，刷新页面后可回到矩阵查看结果。
- **矩阵**：列 = Agent（来自 `bootstrap` 查询），行 = 实例视图；单元格是纯展示组件 + 弹出菜单；大矩阵（> 50 行）使用行列 sticky + 分页；「列表视图」复用同一数据源，是键盘与读屏的等价路径。
- **设计语气**：TEA 自带云控制台风格（信息密度高、蓝色主色），Web 工具版需要更轻：通过主题 token 降低表头色块与边框对比、卡片圆角与留白略增、每屏主按钮唯一；提供「紧凑/舒适」密度切换，默认舒适。顶栏为产品自有页头（Logo、全局搜索、项目切换、连接状态、设置入口），不使用原生窗口控件。
- **可访问性**：状态格必须同时包含图标形状与文字（如「⚠ 已漂移」），颜色仅为辅助；抽屉/弹窗焦点陷阱与 `Esc` 关闭；矩阵提供完整键盘导航（方向键移动、空格触发菜单）。
- **i18n**：`zh-CN` / `en-US` JSON 文案；后端返回错误码与结构化字段，前端翻译；技术标识（文件名、字段名、命令）不翻译。
- **安全**：不使用 `dangerouslySetInnerHTML` 渲染 Markdown 描述（用经白名单过滤的 Markdown 渲染器，禁用原始 HTML）；分享包/导入内容一律先转义展示；令牌只存在于启动终端打印的 URL 中，由用户粘贴时直接交给 `/auth`，前端 JS 不读取、不存储、不打印它。

### 11.4 类型同步

Rust 的 DTO（`mcphub-app::dto`）通过 `ts-rs` 生成到 `src/shared/api/types.gen.ts`；CI 检查生成结果无未提交差异。`call()` 的命令名与参数/返回类型由生成的 `Commands` 类型约束，避免前后端字段漂移。

### 11.5 前端开发模式

- 终端 A：`mcphub --no-open --port 43110 --dev-origins http://localhost:5173`（开发模式允许 `Host`/`Origin` 为指定的本机 Vite 源；生产模式无此选项）。
- 终端 B：`npm run dev`（Vite，`server.proxy` 将 `/api`、`/auth` 代理到 `http://127.0.0.1:43110`）。
- 开发模式下 `mcphub-server` 不内嵌静态资源（`#[cfg(debug_assertions)]` 读 `MCPHUB_WEB_DIR` 或仅提供 API）。E2E 与发布构建使用真实的 `mcphub` 二进制 + 内嵌前端。

---

## 12. 跨平台构建与发布

### 12.1 构建流程

```
npm ci && npm run build            →  src/dist（静态资源）
cargo build --release --target T   →  mcphub[.exe]（含内嵌前端与内置目录）
打包（tar.gz / zip）+ 生成 SHA256SUMS + ed25519 签名清单
```

- 单一产物、无运行时依赖（Linux glibc 版依赖系统 libc；musl 版全静态）。不需要 WebView、Node、Python 等运行时（MCP 探针所需的 `npx`/`uv` 属于所管理 MCP 的运行时，由运行时体检检测，不是 MCPhub 自身的依赖）。
- 前端资源是平台无关的，一次 `npm run build` 供全部目标复用，减少多目标构建时间与不一致风险。

### 12.2 产物矩阵（CI）

| 平台 | 架构 | Rust target | Runner | 产物 |
| --- | --- | --- | --- | --- |
| macOS 12+ | Apple Silicon | `aarch64-apple-darwin` | `macos-14` | `mcphub-<ver>-aarch64-apple-darwin.tar.gz` |
| macOS 12+ | Intel | `x86_64-apple-darwin` | `macos-13` | `mcphub-<ver>-x86_64-apple-darwin.tar.gz` |
| macOS（可选） | 通用 | `universal-apple-darwin`（`lipo` 合并） | `macos-14` | `mcphub-<ver>-universal-apple-darwin.tar.gz` |
| Windows 10+ | x64 | `x86_64-pc-windows-msvc` | `windows-2022` | `mcphub-<ver>-x86_64-pc-windows-msvc.zip` |
| Windows 10+ | arm64 | `aarch64-pc-windows-msvc` | `windows-11-arm`（或自托管 ARM64） | `mcphub-<ver>-aarch64-pc-windows-msvc.zip` |
| Linux（glibc） | x64 | `x86_64-unknown-linux-gnu` | `ubuntu-22.04` | `mcphub-<ver>-x86_64-unknown-linux-gnu.tar.gz` |
| Linux（glibc） | arm64 | `aarch64-unknown-linux-gnu` | `ubuntu-24.04-arm` | `mcphub-<ver>-aarch64-unknown-linux-gnu.tar.gz` |
| Linux（静态） | x64 / arm64 | `x86_64-unknown-linux-musl`、`aarch64-unknown-linux-musl` | 同上 | `mcphub-<ver>-<target>.tar.gz`（任意发行版、容器、WSL 通用） |

- 每个目标在对应 Runner 上执行冒烟测试（§13「平台冒烟」）；ARM 产物必须真实运行验证，不能只编译。
- Linux glibc 基线：Ubuntu 22.04（glibc 2.35+，内核 ≥ 5.15）；其他常见发行版使用 musl 静态版。
- macOS 二进制建议做 Developer ID 签名（避免 Gatekeeper 对未签名可执行文件的拦截）；`mcphub update` 依赖 ed25519 签名清单，不依赖 Apple 公证。压缩包与安装脚本（P1）一并提供。

### 12.3 分发、安装与更新

| 方式 | 优先级 | 说明 |
| --- | --- | --- |
| 压缩包 + 官方安装脚本（`curl … \| sh` / `irm … \| iex`，校验 SHA256 后放入 `~/.local/bin` 或用户目录并提示 PATH） | P1 | 脚本源码公开、可审计；支持 `--version`、`--arch` 固定 |
| Homebrew tap（macOS/Linux）、winget、Scoop（Windows） | P1 | 由包管理器负责升级；`mcphub update` 检测到包管理器安装时只给升级命令 |
| `.deb` / `.rpm` | P1 | `cargo-deb` / `cargo-generate-rpm`；作为 `mcphub` 命令安装，升级走系统包管理器 |
| 容器镜像（`ghcr.io/<org>/mcphub`） | P2 | 运行 `mcphub --no-open` 并挂载配置目录与数据目录，配合端口映射使用 |
| 版本更新通知（P0） | P0 | 设置页「检查更新」按钮触发 `update_check`：请求静态托管的 `latest.json`（含版本号与发布说明链接），仅在用户点击时联网；展示当前/最新版本与对应安装命令 |
| `mcphub update` 自更新（P1） | P1 | 从 `latest.json` 取当前平台产物 URL 与 sha256 → 下载到数据目录 `tmp/` → 校验 sha256 与清单 ed25519 签名 → 原子替换当前可执行文件（Windows：重命名运行中的 exe 为 `mcphub.old.exe` 再落位，下次启动清理）→ 提示重启 `mcphub` |

`latest.json` 与产物清单签名私钥只在发布流水线的受保护环境中；公钥编入二进制。

### 12.4 内置目录流水线（离线，不随用户端运行）

1. 从仓库 `catalog/recipes/*.json` 构建索引；
2. 对每个条目在隔离容器（按 OS/arch 矩阵）中执行自动探测：安装、`initialize`、`tools/list`、超时与失败记录；
3. 从包注册表（npm / PyPI / OCI）核验包名、版本、许可证与仓库链接；
4. 人工审核后签名生成 `index.json`，随二进制内置，并上传到更新源。

---

## 13. 测试策略

| 层级 | 范围 | 工具与做法 |
| --- | --- | --- |
| 单元测试 | `mcphub-core`：变量解析、规划、搜索打分、分面计数、策略、语义哈希 | 纯函数表驱动测试；`proptest` 验证「任意 spec 序列化→反序列化不变」「apply 后 read 等于期望」 |
| 适配器 golden 测试 | 每个 Agent × 每种操作（新增/更新/删除/启停/冲突/异常文件） | `crates/mcphub-adapters/tests/fixtures/<agent>/<case>/{before,ops.json,after}`；断言：期望条目正确 + **文件其余部分字节级或语义级不变** + 原注释保留（适用时） |
| 保格式性质测试 | JSONC、TOML | 对随机生成的含注释文档执行随机增删改，断言无关键与注释仍在、结果可再次解析 |
| 存储与事务 | SQLite 迁移、快照/恢复、并发写（多线程 + 多进程） | 临时 `MCPHUB_HOME`；并发测试验证锁与哈希校验能阻止丢失更新 |
| 探针测试 | `mcphub-mcp` | 假 MCP 服务（Rust/Node）：健康、慢启动、鉴权失败、崩溃、分页 tools、超大 tools、HTTP JSON/SSE 两种响应、会话头、旧版 SSE；断言错误分类、超时与进程树无残留 |
| Web 安全测试 | 鉴权与浏览器攻击面 | 无 Cookie → 401；缺 `X-MCPhub-CSRF` 或 `Origin` 不符 → 403；`Host` 为外部域名 → 403（模拟 DNS 重绑定）；`/auth` 错误令牌 → 401 且不泄露信息；响应头断言（CSP、nosniff、DENY）；`auth.token` 权限 0600；`reset-token` 后旧 Cookie 失效 |
| 静态与目录测试 | 源同步、签名校验、页面回退 | 固化 fixture 索引与测试密钥；断言签名失败拒绝整份索引、SPA 回退不拦截 `/api`、不缓存 `index.html` |
| 前端单测/组件 | 向导状态机、矩阵格状态、过滤条件与 URL 同步、未授权页、脱敏展示 | Vitest + Testing Library（mock `call`） |
| 端到端 | 启动 `mcphub` → 浏览器打开带令牌链接 → 分发 → 漂移 → 覆盖 → 恢复；服务重启后会话保持 | Playwright 驱动真实二进制（fixture HOME），**Chromium / Firefox / WebKit 三引擎**；覆盖 1280×720 与 1024×768 |
| 平台冒烟 | 全部平台/架构产物（含 musl 静态版） | 解压运行 `mcphub --no-open`：启动、Host/鉴权检查、扫描 fixture、分发、回滚；各平台真机/虚拟机 |
| 兼容性巡检（P1） | 真实 Agent 新版本 | 定时任务在虚拟机中安装最新版 Agent，对 fixture 执行真实读写回归，发现格式变更 |

CI 必过门槛：`fmt`、`clippy -D warnings`、全部测试、TS 类型生成无差异、前端 lint/typecheck/test、Playwright 三引擎 E2E、各平台冒烟（发布分支）。

---

## 14. 性能与可观测性

| 指标 | 预算 | 手段 |
| --- | --- | --- |
| 服务就绪（端口可监听） | < 300ms | 不在启动时做任何健康检查；Agent 探测延迟到首个 `bootstrap` 并行执行（单 Agent 超时 300ms） |
| 首屏可交互（本机浏览器） | < 1.5s | 内嵌静态资源 + 预压缩（br/gzip 预生成）；`bootstrap` 一次返回；路由级代码分割 |
| 市场查询 p95 | < 50ms（5,000 条目） | 内存索引 + 预计算 `search_text`；查询纯函数、无 IO |
| 预览生成 | < 200ms | `plan` 纯函数；多目标并行；只读必要的配置文件 |
| 写入 | < 500ms/目标 | 临时文件 + rename；快照必须同步完成之后才允许写入（正确性优先于吞吐） |
| 服务端常驻内存 | 空闲 < 80MB RSS | 无 WebView/浏览器进程；目录索引惰性加载 |
| 健康检查 | 默认 10s 超时；页面始终可交互 | 后台任务 + SSE 推送；并发 3 |
| 静态资源 | 首屏 JS+CSS gzip 后 ≤ 400KB（不含按需加载的页面） | 路由分割、TEA 按需引入、构建体积检查进 CI（超出预算告警） |

日志：`tracing` 分层（`mcphub=info`，探针 stderr 进独立调试日志）；终端 + 文件按天滚动、保留 7 天；脱敏层在输出前生效。无任何默认远程上报；本地「事件」表即审计与使用记录，设置页可下载脱敏 JSONL。

---

## 15. 安全设计与威胁模型

| 威胁 | 场景 | 缓解 |
| --- | --- | --- |
| 恶意网页经浏览器操作本地服务 | CSRF / DNS 重绑定 / 跨站读取 | 会话 Cookie（HttpOnly、SameSite=Strict）+ 变更请求 CSRF 头 + `Origin` 校验 + `Host` 仅回环校验 + 无 CORS；见 §10.2 |
| 恶意条目诱导执行任意命令 | 社区条目写了 `curl … \| sh` 或窃取密钥的命令 | 精选源人工审核 + 签名；信任等级徽标；预览永远展示**实际解析后的命令**；首次安装非官方/已验证条目需知情确认；策略（P2）可限制来源/信任等级/命令前缀；导入的分享包只生成预览 |
| 供应链篡改 | 目录更新源被劫持、发布产物/自更新包被替换 | 目录索引、更新清单与发布产物 ed25519 签名；下载仅 HTTPS；版本默认锁定 |
| 密钥泄露到日志/导出/界面 | 错误信息包含环境变量、导出带密钥 | 统一 `Redactor` 包装所有日志与错误出口；导出路径默认脱敏；含密钥快照查看需二次确认；CI 安全测试覆盖 |
| 密钥明文落盘到 Agent 配置 | 不支持环境变量引用的 Agent | 产品层透明告知 + 0600/ACL + 明文分布视图 + 轮换重分发；长期推动适配器能力支持引用 |
| 访问令牌泄露 | 终端被旁人看到、浏览器历史、日志 | `/auth` 换 Cookie 后立即 302，不留在页面 URL 与历史；令牌不进日志与 `runtime.json`；`auth.token` 0600；`mcphub reset-token` 轮换 |
| 路径逃逸 / 符号链接攻击 | 配置路径被替换为指向别处的符号链接 | 规范路径校验必须位于该 Agent 配置根内；拒绝写入符号链接目标；`open_path` 仅限已登记路径 |
| 参数注入（Windows `cmd /c`） | 用户输入落入 `cmd` 包装参数 | 只对配方声明的 Windows 变体生成 `cmd` 包装；模板输入按类型校验（路径/枚举/正则）并对 `cmd` 元字符做专用引用；禁止把输入拼进命令字符串本身 |
| 本地其他进程/用户窃取密钥 | 同用户恶意进程读取文件或访问 127.0.0.1 | 属操作系统用户边界：`auth.token`、`runtime.json`、数据库均为 0600（Windows 为当前用户 ACL）；钥匙串由系统保护；多用户机器上其他用户无法读取令牌，因而无法调用 API |
| 数据库/快照文件被破坏 | 崩溃、磁盘满 | WAL + 事务；写盘前可用空间检查；原子写保证配置文件不会半写 |
| 分享包/导入内容诱导 | 导入即安装 | 上传/粘贴/CLI 导入都只打开预览；任何写入都需用户确认；解析器限制文件大小（≤ 5 MB）与深度 |

---

## 16. 演进路线（与 PRD P1/P2 对应）

| 能力 | 依赖的现有设计 | 增量工作 |
| --- | --- | --- |
| 套装 / 分享包（P1） | 现有 `DistributionService` 计划管线 | `PresetService`：把套装展开为 `DistributionRequest`；`.mcphub.json` 解析校验；浏览器上传/拖拽/粘贴与 `mcphub import` 预填页面 |
| 项目工作区与 `mcphub.yaml`（P1） | `plan` 纯函数；CLI 直接调用 `mcphub-app` | `mcphub-config` 解析器 + `mcphub apply/check` 复用 `DistributionService`；`--json` 输出约定；GitHub Action 示例 |
| 上下文预算与工具试用台（P1） | `McpProbe` 已返回 tools 与 Schema | 估算函数；试用台按 `inputSchema` 表单生成并保持短会话调用 `tools/call` |
| 更新中心（P1） | 实例带版本，绑定可重分发 | 比较目录最新版 → 批量「更新实例 + 重分发」计划 |
| 安装脚本 / 包管理器 / `mcphub update`（P1） | §12.2 产物与 §12.3 签名清单 | 安装脚本、Homebrew/winget/scoop、自更新替换逻辑 |
| 登录常驻服务（P1） | `mcphub --no-open` 已可无终端运行 | `mcphub service install/uninstall`：launchd LaunchAgent / systemd --user / Windows 计划任务；与 `mcphub open` 配合 |
| 团队策略（P2） | `PolicyEvaluator` 从 P0 起在计划阶段预留调用点（空策略） | 策略文件模型、界面与审计事件 |
| 本地聚合网关（P2） | IR、适配器、探针、进程管理、axum | 新增 `mcphub-gateway` crate：Streamable HTTP MCP 服务端、后端会话池、`server__tool` 命名空间、按 Agent 令牌与工具过滤、懒启动与调用日志；复用 `ProcessMan` |
| 多用户 / 远程访问模式（P2） | 现有令牌鉴权中间件 | 显式开关 + 用户账号与角色 + TLS 终止（内置或反代文档）+ 审计归属；默认关闭，P0/P1 明确不提供 |
