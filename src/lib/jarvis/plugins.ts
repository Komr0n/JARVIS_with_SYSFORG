export type PluginState = 'disabled' | 'enabled' | 'incompatible' | 'failed';
export type PluginExecutionType = 'declarative_tool' | 'external_process';

export interface PluginDependency {
  plugin_id: string;
  version_prefix?: string | null;
}

export interface PluginToolManifest {
  tool_id: string;
  description: string;
  input_schema: Record<string, unknown>;
  required_scopes: string[];
  risk_level: 'R0' | 'R1' | 'R2' | 'R3' | 'R4';
  timeout_ms?: number;
  side_effects?: boolean;
}

export interface PluginManifest {
  id: string;
  name: string;
  version: string;
  author: string;
  description: string;
  api_version: string;
  tools: PluginToolManifest[];
  required_scopes: string[];
  dependencies: PluginDependency[];
  execution_type: PluginExecutionType;
  integrity_hash?: string | null;
}

export interface InstalledPlugin {
  manifest: PluginManifest;
  state: PluginState;
  granted_scopes: string[];
  installed_at: number;
  updated_at: number;
  sandbox_note: string;
  last_error?: string | null;
}

export interface PluginInstallPreview {
  plugin_id: string;
  name: string;
  version: string;
  api_compatible: boolean;
  tools: string[];
  requested_scopes: string[];
  missing_dependencies: string[];
  sandbox_note: string;
  error?: string | null;
}

const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const plugins = {
  list: async (): Promise<InstalledPlugin[]> => {
    if (!isTauri) return [];
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<InstalledPlugin[]>('plugins_list');
  },
  previewInstall: async (manifest: PluginManifest): Promise<PluginInstallPreview> => {
    if (!isTauri) throw new Error('Plugin Manager доступен в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<PluginInstallPreview>('plugins_preview_install', { manifest });
  },
  install: async (manifest: PluginManifest, approvedScopes: string[]): Promise<InstalledPlugin> => {
    if (!isTauri) throw new Error('Plugin Manager доступен в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<InstalledPlugin>('plugins_install', { manifest, approvedScopes });
  },
  setEnabled: async (pluginId: string, enabled: boolean): Promise<InstalledPlugin> => {
    if (!isTauri) throw new Error('Plugin Manager доступен в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<InstalledPlugin>('plugins_set_enabled', { pluginId, enabled });
  },
  update: async (manifest: PluginManifest, newlyApprovedScopes: string[]): Promise<InstalledPlugin> => {
    if (!isTauri) throw new Error('Plugin Manager доступен в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    return invoke<InstalledPlugin>('plugins_update', { manifest, newlyApprovedScopes });
  },
  uninstall: async (pluginId: string): Promise<void> => {
    if (!isTauri) throw new Error('Plugin Manager доступен в настольном приложении');
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('plugins_uninstall', { pluginId });
  },
};
