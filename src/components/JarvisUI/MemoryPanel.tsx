import { useEffect, useState } from 'react';
import { memory, MemoryAccess, MemoryCategory, MemoryRecord } from '../../lib/jarvis/long-term-memory';
import { parseMemoryMarkdown } from '../../lib/jarvis/memory-markdown';

const categories: MemoryCategory[] = [
  'user_preferences',
  'user_facts',
  'projects',
  'technical_knowledge',
  'workflows',
  'conversation_summaries',
];

export function MemoryPanel() {
  const [records, setRecords] = useState<MemoryRecord[]>([]);
  const [content, setContent] = useState('');
  const [category, setCategory] = useState<MemoryCategory>('user_preferences');
  const [access, setAccess] = useState<MemoryAccess>('local_only');
  const [tags, setTags] = useState('');
  const [profileId, setProfileId] = useState('default');
  const [editing, setEditing] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [status, setStatus] = useState('');
  const [archive, setArchive] = useState('');

  const refresh = async (q: string, p = profileId) => {
    try {
      const next = q.trim()
        ? await memory.search(q, 100, { profileId: p })
        : await memory.list({ limit: 100, profileId: p });
      setRecords(next);
    } catch (error) {
      setStatus(String(error));
    }
  };

  useEffect(() => {
    void refresh(query, profileId);
  }, [profileId]);

  const run = async (action: () => Promise<void>) => {
    try {
      await action();
      setStatus('Готово');
      await refresh(query, profileId);
    } catch (error) {
      setStatus(String(error));
    }
  };

  const save = () =>
    run(async () => {
      const input = {
        category,
        content,
        tags: tags.split(',').map((t) => t.trim()).filter(Boolean),
        access,
      };
      if (editing) await memory.update(editing, input, profileId);
      else await memory.remember(input, profileId);
      setContent('');
      setTags('');
      setEditing(null);
      setAccess('local_only');
    });

  return (
    <div style={{ display: 'grid', gap: 10, fontSize: 12 }}>
      <p>
        Явные заметки изолированы по профилю. Заметки <code>local_only</code> не отправляются в облачные модели.
        Секреты (ключи/пароли/токены) блокируются при сохранении.
      </p>
      <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
        <label>Профиль:</label>
        <input
          value={profileId}
          onChange={(e) => setProfileId(e.target.value.replace(/[^a-zA-Z0-9_-]/g, '') || 'default')}
          placeholder="default"
          style={{ width: 120 }}
        />
        <select value={category} onChange={(e) => setCategory(e.target.value as MemoryCategory)}>
          {categories.map((c) => (
            <option key={c}>{c}</option>
          ))}
        </select>
        <select value={access} onChange={(e) => setAccess(e.target.value as MemoryAccess)}>
          <option value="local_only">local_only</option>
          <option value="cloud_allowed">cloud_allowed</option>
        </select>
      </div>
      <textarea
        value={content}
        maxLength={4000}
        onChange={(e) => setContent(e.target.value)}
        placeholder="Текст заметки"
      />
      <input
        value={tags}
        onChange={(e) => setTags(e.target.value)}
        placeholder="Теги через запятую"
      />
      <div style={{ display: 'flex', gap: 6 }}>
        <button disabled={!content.trim()} onClick={() => void save()}>
          {editing ? 'Обновить' : 'Запомнить'}
        </button>
        {editing && (
          <button
            onClick={() => {
              setEditing(null);
              setContent('');
              setTags('');
              setAccess('local_only');
            }}
          >
            Отмена
          </button>
        )}
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void refresh(query, profileId);
        }}
        style={{ display: 'flex', gap: 6 }}
      >
        <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Поиск" />
        <button>Найти</button>
      </form>
      {records.map((r) => (
        <div key={r.id} style={{ border: '1px solid var(--border-color)', padding: 8 }}>
          <small>
            {r.category} · {r.access} · {r.tags.join(', ')}
          </small>
          <div>{r.content}</div>
          <div style={{ display: 'flex', gap: 6, marginTop: 4 }}>
            <button
              onClick={() => {
                setEditing(r.id);
                setCategory(r.category);
                setContent(r.content);
                setTags(r.tags.join(', '));
                setAccess(r.access || 'local_only');
              }}
            >
              Изменить
            </button>
            <button
              onClick={() => {
                if (window.confirm('Удалить заметку?')) {
                  void run(() => memory.forget(r.id, profileId));
                }
              }}
            >
              Удалить
            </button>
          </div>
        </div>
      ))}
      <textarea
        value={archive}
        onChange={(e) => setArchive(e.target.value)}
        placeholder="Архив JSON или Markdown"
      />
      <div style={{ display: 'flex', gap: 6 }}>
        <button onClick={() => void run(async () => setArchive(await memory.export('json', profileId)))}>
          Экспорт JSON
        </button>
        <button onClick={() => void run(async () => setArchive(await memory.export('markdown', profileId)))}>
          Экспорт Markdown
        </button>
        <button
          disabled={!archive.trim()}
          onClick={() =>
            void run(async () => {
              await memory.import(archive, profileId);
            })
          }
        >
          Импорт JSON
        </button>
        <button
          disabled={!archive.trim()}
          onClick={() => void run(async () => {
            const inputs = parseMemoryMarkdown(archive);
            let processed = 0;
            try {
              for (const input of inputs) {
                await memory.remember(input, profileId);
                processed++;
              }
            } catch (error) {
              throw new Error(`Обработано ${processed}/${inputs.length}. ${String(error)}`);
            }
          })}
        >
          Импорт Markdown
        </button>
      </div>
      <div role="status">{status}</div>
    </div>
  );
}
