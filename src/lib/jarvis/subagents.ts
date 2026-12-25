export type SubagentRoleId =
  | 'researcher'
  | 'developer'
  | 'system_administrator'
  | 'network_engineer'
  | 'security_analyst';

export interface RoleProfile {
  role_id: SubagentRoleId;
  display_name: string;
  description: string;
  allowed_tools: string[];
  allowed_scopes: string[];
  max_tool_calls: number;
  max_delegation_depth: number;
  timeout_ms: number;
  can_self_approve: boolean;
}

export interface SubagentToolSpec {
  tool_id: string;
  arguments: Record<string, unknown>;
}

export interface SubagentTaskRequest {
  parent_task_id: string;
  session_id: string;
  role_id: SubagentRoleId;
  goal: string;
  context_summary?: string;
  requested_tools?: SubagentToolSpec[];
  parent_scopes?: string[] | null;
  max_tool_calls?: number | null;
  timeout_ms?: number | null;
  delegation_depth?: number;
}

export interface SubagentReport {
  task_id: string;
  parent_task_id: string;
  role_id: SubagentRoleId;
  goal: string;
  status: 'completed' | 'partial' | 'needs_approval' | 'denied' | 'cancelled' | 'timed_out' | 'failed';
  used_tools: string[];
  tool_results: unknown[];
  summary: string;
  facts: string[];
  uncertainties: string[];
  errors: string[];
  artifacts: string[];
  trust_level: 'untrusted_data' | 'trusted_internal';
  sanitized_context_len: number;
  duration_ms: number;
}

const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const subagents = {
  listRoles: async (): Promise<RoleProfile[]> => {
    if (!isTauri) return [];
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<RoleProfile[]>('agents_list_roles');
  },
  delegate: async (request: SubagentTaskRequest): Promise<SubagentReport> => {
    if (!isTauri) throw new Error('Делегирование субагентам доступно в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<SubagentReport>('agents_delegate_task', { request });
  },
  cancel: async (taskId: string): Promise<boolean> => {
    if (!isTauri) return false;
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<boolean>('agents_cancel_task', { taskId });
  },
  checkConflicts: async (reports: SubagentReport[]): Promise<string[]> => {
    if (!isTauri) return [];
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<string[]>('agents_check_conflicts', { reports });
  },
};
