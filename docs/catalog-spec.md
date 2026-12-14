# 市场条目与适配器规范（Catalog & Adapter Spec）

| 项目 | 内容 |
| --- | --- |
| 规格版本 | 1.0（`schemaVersion: "1.0"`） |
| 文档版本 | v0.1 Draft · 2026-12-14 |
| 关联文档 | [PRD](./PRD.md) · [技术架构](./architecture.md) |

本文档定义四件事：**市场条目（配方）的 JSON 结构**、**市场源索引格式**、**适配器如何把规范 IR 映射为各 Agent 的原生配置**、以及 **P1 的 `mcphub.yaml` 与分享包格式**。

> ⚠️ 关于 Agent 配置路径与字段：§4 的表格是**设计基线**，用于说明适配器需要建模的差异。每个 Agent 的路径、字段名与能力在实现对应适配器时，必须对照官方文档并在真实安装上实测（fixture），以适配器知识库与变更日志为准。基线中标注「以实测为准」的条目尤其不要直接当作事实使用。

---

## 1. 命名、ID 与版本

| 概念 | 规则 | 示例 |
| --- | --- | --- |
| `id` | 条目短标识，`^[a-z0-9][a-z0-9-]{1,38}[a-z0-9]$`，全局尽量唯一 | `filesystem`、`github` |
| `namespace` | 发布者反向域名，`^[a-z0-9.-]+$` | `io.github.modelcontextprotocol` |
| 规范引用（canonical ref） | `<namespace>/<id>` | `io.github.modelcontextprotocol/filesystem` |
| `version` | SemVer 2.0.0，发布后不可修改（不可变版本） | `1.2.0` |
| 引用写法 | 套装、`mcphub.yaml` 中可写规范引用，或写短 `id`（仅在目录中无歧义时允许；有歧义必须报错要求写全） | `github` |
| 默认条目 key | 由 `id` 生成（`ServerKey`：`^[a-z0-9][a-z0-9-_]{0,39}$`），可被用户改名 | `filesystem` |

**同一 `id` 出现在多个源**：按源的 `priority`（数值小者优先）取用完整条目；高优先级源「墓碑」（`removed` 列表）会屏蔽低优先级源的同名条目。条目详情页必须展示其来源。

**Schema 兼容**：解析器只接受主版本 `1.x`；遇到 `schemaVersion` 主版本更高的条目，跳过并记录警告，不阻断其余条目与同步。

---

## 2. 市场条目（Recipe Manifest）

### 2.1 字段总览

| 字段 | 类型 | 必填 | 说明 |
| --- | --- | --- | --- |
| `schemaVersion` | string | ✓ | 固定 `"1.0"` |
| `id` / `namespace` | string | ✓ | 见 §1 |
| `version` | string | ✓ | SemVer 2.0.0 |
| `name` | string | ✓ | 展示名（≤ 40 字符） |
| `summary` | string | ✓ | 一句话简介（≤ 80 字符） |
| `description` | string | | Markdown 长描述（渲染时禁用原始 HTML） |
| `icon` | string | | 图标：`icons/<file>.svg` 相对路径，或 `https://` 链接（仅索引中内联时可校验域名白名单） |
| `author` | `{name, url?}` | ✓ | 作者/发布组织 |
| `license` | string | ✓ | SPDX 标识符 |
| `repository` | string (URL) | | 源码仓库 |
| `categories` | string[] | ✓ | 1～3 个，取自 §2.4 枚举 |
| `tags` | string[] | | 0～10 个小写标签，`^[a-z0-9][a-z0-9-]{0,23}$` |
| `trust` | `{level, publisher?, signer?}` | ✓ | `official` / `verified` / `community` / `local`；索引签名只证明条目未被篡改，`level` 由目录维护方审核赋予 |
| `risk` | string[] | ✓ | 风险标签，取自 §2.5；可空数组 |
| `variants` | Variant[] | ✓ | 至少 1 个，见 §2.2 |
| `inputs` | Input[] | | 用户需要提供的变量声明，见 §2.3 |
| `tools` | `{name, description}[]` | | 由目录流水线探测写入的只读摘要；用户端不修改 |
| `links` | `{docs?, changelog?, privacy?}` | | 外部链接 |
| `deprecated` | `{reason, replacement?}` | | 标记弃用，市场仍可检索但显著提示 |
| `stats` | `{popularity?}` | | 由目录源维护的热度（0～100），缺失时不参与「最热」排序 |

**未知字段必须被忽略**（前向兼容）；解析器不得因未知字段拒绝条目。

### 2.2 Variant（平台/运行时变体）

一个条目可包含多个变体（如 `npx`、`uvx`、`docker`、`binary`）；客户端按当前 OS、架构与已安装运行时选择，同一条目只会实例化一个变体。

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `id` | string | 变体内唯一，如 `npx`、`docker`、`http` |
| `label` | string | 展示名，默认用 `id` |
| `transport` | `"stdio"` \| `"http"` \| `"sse"` | `http` 指 Streamable HTTP；`sse` 为旧版传输 |
| `platforms` | `{os: Os[], arch: Arch[]}` | `os ∈ {macos, linux, windows}`，`arch ∈ {x64, arm64}`；必须显式声明 |
| `requires` | `{kind, name?, version?}[]` | 运行时要求：`kind: "runtime"`，`name ∈ {node, uv, python, docker, git, bun}`，`version` 为 semver 范围（如 `>=18`） |
| `command` | string | stdio 必填。命令名或路径；二进制变体可用 `${installDir}` 前缀 |
| `args` | string[] | stdio 用，可含占位符 |
| `env` | `{string: string}` | stdio 用，进程环境变量映射，值可含占位符 |
| `cwd` | string | 可选；仅当目标 Agent 能力表声明支持时写入，否则忽略并提示 |
| `windows` | `{command?, args?, env?}` | 仅 Windows 生效的字段覆盖；用于 `cmd /c` 包装等（见 §2.6） |
| `url` | string | `http`/`sse` 必填，可含占位符 |
| `headers` | `{string: string}` | `http`/`sse` 用，可含占位符与密钥 |
| `download` | object | 二进制变体（P1 支持）：`{url, format: {os: "zip"|"tar.gz"|"tgz"|"binary"}, sha256: {"<os>-<arch>": hex}, bin?: string}` |
| `timeoutSec` | number | 健康检查超时，5～60，默认 10 |
| `notes` | string | 展示给用户的变体说明（如「需要本机 Docker 守护进程运行中」） |

**变体选择规则**：过滤 `platforms` 包含当前 OS/架构且 `requires` 全部满足的变体 → 按 `requires` 越少、运行时已安装优先、声明顺序次之选择；用户可在向导中手动切换。无可用变体时条目仍可浏览，但不能分发，原因分「平台不支持」与「缺少运行时」两种。

### 2.3 Input（变量与密钥声明）

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `key` | string | `^[A-Z][A-Z0-9_]{0,47}$`；在条目内唯一；占位符 `${KEY}` 引用它 |
| `label` | string | 表单标签 |
| `description` | string | 帮助文案 |
| `type` | `"string"` \| `"secret"` \| `"path"` \| `"url"` \| `"number"` \| `"enum"` \| `"bool"` | `secret` 只能存钥匙串或引用系统环境变量 |
| `required` | bool | 默认 `false` |
| `default` | string | `secret` 类型**禁止**设置默认值 |
| `pattern` | string | 正则（RE2 语法子集），用于 `string`/`secret` |
| `options` | string[] | `enum` 必填 |
| `placeholder` / `example` | string | 表单提示；`example` 不得是真实凭据 |
| `appliesTo` | string[] | 可选：仅列出的变体 `id` 需要该输入（默认全部） |

**输入的三种来源**（用户在选择时决定，写入 `instance_inputs.kind`）：

| 来源 | 含义 | 写回 Agent 配置的形式 |
| --- | --- | --- |
| `plain` | 非密钥字面值或密钥保存到系统钥匙串 | 解析为字面值（密钥即明文写入，除非适配器支持引用——见 §5.4） |
| `from_env` | 不交给 Hub 保存，运行时读取系统环境变量 `NAME` 的值 | 适配器支持环境变量引用 → 写引用语法；**不支持 → 规划阶段报 `ENV_REF_UNSUPPORTED`**，提示改用钥匙串（明文）或取消 |

`secret` 类型只允许 `plain`（存钥匙串）或 `from_env`。非 `secret` 类型三种皆可。

### 2.4 分类枚举（`categories`）

| id | 中文名 | 示例 |
| --- | --- | --- |
| `files` | 文件与存储 | Filesystem、Obsidian、Google Drive |
| `dev` | 代码与 DevOps | GitHub、GitLab、Sentry、Context7 |
| `database` | 数据库 | PostgreSQL、SQLite、MongoDB、Redis |
| `web` | 搜索与网页 | Brave Search、Exa、Fetch、Firecrawl |
| `browser` | 浏览器与自动化 | Playwright、Puppeteer、Chrome DevTools |
| `cloud` | 云与基础设施 | Cloudflare、AWS、Vercel、Kubernetes |
| `collab` | 通讯与协作 | Slack、Notion、Linear、Jira |
| `productivity` | 办公与生产力 | 日历、邮件、知识库 |
| `design` | 设计与多媒体 | Figma、图片/视频处理 |
| `data` | 数据与 AI | 分析、向量库、模型服务 |
| `security` | 安全 | 漏洞扫描、密钥扫描 |
| `life` | 生活服务 | 地图、出行、天气 |

标签（`tags`）是自由词表；目录运营维护一份同义词表（如 `vcs` ≡ `git`），仅用于搜索归一化，不改写条目原始标签。

### 2.5 风险标签枚举（`risk`）

| id | 展示文案 | 判定依据 |
| --- | --- | --- |
| `exec` | 执行本机命令 | stdio 变体默认具备（启动本地进程） |
| `network` | 访问网络 | `http`/`sse` 变体默认具备；stdio 可由作者声明 |
| `fs.read` | 读取本地文件 | 作者声明（如 filesystem、git） |
| `fs.write` | 修改本地文件 | 作者声明 |
| `secrets` | 需要凭据 | 存在 `type: "secret"` 的输入时自动附加 |
| `external.write` | 可修改外部数据 | 作者声明（如创建 Issue、发消息、写数据库） |

`exec`、`network`、`secrets` 由系统自动推导，作者不能删除；`fs.read`、`fs.write`、`external.write` 由作者声明，目录审核时可增补。风险标签不能替代用户查看实际命令。

### 2.6 完整示例

**示例 A · stdio（npx，多平台，含密钥与路径输入）**

```json
{
  "schemaVersion": "1.0",
  "id": "github",
  "namespace": "io.github.github",
  "version": "1.0.0",
  "name": "GitHub",
  "summary": "管理 GitHub 仓库、Issue、PR 与代码搜索",
  "description": "连接 GitHub API，让 Agent 读取仓库信息、检索代码、管理 Issue 与 Pull Request。",
  "icon": "icons/github.svg",
  "author": { "name": "GitHub", "url": "https://github.com/github" },
  "license": "MIT",
  "repository": "https://github.com/github/github-mcp-server",
  "categories": ["dev"],
  "tags": ["git", "github", "issues", "pull-requests", "code-search"],
  "trust": { "level": "verified", "publisher": "GitHub", "signer": "mcphub-curated-2026" },
  "risk": ["exec", "network", "secrets", "external.write"],
  "variants": [
    {
      "id": "npx",
      "label": "npx（Node）",
      "transport": "stdio",
      "platforms": { "os": ["macos", "linux", "windows"], "arch": ["x64", "arm64"] },
      "requires": [{ "kind": "runtime", "name": "node", "version": ">=18" }],
      "command": "npx",
      "args": ["-y", "github-mcp-server@${version}", "stdio"],
      "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "${GITHUB_TOKEN}" },
      "windows": {
        "command": "cmd",
        "args": ["/c", "npx", "-y", "github-mcp-server@${version}", "stdio"]
      },
      "timeoutSec": 20
    }
  ],
  "inputs": [
    {
      "key": "GITHUB_TOKEN",
      "label": "GitHub 个人访问令牌",
      "description": "建议使用细粒度令牌，仅授予需要的仓库权限。",
      "type": "secret",
      "required": true,
      "placeholder": "github_pat_…"
    }
  ],
  "tools": [
    { "name": "search_repositories", "description": "搜索仓库" },
    { "name": "get_file_contents", "description": "读取文件内容" },
    { "name": "create_issue", "description": "创建 Issue" }
  ],
  "stats": { "popularity": 98 }
}
```

**示例 B · stdio（Filesystem，带路径输入与 Docker 备选变体）**

```json
{
  "schemaVersion": "1.0",
  "id": "filesystem",
  "namespace": "io.github.modelcontextprotocol",
  "version": "1.2.0",
  "name": "Filesystem",
  "summary": "在允许的目录内读写与搜索文件",
  "author": { "name": "Model Context Protocol", "url": "https://github.com/modelcontextprotocol" },
  "license": "MIT",
  "categories": ["files"],
  "tags": ["filesystem", "files", "local"],
  "trust": { "level": "official", "publisher": "Model Context Protocol" },
  "risk": ["exec", "fs.read", "fs.write"],
  "variants": [
    {
      "id": "npx",
      "transport": "stdio",
      "platforms": { "os": ["macos", "linux", "windows"], "arch": ["x64", "arm64"] },
      "requires": [{ "kind": "runtime", "name": "node", "version": ">=18" }],
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem@${version}", "${ALLOWED_DIR}"],
      "windows": {
        "command": "cmd",
        "args": ["/c", "npx", "-y", "@modelcontextprotocol/server-filesystem@${version}", "${ALLOWED_DIR}"]
      }
    },
    {
      "id": "docker",
      "label": "Docker",
      "transport": "stdio",
      "platforms": { "os": ["macos", "linux", "windows"], "arch": ["x64", "arm64"] },
      "requires": [{ "kind": "runtime", "name": "docker", "version": ">=20" }],
      "command": "docker",
      "args": [
        "run", "-i", "--rm",
        "--mount", "type=bind,src=${ALLOWED_DIR},dst=/projects",
        "mcp/filesystem", "/projects"
      ],
      "notes": "需要本机 Docker 守护进程正在运行，且目录需被 Docker 允许挂载。"
    }
  ],
  "inputs": [
    {
      "key": "ALLOWED_DIR",
      "label": "允许访问的目录",
      "description": "MCP 只能读写该目录下的文件。",
      "type": "path",
      "required": true,
      "default": "${workspace}"
    }
  ]
}
```

**示例 C · 远程 Streamable HTTP（无本地进程）**

```json
{
  "schemaVersion": "1.0",
  "id": "acme-docs",
  "namespace": "com.acme",
  "version": "0.3.0",
  "name": "Acme Docs",
  "summary": "检索 Acme 内部文档",
  "author": { "name": "Acme" },
  "license": "Proprietary",
  "categories": ["productivity"],
  "tags": ["docs", "search"],
  "trust": { "level": "community", "publisher": "Acme" },
  "risk": ["network", "secrets"],
  "variants": [
    {
      "id": "http",
      "transport": "http",
      "platforms": { "os": ["macos", "linux", "windows"], "arch": ["x64", "arm64"] },
      "url": "https://mcp.acme.example/v1/mcp",
      "headers": { "Authorization": "Bearer ${ACME_API_KEY}" },
      "timeoutSec": 15
    }
  ],
  "inputs": [
    { "key": "ACME_API_KEY", "label": "Acme API Key", "type": "secret", "required": true }
  ]
}
```

**示例 D · 二进制变体（P1 下载器；清单自 1.0 起允许出现）**

```json
{
  "id": "binary",
  "transport": "stdio",
  "platforms": { "os": ["macos", "linux", "windows"], "arch": ["x64", "arm64"] },
  "download": {
    "url": "https://github.com/acme/tool/releases/download/v${version}/tool-${os}-${arch}.${archiveExt}",
    "format": { "windows": "zip", "linux": "tar.gz", "macos": "tar.gz" },
    "sha256": {
      "macos-arm64": "<64 hex>", "macos-x64": "<64 hex>",
      "linux-arm64": "<64 hex>", "linux-x64": "<64 hex>",
      "windows-arm64": "<64 hex>", "windows-x64": "<64 hex>"
    },
    "bin": "tool"
  },
  "command": "${installDir}/tool",
  "args": ["--stdio"]
}
```

不支持下载的客户端（P0）遇到仅含 `binary` 变体的条目时，显示「需要更新 MCPhub 以使用二进制安装」并禁止分发。

---

## 3. 市场源索引（`mcphub-index`）

```json
{
  "schemaVersion": "1.0",
  "name": "MCPhub 精选目录",
  "publisher": "mcphub",
  "generatedAt": "2026-12-01T08:00:00Z",
  "items": [ /* 完整 Recipe 清单；同一 id 可出现多个版本 */ ],
  "removed": ["legacy-tool"],
  "signature": {
    "alg": "ed25519",
    "keyId": "mcphub-catalog-2026",
    "value": "<base64>"
  }
}
```

- `items` 内同一 `id` 的多个版本都合法；客户端取满足 schema 的最高 SemVer 为最新版，并保留最近若干版本供用户选择。
- `removed` 为墓碑：该源不再提供这些 `id`（同时屏蔽低优先级源的同名条目）。
- **签名**：`value` 是对「去掉 `signature` 字段后的 JSON 按 RFC 8785（JCS）规范化后的 UTF-8 字节」的 ed25519 签名。验签失败 → 拒绝整份索引（保留旧缓存），UI 标记源为 `invalid`。公钥内置于应用；`keyId` 用于轮换（应用同时信任新旧公钥，旧公钥有退役期）。
- 本地文件/目录源格式相同但不要求 `signature`；状态显示为 `unsigned`。本地目录源 = 一个 `index.json`，或包含多个配方 JSON 的目录（客户端为其生成内存索引，`items` 按文件名排序）。
- 远程源限制：HTTPS、响应体 ≤ 5 MB、超时 15 秒、最多 2 次重定向且不跨域降级到 HTTP。

**用户端物化（对应 `architecture.md §8`）**：解析 → 校验 → 每个 `(item_id, source_id)` 选最新版并计算 `search_text`（小写、NFKC 归一化，拼接 id、name、tags、categories、summary、inputs.label、tools.name、author）→ 事务替换该源记录 → 重建内存索引。

---

## 4. 适配器与配置映射

### 4.1 规范 IR 与物理字段的映射模型

每个适配器负责三件事：

1. **读取**：物理条目 → `RawEntry { spec: Option<ServerSpec>, unknown_fields: Value }`；
2. **渲染**：`(ServerSpec, 命令风格) → 物理条目`，更新时保留 `unknown_fields`；
3. **能力声明**：`Capabilities`（格式、传输、作用域、禁用标记、环境变量引用语法、key 规则、上限、写入方式）。

**能力声明（Rust 视图，摘自 `architecture.md §5`）**

| 字段 | 取值 | 用途 |
| --- | --- | --- |
| `format` | `json` \| `jsonc` \| `toml` \| `yaml` | 决定使用哪个保格式编辑器 |
| `transports` | `stdio` / `http` / `sse` 的位掩码 | 目标选择时置灰不支持的 Agent |
| `scopes` | `user` / `project` 位掩码 | 同上 |
| `supports_disabled_flag` | bool | 是否支持「已禁用」状态；不支持时矩阵启停等于移除/重新添加 |
| `env_interpolation` | `None` 或引用语法，如 `${env:NAME}`、`{env:NAME}`、`${NAME}` | 决定 `from_env` 输入能否以引用形式写入 |
| `per_target_key` | 正则 + 最大长度 + 保留字 | 校验 `ServerKey`、提示冲突 |
| `max_servers` | `Option<usize>` | 超出时在预览阶段警告 |
| `write_via` | `DirectFile` 或 `Cli { program, args }` | 见 §4.3 |

### 4.2 基线能力矩阵（首发 8 个 P0 适配器）

| Agent（`agentId`） | 配置格式 | 用户级位置（基线） | 项目级位置（基线） | 顶层结构 | 传输（基线） | 写入方式 | 备注 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Claude Code（`claude-code`） | JSON | 由 `claude mcp add -s user` 管理（数据位于 `~/.claude.json`，**不直接手改**） | `<project>/.mcp.json` | `mcpServers` | stdio、http、sse | 用户级优先 CLI（不可用则回退直写并标注）；项目级直写 | 项目文件支持环境变量展开（语法以实测为准） |
| Cursor（`cursor`） | JSON | `~/.cursor/mcp.json` | `<project>/.cursor/mcp.json` | `mcpServers` | stdio、http、sse | 直写 | 全局与项目级并存，同名时 Agent 自身有优先级规则 |
| VS Code / Copilot（`vscode`） | JSONC | 用户配置目录下的 `mcp.json`（Profile 感知） | `<project>/.vscode/mcp.json` | `servers` | stdio、http | 直写 | 必须保留注释；支持 `inputs` 变量提示；Stable/Insiders 视为不同安装 |
| Codex CLI（`codex`） | TOML | `~/.codex/config.toml` | 基线未启用（随版本实测决定） | `[mcp_servers.<key>]` | stdio、http | 直写（`toml_edit`） | 禁用标记、超时字段名以实测为准；保留文件其余表与注释 |
| Gemini CLI（`gemini-cli`） | JSON | `~/.gemini/settings.json` | `<project>/.gemini/settings.json` | `mcpServers` | stdio、sse、http | 直写 | 远程字段（`url` / `httpUrl`）以实测为准 |
| Windsurf（`windsurf`） | JSON | `~/.codeium/windsurf/mcp_config.json` | 基线无项目级 | `mcpServers` | stdio、http | 直写 | |
| Cline（`cline`） | JSON | 扩展 globalStorage 下的 `…/saoudrizwan.claude-dev/settings/cline_mcp_settings.json`（按 OS 解析） | 基线无项目级 | `mcpServers` | stdio、sse、http | 直写 | 路径随扩展版本变化，定位失败时提示手动指定 |
| OpenCode（`opencode`） | JSON | `~/.config/opencode/opencode.json`（遵循 XDG） | `<project>/opencode.json` | `mcp` | stdio、http | 直写 | `type: "local"` 用 `command` 数组；`type: "remote"` 用 `url`；带 `enabled` 字段 |

**P1 适配器（先列方向，实测后补全）**：Roo Code、Kilo Code（与 Cline 同族的 JSON `mcpServers`，globalStorage 路径不同）、Continue（YAML `mcpServers` 列表）、Zed（JSON `context_servers`）、Trae、Qwen Code、Amp、Kiro、JetBrains AI Assistant、Goose 等。每个适配器必须附带自己的 fixture 与能力表，不允许「照着 Cline 抄一个」而无测试。

### 4.3 映射示例（以「github」实例为例）

IR（解析后、密钥未脱敏前）：

```json
{
  "transport": "stdio",
  "command": "npx",
  "args": ["-y", "github-mcp-server@1.0.0", "stdio"],
  "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "<TOKEN>" }
}
```

**Cursor（`~/.cursor/mcp.json`，JSON）**

```json
{
  "mcpServers": {
    "github": {
      "command": "npx",
      "args": ["-y", "github-mcp-server@1.0.0", "stdio"],
      "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "${env:GITHUB_TOKEN}" }
    }
  }
}
```

（若 `GITHUB_TOKEN` 来自钥匙串，则 `"env"` 中为字面值，并在向导中给出明文警告。`${env:NAME}` 是否被支持以能力表为准。）

**VS Code（`<project>/.vscode/mcp.json`，JSONC——注释与既有内容保留）**

```jsonc
{
  // 团队共享的 MCP 配置
  "servers": {
    "github": {
      "type": "stdio",
      "command": "npx",
      "args": ["-y", "github-mcp-server@1.0.0", "stdio"],
      "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "${env:GITHUB_TOKEN}" }
    }
  },
  "inputs": [] // 原有字段保持不变
}
```

远程（Streamable HTTP）在 VS Code 中形如 `{ "type": "http", "url": "…", "headers": { … } }`。

**Codex（`~/.codex/config.toml`，TOML——其他表与注释保留）**

```toml
# 我的 Codex 配置
model = "gpt-5-codex"

[mcp_servers.github]
command = "npx"
args = ["-y", "github-mcp-server@1.0.0", "stdio"]
env = { GITHUB_PERSONAL_ACCESS_TOKEN = "${env:GITHUB_TOKEN}" }
```

**OpenCode（`<project>/opencode.json`，JSON）**

```json
{
  "mcp": {
    "github": {
      "type": "local",
      "command": ["npx", "-y", "github-mcp-server@1.0.0", "stdio"],
      "environment": { "GITHUB_PERSONAL_ACCESS_TOKEN": "{env:GITHUB_TOKEN}" },
      "enabled": true
    }
  }
}
```

远程在 OpenCode 中为 `{ "type": "remote", "url": "…", "headers": { … }, "enabled": true }`。

**Claude Code 项目级（`<project>/.mcp.json`）**

```json
{
  "mcpServers": {
    "github": {
      "type": "stdio",
      "command": "npx",
      "args": ["-y", "github-mcp-server@1.0.0", "stdio"],
      "env": { "GITHUB_PERSONAL_ACCESS_TOKEN": "${GITHUB_TOKEN}" }
    }
  }
}
```

**通用转换规则（适配器实现清单）**

| IR | 物理表示要点 |
| --- | --- |
| `Stdio.command/args/env` | 数组传参，绝不拼 shell 字符串；`env` 只写声明过的键，不继承/不删除 Agent 配置里已有的其他 env 键（更新时合并 Hub 管理的键） |
| `Stdio.cwd` | 能力不支持则丢弃并在 plan 中附 warning；支持则按适配器字段写入 |
| `Http.url/headers` | 字段名按适配器（如 `url`/`headers`、`serverUrl`、`httpUrl`）；header 值按环境变量引用规则处理 |
| `Sse.url/headers` | 同上，且仅当能力表声明支持 `sse` |
| `enabled` | `supports_disabled_flag=false` 时无法在文件中表达禁用：矩阵不提供「禁用」开关（或按适配器实测结果降级为「移除并保留绑定记录」），不得伪造禁用状态 |

实现时若发现某 Agent 不支持「禁用标记」，应按实测结果更新能力表，并在向导与矩阵文案中如实说明。

### 4.4 条目更新时的字段保留

更新一个已托管条目时，适配器按「Hub 管理的字段」重写，条目内其余私有字段（如 Agent 自行写入的开关或扩展字段）原样保留。读取时这些字段不参与 `ServerSpec` 构造与语义哈希。若文件中的私有字段与期望值冲突导致 Agent 行为与 Hub 认知不一致，plan 生成 warning（不阻断）。

---

## 5. 模板变量与占位符

### 5.1 语法

- 占位符写作 `${NAME}`；`$$` 转义为字面量 `$`。
- 仅在以下位置展开：`args[]`、`env` 值、`url`、`headers` 值、`cwd`、`inputs[].default`、`download.url`（其中 `${archiveExt}` 为内置）。`command` 中只允许内置 `${installDir}`（二进制变体）。
- 出现未知占位符 → 规划阶段报 `PLACEHOLDER_UNKNOWN`，不写入。

### 5.2 内置变量

| 占位符 | 取值 | 可用位置 |
| --- | --- | --- |
| `${version}` | 选定的配方版本 | 全部 |
| `${workspace}` | 项目级绑定：项目根绝对路径；用户级绑定：`$HOME`（并在表单提示） | 输入默认值、参数 |
| `${home}` | 当前用户主目录 | 全部 |
| `${os}` | `macos` \| `linux` \| `windows` | 全部 |
| `${arch}` | `x64` \| `arm64` | 全部 |
| `${archiveExt}` | 由 `download.format` 解析的扩展名 | `download.url` |
| `${installDir}` | 二进制变体安装目录（应用数据目录下） | `command`、`args`、`env` |
| `${env:NAME}` | 直接读取系统环境变量 `NAME` 的值（不经过输入声明） | 仅 `download` 之外的运行字段——**不推荐**，密钥应使用 `inputs` + `from_env`，以便校验与审计 |

### 5.3 解析顺序

1. 展开 `${version}`、`${os}`、`${arch}`、`${home}`、`${workspace}` 等内置变量；
2. 按 `inputs` 声明收集用户值 / 默认值 / 系统环境变量（`from_env`），做必填、类型、`pattern`、`options` 校验；
3. 用输入值替换 `${KEY}`；
4. 应用 Windows 覆盖（`windows.command/args/env`）**之后**再展开一次占位符（覆盖块里的模板同样可含占位符）；
5. 若 `cwd` 出现在改后的 IR 中但目标适配器不支持 → 移除并加 warning；
6. 产出 `ResolvedSpec { spec, secret_keys, write_mode }`，交给适配器 `plan`。

### 5.4 密钥写回规则

| 输入来源 | 适配器 `env_interpolation` | 结果 |
| --- | --- | --- |
| `from_env` | 支持（语法 S） | 写入 S 形式的引用（如 `${env:NAME}`），密钥不落盘 |
| `from_env` | 不支持 | 报 `ENV_REF_UNSUPPORTED`；建议改用钥匙串（明文）或换目标 Agent |
| `plain` 且非密钥 | 任意 | 写解析后的字面值 |
| `plain` 且为密钥（存于钥匙串） | 支持或否 | 写解析后的字面值（明文），plan 附 `PlaintextSecret` 警告，列出目标文件；文件权限按架构文档收紧 |

---

## 6. 错误码（稳定枚举）

前端与 CLI `--json` 都依赖这些错误码，新增只能追加、不得改名。

| 错误码 | 触发阶段 | 说明 / 前端动作 |
| --- | --- | --- |
| `PLAN_EXPIRED` | apply | 预览已过期（默认 10 分钟）；重新生成预览 |
| `FILE_CHANGED` | apply | 目标文件在预览后被修改；重新生成预览并高亮变化 |
| `FILE_LOCKED` | apply | 拿不到文件锁或文件被占用；提示重试/关闭占用程序 |
| `CONFIG_PARSE_ERROR` | read/plan | 配置解析失败；展示路径与行列号，禁止写入 |
| `CONFIG_UNSUPPORTED_LAYOUT` | plan | 文件结构无法安全编辑（如复杂 YAML）；提示手动编辑 |
| `UNSUPPORTED_TRANSPORT` | plan | 目标 Agent 不支持该传输方式 |
| `UNSUPPORTED_SCOPE` | plan | 目标 Agent 不支持该项目级/用户级 |
| `ENV_MISSING` | plan | 必填输入为空 |
| `ENV_PATTERN_MISMATCH` | plan | 输入不满足 `pattern`/类型/枚举 |
| `ENV_REF_UNSUPPORTED` | plan | `from_env` 输入无法以引用写入目标 Agent |
| `PLACEHOLDER_UNKNOWN` | plan | 配方含未知占位符 |
| `RUNTIME_MISSING` | plan | 变体所需运行时未安装（`detail.runtime`） |
| `NO_VARIANT_FOR_PLATFORM` | plan | 当前 OS/架构无可用变体 |
| `SERVER_KEY_CONFLICT` | plan | 目标中已存在未托管同名条目；需用户选择覆盖/重命名/跳过 |
| `SERVER_KEY_INVALID` | plan | key 不符合正则或超长 |
| `POLICY_VIOLATION` | plan | （P2）命中团队策略 |
| `SECRET_STORE_UNAVAILABLE` | save | 系统钥匙串不可用；建议改用引用系统环境变量 |
| `TOO_LARGE` / `SYMLINK_ESCAPE` / `IO_ERROR` | plan/apply | 文件过大 / 符号链接越界 / 其他 IO 错误 |

---

## 7. 项目声明文件 `mcphub.yaml`（P1）

```yaml
version: 1

# 可选：限定本项目允许的目标 Agent；缺省为「全部已检测且支持项目级的 Agent」
agents: [claude-code, cursor, vscode, codex]

servers:
  github:
    recipe: github              # 短 id 或规范引用；有歧义时必须写规范引用
    version: 1.0.0              # 建议精确固定；写 "latest" 时 check 会给出警告并视为不通过
    targets: [claude-code, cursor, vscode]
    inputs:
      GITHUB_TOKEN:
        from_env: GITHUB_TOKEN  # 只能来自环境变量，不落盘

  filesystem:
    recipe: filesystem
    version: 1.2.0
    targets: all                # all = 上述 agents 与支持项目级的 Agent 的交集
    inputs:
      ALLOWED_DIR: "${workspace}"
```

**规则**

- `servers` 的键即条目 key（`ServerKey` 规则），本文件只管理**项目级**绑定（写入各 Agent 的项目配置文件）。
- `recipe` 必须能在已启用的市场源中解析到；解析不到 → 报错并列出缺失条目。
- `version` 推荐精确 SemVer；`"latest"` 解析为当前目录最新版，但 `mcphub check` 将其视为「未固定」并使退出码非零。
- `inputs`：字面量（字符串/数字/布尔）或 `{from_env: NAME}`；`secret` 类型不允许字面量（校验失败）。
- `targets`：agentId 列表或 `all`；包含未安装或不支持项目级的 Agent 时：`apply` 跳过并警告，`check` 视为不通过。
- 删除某个 server 条目后再次 `apply`：移除 Hub 托管的对应项目级绑定（同样快照）。
- 文件本身不进入 Agent 配置；它只是 Hub 的期望状态输入。

**CLI 退出码**：`0` 成功/已收敛；`1` 存在漂移、缺失、未固定版本或不支持的 target（`check`）；`2` 参数或配置解析错误；`3` IO/内部错误。

---

## 8. 分享包 `.mcphub.json`（P1）

```json
{
  "kind": "mcphub.bundle",
  "version": 1,
  "exportedBy": "MCPhub 1.0.0",
  "preset": {
    "id": "frontend-basic",
    "name": "前端开发基础",
    "description": "代码托管 + 浏览器自动化 + 组件文档检索",
    "steps": [
      {
        "recipe": "github",
        "version": "1.0.0",
        "inputs": { "GITHUB_TOKEN": "{{SECRET:GITHUB_TOKEN}}" },
        "targets": "all-detected"
      },
      {
        "recipe": "playwright",
        "version": "0.9.0",
        "inputs": {},
        "targets": "all-detected"
      }
    ]
  },
  "recipes": []
}
```

- `recipes` 仅在套装引用「本地自定义配方」时内嵌完整清单；公共配方只存引用。导入时先按来源解析，解析不到且未内嵌的条目标记缺失，不允许应用。
- `{{SECRET:NAME}}` 为密钥占位：导入后由用户在向导中补填（或映射到系统环境变量）；导出绝不包含真实密钥。
- `targets`：`"all-detected"` 或 agentId 数组。
- 导入永远只生成预览，不自动写入。Web 端通过文件上传、拖拽或粘贴 JSON 导入；`mcphub import <file|url>` 仅负责在浏览器中打开预填好的导入预览页。

---

## 9. 版本演进规则

| 变更类型 | 处理 |
| --- | --- |
| 向 1.x 增加可选字段 | 允许；旧客户端忽略 |
| 向枚举（分类、风险、输入类型、变体传输）增加新值 | 允许；旧客户端对未知枚举值按原始字符串展示，不据此阻断 |
| 修改字段语义或必填性、删除字段 | 必须提升 `schemaVersion` 主版本；旧客户端跳过更高主版本的条目 |
| 适配器能力变更 | 提升适配器 `adapter_version`；写入对应 CHANGELOG 与 fixture 变更 |
| 错误码 | 只增不改；前端对未知错误码回退到通用展示 |
| 索引签名公钥轮换 | `keyId` 区分；应用同时信任新旧公钥，旧公钥设置退役版本 |
