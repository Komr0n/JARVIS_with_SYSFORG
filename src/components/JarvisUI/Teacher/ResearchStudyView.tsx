// src/components/JarvisUI/Teacher/ResearchStudyView.tsx
// Исследовательский цикл «Хочу изучить тему X»:
// 1. Уточнение цели и формирование модульного плана
// 2. Конспект со ссылками на первоисточники (локальное сохранение)
// 3. Интерактивный квиз с проверкой
// 4. Экспорт ключевых терминов в FSRS

import React, { useState } from 'react';
import { useTeacherStore, CurriculumModule } from '../../../store/teacherStore';
import {
  GraduationCap,
  Sparkles,
  ArrowRight,
  FolderCheck,
  PlusCircle,
  CheckCircle,
} from 'lucide-react';

export const ResearchStudyView: React.FC = () => {
  const {
    currentTopic,
    currentGoal,
    learningPlan,
    activeLesson,
    quizSelectedAnswers,
    quizSubmitted,
    isResearching,
    generateCurriculum,
    generateLesson,
    selectQuizAnswer,
    submitQuiz,
    addCard,
    setActiveView,
  } = useTeacherStore();

  const [topicInput, setTopicInput] = useState(currentTopic || '');
  const [goalInput, setGoalInput] = useState(currentGoal || 'Практическое освоение и написание проектов');
  const [exportedCards, setExportedCards] = useState<Record<string, boolean>>({});

  const handleStartPlan = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!topicInput.trim()) return;
    await generateCurriculum(topicInput.trim(), goalInput.trim());
  };

  const handleOpenModule = async (mod: CurriculumModule) => {
    await generateLesson(mod);
  };

  const handleExportFlashcards = async () => {
    if (!activeLesson?.suggested_flashcards) return;
    for (const [term, def] of activeLesson.suggested_flashcards) {
      await addCard(term, def, def, `Из конспекта по теме: ${activeLesson.topic}`);
      setExportedCards((p) => ({ ...p, [term]: true }));
    }
  };

  const calculateScore = () => {
    if (!activeLesson?.quiz) return 0;
    let correct = 0;
    activeLesson.quiz.forEach((q) => {
      if (quizSelectedAnswers[q.id] === q.correct_option_index) {
        correct += 1;
      }
    });
    return correct;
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
      {/* Header */}
      <div
        style={{
          padding: '12px 18px',
          background: 'linear-gradient(90deg, rgba(0,212,255,0.08) 0%, rgba(16,185,129,0.05) 100%)',
          borderBottom: '1px solid rgba(0,212,255,0.2)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
        }}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
          <GraduationCap size={20} color="#00d4ff" />
          <div>
            <div style={{ fontSize: 13, fontWeight: 700, color: '#00d4ff', letterSpacing: 1 }}>
              ИССЛЕДОВАТЕЛЬСКИЙ ЦИКЛ «ХОЧУ ИЗУЧИТЬ X»
            </div>
            <div style={{ fontSize: 10, color: '#94a3b8' }}>
              План модулей • Конспекты со ссылками • Тестирование • Экспорт в FSRS
            </div>
          </div>
        </div>

        <button
          onClick={() => setActiveView('none')}
          style={{
            padding: '4px 12px',
            fontSize: 11,
            background: '#1e293b',
            border: '1px solid #334155',
            color: '#94a3b8',
            borderRadius: 6,
            cursor: 'pointer',
          }}
        >
          Закрыть
        </button>
      </div>

      {/* Main Body */}
      <div style={{ flex: 1, display: 'flex', overflow: 'hidden' }}>
        {/* Left Sidebar: Plan & Modules */}
        <div
          style={{
            width: 320,
            borderRight: '1px solid rgba(255,255,255,0.08)',
            display: 'flex',
            flexDirection: 'column',
            background: '#0d111b',
          }}
        >
          {/* Topic search / start form */}
          <form
            onSubmit={handleStartPlan}
            style={{ padding: 14, borderBottom: '1px solid rgba(255,255,255,0.06)', display: 'flex', flexDirection: 'column', gap: 8 }}
          >
            <label style={{ fontSize: 10, color: '#94a3b8', textTransform: 'uppercase' }}>Тема для исследования:</label>
            <input
              type="text"
              placeholder="e.g. Rust Concurrency, Docker, Neovim"
              value={topicInput}
              onChange={(e) => setTopicInput(e.target.value)}
              style={{
                background: '#131826',
                border: '1px solid #334155',
                borderRadius: 6,
                padding: '6px 10px',
                color: '#fff',
                fontSize: 12,
              }}
            />
            <input
              type="text"
              placeholder="Ваша цель / фокус"
              value={goalInput}
              onChange={(e) => setGoalInput(e.target.value)}
              style={{
                background: '#131826',
                border: '1px solid #334155',
                borderRadius: 6,
                padding: '6px 10px',
                color: '#fff',
                fontSize: 11,
              }}
            />
            <button
              type="submit"
              disabled={isResearching || !topicInput.trim()}
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 6,
                padding: '8px 12px',
                borderRadius: 6,
                border: 'none',
                background: '#0284c7',
                color: '#fff',
                fontWeight: 700,
                fontSize: 11,
                cursor: 'pointer',
                marginTop: 4,
              }}
            >
              <Sparkles size={12} /> {isResearching ? 'Исследую тему...' : 'Сформировать учебный план'}
            </button>
          </form>

          {/* Modules List */}
          <div style={{ flex: 1, overflowY: 'auto', padding: 12 }}>
            <div style={{ fontSize: 11, fontWeight: 700, color: '#64748b', textTransform: 'uppercase', marginBottom: 8 }}>
              Модули программы:
            </div>

            {learningPlan?.modules ? (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {learningPlan.modules.map((m) => {
                  const isCurrent = activeLesson?.module_number === m.module_number;
                  return (
                    <div
                      key={m.module_number}
                      onClick={() => handleOpenModule(m)}
                      style={{
                        padding: 10,
                        borderRadius: 8,
                        background: isCurrent ? 'rgba(0,212,255,0.12)' : '#131826',
                        border: isCurrent ? '1px solid #00d4ff' : '1px solid #2d3748',
                        cursor: 'pointer',
                        transition: 'all 0.15s ease',
                      }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                        <span style={{ fontSize: 10, color: '#38bdf8', fontWeight: 700 }}>
                          МОДУЛЬ {m.module_number}
                        </span>
                        <ArrowRight size={12} color={isCurrent ? '#00d4ff' : '#64748b'} />
                      </div>
                      <div style={{ fontSize: 12, fontWeight: 600, color: '#f8fafc', marginTop: 4 }}>
                        {m.title}
                      </div>
                      <div style={{ fontSize: 10, color: '#94a3b8', marginTop: 4 }}>
                        {m.description}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div style={{ fontSize: 11, color: '#64748b', textAlign: 'center', padding: '30px 10px' }}>
                Введите интересующую тему и цель, чтобы Jarvis составил модульный план со ссылками на источники.
              </div>
            )}
          </div>
        </div>

        {/* Right Content Area: Lesson, Sources & Quiz */}
        <div style={{ flex: 1, overflowY: 'auto', padding: '20px 28px', display: 'flex', flexDirection: 'column', gap: 20 }}>
          {isResearching ? (
            <div style={{ textAlign: 'center', padding: '60px 20px', color: '#00d4ff', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 12 }}>
              <Sparkles size={28} className="animate-spin" />
              <div style={{ fontSize: 15, fontWeight: 700 }}>Jarvis исследует тему, структурирует конспект и верифицирует источники...</div>
            </div>
          ) : activeLesson ? (
            <>
              {/* Lesson Title & Save Note Badge */}
              <div>
                <div style={{ fontSize: 11, color: '#38bdf8', fontWeight: 700, textTransform: 'uppercase' }}>
                  {activeLesson.topic} • Модуль {activeLesson.module_number}
                </div>
                <div style={{ fontSize: 20, fontWeight: 800, color: '#ffffff', marginTop: 4 }}>
                  {activeLesson.module_title}
                </div>

                {activeLesson.saved_filepath && (
                  <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 11, color: '#10b981', marginTop: 6 }}>
                    <FolderCheck size={13} /> Конспект сохранен локально: {activeLesson.saved_filepath}
                  </div>
                )}
              </div>

              {/* Summary Markdown Area */}
              <div
                style={{
                  background: '#111827',
                  border: '1px solid rgba(255,255,255,0.08)',
                  borderRadius: 10,
                  padding: 18,
                  fontSize: 13,
                  lineHeight: 1.6,
                  color: '#e2e8f0',
                  whiteSpace: 'pre-wrap',
                }}
              >
                {activeLesson.summary_markdown}
              </div>

              {/* References with Links */}
              {activeLesson.references && activeLesson.references.length > 0 && (
                <div
                  style={{
                    background: 'rgba(56, 189, 248, 0.05)',
                    border: '1px solid rgba(56, 189, 248, 0.2)',
                    borderRadius: 8,
                    padding: 14,
                  }}
                >
                  <div style={{ fontSize: 11, fontWeight: 700, color: '#38bdf8', marginBottom: 8 }}>
                    📚 ИСТОЧНИКИ И ДОКУМЕНТАЦИЯ (ПЕРВОИСТОЧНИКИ):
                  </div>
                  <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12, display: 'flex', flexDirection: 'column', gap: 6 }}>
                    {activeLesson.references.map((ref, idx) => (
                      <li key={idx} style={{ color: '#93c5fd' }}>
                        <span style={{ wordBreak: 'break-all' }}>{ref}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              )}

              {/* Interactive Quiz */}
              {activeLesson.quiz && activeLesson.quiz.length > 0 && (
                <div
                  style={{
                    background: '#131826',
                    border: '1px solid rgba(124, 106, 255, 0.3)',
                    borderRadius: 10,
                    padding: 18,
                  }}
                >
                  <div style={{ fontSize: 13, fontWeight: 700, color: '#a78bfa', marginBottom: 12 }}>
                    🧠 ПРОВЕРОЧНЫЙ МИНИ-ТЕСТ ПО МОДУЛЮ:
                  </div>

                  <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
                    {activeLesson.quiz.map((q) => {
                      const selected = quizSelectedAnswers[q.id];
                      return (
                        <div key={q.id} style={{ background: '#0a0d14', padding: 12, borderRadius: 8, border: '1px solid #1f2937' }}>
                          <div style={{ fontSize: 12, fontWeight: 600, color: '#f8fafc', marginBottom: 8 }}>
                            {q.id}. {q.question}
                          </div>

                          <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                            {q.options.map((opt, optIdx) => {
                              const isChecked = selected === optIdx;
                              const isCorrect = q.correct_option_index === optIdx;
                              let optBg = '#131826';
                              let optBorder = '#2d3748';

                              if (quizSubmitted) {
                                if (isCorrect) {
                                  optBg = 'rgba(16, 185, 129, 0.2)';
                                  optBorder = '#10b981';
                                } else if (isChecked && !isCorrect) {
                                  optBg = 'rgba(239, 68, 68, 0.2)';
                                  optBorder = '#ef4444';
                                }
                              } else if (isChecked) {
                                optBg = 'rgba(0, 212, 255, 0.15)';
                                optBorder = '#00d4ff';
                              }

                              return (
                                <button
                                  key={optIdx}
                                  onClick={() => !quizSubmitted && selectQuizAnswer(q.id, optIdx)}
                                  style={{
                                    display: 'flex',
                                    alignItems: 'center',
                                    gap: 8,
                                    padding: '8px 12px',
                                    borderRadius: 6,
                                    background: optBg,
                                    border: `1px solid ${optBorder}`,
                                    color: '#f8fafc',
                                    fontSize: 11,
                                    textAlign: 'left',
                                    cursor: quizSubmitted ? 'default' : 'pointer',
                                  }}
                                >
                                  <span style={{ fontWeight: 700, color: '#94a3b8' }}>
                                    {String.fromCharCode(65 + optIdx)}.
                                  </span>
                                  <span>{opt}</span>
                                </button>
                              );
                            })}
                          </div>

                          {quizSubmitted && (
                            <div style={{ marginTop: 8, fontSize: 10, color: '#94a3b8', background: 'rgba(0,0,0,0.3)', padding: 6, borderRadius: 4 }}>
                              💡 {q.explanation}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>

                  <div style={{ marginTop: 14, display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                    {quizSubmitted ? (
                      <div style={{ fontSize: 13, fontWeight: 700, color: '#10b981' }}>
                        Результат: {calculateScore()} из {activeLesson.quiz.length} верно!
                      </div>
                    ) : (
                      <button
                        onClick={submitQuiz}
                        style={{
                          padding: '8px 20px',
                          borderRadius: 6,
                          background: '#7c6aff',
                          border: 'none',
                          color: '#fff',
                          fontWeight: 700,
                          fontSize: 11,
                          cursor: 'pointer',
                        }}
                      >
                        Проверить ответы
                      </button>
                    )}
                  </div>
                </div>
              )}

              {/* FSRS Terminology Export */}
              {activeLesson.suggested_flashcards && activeLesson.suggested_flashcards.length > 0 && (
                <div
                  style={{
                    background: 'rgba(16, 185, 129, 0.08)',
                    border: '1px solid rgba(16, 185, 129, 0.25)',
                    borderRadius: 8,
                    padding: 12,
                    display: 'flex',
                    alignItems: 'center',
                    justifyContent: 'space-between',
                  }}
                >
                  <div>
                    <div style={{ fontSize: 12, fontWeight: 700, color: '#10b981' }}>
                      Синхронизация терминов в FSRS интервальное повторение
                    </div>
                    <div style={{ fontSize: 10, color: '#94a3b8', marginTop: 2 }}>
                      Добавить {activeLesson.suggested_flashcards.length} ключевых терминов модуля в персональную колоду FSRS.
                    </div>
                  </div>

                  <button
                    onClick={handleExportFlashcards}
                    disabled={Object.keys(exportedCards).length > 0}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: 4,
                      padding: '6px 14px',
                      borderRadius: 6,
                      background: Object.keys(exportedCards).length > 0 ? '#15803d' : '#059669',
                      border: 'none',
                      color: '#fff',
                      fontSize: 11,
                      fontWeight: 700,
                      cursor: Object.keys(exportedCards).length > 0 ? 'default' : 'pointer',
                    }}
                  >
                    {Object.keys(exportedCards).length > 0 ? (
                      <>
                        <CheckCircle size={12} /> Экспортировано в FSRS
                      </>
                    ) : (
                      <>
                        <PlusCircle size={12} /> Добавить в FSRS
                      </>
                    )}
                  </button>
                </div>
              )}
            </>
          ) : (
            <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#64748b' }}>
              Выберите модуль в левой панели, чтобы открыть интерактивный конспект и проверочный тест.
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
