# MCPhub

> **一次配置，处处可用** —— 本地优先的多 Code Agent MCP 市场与分发中心。

后端 Rust · 前端 React + [tea-component] · 单个 `mcphub` 二进制在本机启动 Web 服务并内嵌托管前端 · Windows / macOS / Linux · x86_64 + arm64。

完整的产品 / 架构 / 规范设计文档在 [`docs/`](./docs) 目录：

- [docs/PRD.md](./docs/PRD.md) — 产品需求文档
- [docs/architecture.md](./docs/architecture.md) — 技术架构
- [docs/catalog-spec.md](./docs/catalog-spec.md) — 市场目录与适配器规范

## 界面截图

| 概览 | MCP 市场 |
| --- | --- |
| ![概览](./docs/screenshots/dashboard.png) | ![MCP 市场](./docs/screenshots/market.png) |
| **配方详情** | **分发向导：预览差异** |
| ![配方详情](./docs/screenshots/recipe-detail.png) | ![分发向导预览](./docs/screenshots/wizard-preview.png) |
| **已安装：分发矩阵（含漂移检测）** | **体检：真实 MCP 握手** |
| ![已安装分发矩阵](./docs/screenshots/installed-matrix.png) | ![体检](./docs/screenshots/doctor.png) |
| **历史与快照** | **设置与 Agent 配置路径** |
| ![历史与快照](./docs/screenshots/history.png) | ![设置](./docs/screenshots/settings.png) |

> 截图使用演示数据在 Windows 上截取（1440×900 视口）。

## 它解决什么问题

同一个 MCP 服务器，要在 Claude Code、Cursor、VS Code、Codex CLI、Gemini CLI、Windsurf、Cline、OpenCode 里分别配置一遍；不同 Agent 的配置文件格式不同（JSON / JSONC / TOML），密钥、项目级作用域、改坏了怎么恢复也是问题。

MCPhub 把这件事标准化：

- **市场**：本地可离线使用的 MCP 目录，按分类、标签、传输方式、信任等级、运行时可用性与分发状态筛选。
- **本地发现**：自动发现本机各 Code Agent 已有的 MCP 配置，未接管的条目可一键纳管。
- **分发**：同一配方安装为实例后，可分发到任意「Agent × 用户级/项目级」；写入前预览真实 diff，写入时保留 JSONC 注释、未知字段与格式。
- **矩阵与漂移**：实例 × Agent 一览，启停、编辑重分发、移除绑定；语义哈希检测配置漂移，支持覆盖 / 采纳 / 取消纳管。
- **体检与恢复**：真实 MCP 握手（`initialize` → `tools/list`）检查连通性；每次写入前自动快照，可看差异并一键恢复；审计日志记录所有操作。

## 快速开始

前置：Rust 工具链（stable，已在 1.99 验证）、Node.js 18+ 与 npm（仅从头构建前端时需要）。

```bash
# 1) 构建前端（产物输出到 src/dist；仓库已包含构建好的 src/dist，可跳过这步）
cd src
npm install
npm run build

# 2) 构建并启动（在仓库根目录）
cd ..
cargo build --release -p mcphub-cli
./target/release/mcphub            # Windows: .\target\release\mcphub.exe
```

启动后终端会打印「访问链接」（`http://127.0.0.1:43110/auth?token=…`），并自动打开默认浏览器；未自动打开时手动复制该链接即可。调试构建可用 `cargo build -p mcphub-cli && ./target/debug/mcphub --no-open`。

常用参数与环境变量：

| 项 | 说明 |
| --- | --- |
| `--port <N>` / `MCPHUB_PORT` | 本地服务端口，默认 43110（被占用时自动顺延） |
| `--data-dir <PATH>` / `MCPHUB_DATA_DIR` | 数据目录（默认随系统用户配置目录） |
| `--home <PATH>` / `MCPHUB_AGENT_HOME` | 覆盖 Agent 主目录（用于测试/隔离环境） |
| `--no-open` | 不自动打开浏览器 |
| `--dev-origins <csv>` | 前端开发模式额外允许的 Origin（Vite dev server 用） |
| `MCPHUB_CATALOG_DIR` | 用本地目录的 `*.json` 配方覆盖内置市场目录 |
| `--help` | 查看全部选项 |

前端热更新开发：`cd src && npm run dev`（Vite 5173，代理到 `http://127.0.0.1:43110`），后端启动时加 `--dev-origins http://localhost:5173`。

测试：`cargo test --workspace`（包含适配器格式保真写回等 13 个集成测试）。

## 仓库结构

```
crates/
  mcphub-core/      领域模型、配方 schema/校验、变体解析、语义哈希、diff、市场查询/分面
  mcphub-adapters/  8 个 Code Agent 适配器 + JSONC 保格式编辑器 + Codex TOML(toml_edit) 编辑器
  mcphub-fs/        原子写入（临时文件 + fsync + rename，Unix 0600）等文件工具
  mcphub-app/       业务服务：状态、分发计划/应用、漂移、快照、MCP 体检、命令分发
  mcphub-server/    axum 本地回环 HTTP 服务：鉴权/CSRF/Host 校验、SSE、命令 API、内嵌静态资源
  mcphub-cli/       mcphub 可执行文件入口
catalog/recipes/    15 个内置配方（编译时打包进二进制）
src/                React 18 + tea-component 2.8 + TanStack Query + zustand 前端
docs/               产品 / 架构 / 目录规范设计文档
```

## 功能说明

- **本地 Web 服务与安全**：仅监听 `127.0.0.1`；每次启动生成随机访问令牌，`/auth?token=` 换取 `HttpOnly; SameSite=Strict` 会话 Cookie 后 302 回到首页；命令 API `POST /api/v1/commands/<name>` 需要 CSRF 头 + JSON + Origin/Sec-Fetch-Site 校验（支持 `Authorization: Bearer` 自动化调用）；校验 Host 必须为本机回环；无 CORS；CSP 等安全响应头；`GET /api/v1/events` SSE 实时通知前端刷新。
- **MCP 市场**：15 个内置配方（filesystem、github、memory、sequential-thinking、everything、brave-search、slack、postgres、playwright、context7、fetch、git、time、sqlite、deepwiki），支持关键词搜索、分类、标签、传输方式、信任等级、运行时可用性、分发状态过滤，分面计数、排序、分页；配方详情抽屉展示变体、输入项、工具、风险/信任标签。
- **8 个适配器**：Claude Code、Cursor、VS Code、Codex CLI、Gemini CLI、Windsurf、Cline、OpenCode；用户级 + 项目级配置路径，支持自定义路径覆盖；JSON/JSONC 定点编辑保留注释、未知字段、缩进与 CRLF；Codex 使用 TOML 保格式写入（仅 stdio）；Cline / OpenCode 支持下发行内禁用；Claude Code / Cursor 支持环境变量引用语法（`${VAR}` / `${env:VAR}`）。
- **分发向导（预览 → 确认 → 应用）**：配置名称/服务器键名/变体/输入（直接填写、本地密钥、引用系统环境变量），选择用户级与多个项目级目标，生成 10 分钟有效的计划；逐目标展示真实 diff、脱敏配置、错误与修复建议；应用时校验目标文件哈希未变化、写入前创建快照、原子写入、逐目标返回结果；支持编辑已有实例重新分发（留空的密钥输入沿用已保存值）。
- **分发矩阵与本地发现**：实例 × (Agent × 作用域/工作区) 矩阵，语义哈希漂移检测；单元格弹窗支持编辑重分发、启停、移除绑定、漂移三选一（覆盖 / 采纳 / 取消纳管）；未纳管的已有 Agent 条目可一键纳管；实例重命名/备注、卸载。
- **体检**：真实 MCP 握手（initialize → notifications/initialized → tools/list），stdio 启动子进程（Windows 处理 `.cmd`/`.bat` 包装），HTTP 走 Streamable HTTP（JSON 或 SSE 响应）；展示服务器信息、延迟、协议版本、工具列表、上下文 tokens 粗略估算、运行时环境检测。
- **历史与恢复**：每次写入前自动快照（最多 200 份），支持查看当前文件 → 快照的差异与一键恢复（恢复前自动备份当前内容）；审计日志（最多 500 条）。
- **设置**：健康检查超时、默认项目目录、Agent 用户级配置路径覆盖与恢复默认、停止本地服务、更新检查（占位）。
- **前端页面**：概览、MCP 市场、已安装（矩阵 + 未纳管条目）、体检、历史与快照、设置、登录引导页；浅色主题；响应式基础适配（面向桌面浏览器）。

## 已知简化与注意事项

- **数据存储**：当前使用数据目录下的 `state.json`（原子写入）保存实例、绑定、快照索引、审计与设置，尚未迁移到 SQLite。**配方密钥以明文保存在 `state.json`**（Unix 上写入权限为 0600），请妥善保护数据目录；接入系统钥匙串是后续计划。体检与分发时密钥不会出现在预览差异、脱敏配置或审计日志中。
- **市场目录**：内置 15 个配方并打包进二进制，未接入在线/签名源；`update_check` 目前为占位实现。可通过 `MCPHUB_CATALOG_DIR` 加载本地配方目录。
- **主题**：仅提供浅色主题（`tea-component` 暗色主题未接入）。
- **适配器差异**：Codex 仅支持 stdio 变体；Windsurf 与 Cline 仅支持用户级配置；仅 Cline / OpenCode 支持就地禁用；不支持环境变量引用语法的 Agent 在输入模式为「引用系统环境变量」时会逐目标报错并给出提示。
- **分发与回滚**：多目标分发逐目标独立执行，可能部分成功（结果页逐个展示）；失败目标不会回滚已成功目标，但每个被修改的文件都有写前快照，可在「历史与快照」恢复。分发计划当前保存在内存中，服务重启后需重新生成预览。
- **体检**：使用已保存凭据真实启动/连接服务器；本地纳管条目中的环境变量引用在体检时从服务进程环境展开。
- **尚未实现的设计功能**：套装/分享包、`mcphub.yaml` 项目声明式同步、上下文预算策略、团队策略、工具试用台、更新中心、矩阵批量操作等（详见 [docs/PRD.md](./docs/PRD.md)）。
- **许可证提示**：前端依赖 `tea-component@2.8.0` 的 `package.json` 标注 `license: "UNLICENSED"`；正式对外分发前请确认其授权与合规性（必要时替换为内部获授权版本或其他组件库）。
- **发布构建注意**：release 模式会把 `src/dist` 前端产物编译进二进制，改动前端后必须先 `npm install && npm run build` 再 `cargo build --release -p mcphub-cli`；debug 构建运行时从 `src/dist` 读取。

## CI 与发布

- `.github/workflows/ci.yml`：推送到 `main` 或创建 PR 时，在 Linux x86_64、macOS arm64、Windows x86_64 上运行 `cargo test --workspace --locked` 并构建 release 二进制。
- `.github/workflows/release.yml`：推送 `v*` 标签时触发，在 6 个平台 / 架构组合（Linux / macOS / Windows × x86_64 / arm64）上测试、构建并打包，自动创建 GitHub Release 并附加所有产物。

```bash
git tag -a v0.1.0 -m "MCPhub v0.1.0"
git push origin v0.1.0
```

## 设计文档

| 文档 | 内容 |
| --- | --- |
| [docs/PRD.md](./docs/PRD.md) | 产品需求：背景与痛点、定位、对象模型、P0/P1/P2 功能详述、Web 信息架构与线框图、非功能需求、多平台方案、排期、验收标准、风险、待确认问题 |
| [docs/architecture.md](./docs/architecture.md) | 技术架构：总览、crate 划分、领域模型、适配器框架、分发事务管线、存储与密钥、目录与搜索、MCP 探针、本地 Web 服务安全模型与 HTTP/SSE API、前端架构、构建发布、测试、威胁模型、演进路线 |
| [docs/catalog-spec.md](./docs/catalog-spec.md) | 规范：市场条目（配方）JSON 结构、市场源索引与签名、Agent 适配器基线能力矩阵与映射示例、占位符规则、错误码、`mcphub.yaml`、分享包 |

[tea-component]: https://www.npmjs.com/package/tea-component
