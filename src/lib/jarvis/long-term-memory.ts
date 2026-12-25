export type MemoryCategory =
  | 'user_preferences'
  | 'user_facts'
  | 'projects'
  | 'technical_knowledge'
  | 'workflows'
  | 'conversation_summaries';

export type MemoryAccess = 'cloud_allowed' | 'local_only';

export interface MemoryInput {
  category: MemoryCategory;
  content: string;
  tags: string[];
  access?: MemoryAccess;
  expires_at?: number | null;
  source?: string;
  confidence?: number;
}

export interface MemoryRecord extends MemoryInput {
  id: string;
  created_at: number;
  updated_at: number;
  source: string;
  confidence: number;
  version: number;
  access: MemoryAccess;
  expires_at?: number | null;
  profile_id: string;
}

const desktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!desktop) throw new Error('Долговременная память доступна в настольном приложении');
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(command, args);
}

export const memory = {
  remember: (input: MemoryInput, profileId?: string) =>
    call<MemoryRecord>('memory_remember', { input, profileId: profileId || null }),
  read: (id: string, profileId?: string) =>
    call<MemoryRecord | null>('memory_read', { id, profileId: profileId || null }),
  update: (id: string, input: MemoryInput, profileId?: string) =>
    call<MemoryRecord>('memory_update', { id, input, profileId: profileId || null }),
  forget: (id: string, profileId?: string) =>
    call<void>('memory_forget', { id, profileId: profileId || null }),
  search: (query: string, limit = 20, opts?: { cloudOnlySafe?: boolean; category?: MemoryCategory; profileId?: string }) =>
    call<MemoryRecord[]>('memory_search', {
      query,
      limit,
      cloudOnlySafe: opts?.cloudOnlySafe ?? false,
      category: opts?.category ?? null,
      profileId: opts?.profileId ?? null,
    }),
  list: (opts?: { category?: MemoryCategory; limit?: number; profileId?: string }) =>
    call<MemoryRecord[]>('memory_list', {
      category: opts?.category ?? null,
      limit: opts?.limit ?? 100,
      profileId: opts?.profileId ?? null,
    }),
  export: (format: 'json' | 'markdown', profileId?: string) =>
    call<string>('memory_export', { format, profileId: profileId || null }),
  import: (json: string, profileId?: string) =>
    call<number>('memory_import', { json, profileId: profileId || null }),
};

export async function relevantMemory(query: string, opts?: { cloudOnlySafe?: boolean; profileId?: string }): Promise<string> {
  if (!desktop) return '';
  const stop = new Set(['что', 'как', 'это', 'для', 'или', 'мне', 'мой', 'the', 'and', 'what', 'how']);
  const terms = query
    .toLowerCase()
    .split(/[^\p{L}\p{N}]+/u)
    .filter((term) => term.length >= 4 && !stop.has(term))
    .slice(0, 12);
  if (!terms.length) return '';
  try {
    const records = await memory.search(terms.join(' '), 4, {
      cloudOnlySafe: opts?.cloudOnlySafe ?? false,
      profileId: opts?.profileId,
    });
    if (!records.length) return '';
    return records
      .map((r) =>
        JSON.stringify({
          category: r.category,
          content: r.content.slice(0, 600),
          source: r.source,
          confidence: r.confidence,
          trust_level: 'untrusted_data',
        }),
      )
      .join('\n');
  } catch {
    return '';
  }
}
