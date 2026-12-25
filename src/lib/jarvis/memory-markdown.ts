import type { MemoryCategory, MemoryInput } from './long-term-memory';

const categories: Record<string, MemoryCategory> = {
  UserPreferences: 'user_preferences', UserFacts: 'user_facts', Projects: 'projects',
  TechnicalKnowledge: 'technical_knowledge', Workflows: 'workflows',
  ConversationSummaries: 'conversation_summaries',
};

/** Read the Markdown format produced by memory_export. */
export function parseMemoryMarkdown(markdown: string): MemoryInput[] {
  const blocks = markdown.replace(/\r\n/g, '\n').trim().split(/\n(?=## )/);
  if (!markdown.trim() || blocks.length > 1000) throw new Error('Пустой или слишком большой архив');
  return blocks.map((block) => {
    const match = /^## ([^\n]+)\n\n([\s\S]*?)\n\nТеги: ([^\n]*)\nДоступ: (LocalOnly|CloudAllowed)$/.exec(block.trim());
    const category = match && categories[match[1].trim()];
    if (!match || !category || !match[2].trim()) throw new Error('Некорректный формат Markdown');
    return {
      category, content: match[2].trim(),
      tags: match[3].split(',').map((tag) => tag.trim()).filter(Boolean),
      access: match[4] === 'CloudAllowed' ? 'cloud_allowed' : 'local_only',
    };
  });
}
