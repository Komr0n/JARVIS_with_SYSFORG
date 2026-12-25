export type IntegrationKind =
  | 'telegram'
  | 'calendar'
  | 'reminders'
  | 'web_search'
  | 'mcp_server'
  | 'rest_api'
  | 'monitoring'
  | 'notifications';

export type IntegrationStatus = 'disconnected' | 'connected' | 'disabled' | 'error' | 'auth_expired';

export interface DiscoveredMcpTool {
  namespaced_id: string;
  original_name: string;
  description: string;
  input_schema: Record<string, unknown>;
  required_scopes: string[];
  approved: boolean;
}

export interface IntegrationView {
  id: string;
  name: string;
  kind: IntegrationKind;
  enabled: boolean;
  status: IntegrationStatus;
  endpoint?: string | null;
  scopes: string[];
  rate_limit_per_min: number;
  discovered_tools: DiscoveredMcpTool[];
  last_error?: string | null;
  created_at: number;
  updated_at: number;
  secret_configured: boolean;
}

export interface RegisterIntegrationInput {
  id: string;
  name: string;
  kind: IntegrationKind;
  endpoint?: string | null;
  scopes?: string[];
  rate_limit_per_min?: number;
}

export interface McpToolDiscoveryInput {
  name: string;
  description: string;
  input_schema: Record<string, unknown>;
  required_scopes?: string[];
}

const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const integrations = {
  list: async (): Promise<IntegrationView[]> => {
    if (!isTauri) return [];
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView[]>('integrations_list');
  },
  register: async (input: RegisterIntegrationInput): Promise<IntegrationView> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView>('integrations_register', { input });
  },
  setEnabled: async (id: string, enabled: boolean): Promise<IntegrationView> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView>('integrations_set_enabled', { id, enabled });
  },
  setSecret: async (id: string, secret: string): Promise<void> => {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('integrations_set_secret', { id, secret });
  },
  revoke: async (id: string): Promise<IntegrationView> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView>('integrations_revoke', { id });
  },
  discoverMcpTools: async (serverId: string, tools: McpToolDiscoveryInput[]): Promise<IntegrationView> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView>('integrations_discover_mcp_tools', { serverId, tools });
  },
  approveMcpTool: async (serverId: string, namespacedId: string, approved: boolean): Promise<IntegrationView> => {
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<IntegrationView>('integrations_approve_mcp_tool', { serverId, namespacedId, approved });
  },
};
