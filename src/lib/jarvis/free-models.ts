// Preferred chat models on free tiers. Availability is checked against the account's model list.
const candidates: Record<string, string[]> = {
  gemini: ['gemini-3.5-flash-lite', 'gemini-3.1-flash-lite', 'gemini-2.5-flash-lite'],
  groq: ['llama-3.1-8b-instant', 'llama-3.3-70b-versatile', 'openai/gpt-oss-20b'],
  mistral: ['ministral-3b-latest', 'ministral-8b-latest', 'mistral-small-latest'],
  openrouter: ['openrouter/free'],
};

export function freeCandidates(id: string): string[] {
  return candidates[id] || [];
}

export function selectListedModel(id: string, listed: string[]): string | undefined {
  return freeCandidates(id).find((model) => listed.includes(model));
}

const cache = new Map<string, { key: string; model: string; expires: number }>();

export async function resolveFreeModel(
  id: string, apiKey: string, baseUrl: string,
  request: (url: string, headers: Record<string, string>) => Promise<any>,
  excluded: string[] = [],
): Promise<string> {
  if (id === 'openrouter') return 'openrouter/free';
  if (id === 'mistral') {
    throw new Error('Mistral не сообщает бесплатность модели в списке API. Автовыбор отключён для защиты от списаний.');
  }
  const cached = cache.get(id);
  if (cached && cached.key === apiKey && cached.expires > Date.now() && !excluded.includes(cached.model)) return cached.model;
  const root = baseUrl.replace(/\/+$/, '');
  const url = id === 'gemini'
    ? 'https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000'
    : `${root}/models`;
  const headers: Record<string, string> = id === 'gemini'
    ? { 'x-goog-api-key': apiKey }
    : { Authorization: `Bearer ${apiKey}` };
  let data = await request(url, headers);
  const geminiModels = [...(data.models || [])];
  const seenTokens = new Set<string>();
  while (id === 'gemini' && data.nextPageToken && seenTokens.size < 20 && !seenTokens.has(data.nextPageToken)) {
    seenTokens.add(data.nextPageToken);
    data = await request(`${url}&pageToken=${encodeURIComponent(data.nextPageToken)}`, headers);
    geminiModels.push(...(data.models || []));
  }
  const listed: string[] = id === 'gemini'
    ? geminiModels.filter((m: any) => m.supportedGenerationMethods?.includes('generateContent'))
        .map((m: any) => String(m.name).replace(/^models\//, ''))
    : (data.data || []).map((m: any) => m.id);
  const model = selectListedModel(id, listed.filter((m) => !excluded.includes(m)));
  if (!model) throw new Error('Нет доступной модели из списка для бесплатного режима');
  cache.set(id, { key: apiKey, model, expires: Date.now() + 300_000 });
  return model;
}

export function invalidateFreeModel(id: string): void {
  cache.delete(id);
}
