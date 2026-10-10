// src/components/JarvisUI/Teacher/EnglishCoachView.tsx
// Голосовая практика английского языка с раздельным выводом карточек исправлений (Feedback Cards)
// Режимы: Free Talk, Roleplay, Interview, Read Aloud. Уровни CEFR A1-C2.

import React, { useState, useRef, useEffect } from 'react';
import { useTeacherStore } from '../../../store/teacherStore';
import {
  MessageSquare,
  Sparkles,
  Send,
  Trash2,
  BookOpen,
  Briefcase,
  Users,
  Mic,
  PlusCircle,
  CheckCircle,
} from 'lucide-react';

const CEFR_LEVELS = ['A1', 'A2', 'B1', 'B2', 'C1', 'C2'] as const;

export const EnglishCoachView: React.FC = () => {
  const {
    cefrLevel,
    coachMode,
    scenarioContext,
    messages,
    isCoachThinking,
    setCefrLevel,
    setCoachMode,
    setScenarioContext,
    sendUserMessage,
    clearCoachChat,
    addCard,
    setActiveView,
  } = useTeacherStore();

  const [inputText, setInputText] = useState('');
  const [addedWords, setAddedWords] = useState<Record<string, boolean>>({});
  const chatEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    chatEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages, isCoachThinking]);

  const handleSend = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!inputText.trim()) return;
    const txt = inputText;
    setInputText('');
    await sendUserMessage(txt);
  };

  const handleAddVocabularyToFSRS = async (word: string, translation: string, def: string, ex: string) => {
    await addCard(word, translation, def, ex);
    setAddedWords((prev) => ({ ...prev, [word]: true }));
  };

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        background: '#0a0d14',
        color: '#e2e8f0',
        fontFamily: 'var(--font-mono, monospace)',
      }}
    >
      {/* Top Header & Settings */}
      <div
        style={{
          padding: '12px 18px',
          borderBottom: '1px solid rgba(124, 106, 255, 0.2)',
          background: 'linear-gradient(90deg, rgba(124,106,255,0.08) 0%, rgba(0,212,255,0.05) 100%)',
          display: 'flex',
          flexWrap: 'wrap',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 12,
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <span style={{ fontSize: 20 }}>🇬🇧</span>
          <div>
            <div style={{ fontSize: 13, fontWeight: 700, color: '#a78bfa', letterSpacing: 1 }}>
              JARVIS ENGLISH COACH
            </div>
            <div style={{ fontSize: 10, color: '#94a3b8' }}>
              Разговорная практика • Отдельные карточки ошибок • FSRS интеграция
            </div>
          </div>
        </div>

        {/* Controls: Mode & CEFR Level */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          {/* Mode Selector */}
          <div style={{ display: 'flex', background: '#131826', borderRadius: 6, padding: 2, border: '1px solid #2d3748' }}>
            <button
              onClick={() => setCoachMode('free_talk')}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 8px',
                fontSize: 11,
                border: 'none',
                borderRadius: 4,
                cursor: 'pointer',
                background: coachMode === 'free_talk' ? '#7c6aff' : 'transparent',
                color: coachMode === 'free_talk' ? '#fff' : '#94a3b8',
              }}
            >
              <MessageSquare size={12} /> Разговор
            </button>
            <button
              onClick={() => setCoachMode('roleplay')}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 8px',
                fontSize: 11,
                border: 'none',
                borderRadius: 4,
                cursor: 'pointer',
                background: coachMode === 'roleplay' ? '#7c6aff' : 'transparent',
                color: coachMode === 'roleplay' ? '#fff' : '#94a3b8',
              }}
            >
              <Users size={12} /> Ролевая игра
            </button>
            <button
              onClick={() => setCoachMode('interview')}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 8px',
                fontSize: 11,
                border: 'none',
                borderRadius: 4,
                cursor: 'pointer',
                background: coachMode === 'interview' ? '#7c6aff' : 'transparent',
                color: coachMode === 'interview' ? '#fff' : '#94a3b8',
              }}
            >
              <Briefcase size={12} /> Собеседование
            </button>
            <button
              onClick={() => setCoachMode('read_aloud')}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 8px',
                fontSize: 11,
                border: 'none',
                borderRadius: 4,
                cursor: 'pointer',
                background: coachMode === 'read_aloud' ? '#7c6aff' : 'transparent',
                color: coachMode === 'read_aloud' ? '#fff' : '#94a3b8',
              }}
            >
              <BookOpen size={12} /> Чтение
            </button>
          </div>

          {/* CEFR Level buttons */}
          <div style={{ display: 'flex', gap: 3 }}>
            {CEFR_LEVELS.map((lvl) => (
              <button
                key={lvl}
                onClick={() => setCefrLevel(lvl)}
                style={{
                  padding: '3px 7px',
                  fontSize: 10,
                  fontWeight: 700,
                  borderRadius: 4,
                  border: cefrLevel === lvl ? '1px solid #a78bfa' : '1px solid rgba(255,255,255,0.08)',
                  background: cefrLevel === lvl ? 'rgba(124, 106, 255, 0.3)' : '#131826',
                  color: cefrLevel === lvl ? '#c4b5fd' : '#64748b',
                  cursor: 'pointer',
                }}
              >
                {lvl}
              </button>
            ))}
          </div>

          <button
            onClick={() => setActiveView('fsrs')}
            style={{
              padding: '4px 10px',
              fontSize: 11,
              background: 'rgba(0, 212, 255, 0.12)',
              border: '1px solid rgba(0, 212, 255, 0.35)',
              color: '#38bdf8',
              borderRadius: 6,
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              gap: 4,
            }}
          >
            🗂️ FSRS Карточки
          </button>

          <button
            onClick={clearCoachChat}
            title="Очистить диалог"
            style={{
              padding: '4px 8px',
              background: 'transparent',
              border: '1px solid #334155',
              color: '#94a3b8',
              borderRadius: 6,
              cursor: 'pointer',
            }}
          >
            <Trash2 size={13} />
          </button>
        </div>
      </div>

      {/* Scenario Context Bar (if roleplay or interview) */}
      {(coachMode === 'roleplay' || coachMode === 'interview') && (
        <div
          style={{
            padding: '6px 18px',
            background: '#111827',
            borderBottom: '1px solid rgba(255,255,255,0.06)',
            display: 'flex',
            alignItems: 'center',
            gap: 10,
            fontSize: 11,
          }}
        >
          <span style={{ color: '#a78bfa' }}>Сценарий:</span>
          <input
            type="text"
            placeholder={
              coachMode === 'interview'
                ? 'Например: Senior Backend Engineer at Stripe (system design & concurrency)'
                : 'Например: Hotel reception in London, asking for room upgrade'
            }
            value={scenarioContext}
            onChange={(e) => setScenarioContext(e.target.value)}
            style={{
              flex: 1,
              background: '#0a0d14',
              border: '1px solid #374151',
              borderRadius: 4,
              padding: '3px 8px',
              color: '#f3f4f6',
              fontSize: 11,
            }}
          />
        </div>
      )}

      {/* Chat Messages Stream */}
      <div
        style={{
          flex: 1,
          overflowY: 'auto',
          padding: '16px 20px',
          display: 'flex',
          flexDirection: 'column',
          gap: 16,
        }}
      >
        {messages.map((msg) => {
          const isUser = msg.role === 'user';
          return (
            <div
              key={msg.id}
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: isUser ? 'flex-end' : 'flex-start',
                maxWidth: '85%',
                alignSelf: isUser ? 'flex-end' : 'flex-start',
              }}
            >
              {/* Message Bubble */}
              <div
                style={{
                  background: isUser
                    ? 'linear-gradient(135deg, #1d4ed8 0%, #2563eb 100%)'
                    : '#131826',
                  color: '#ffffff',
                  padding: '10px 14px',
                  borderRadius: isUser ? '12px 12px 2px 12px' : '12px 12px 12px 2px',
                  border: isUser ? '1px solid #3b82f6' : '1px solid rgba(124, 106, 255, 0.25)',
                  boxShadow: isUser
                    ? '0 2px 10px rgba(37,99,235,0.2)'
                    : '0 2px 10px rgba(0,0,0,0.3)',
                  fontSize: 13,
                  lineHeight: 1.5,
                  wordBreak: 'break-word',
                }}
              >
                {!isUser && (
                  <div
                    style={{
                      fontSize: 10,
                      fontWeight: 700,
                      color: '#a78bfa',
                      marginBottom: 4,
                      display: 'flex',
                      alignItems: 'center',
                      gap: 4,
                    }}
                  >
                    <Sparkles size={11} /> JARVIS TUTOR ({cefrLevel})
                  </div>
                )}
                {msg.text}
              </div>

              {/* Timestamp */}
              <div style={{ fontSize: 9, color: '#64748b', marginTop: 3, padding: '0 4px' }}>
                {msg.timestamp}
              </div>

              {/* Separate Feedback / Correction Cards */}
              {msg.corrections && msg.corrections.length > 0 && (
                <div
                  style={{
                    marginTop: 8,
                    width: '100%',
                    display: 'flex',
                    flexDirection: 'column',
                    gap: 8,
                  }}
                >
                  {msg.corrections.map((corr, idx) => (
                    <div
                      key={idx}
                      style={{
                        background: 'rgba(239, 68, 68, 0.06)',
                        border: '1px solid rgba(239, 68, 68, 0.3)',
                        borderRadius: 8,
                        padding: '10px 12px',
                        fontSize: 11,
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 4 }}>
                        <span style={{ fontWeight: 700, color: '#f87171', display: 'flex', alignItems: 'center', gap: 4 }}>
                          ⚠️ Заметка преподавателя
                        </span>
                        <span
                          style={{
                            fontSize: 9,
                            background: '#7f1d1d',
                            color: '#fecaca',
                            padding: '1px 6px',
                            borderRadius: 4,
                            textTransform: 'uppercase',
                          }}
                        >
                          {corr.error_type} • {corr.cefr_level}
                        </span>
                      </div>

                      <div style={{ display: 'flex', flexDirection: 'column', gap: 4, marginTop: 4 }}>
                        <div style={{ color: '#fca5a5' }}>
                          <span style={{ color: '#94a3b8' }}>Вы сказали:</span> «{corr.original}»
                        </div>
                        <div style={{ color: '#86efac', fontWeight: 600 }}>
                          <span style={{ color: '#94a3b8' }}>Правильнее:</span> «{corr.corrected}»
                        </div>
                        <div style={{ color: '#cbd5e1', fontSize: 10, marginTop: 2, background: 'rgba(0,0,0,0.25)', padding: 6, borderRadius: 4 }}>
                          💡 {corr.explanation}
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}

              {/* Suggested Vocabulary Cards with 1-click FSRS add */}
              {msg.suggestedVocabulary && msg.suggestedVocabulary.length > 0 && (
                <div style={{ marginTop: 8, width: '100%', display: 'flex', flexDirection: 'column', gap: 6 }}>
                  {msg.suggestedVocabulary.map((v, idx) => (
                    <div
                      key={idx}
                      style={{
                        background: 'rgba(56, 189, 248, 0.06)',
                        border: '1px solid rgba(56, 189, 248, 0.25)',
                        borderRadius: 8,
                        padding: '8px 12px',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        gap: 10,
                      }}
                    >
                      <div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                          <span style={{ fontWeight: 700, color: '#38bdf8', fontSize: 12 }}>{v.word}</span>
                          <span style={{ color: '#94a3b8', fontSize: 11 }}>— {v.translation}</span>
                        </div>
                        <div style={{ fontSize: 10, color: '#64748b', marginTop: 2 }}>{v.example}</div>
                      </div>

                      <button
                        onClick={() => handleAddVocabularyToFSRS(v.word, v.translation, v.definition, v.example)}
                        disabled={addedWords[v.word]}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: 4,
                          padding: '4px 10px',
                          fontSize: 10,
                          fontWeight: 600,
                          borderRadius: 6,
                          border: 'none',
                          background: addedWords[v.word] ? '#15803d' : '#0284c7',
                          color: '#ffffff',
                          cursor: addedWords[v.word] ? 'default' : 'pointer',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {addedWords[v.word] ? (
                          <>
                            <CheckCircle size={11} /> В FSRS
                          </>
                        ) : (
                          <>
                            <PlusCircle size={11} /> В FSRS
                          </>
                        )}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}

        {isCoachThinking && (
          <div
            style={{
              alignSelf: 'flex-start',
              background: '#131826',
              padding: '8px 14px',
              borderRadius: 12,
              border: '1px solid rgba(124, 106, 255, 0.3)',
              color: '#a78bfa',
              fontSize: 12,
              display: 'flex',
              alignItems: 'center',
              gap: 8,
            }}
          >
            <Sparkles size={13} className="animate-spin" /> Jarvis обдумывает ответ и проверяет грамматику...
          </div>
        )}
        <div ref={chatEndRef} />
      </div>

      {/* Input Form */}
      <form
        onSubmit={handleSend}
        style={{
          padding: '12px 18px',
          background: '#0e131f',
          borderTop: '1px solid rgba(255,255,255,0.08)',
          display: 'flex',
          gap: 10,
          alignItems: 'center',
        }}
      >
        <input
          type="text"
          placeholder="Speak or type in English... (например: 'Yesterday I have visited a museum...')"
          value={inputText}
          onChange={(e) => setInputText(e.target.value)}
          style={{
            flex: 1,
            background: '#131826',
            border: '1px solid #334155',
            borderRadius: 8,
            padding: '10px 14px',
            color: '#f8fafc',
            fontSize: 13,
            outline: 'none',
          }}
        />

        <button
          type="button"
          title="Голосовой ввод (голосовая практика)"
          style={{
            padding: '10px 14px',
            borderRadius: 8,
            background: '#1e293b',
            border: '1px solid #334155',
            color: '#38bdf8',
            cursor: 'pointer',
          }}
        >
          <Mic size={16} />
        </button>

        <button
          type="submit"
          disabled={!inputText.trim()}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 6,
            padding: '10px 18px',
            borderRadius: 8,
            border: 'none',
            background: inputText.trim() ? '#7c6aff' : '#334155',
            color: '#ffffff',
            fontWeight: 700,
            fontSize: 12,
            cursor: inputText.trim() ? 'pointer' : 'default',
          }}
        >
          <Send size={14} /> Отправить
        </button>
      </form>
    </div>
  );
};
