import type { AgentChangesPage, AppOverview, BasePublished, BslLsState, ConfigProfile, DashboardData, FsBrowseResult, LogEntry, McpServer, ModelProvider, ServerStatus, Skill, StatsRequest, StatsSummary } from '../types';
import type {
  AgentItem, SkillFileItem, PatternItem, AgentOverview,
  AgentBackendStatus, EnvEntry, LiveAgents, LiveSkills, LiveTools,
  Me, UserDto,
  RagDocumentDetail, RagDocumentItem, RagReingestResult, RagSearchResult, RagStatus,
} from '../types';

const BASE = import.meta.env.VITE_API_BASE || '';

const TOKEN_KEY = 'ai1c_token';

export function getToken(): string | null {
  return localStorage.getItem(TOKEN_KEY);
}

export function setToken(token: string | null) {
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
  window.dispatchEvent(new Event('ai1c:token'));
}

/** При 401 проверяем, жива ли сессия (GET /auth/me): если да — не сбрасываем
 *  токен, а возвращаем ошибку про 401 на конкретном запросе. Иначе сервер мог
 *  вернуть 401 «насквозь» из внешнего сервиса (например, 1С) и мы бы случайно
 *  выкинули пользователя на экран логина. */
async function handle401(path: string): Promise<never> {
  const token = getToken();
  if (token) {
    try {
      const me = await fetch(`${BASE}/api/admin/auth/me`, {
        headers: { Authorization: `Bearer ${token}` },
      });
      if (me.ok) {
        throw new Error(`Сервер вернул 401 на запросе ${path} — проверьте настройки и повторите`);
      }
    } catch (e) {
      if (e instanceof Error && e.message.includes('401')) throw e;
    }
  }
  setToken(null);
  throw new Error('Unauthorized: invalid or missing API token');
}

async function request<T>(path: string, options?: RequestInit): Promise<T> {
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    ...((options?.headers as Record<string, string>) || {}),
  };
  const token = getToken();
  if (token) headers['Authorization'] = `Bearer ${token}`;
  const res = await fetch(`${BASE}/api/admin${path}`, { ...options, headers });
  if (res.status === 401) {
    throw await handle401(path);
  }
  if (!res.ok) {
    const text = await res.text().catch(() => '');
    throw new Error(extractError(text) || `API error: ${res.status}`);
  }
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

/** Вытаскивает читаемый текст из тела ошибки {"error": "..."}.
 *  Возвращает null, если распарсить не удалось — тогда caller подставит fallback. */
export function extractError(text: string): string | null {
  const t = text.trim();
  if (!t) return null;
  if (t.startsWith('{')) {
    try {
      const parsed = JSON.parse(t);
      if (typeof parsed?.error === 'string' && parsed.error.trim()) return parsed.error.trim();
      if (typeof parsed?.message === 'string' && parsed.message.trim()) return parsed.message.trim();
    } catch { /* не JSON */ }
  }
  return t.length <= 300 ? t : null;
}

/** Raw fetch with the stored Bearer token attached (for blobs/uploads).
 *  Same 401 handling as `request`: clears the token and throws. */
export async function authFetch(path: string, options?: RequestInit): Promise<Response> {
  const headers: Record<string, string> = {
    ...((options?.headers as Record<string, string>) || {}),
  };
  const token = getToken();
  if (token) headers['Authorization'] = `Bearer ${token}`;
  const res = await fetch(`${BASE}/api/admin${path}`, { ...options, headers });
  if (res.status === 401) {
    throw await handle401(path);
  }
  return res;
}

export const api = {
  getStatus: () => request<ServerStatus[]>('/status'),
  getDashboard: () => request<DashboardData>('/dashboard'),

  getMcpServers: () => request<McpServer[]>('/mcp-servers'),
  getMcpServer: (id: string) => request<McpServer>(`/mcp-servers/${id}`),
  createMcpServer: (data: Partial<McpServer>) =>
    request<McpServer>('/mcp-servers', { method: 'POST', body: JSON.stringify(data) }),
  updateMcpServer: (id: string, data: Partial<McpServer>) =>
    request<McpServer>(`/mcp-servers/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteMcpServer: (id: string) => request<void>(`/mcp-servers/${id}`, { method: 'DELETE' }),
  restartMcpServer: (id: string) =>
    request<{ id: string; running: boolean }>(`/mcp-servers/${id}/restart`, { method: 'POST' }),
  getMcpStats: (id: string) =>
    request<{ id: string; text: string; raw: unknown }>(`/mcp-servers/${id}/stats`),
  getMcpTools: (id: string) =>
    request<{ id: string; tools: { name: string; description?: string; inputSchema?: unknown }[] }>(`/mcp-servers/${id}/tools`),
  reindexMcp: (id: string) =>
    request<{ job_id: string; server_id: string }>(
      `/mcp-servers/${id}/reindex`, { method: 'POST' }),
  getReindexJob: (jobId: string) =>
    request<{
      job_id: string; server_id: string; server_name: string; state: string;
      progress: number; message: string; roots: string[]; neighbors: string[];
      deleted: string[]; error: string | null; started_at: string; finished_at: string | null;
    }>(`/mcp-servers/reindex/job/${jobId}`),
  exportMcpConfig: (format: string, base?: string) =>
    request<unknown>(`/mcp-servers/export?format=${format}${base ? `&base=${encodeURIComponent(base)}` : ''}`),

  getSkills: () => request<Skill[]>('/skills'),
  getSkill: (id: string) => request<Skill>(`/skills/${id}`),
  createSkill: (data: Partial<Skill>) =>
    request<Skill>('/skills', { method: 'POST', body: JSON.stringify(data) }),
  updateSkill: (id: string, data: Partial<Skill>) =>
    request<Skill>(`/skills/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteSkill: (id: string) => request<void>(`/skills/${id}`, { method: 'DELETE' }),

  getModelProviders: () => request<ModelProvider[]>('/model-providers'),
  getModelProvider: (id: string) => request<ModelProvider>(`/model-providers/${id}`),
  createModelProvider: (data: { name: string; base_url: string; api_key?: string; models?: string[]; enabled?: boolean; is_default?: boolean }) =>
    request<ModelProvider>('/model-providers', { method: 'POST', body: JSON.stringify(data) }),
  updateModelProvider: (id: string, data: { name?: string; base_url?: string; api_key?: string; models?: string[]; enabled?: boolean; is_default?: boolean }) =>
    request<ModelProvider>(`/model-providers/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteModelProvider: (id: string) => request<void>(`/model-providers/${id}`, { method: 'DELETE' }),
  probeModelProvider: (id: string) =>
    request<{ ok: boolean; models: string[]; error?: string }>(`/model-providers/${id}/probe`, { method: 'POST' }),
  probeModelProviderUrl: (data: { base_url: string; api_key?: string }) =>
    request<{ ok: boolean; models: string[]; error?: string }>('/model-providers/probe', { method: 'POST', body: JSON.stringify(data) }),
  getModelProviderOptions: () =>
    request<{ providers: { name: string; default_model: string | null; models: string[]; is_default: boolean }[] }>('/model-providers/options'),

  getConfigProfiles: () => request<ConfigProfile[]>('/config-profiles'),
  getConfigProfile: (id: string) => request<ConfigProfile>(`/config-profiles/${id}`),
  createConfigProfile: (data: Partial<ConfigProfile>) =>
    request<ConfigProfile>('/config-profiles', { method: 'POST', body: JSON.stringify(data) }),
  updateConfigProfile: (id: string, data: Partial<ConfigProfile>) =>
    request<ConfigProfile>(`/config-profiles/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteConfigProfile: (id: string) => request<void>(`/config-profiles/${id}`, { method: 'DELETE' }),

  // ─── Базы 1С (публикации) ────────────────────────────────────────────
  getBasesPublished: () => request<BasePublished[]>('/bases-published'),
  createBasePublished: (data: Partial<BasePublished>) =>
    request<BasePublished>('/bases-published', { method: 'POST', body: JSON.stringify(data) }),
  updateBasePublished: (id: string, data: Partial<BasePublished>) =>
    request<BasePublished>(`/bases-published/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteBasePublished: (id: string) => request<void>(`/bases-published/${id}`, { method: 'DELETE' }),

  // ─── Пользователи 1С ─────────────────────────────────────────────────
  getOnecUsers: () => request<OnecUser[]>('/onec-users'),
  syncOnecUsers: () => request<{ ok: boolean; bases_processed: number; new_users_added: number; errors: string[] }>('/onec-users/sync', { method: 'POST' }),
  deleteOnecUser: (id: string) => request<void>(`/onec-users/${id}`, { method: 'DELETE' }),
  clearOnecUsers: () => request<{ ok: boolean; deleted: number }>('/onec-users', { method: 'DELETE' }),

  getSettings: () => request<{ key: string; value: string | null }[]>('/settings'),
  putSetting: (key: string, value: string) =>
    request<{ key: string; value: string | null }>('/settings', { method: 'PUT', body: JSON.stringify({ key, value }) }),
  getAuthToken: () => request<{ token: string | null; auth_required: boolean }>('/auth/token'),
  rotateToken: () => request<{ token: string }>('/auth/rotate', { method: 'POST' }),

  // ─── Приложение (десктоп-клиент) ────────────────────────────────────
  getAppOverview: () => request<AppOverview>('/app/overview'),
  uploadAppRelease: async (file: File, sigFile: File | null, meta: {
    version: string; platform: string; arch: string; channel: string;
    notes?: string; required?: boolean; published?: boolean;
  }) => {
    const fd = new FormData();
    fd.append('file', file);
    if (sigFile) fd.append('sig', sigFile);
    fd.append('meta', JSON.stringify(meta));
    const res = await authFetch('/app/releases', { method: 'POST', body: fd });
    if (!res.ok) {
      const text = await res.text().catch(() => '');
      throw new Error(extractError(text) || `API error: ${res.status}`);
    }
    return (await res.json()) as import('../types').AppRelease;
  },
  updateAppRelease: (id: number, data: { notes?: string; required?: boolean; published?: boolean; signature?: string }) =>
    request<import('../types').AppRelease>(`/app/releases/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteAppRelease: (id: number) => request<{ ok: boolean }>(`/app/releases/${id}`, { method: 'DELETE' }),
  setAppReleasePublish: (id: number, published: boolean) =>
    request<import('../types').AppRelease>(`/app/releases/${id}/publish`, { method: 'POST', body: JSON.stringify({ published }) }),
  getAppClients: () => request<import('../types').AppClient[]>('/app/clients'),
  clearAppClients: () => request<{ ok: boolean; deleted: number }>('/app/clients', { method: 'POST' }),
  getAppSettings: () => request<import('../types').AppSettings>('/app/settings'),
  putAppSettings: (data: Partial<import('../types').AppSettings>) =>
    request<import('../types').AppSettings>('/app/settings', { method: 'PUT', body: JSON.stringify(data) }),
  getAppUpdatePreview: (params: { version?: string; platform?: string; arch?: string; channel?: string }) => {
    const qs = new URLSearchParams();
    if (params.version) qs.set('version', params.version);
    if (params.platform) qs.set('platform', params.platform);
    if (params.arch) qs.set('arch', params.arch);
    if (params.channel) qs.set('channel', params.channel);
    const s = qs.toString();
    return request<{ status: number; body?: Record<string, unknown> | null; note?: string; error?: string }>(`/app/update-preview${s ? `?${s}` : ''}`);
  },
  // ─── Баг-репорты из приложения ──────────────────────────────────────
  getBugReports: (params?: { status?: string; search?: string; limit?: number }) => {
    const q = new URLSearchParams();
    if (params?.status) q.set('status', params.status);
    if (params?.search) q.set('search', params.search);
    if (params?.limit) q.set('limit', String(params.limit));
    const s = q.toString();
    return request<import('../types').BugReportList>(`/app/bug-reports${s ? `?${s}` : ''}`);
  },
  getBugReport: (id: number) =>
    request<import('../types').BugReportDetail>(`/app/bug-reports/${id}`),
  setBugReportStatus: (id: number, status: string, comment?: string) =>
    request<{ ok: boolean }>(`/app/bug-reports/${id}`, { method: 'PUT', body: JSON.stringify({ status, comment }) }),
  deleteBugReport: (id: number) => request<{ ok: boolean }>(`/app/bug-reports/${id}`, { method: 'DELETE' }),
  clearBugReports: () => request<{ ok: boolean; deleted: number }>('/app/bug-reports/clear', { method: 'POST' }),
  bugReportFileUrl: (id: number, name: string) =>
    `${BASE}/api/admin/app/bug-reports/${id}/files/${encodeURIComponent(name)}`,

  getBslLs: () => request<BslLsState>('/bsl-ls'),
  updateBslLs: (data: { config: { java_path: string; jar_path: string; port: number; enabled: boolean } }) =>
    request<BslLsState>('/bsl-ls/config', { method: 'POST', body: JSON.stringify(data) }),
  restartBslLs: () => request<BslLsState>('/bsl-ls/restart', { method: 'POST' }),
  stopBslLs: () => request<BslLsState>('/bsl-ls/stop', { method: 'POST' }),
    getLogs: (params?: { level?: string; limit?: number; search?: string; target?: string }) => {    const q = new URLSearchParams();
    if (params?.level) q.set('level', params.level);
    if (params?.limit) q.set('limit', String(params.limit));
    if (params?.search) q.set('search', params.search);
    if (params?.target) q.set('target', params.target);
    const qs = q.toString();
    return request<LogEntry[]>(`/logs${qs ? `?${qs}` : ''}`);
  },
  getLogsHistory: (params?: { level?: string; limit?: number; search?: string; target?: string; offset?: number }) => {
    const q = new URLSearchParams();
    if (params?.level) q.set('level', params.level);
    if (params?.limit) q.set('limit', String(params.limit));
    if (params?.search) q.set('search', params.search);
    if (params?.target) q.set('target', params.target);
    if (params?.offset) q.set('offset', String(params.offset));
    const qs = q.toString();
    return request<LogEntry[]>(`/logs/history${qs ? `?${qs}` : ''}`);
  },
  getLogTargets: () => request<{ targets: string[] }>('/logs/targets'),
  clearLogs: () => request<{ ok: boolean }>('/logs/clear', { method: 'POST' }),
  getBslLsLogs: () => request<string[]>('/bsl-ls/logs'),
  clearBslLsLogs: () => request<void>('/bsl-ls/logs/clear', { method: 'POST' }),
  browseFs: (path?: string, showHidden = true) => {
    const q = new URLSearchParams();
    if (path) q.set('path', path);
    q.set('show_hidden', String(showHidden));
    return request<FsBrowseResult>(`/fs/browse?${q.toString()}`);
  },
  reindex: () => request<void>('/reindex', { method: 'POST' }),

  getAgentOverview: () => request<AgentOverview>('/agent-files'),
  getAgentTools: () => request<string[]>('/agent-files/tools'),
  getAgentMcpOptions: () =>
    request<{ servers: { name: string; running: boolean }[] }>('/agent-files/mcp-options'),
  getBaseUsers: (base: string) =>
    request<{ base: string; cached: boolean; users: string[] }>(`/agent-files/base-users?base=${encodeURIComponent(base)}`),
  createAgent: (data: Partial<AgentItem>) =>
    request<AgentItem>('/agent-files/agents', { method: 'POST', body: JSON.stringify(data) }),
  updateAgent: (name: string, data: Partial<AgentItem>) =>
    request<AgentItem>(`/agent-files/agents/${name}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteAgent: (name: string) => request<void>(`/agent-files/agents/${name}`, { method: 'DELETE' }),
  createAgentSkill: (data: Partial<SkillFileItem>) =>
    request<SkillFileItem>('/agent-files/skills', { method: 'POST', body: JSON.stringify(data) }),
  updateAgentSkill: (name: string, data: Partial<SkillFileItem>) =>
    request<SkillFileItem>(`/agent-files/skills/${name}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteAgentSkill: (name: string) => request<void>(`/agent-files/skills/${name}`, { method: 'DELETE' }),
  createPattern: (data: Partial<PatternItem>) =>
    request<PatternItem>('/agent-files/patterns', { method: 'POST', body: JSON.stringify(data) }),
  updatePattern: (name: string, data: Partial<PatternItem>) =>
    request<PatternItem>(`/agent-files/patterns/${name}`, { method: 'PUT', body: JSON.stringify(data) }),
  deletePattern: (name: string) => request<void>(`/agent-files/patterns/${name}`, { method: 'DELETE' }),
  togglePattern: (name: string) =>
    request<PatternItem>(`/agent-files/patterns/${name}/toggle`, { method: 'POST' }),

  getAgentBackendStatus: () => request<AgentBackendStatus>('/agent-backend/status'),
  agentBackendUp: (services: string[], profiles: string[]) =>
    request<{ ok: boolean; output: string }>('/agent-backend/up', { method: 'POST', body: JSON.stringify({ services, profiles }) }),
  agentBackendStop: (services: string[]) =>
    request<{ ok: boolean; output: string }>('/agent-backend/stop', { method: 'POST', body: JSON.stringify({ services }) }),
  agentBackendRestart: (services: string[]) =>
    request<{ ok: boolean; output: string }>('/agent-backend/restart', { method: 'POST', body: JSON.stringify({ services }) }),
  getAgentBackendLogs: (service?: string, tail?: number, timestamps?: boolean, grep?: string) => {
    const q = new URLSearchParams();
    if (service) q.set('service', service);
    if (tail) q.set('tail', String(tail));
    if (timestamps) q.set('timestamps', 'true');
    if (grep) q.set('grep', grep);
    const qs = q.toString();
    return request<{ service: string | null; log: string }>(`/agent-backend/logs${qs ? `?${qs}` : ''}`);
  },
  getAgentEnv: () => request<EnvEntry[]>('/agent-backend/env'),
  putAgentEnv: (key: string, value: string) =>
    request<{ ok: boolean; key: string; restart_required: boolean }>('/agent-backend/env', { method: 'PUT', body: JSON.stringify({ key, value }) }),
  getLiveAgents: () => request<LiveAgents>('/agent-backend/live/agents'),
  getLiveSkills: (agent?: string) =>
    request<LiveSkills>(`/agent-backend/live/skills${agent ? `?agent=${encodeURIComponent(agent)}` : ''}`),
  getLiveTools: (baseUrl?: string) =>
    request<LiveTools>(`/agent-backend/live/tools${baseUrl ? `?base_url=${encodeURIComponent(baseUrl)}` : ''}`),
  getOnecTools: () => request<import('../types').OnecToolsStatus>('/agent-backend/live/onec-tools'),
  getAgentBases: () => request<{ source: string; bases: { name: string; url: string }[] }>('/agent-backend/bases'),
  putAgentBase: (name: string, url: string, oldName?: string) =>
    request<{ ok: boolean; name: string; url: string }>(oldName ? `/agent-backend/bases/${encodeURIComponent(oldName)}` : '/agent-backend/bases', { method: 'PUT', body: JSON.stringify({ name, url }) }),
  deleteAgentBase: (name: string) =>
    request<{ ok: boolean; name: string }>(`/agent-backend/bases/${encodeURIComponent(name)}`, { method: 'DELETE' }),
  getSearchMaps: () =>
    request<{ source: string; format: 'v1' | 'v2'; servers: { name: string; bases: string[] }[]; wildcard: string[] | null; blocks: string[]; warnings?: string[] }>('/agent-backend/search-maps'),
  putSearchMapKey: (key: string, bases: string[]) =>
    request<{ ok: boolean; key: string; bases: string[] }>(`/agent-backend/search-maps/${encodeURIComponent(key)}`, { method: 'PUT', body: JSON.stringify({ bases }) }),
  deleteSearchMap: (key: string) =>
    request<{ ok: boolean; key: string }>(`/agent-backend/search-maps/${encodeURIComponent(key)}`, { method: 'DELETE' }),
  convertSearchMaps: () =>
    request<{ ok: boolean; already?: boolean }>('/agent-backend/search-maps/convert', { method: 'POST' }),
  getStatsRequests: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<{ ok: boolean; data?: { total: number; items: StatsRequest[] }; error?: string }>(`/agent-backend/stats/requests${qs ? `?${qs}` : ''}`);
  },
  getStatsSummary: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<{ ok: boolean; data?: StatsSummary; error?: string }>(`/agent-backend/stats/summary${qs ? `?${qs}` : ''}`);
  },
  getStatsDistinct: () =>
    request<{ ok: boolean; data?: { user_ids: string[]; base_names: string[]; agents: string[] }; error?: string }>('/agent-backend/stats/distinct'),
  getOpencodeStats: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<{ ok: boolean; data?: import('../types').OpencodeStatsData; error?: string }>(`/opencode/stats${qs ? `?${qs}` : ''}`);
  },
  // Статистика OpenCode по сессиям (/stats)
  getOcSessions: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v !== '' && v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<{ ok: boolean; data?: import('../types').OcSessionsData; error?: string }>(`/opencode/stats/sessions${qs ? `?${qs}` : ''}`);
  },
  getOcSessionDetail: (serverId: string, sid: string) =>
    request<{ ok: boolean; data?: import('../types').OcSessionDetail; error?: string }>(`/opencode/stats/sessions/${encodeURIComponent(serverId)}/${encodeURIComponent(sid)}`),
  getSessions: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<{ ok: boolean; data?: { total: number; items: import('../types').ChatSessionItem[] }; error?: string }>(`/agent-backend/sessions${qs ? `?${qs}` : ''}`);
  },
  getSessionMessages: (id: number, limit = 200) =>
    request<{ ok: boolean; data?: import('../types').ChatSessionDetail; error?: string }>(`/agent-backend/sessions/${id}/messages?limit=${limit}`),
  getSessionRounds: (id: number, limit = 500) =>
    request<{ ok: boolean; data?: import('../types').AgentRoundsDetail; error?: string }>(`/agent-backend/sessions/${id}/rounds?limit=${limit}`),
  getSessionStats: (id: number) =>
    request<{ ok: boolean; data?: import('../types').SessionStats; error?: string }>(`/agent-backend/sessions/${id}/stats`),

  // ─── База знаний (RAG) — knowledge-rag MCP сервер (:8179) ───
  getRagStatus: () => request<RagStatus & { error?: string }>('/knowledge-rag/status'),
  getRagDocuments: (params: { q?: string; collection?: string; limit?: number; offset?: number }) => {
    const qs = new URLSearchParams();
    if (params.q) qs.set('q', params.q);
    if (params.collection) qs.set('collection', params.collection);
    if (params.limit) qs.set('limit', String(params.limit));
    if (params.offset) qs.set('offset', String(params.offset));
    const s = qs.toString();
    return request<{ total: number; items: RagDocumentItem[]; error?: string }>(`/knowledge-rag/documents${s ? `?${s}` : ''}`);
  },
  getRagDocument: (id: number) =>
    request<RagDocumentDetail & { error?: string }>(`/knowledge-rag/documents/${id}`),
  deleteRagDocument: (id: number) =>
    request<{ ok: boolean; error?: string }>(`/knowledge-rag/documents/${id}`, { method: 'DELETE' }),
  uploadRagDocument: (data: { title: string; content: string; collection?: string; access_profile?: string; agent_name?: string | null; filename?: string | null }) =>
    request<{ ok: boolean; id?: number; chunks?: number; title?: string; error?: string }>('/knowledge-rag/documents', { method: 'POST', body: JSON.stringify(data) }),
  searchRag: (data: { query: string; top_k?: number; min_score?: number | null }) =>
    request<RagSearchResult & { error?: string }>('/knowledge-rag/search', { method: 'POST', body: JSON.stringify(data) }),
  reingestRag: (data: { force?: boolean; full_rebuild?: boolean }) =>
    request<RagReingestResult & { error?: string }>('/knowledge-rag/reingest', { method: 'POST', body: JSON.stringify(data) }),
  deleteRagCollection: (name: string) =>
    request<{ ok: boolean; removed?: number; error?: string }>(`/knowledge-rag/collections/${encodeURIComponent(name)}`, { method: 'DELETE' }),

  getAgentChanges: (params: Record<string, string>) => {
    const qs = Object.entries(params).filter(([, v]) => v).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
    return request<AgentChangesPage>(`/agent-changes${qs ? `?${qs}` : ''}`);
  },
  getAgentChangesDistinct: () =>
    request<{ users: string[]; entities: { entity_type: string; entity_name: string }[] }>('/agent-changes/distinct'),
  getAgentChangeDiff: (id: number) =>
    request<{ commit: string; diff: string }>(`/agent-changes/${id}/diff`),
  revertAgentChange: (id: number) =>
    request<{ ok: boolean; commit: string }>(`/agent-changes/${id}/revert`, { method: 'POST' }),

  login: (username: string, password: string, remember?: boolean) =>
    request<{ token: string; username: string; role: string; sections: string[] }>(
      '/auth/login', { method: 'POST', body: JSON.stringify({ username, password, remember: !!remember }) }),
  getMe: () => request<Me>('/auth/me'),
  changePassword: (old_password: string, new_password: string) =>
    request<{ ok: boolean }>('/auth/password', { method: 'POST', body: JSON.stringify({ old_password, new_password }) }),
  getUsers: () => request<UserDto[]>('/users'),
  createUser: (data: { username: string; password: string; role: string }) =>
    request<UserDto>('/users', { method: 'POST', body: JSON.stringify(data) }),
  updateUser: (id: string, data: { role?: string; enabled?: boolean; sections?: Record<string, boolean> | null }) =>
    request<{ ok: boolean }>(`/users/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  resetUserPassword: (id: string) =>
    request<{ username: string; password: string }>(`/users/${id}/reset-password`, { method: 'POST' }),
  setUserPassword: (id: string, password: string) =>
    request<{ ok: boolean; username: string }>(`/users/${id}/password`, { method: 'POST', body: JSON.stringify({ password }) }),
  deleteUser: (id: string) => request<void>(`/users/${id}`, { method: 'DELETE' }),
  getRoles: () => request<{ roles: Record<string, string[]> }>('/users/roles'),
  updateRoles: (roles: Record<string, string[]>) =>
    request<{ ok: boolean }>('/users/roles', { method: 'PUT', body: JSON.stringify({ roles }) }),

  // ─── OpenCode gateway ──────────────────────────────────────────────
  getOpencodeStatus: () =>
    request<{ project_root?: string; gateway_url?: string; port?: number; env?: string; alive?: boolean; password_set?: boolean; session_count?: number; maintenance_mode?: boolean; maintenance_message?: string; servers: Array<Record<string, any>> }>('/opencode/status'),
  getOpencodeGatewayLogs: (limit = 300) =>
    request<{ ts: string; level: string; target: string; msg: string }[]>(`/opencode/logs?limit=${limit}`),
  getOpencodeServers: () => request<import('../types').OpencodeServer[]>('/opencode/servers'),
  createOpencodeServer: (data: Partial<import('../types').OpencodeServer>) =>
    request<{ server: import('../types').OpencodeServer; port: number; compose_service: string; warnings: string[] }>('/opencode/servers', { method: 'POST', body: JSON.stringify(data) }),
  getOpencodeNextPort: () =>
    request<{ base_port: number; used_ports: number[]; next_port: number }>('/opencode/servers/next-port'),
  updateOpencodeServer: (id: string, data: Partial<import('../types').OpencodeServer>) =>
    request<import('../types').OpencodeServer>(`/opencode/servers/${id}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteOpencodeServer: (id: string) => request<void>(`/opencode/servers/${id}`, { method: 'DELETE' }),
  opencodeLifecycle: (id: string, action: 'up' | 'stop' | 'restart') =>
    request<{ ok: boolean; output?: string }>(`/opencode/servers/${id}/${action}`, {
      method: 'POST', body: JSON.stringify({ server: id }),
    }),
  getOpencodeLogs: (id: string, tail = 200) =>
    request<{ server: string; logs: string }>(`/opencode/servers/${id}/logs?tail=${tail}`),
  getOpencodeConfig: (id: string) =>
    request<{ exists: boolean; content: string | null; error?: string | null }>(`/opencode/servers/${id}/config`),
  putOpencodeConfig: (id: string, content: string) =>
    request<{ ok: boolean; path: string }>(`/opencode/servers/${id}/config`, { method: 'PUT', body: JSON.stringify({ content }) }),
  // Проектные конфиги OpenCode (projects/<server>/<project>/.opencode/opencode.jsonc)
  getOpencodeProjects: (id: string) =>
    request<{
      server: string; dir: string; plugin_files: boolean;
      projects: {
        name: string; has_config: boolean; has_env: boolean;
        config_error?: string | null; env_auth: boolean; mcp_servers: string[];
      }[];
    }>(`/opencode/servers/${id}/projects`),
  getOpencodeProjectConfig: (id: string, project: string) =>
    request<{
      exists: boolean; content: string | null; error?: string | null;
      has_env: boolean; env_auth: boolean; mcp_servers: string[];
    }>(`/opencode/servers/${id}/projects/${encodeURIComponent(project)}/config`),
  putOpencodeProjectConfig: (id: string, project: string, content: string) =>
    request<{ ok: boolean; path: string }>(
      `/opencode/servers/${id}/projects/${encodeURIComponent(project)}/config`,
      { method: 'PUT', body: JSON.stringify({ content }) }
    ),
  opencodeProjectEnvAuthInstall: (id: string, project: string, data: { mcp_name?: string; mcp_url?: string }) =>
    request<{
      ok: boolean; path: string; created: boolean;
      has_env: boolean; env_auth: boolean; mcp_servers: string[];
    }>(
      `/opencode/servers/${id}/projects/${encodeURIComponent(project)}/env-auth/install`,
      { method: 'POST', body: JSON.stringify(data) }
    ),
  opencodeProjectEnvAuthUninstall: (id: string, project: string) =>
    request<{ ok: boolean; removed: boolean }>(
      `/opencode/servers/${id}/projects/${encodeURIComponent(project)}/env-auth/uninstall`,
      { method: 'POST', body: JSON.stringify({}) }
    ),
  getOpencodeConfigModels: (id: string) =>
    request<{ models: string[]; model?: string | null; providers_status?: Record<string, { available: boolean; context?: number; error?: string }> }>(`/opencode/servers/${id}/config/models`),
  getOpencodeMcpOptions: (id: string) =>
    request<{ servers: { name: string; transport: string; running: boolean }[] }>(`/opencode/servers/${id}/mcp-options`),
  getOpencodeAgents: (id: string) =>
    request<{ server: string; dir: string; agents: { name: string; title?: string; description?: string; mode?: string; model?: string; frontmatter: string; body: string }[] }>(`/opencode/servers/${id}/agents`),
  putOpencodeAgent: (id: string, data: { name?: string; frontmatter?: string; body: string }) =>
    request<{ ok: boolean; name: string }>(`/opencode/servers/${id}/agents/${encodeURIComponent(data.name || '')}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteOpencodeAgent: (id: string, name: string) =>
    request<{ ok: boolean }>(`/opencode/servers/${id}/agents/${encodeURIComponent(name)}`, { method: 'DELETE' }),
  getOpencodeSkills: (id: string) =>
    request<{ server: string; dir: string; skills: { name: string; description?: string; body: string }[] }>(`/opencode/servers/${id}/skills`),
  putOpencodeSkill: (id: string, data: { name?: string; description?: string; body: string }) =>
    request<{ ok: boolean; name: string }>(`/opencode/servers/${id}/skills/${encodeURIComponent(data.name || '')}`, { method: 'PUT', body: JSON.stringify(data) }),
  deleteOpencodeSkill: (id: string, name: string) =>
    request<{ ok: boolean }>(`/opencode/servers/${id}/skills/${encodeURIComponent(name)}`, { method: 'DELETE' }),
  opencodeToolsSync: (id: string) =>
    request<{ ok: boolean; count: number; path?: string; token?: string }>(`/opencode/servers/${id}/tools/sync`, { method: 'POST' }),
  opencodeToolsCatalog: (id: string) =>
    request<{ tools: { name: string; description?: string }[] }>(`/opencode/servers/${id}/tools/catalog`),
  opencodeToolsTest: (id: string, tool: string, arguments_?: Record<string, unknown>) =>
    request<{ ok: boolean; status: number; elapsed_ms: number; result: unknown }>(`/opencode/servers/${id}/tools/test`, { method: 'POST', body: JSON.stringify({ tool, arguments: arguments_ }) }),
  opencodeToolsGenerate: (id: string) =>
    request<{ ok: boolean; count: number; dir?: string }>(`/opencode/servers/${id}/tools/generate`, { method: 'POST' }),
  opencodeToolsApply: (id: string) =>
    request<{ ok: boolean; synced: number; generated: number; changed: boolean; restarted: boolean; dir?: string }>(`/opencode/servers/${id}/tools/apply`, { method: 'POST' }),
  opencodeToolsInstallDeps: (id: string) =>
    request<{ ok: boolean; dir?: string }>(`/opencode/servers/${id}/tools/install-deps`, { method: 'POST' }),
  getOpencodePluginToken: (id: string) => request<{ token: string }>(`/opencode/servers/${id}/plugin/token`),
  getOpencodeSessions: () =>
    request<{ count: number; sessions: { session_id: string; server: string; user?: string | null; base?: string | null; has_jwt: boolean; expires_at: number }[] }>('/opencode/sessions'),
  getOpencodeServerSessions: (id: string) =>
    request<{
      count: number;
      sessions: {
        id: string; title?: string | null; agent?: string | null; model?: string | null; provider?: string | null;
        created?: number | null; updated?: number | null; idle?: number | null; viewed?: number | null;
        outcome?: string | null; active: boolean;
        tokens_in?: number | null; tokens_out?: number | null; cost?: number | null;
        user?: string | null; base?: string | null;
      }[];
    }>(`/opencode/servers/${id}/sessions?limit=200`),
  getOpencodeServerSessionMessages: (id: string, sid: string) =>
    request<{ count: number; messages: { role: 'user' | 'assistant'; text: string; time?: number | null; agent?: string | null; model?: string | null }[] }>(`/opencode/servers/${id}/sessions/${sid}/messages`),
  dropOpencodeSession: (session_id: string) =>
    request<{ ok: boolean }>('/opencode/sessions/drop', { method: 'POST', body: JSON.stringify({ session_id }) }),
  getAi1cToken: () => request<{ token_set: boolean }>('/opencode/ai1c/token'),
  putAi1cToken: (token: string) =>
    request<{ token_set: boolean }>('/opencode/ai1c/token', { method: 'PUT', body: JSON.stringify({ token }) }),

  // ─── Gateway Agents (агрегация со всех серверов OpenCode) ──────────
  getGatewayAgents: async (): Promise<{ data: GatewayAgent[] }> => {
    const status = await api.getOpencodeStatus();
    const gwUrl = status.gateway_url || 'http://localhost:9020';
    const token = getToken();
    const headers: Record<string, string> = {};
    if (token) headers['Authorization'] = `Bearer ${token}`;
    const res = await fetch(`${gwUrl}/api/agent`, { headers });
    if (!res.ok) throw new Error(`Gateway /api/agent: ${res.status}`);
    return res.json();
  },

  // ─── Agent Access Control ──────────────────────────────────────────
  getAgentAccess: () =>
    request<{ records: AgentAccessRecord[] }>('/opencode/agent-access'),
  getAgentAccessForUser: (userLogin: string) =>
    request<AgentAccessRecord>(`/opencode/agent-access/${encodeURIComponent(userLogin)}`),
  putAgentAccess: (userLogin: string, agents: Array<{ server_id: string; agent: string }>) =>
    request<{ ok: boolean; user_login: string; agents: Array<{ server_id: string; agent: string }> }>(
      `/opencode/agent-access/${encodeURIComponent(userLogin)}`,
      { method: 'PUT', body: JSON.stringify({ agents }) }
    ),
  deleteAgentAccess: (userLogin: string) =>
    request<{ ok: boolean; user_login: string }>(
      `/opencode/agent-access/${encodeURIComponent(userLogin)}`,
      { method: 'DELETE' }
    ),

  // ─── 1C Users Sync (через OpenCode gateway) ────────────────────────
  syncOnecUsersViaGateway: () =>
    request<{ ok: boolean; bases_processed: number; new_users_added: number; errors: string[] }>(
      '/opencode/onec-users/sync',
      { method: 'POST' }
    ),
};

// ─── Типы для страницы «Агенты» ────────────────────────────────────────

export interface GatewayAgent {
  name: string;
  title?: string;
  description?: string;
  mode?: string;
  model?: string;
  server: string;
  server_title: string;
  server_id: string;
}

export interface AgentAccessRecord {
  user_login: string;
  agents: Array<{ server_id: string; agent: string }> | null;
  updated_at: string | null;
}

export interface OnecUser {
  id: string;
  username: string;
  source_base: string;
}
