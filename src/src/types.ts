export type InputMode = 'plain' | 'secret' | 'from_env';
export type Scope = 'user' | 'project';

export interface InputView {
  key: string;
  mode: InputMode;
  hasValue: boolean;
  display: string;
}

export interface InputValue {
  key: string;
  mode: InputMode;
  value: string;
}

export interface Trust {
  level: string;
  publisher?: string | null;
  signer?: string | null;
}

export interface VariantView {
  id: string;
  label: string;
  transport: string;
  platforms?: { os: string[]; arch: string[] };
  requires?: { kind?: string; name?: string | null; version?: string | null }[];
  notes?: string | null;
  timeoutSec?: number | null;
  platformOk: boolean;
  runnable: boolean;
  missingRuntimes: string[];
  launchHint?: string | null;
}

export interface InputDecl {
  key: string;
  label: string;
  description?: string;
  type: string;
  required?: boolean;
  default?: string | null;
  pattern?: string | null;
  options?: string[];
  placeholder?: string | null;
  example?: string | null;
  appliesTo?: string[];
}

export interface ToolDecl {
  name: string;
  description?: string;
}

export interface Author {
  name: string;
  url?: string | null;
}

export interface Recipe {
  schemaVersion: string;
  id: string;
  namespace?: string;
  version: string;
  name: string;
  summary: string;
  description?: string;
  icon?: string | null;
  author: Author;
  license?: string;
  repository?: string | null;
  categories: string[];
  tags: string[];
  trust: Trust;
  risk: string[];
  variants: VariantView[];
  inputs: InputDecl[];
  tools: ToolDecl[];
  links?: any;
  deprecated?: any;
  stats?: { popularity?: number | null } | null;
}

export interface RunnableInfo {
  runnable: boolean;
  platformsOk: boolean;
  missingRuntimes: string[];
  transports: string[];
  runtimes: string[];
}

export interface Labels {
  categories: Record<string, string>;
  risks: Record<string, string>;
  trusts: Record<string, string>;
}

export interface CatalogItem {
  id: string;
  namespace: string;
  version: string;
  name: string;
  summary: string;
  icon?: string | null;
  categories: string[];
  tags: string[];
  trust: Trust;
  risk: string[];
  transports: string[];
  runtimes: string[];
  platformsOk: boolean;
  runnable: boolean;
  missingRuntimes: string[];
  popularity: number;
  toolsCount: number;
  installed: boolean;
  installedTargets: string[];
  deprecated: boolean;
}

export interface FacetCount {
  id: string;
  count: number;
}

export interface Facets {
  categories: FacetCount[];
  tags: FacetCount[];
  transports: FacetCount[];
  trusts: FacetCount[];
  allCategories: FacetCount[];
}

export interface CatalogPage {
  items: CatalogItem[];
  total: number;
  page: number;
  pageSize: number;
  facets: Facets;
  labels: Labels;
}

export interface CatalogDetail {
  recipe: Recipe;
  runnableInfo: RunnableInfo;
  variants: VariantView[];
  installed: boolean;
  installedTargets: string[];
  labels: Labels;
}

export interface AgentInfo {
  id: string;
  name: string;
  vendor: string;
  format: string;
  supportsUserScope: boolean;
  supportsProjectScope: boolean;
  envRefSyntax: string | null;
  supportsDisable: boolean;
  docsUrl: string;
  configHint: string;
  scopes: Scope[];
  userPath: string | null;
  userPathOverride: string | null;
  detected: boolean;
  userColumnId: string;
}

export interface RuntimeInfo {
  name: string;
  label: string;
  available: boolean;
  path: string | null;
  hint: string;
}

export interface AppMeta {
  name: string;
  version: string;
  os: string;
  arch: string;
  home: string;
  dataDir: string;
  startedAt: number;
}

export interface Settings {
  theme: string;
  autoCheckUpdates: boolean;
  healthTimeoutSec: number;
  defaultProjectPath: string | null;
}

export interface Stats {
  recipes: number;
  instances: number;
  bindings: number;
  drift: number;
  observed: number;
  agentsDetected: number;
  snapshots: number;
  audit: number;
}

export interface Bootstrap {
  app: AppMeta;
  settings: Settings;
  agents: AgentInfo[];
  runtimes: RuntimeInfo[];
  labels: Labels;
  stats: Stats;
}

export interface RecipeBrief {
  id: string;
  ref: string;
  name: string;
  summary: string;
  icon?: string | null;
  categories: string[];
  trust: Trust;
  risk: string[];
  deprecated: boolean;
}

export interface InstanceView {
  id: string;
  recipeId: string;
  recipeRef: string;
  recipeVersion: string;
  name: string;
  serverKey: string;
  origin: string;
  variantId: string | null;
  notes: string;
  inputs: InputView[];
  createdAt: number;
  updatedAt: number;
  recipe: RecipeBrief | null;
  customSpecSummary: string | null;
  bindingCount: number;
}

export type CellState = 'none' | 'synced' | 'disabled' | 'drift' | 'missing' | 'error';

export interface MatrixColumn {
  id: string;
  agentId: string;
  agentName: string;
  scope: Scope;
  workspace: string | null;
  path: string;
  fileExists: boolean;
  detected: boolean;
  overridden: boolean;
  label: string;
}

export interface MatrixCell {
  columnId: string;
  state: CellState;
  bindingId: string | null;
  message: string | null;
}

export interface MatrixRow {
  instance: InstanceView;
  cells: MatrixCell[];
}

export interface ObservedItem {
  columnId: string;
  agentId: string;
  agentName: string;
  scope: Scope;
  workspace: string | null;
  path: string;
  key: string;
  transport: string;
  summary: string;
  specHash: string | null;
  spec: any;
}

export interface Matrix {
  columns: MatrixColumn[];
  rows: MatrixRow[];
  observed: ObservedItem[];
  generatedAt: number;
}

export interface ObservedEntry extends ObservedItem {
  managed: boolean;
  instanceId: string | null;
}

export interface DiffLine {
  kind: 'same' | 'add' | 'del';
  text: string;
}

export interface ApiErrorShape {
  code: string;
  message: string;
  detail?: any;
  remediation?: { kind: string; label: string; value?: string }[];
}

export interface PreviewTarget {
  agentId: string;
  agentName: string;
  scope: Scope;
  workspace: string | null;
  columnId: string;
  label: string;
  path: string;
  action: 'create' | 'update' | 'noop' | 'error';
  changed: boolean;
  existed: boolean;
  supported: boolean;
  diff: DiffLine[];
  specPreview: any;
  error: ApiErrorShape | null;
}

export interface PreviewWarning {
  code: string;
  level: string;
  message: string;
}

export interface PreviewResult {
  planId: string;
  expiresAt: number;
  recipe: { id: string; ref: string; version: string; name: string };
  variant: { id: string | null; label: string | null; transport: string };
  serverKey: string;
  name: string;
  instanceId: string | null;
  maskedSpec: any;
  warnings: PreviewWarning[];
  targets: PreviewTarget[];
  hasChanges: boolean;
}

export interface ApplyTargetResult {
  agentId: string;
  agentName: string;
  scope: Scope;
  workspace: string | null;
  columnId: string;
  label: string;
  path: string;
  status: 'created' | 'updated' | 'noop' | 'error';
  changed: boolean;
  snapshotId: string | null;
  error: ApiErrorShape | null;
}

export interface ApplyResult {
  planId: string;
  instanceId: string | null;
  instance: InstanceView | null;
  results: ApplyTargetResult[];
  okCount: number;
  failCount: number;
}

export interface RemoveTargetResult {
  agentId: string;
  agentName: string;
  scope: Scope;
  workspace: string | null;
  label: string;
  path: string;
  status: string;
  removed?: boolean;
  snapshotId: string | null;
  error: ApiErrorShape | null;
}

export interface HealthTool {
  name: string;
  description: string;
}

export interface HealthResult {
  instanceId: string;
  target: string;
  status: 'ok' | 'error';
  latencyMs: number;
  serverInfo: { name: string; version: string } | null;
  protocolVersion: string | null;
  tools: HealthTool[];
  warning: string | null;
  error: string | null;
  checkedAt: number;
}

export interface SnapshotMeta {
  id: string;
  path: string;
  agentId: string;
  agentName?: string;
  label?: string;
  columnId?: string;
  scope: Scope;
  workspace: string | null;
  reason: string;
  createdAt: number;
  existedBefore: boolean;
  size: number;
  instanceId: string | null;
  fileName: string;
  available?: boolean;
}

export interface SnapshotDiff {
  id: string;
  path: string;
  currentExists: boolean;
  identical: boolean;
  diff: DiffLine[];
  meta: SnapshotMeta;
}

export interface AuditEvent {
  id: string;
  ts: number;
  kind: string;
  title: string;
  detail: string;
  ok: boolean;
  instanceId?: string | null;
  agentId?: string | null;
  path?: string | null;
}

export interface DirEntry {
  name: string;
  path: string;
}

export interface DirListing {
  path: string;
  parent: string | null;
  dirs: DirEntry[];
  roots: string[];
  home: string;
}
