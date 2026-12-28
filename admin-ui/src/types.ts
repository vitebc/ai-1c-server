export interface McpServer {
  id: string;
  name: string;
  description: string | null;
  server_type: string;
  transport: string;
  command: string | null;
  args: string | null;
  env: string | null;
  url: string | null;
  enabled: boolean;
  config: string | null;
  created_at: string;
  updated_at: string;
}

export interface ModelProvider {
  id: string;
  name: string;
  base_url: string;
  api_key_set: boolean;
  models: string[];
  enabled: boolean;
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

export interface Skill {
  id: string;
  name: string;
  description: string | null;
  instruction: string | null;
  server_id: string | null;
  tool_name: string;
  tool_schema: string;
  category: string | null;
  version: string | null;
  enabled: boolean;
  metadata: string | null;
  created_at: string;
  updated_at: string;
}

export interface ConfigProfile {
  id: string;
  name: string;
  path: string;
  active: boolean;
  parent_id: string | null;
  last_indexed: string | null;
  created_at: string;
  updated_at: string;
}

// Базы 1С (публикации): отдельный реестр веб-публикаций баз.
export interface BasePublished {
  id: string;
  name: string;
  title: string;
  url: string;
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

// Приложение (десктоп-клиент): релизы Tauri updater.
export interface AppRelease {
  id: number;
  version: string;
  platform: string;
  arch: string;
  channel: string;
  file_name: string;
  original_name: string;
  signature: string;
  sha256: string;
  size: number;
  notes: string;
  required: boolean;
  published: boolean;
  downloads: number;
  created_by: string;
  created_at: string;
}

export interface AppClient {
  client_id: string;
  version: string;
  platform: string;
  hostname: string;
  user_name: string;
  first_seen_at: string;
  last_seen_at: string;
}

export interface AppSettings {
  enabled: boolean;
  base_url: string;
  channel: string;
  require_signature: boolean;
  pubkey: string | null;
  releases_dir: string;
}

export interface AppOverview {
  releases: AppRelease[];
  clients: AppClient[];
  settings: AppSettings;
}

// Баг-репорты из приложения.
export type BugReportStatus = 'new' | 'in_progress' | 'resolved' | 'closed' | 'wontfix';

export interface BugReport {
  id: number;
  client_id: string;
  version: string;
  platform: string;
  hostname: string;
  user_name: string;
  title: string;
  message: string;
  attachments: string[];
  status: BugReportStatus;
  admin_comment: string;
  created_at: string;
  updated_at: string;
}

export interface BugReportList {
  reports: BugReport[];
  counts: Record<string, number>;
}

export interface BugReportDetail {
  report: BugReport;
  client: AppClient | null;
}

export interface ServerStatus {
  id: string;
  name: string;
  status: string;
}

export interface OnecToolsStatus {
  ok: boolean;
  url: string;
  tools_count?: number;
  error?: string;
}

export interface DashboardData {
  servers: number;
  skills: number;
  configs: number;
  clients: number;
  app_clients: number;
  bug_new: number;
  bug_in_progress: number;
  mcp: ServerStatus[];
  bsl: BslLsState;
  agent_backend: AgentBackendStatus;
  onec_tools?: OnecToolsStatus | null;
}

export interface LogEntry {
  ts: string;
  level: string;
  target: string;
  msg: string;
}

export interface FsEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size: number | null;
}

export interface FsBrowseResult {
  path: string;
  parent: string | null;
  entries: FsEntry[];
}

export interface BslLsConfig {
  java_path: string;
  jar_path: string;
  port: number;
  enabled: boolean;
  data_dir: string;
}

export interface BslLsState {
  status: string;
  pid: number | null;
  error: string | null;
  config: BslLsConfig;
}

export interface BslLsRelease {
  version: string;
  jar_url: string | null;
  published_at: string;
}

export interface Me {
  username: string;
  role: string;
  sections: string[];
  system: boolean;
}

export interface UserDto {
  id: string;
  username: string;
  role: string;
  sections: Record<string, boolean> | null;
  enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface AgentItem {
  name: string;
  title: string;
  description: string;
  tools: string[];
  skills: string[];
  mcp: string[];
  /** restricted=true — агент недоступен никому (переопределяет bases/users). */
  restricted?: boolean;
  /** Доступность по базам (пусто = всем): имена из мапы ONEC_BASES. */
  bases?: string[];
  /** Доступность по пользователям 1С (пусто = всем): onec_id. */
  users?: string[];
  model: string;
  provider: string;
  body: string;
  error: string | null;
}

export interface SkillFileItem {
  name: string;
  description: string;
  tools: string[];
  body: string;
  error: string | null;
}

export interface PatternItem {
  name: string;
  description: string;
  body: string;
  enabled?: boolean; // нет флага в frontmatter = включён
  error: string | null;
}

export interface AgentOverview {
  root: string;
  root_exists: boolean;
  agents: AgentItem[];
  skills: SkillFileItem[];
  patterns: PatternItem[];
}

export interface ComposeService {
  name: string;
  state: string;
  health: string | null;
}

export interface AgentBackendStatus {
  root: string;
  root_exists: boolean;
  compose_available: boolean;
  services: ComposeService[];
  backend_reachable: boolean;
  backend_health: unknown;
  backend_url: string;
}

export interface EnvEntry {
  key: string;
  value: string | null;
  masked: boolean;
  present: boolean;
}

export interface LiveAgents {
  reachable: boolean;
  error?: string;
  data?: {
    default: string;
    agents: { name: string; title: string; description: string; tools: string[]; skills: string[] }[];
    errors: string[];
  };
}

export interface LiveSkills {
  reachable: boolean;
  error?: string;
  data?: {
    skills: { name: string; description: string; tools: string[] }[];
    errors: string[];
  };
}

export interface LiveToolItem {
  name: string;
  description: string;
}

export interface LiveTools {
  reachable: boolean;
  error?: string;
  data?: {
    mode: string;
    tools: LiveToolItem[];
  };
}

export interface StatsRequest {
  id: number;
  user_id: string;
  session_id: number | null;
  base_name: string | null;
  base_url: string | null;
  agent: string | null;
  skill: string | null;
  model: string | null;
  question: string;
  answer: string | null;
  status: 'ok' | 'error';
  error: string | null;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  rounds: number;
  tool_calls: string[] | null;
  elapsed_s: number;
  created_at: string | null;
}

export interface StatsSummary {
  from: string;
  to: string;
  total_requests: number;
  total_tokens: number;
  avg_elapsed_s: number;
  by_user: { user_id: string; count: number; tokens: number }[];
  by_base: { base_name: string; count: number }[];
  by_agent: { agent: string; count: number }[];
}

/** Запрос OpenCode (отправка промпта через шлюз :9020). */
export interface OpencodeRequest {
  id: number;
  ts: string;
  client: 'onec' | 'ai1c';
  user_id: string | null;
  base: string | null;
  server: string;
  path: string;
  status: number;
  prompt: string | null;
  agent: string | null;
  tokens_in: number | null;
  tokens_out: number | null;
  duration_ms: number | null;
}

export interface OpencodeStatsData {
  total: number;
  items: OpencodeRequest[];
  by_client: { key: string; count: number }[];
  by_base: { key: string; count: number }[];
  by_server: { key: string; count: number }[];
  by_agent: { key: string; count: number }[];
  tokens_in_total: number;
  tokens_out_total: number;
}

// ─── Статистика OpenCode по сессиям (/stats) ────────────────────────

export interface OcSessionRow {
  id: string;
  server_id: string;
  server_name: string;
  title: string | null;
  agent: string | null;
  model: string | null;
  created: number;
  updated: number | null;
  outcome: string | null;
  tokens_in: number;
  tokens_out: number;
  cache_read: number;
  cache_write: number;
  cost: number;
  user: string | null;
  base: string | null;
  client: string;
  messages?: number;
}

export interface OcGroupAgg {
  key: string;
  sessions: number;
  users: number;
  tokens_in: number;
  tokens_out: number;
  cache_read: number;
  cache_write: number;
  cost: number;
  messages?: number;
  mcp_calls?: number;
}

export interface OcSessionsData {
  total: number;
  items: OcSessionRow[];
  summary: { sessions: number; users: number; tokens_in: number; tokens_out: number; cache_read: number; cache_write: number; cost: number; messages?: number; mcp_calls?: number; mcp_server_count?: number };
  by_server: OcGroupAgg[];
  by_agent: OcGroupAgg[];
  by_user: OcGroupAgg[];
  by_base: OcGroupAgg[];
  filters: { servers: string[]; agents: string[]; users: string[]; bases: string[] };
  server_errors: { server: string; error: string }[];
}

export interface OcToolStat {
  name: string;
  calls: number;
  succeeded: number;
  failed: number;
  unfinished: number;
  duration_p50_ms: number | null;
}

export interface OcMcpGroup extends OcToolStat {
  tools: OcToolStat[];
}

export interface OcContextPart {
  label: string | null;
  source: string | null;
  chars: number | null;
  tokens: number | null;
  text: string | null;
}

export interface OcSessionDetail {
  meta: {
    id: string;
    server_id: string;
    title: string | null;
    agent: string | null;
    model: string | null;
    provider: string | null;
    outcome: string | null;
    created: number | null;
    updated: number | null;
    idle: number | null;
    tokens_in: number;
    tokens_out: number;
    tokens_reasoning: number;
    cache_read: number;
    cache_write: number;
    cost: number;
    user: string | null;
    base: string | null;
    client: string | null;
  };
  messages: { user: number; assistant: number; total: number };
  tools: {
    total_calls: number;
    succeeded: number;
    failed: number;
    unfinished: number;
    by_mcp: OcMcpGroup[];
    by_tool: OcToolStat[];
  };
  system_tools: {
    available: boolean;
    reason?: string;
    estimated_total?: number | null;
    compacted?: boolean | null;
    compaction_count?: number | null;
    window?: { measured: number | null; limit: number | null } | null;
    system?: OcContextPart[];
    tools?: OcContextPart[];
    buckets?: { id: string | null; tokens: number | null; count: number | null }[];
  };
}

export interface ChatSessionItem {
  id: number;
  user_id: string;
  display_name: string;
  base_name: string | null;
  agent_name: string | null;
  skill_name: string | null;
  title: string | null;
  created_at: string | null;
  last_message_at: string | null;
  message_count: number;
  user_message_count?: number;
  assistant_message_count?: number;
  tool_calls_count?: number;
}

export interface ChatSessionDetail {
  session: ChatSessionItem;
  messages: { role: 'user' | 'assistant'; content: string; created_at: string | null }[];
}

/** Детальная статистика сессии — GET /sessions/{id}/stats. */
export interface SessionStats {
  session_id: number;
  messages: {
    user: number;
    assistant: number;
    total: number;
  };
  tools: {
    total_calls: number;
    total_errors: number;
    by_name: { name: string; count: number; error_count: number }[];
  };
  tokens: {
    prompt: number;
    completion: number;
    total: number;
    requests_count: number;
  };
}

/** Один шаг агентской петли (раунд LLM или вызов инструмента) — GET /sessions/{id}/rounds. */
export interface AgentRoundStep {
  round_no: number;
  step: number;
  role: 'assistant' | 'tool';
  tool_name: string | null;
  tool_args: Record<string, unknown> | null;
  content: string;
  is_error: boolean;
  created_at: string | null;
}

export interface AgentRoundsDetail {
  session_id: number;
  steps: AgentRoundStep[];
}

export interface AgentChange {
  id: number;
  timestamp: string;
  user_id: string;
  username: string;
  entity_type: 'agent' | 'skill' | 'pattern';
  entity_name: string;
  action: 'create' | 'update' | 'delete' | 'revert';
  git_commit_hash: string;
  diff_summary: string;
}

export interface AgentChangesPage {
  items: AgentChange[];
  total: number;
}

// ─── База знаний (RAG) ───

export interface RagStatus {
  provider: string;
  base_url: string;
  model: string;
  embedding_dim: number;
  kb_dir: string;
  kb_dir_exists: boolean;
  skill_match_threshold: number;
  kb_min_score: number;
  documents: number;
  chunks: number;
  collections: { name: string; documents: number; chunks: number }[];
  /** Файлы документов в папках коллекций на диске: count — всего, unique — без дублей. */
  files_on_disk?: Record<string, { count: number; unique: number }>;
}

export interface RagDocumentItem {
  id: number;
  title: string;
  source: string;
  access_profile: string;
  agent_name: string | null;
  chunks: number;
}

export interface RagChunkItem {
  id: number;
  position: number;
  text: string;
  is_header: boolean;
}

export interface RagDocumentDetail {
  id: number;
  title: string;
  source: string;
  access_profile: string;
  agent_name: string | null;
  created_at: string | null;
  chunks: RagChunkItem[];
}

export interface RagFragment {
  title: string;
  text: string;
}

export interface RagSearchResult {
  query: string;
  min_score: number;
  found: boolean;
  fragments: RagFragment[];
}

export interface RagReingestResult {
  ok: boolean;
  status?: string;
  files: number;
  documents: number;
  chunks: number;
  removed: number;
  updated?: number;
  skipped?: number;
  errors?: number;
  error?: string | null;
}

// ─── OpenCode gateway ──────────────────────────────────────────────

export interface OnecBase {
  name: string;
  /** Непустой = база доступна для авторизации пользователя (AI-1C, GET /api/bases). */
  title?: string;
}

export interface OpencodeServer {
  id: string;
  name: string;
  title: string;
  config_dir: string;
  url: string;
  username: string;
  password_set: boolean;
  bases: OnecBase[];
  compose_service: string;
  compose_profile: string;
  onec_user: string;
  onec_password_set: boolean;
  enabled: boolean;
  is_default: boolean;
  visible_agents: string[];
  code_indexes: string[];
  created_at: string;
  updated_at: string;
}
