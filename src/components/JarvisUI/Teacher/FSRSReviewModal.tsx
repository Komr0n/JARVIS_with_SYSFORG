// src/components/JarvisUI/Teacher/FSRSReviewModal.tsx
// Полнофункциональный интерфейс интервального повторения FSRS (Free Spaced Repetition Scheduler)

import React, { useEffect, useState } from 'react';
import { useTeacherStore, FSRSCard } from '../../../store/teacherStore';
import { Brain, RotateCw, Plus, X, Award, Flame, Check } from 'lucide-react';

export const FSRSReviewModal: React.FC = () => {
  const {
    dueCards,
    deckStats,
    currentCardIndex,
    isFSRSFlipped,
    loadDeck,
    reviewCard,
    addCard,
    setIsFSRSFlipped,
    setActiveView,
  } = useTeacherStore();

  const [isAdding, setIsAdding] = useState(false);
  const [newWord, setNewWord] = useState('');
  const [newTranslation, setNewTranslation] = useState('');
  const [newDefinition, setNewDefinition] = useState('');
  const [newExample, setNewExample] = useState('');

  useEffect(() => {
    loadDeck();
  }, [loadDeck]);

  const currentCard: FSRSCard | undefined = dueCards[currentCardIndex];
  const isFinished = !currentCard || currentCardIndex >= dueCards.length;

  const handleRating = async (rating: number) => {
    if (!currentCard) return;
    await reviewCard(currentCard.id, rating);
  };

  const handleAddNewCard = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newWord.trim() || !newTranslation.trim()) return;
    await addCard(newWord.trim(), newTranslation.trim(), newDefinition.trim(), newExample.trim());
    setNewWord('');
    setNewTranslation('');
    setNewDefinition('');
    setNewExample('');
    setIsAdding(false);
  };

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 9990,
        background: 'rgba(5, 7, 12, 0.88)',
        backdropFilter: 'blur(10px)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        fontFamily: 'var(--font-mono, monospace)',
        color: '#f8fafc',
      }}
    >
      <div
        style={{
          background: '#0d111b',
          border: '1px solid rgba(0, 212, 255, 0.25)',
          boxShadow: '0 0 40px rgba(0, 212, 255, 0.15)',
          borderRadius: 12,
          width: '90%',
          maxWidth: 620,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: '14px 20px',
            background: 'linear-gradient(90deg, rgba(0,212,255,0.08) 0%, rgba(124,106,255,0.08) 100%)',
            borderBottom: '1px solid rgba(255,255,255,0.08)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <Brain size={20} color="#00d4ff" />
            <div>
              <div style={{ fontSize: 14, fontWeight: 700, color: '#00d4ff', letterSpacing: 1 }}>
                FSRS ИНТЕРВАЛЬНОЕ ПОВТОРЕНИЕ
              </div>
              <div style={{ fontSize: 10, color: '#94a3b8' }}>
                Алгоритм Free Spaced Repetition Scheduler v4.5
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <button
              onClick={() => setIsAdding(true)}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: 4,
                padding: '4px 10px',
                fontSize: 11,
                background: '#1e293b',
                border: '1px solid #334155',
                color: '#38bdf8',
                borderRadius: 6,
                cursor: 'pointer',
              }}
            >
              <Plus size={12} /> Новая карточка
            </button>
            <button
              onClick={() => setActiveView('none')}
              style={{
                background: 'transparent',
                border: 'none',
                color: '#94a3b8',
                cursor: 'pointer',
                padding: 4,
              }}
            >
              <X size={18} />
            </button>
          </div>
        </div>

        {/* Stats Summary Bar */}
        {deckStats && (
          <div
            style={{
              padding: '8px 20px',
              background: '#090d16',
              borderBottom: '1px solid rgba(255,255,255,0.05)',
              display: 'flex',
              justifyContent: 'space-around',
              fontSize: 11,
              color: '#94a3b8',
            }}
          >
            <div>
              <Flame size={12} color="#f97316" style={{ display: 'inline', marginRight: 4 }} />
              На сегодня: <strong style={{ color: '#f97316' }}>{deckStats.due_today}</strong>
            </div>
            <div>
              Всего в колоде: <strong style={{ color: '#e2e8f0' }}>{deckStats.total_cards}</strong>
            </div>
            <div>
              <Award size={12} color="#10b981" style={{ display: 'inline', marginRight: 4 }} />
              Удержание: <strong style={{ color: '#10b981' }}>{deckStats.average_retention_pct}%</strong>
            </div>
          </div>
        )}

        {/* Card Body or Finished State */}
        <div style={{ padding: 24, minHeight: 280, display: 'flex', flexDirection: 'column' }}>
          {isAdding ? (
            /* Add Card Form */
            <form onSubmit={handleAddNewCard} style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              <div style={{ fontSize: 13, fontWeight: 700, color: '#38bdf8' }}>
                Добавить новое слово в FSRS-словарь:
              </div>
              <input
                type="text"
                placeholder="Слово или выражение (e.g. resilient)"
                value={newWord}
                onChange={(e) => setNewWord(e.target.value)}
                required
                style={{
                  background: '#131826',
                  border: '1px solid #334155',
                  borderRadius: 6,
                  padding: '8px 12px',
                  color: '#fff',
                  fontSize: 13,
                }}
              />
              <input
                type="text"
                placeholder="Перевод (e.g. устойчивый, жизнестойкий)"
                value={newTranslation}
                onChange={(e) => setNewTranslation(e.target.value)}
                required
                style={{
                  background: '#131826',
                  border: '1px solid #334155',
                  borderRadius: 6,
                  padding: '8px 12px',
                  color: '#fff',
                  fontSize: 13,
                }}
              />
              <input
                type="text"
                placeholder="Определение на английском (опционально)"
                value={newDefinition}
                onChange={(e) => setNewDefinition(e.target.value)}
                style={{
                  background: '#131826',
                  border: '1px solid #334155',
                  borderRadius: 6,
                  padding: '8px 12px',
                  color: '#fff',
                  fontSize: 12,
                }}
              />
              <input
                type="text"
                placeholder="Пример использования в контексте"
                value={newExample}
                onChange={(e) => setNewExample(e.target.value)}
                style={{
                  background: '#131826',
                  border: '1px solid #334155',
                  borderRadius: 6,
                  padding: '8px 12px',
                  color: '#fff',
                  fontSize: 12,
                }}
              />
              <div style={{ display: 'flex', gap: 10, justifyContent: 'flex-end', marginTop: 8 }}>
                <button
                  type="button"
                  onClick={() => setIsAdding(false)}
                  style={{
                    padding: '8px 14px',
                    borderRadius: 6,
                    background: '#1e293b',
                    border: '1px solid #334155',
                    color: '#94a3b8',
                    cursor: 'pointer',
                    fontSize: 12,
                  }}
                >
                  Отмена
                </button>
                <button
                  type="submit"
                  style={{
                    padding: '8px 18px',
                    borderRadius: 6,
                    background: '#0284c7',
                    border: 'none',
                    color: '#fff',
                    fontWeight: 700,
                    cursor: 'pointer',
                    fontSize: 12,
                  }}
                >
                  Сохранить в FSRS
                </button>
              </div>
            </form>
          ) : isFinished ? (
            /* Finished All Cards */
            <div
              style={{
                flex: 1,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                textAlign: 'center',
                gap: 12,
                padding: 20,
              }}
            >
              <div
                style={{
                  width: 56,
                  height: 56,
                  borderRadius: '50%',
                  background: 'rgba(16, 185, 129, 0.15)',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  color: '#10b981',
                }}
              >
                <Check size={28} />
              </div>
              <div style={{ fontSize: 16, fontWeight: 700, color: '#f8fafc' }}>
                Все карточки на сегодня пройдены!
              </div>
              <div style={{ fontSize: 12, color: '#94a3b8', maxWidth: 380 }}>
                Отличная работа! FSRS рассчитал следующие оптимальные интервалы для максимального сохранения в долговременной памяти.
              </div>
              <button
                onClick={() => setActiveView('none')}
                style={{
                  marginTop: 12,
                  padding: '8px 24px',
                  borderRadius: 6,
                  background: '#0284c7',
                  border: 'none',
                  color: '#fff',
                  fontWeight: 700,
                  fontSize: 12,
                  cursor: 'pointer',
                }}
              >
                Вернуться к Jarvis
              </button>
            </div>
          ) : (
            /* Active Card Review */
            <div style={{ flex: 1, display: 'flex', flexDirection: 'column' }}>
              {/* Progress counter */}
              <div style={{ fontSize: 11, color: '#64748b', marginBottom: 12, display: 'flex', justifyContent: 'space-between' }}>
                <span>
                  Карточка {currentCardIndex + 1} из {dueCards.length}
                </span>
                <span style={{ color: '#00d4ff' }}>Состояние: {currentCard.state}</span>
              </div>

              {/* Main Flip Card Area */}
              <div
                onClick={() => setIsFSRSFlipped(!isFSRSFlipped)}
                style={{
                  flex: 1,
                  background: 'linear-gradient(180deg, #131826 0%, #0d121f 100%)',
                  border: isFSRSFlipped
                    ? '1px solid rgba(0, 212, 255, 0.4)'
                    : '1px solid rgba(255, 255, 255, 0.1)',
                  borderRadius: 10,
                  padding: 20,
                  display: 'flex',
                  flexDirection: 'column',
                  alignItems: 'center',
                  justifyContent: 'center',
                  textAlign: 'center',
                  cursor: 'pointer',
                  userSelect: 'none',
                  minHeight: 180,
                  position: 'relative',
                }}
              >
                <div style={{ fontSize: 26, fontWeight: 800, color: '#ffffff', letterSpacing: 1 }}>
                  {currentCard.word}
                </div>

                {currentCard.definition && (
                  <div style={{ fontSize: 12, color: '#94a3b8', marginTop: 8, maxWidth: 440 }}>
                    {currentCard.definition}
                  </div>
                )}

                {currentCard.example && (
                  <div style={{ fontSize: 11, color: '#64748b', fontStyle: 'italic', marginTop: 8 }}>
                    «{currentCard.example}»
                  </div>
                )}

                {/* Back of Card: Translation & Metrics */}
                {isFSRSFlipped ? (
                  <div
                    style={{
                      marginTop: 16,
                      paddingTop: 16,
                      borderTop: '1px dashed rgba(255,255,255,0.15)',
                      width: '100%',
                    }}
                  >
                    <div style={{ fontSize: 20, fontWeight: 700, color: '#38bdf8' }}>
                      {currentCard.translation}
                    </div>
                    <div style={{ fontSize: 10, color: '#64748b', marginTop: 6 }}>
                      Стабильность: S={currentCard.stability.toFixed(1)} дн. • Сложность: D={currentCard.difficulty.toFixed(1)} • Повторений: {currentCard.reps}
                    </div>
                  </div>
                ) : (
                  <div
                    style={{
                      position: 'absolute',
                      bottom: 10,
                      fontSize: 10,
                      color: '#475569',
                      display: 'flex',
                      alignItems: 'center',
                      gap: 4,
                    }}
                  >
                    <RotateCw size={11} /> Нажмите для показа перевода
                  </div>
                )}
              </div>

              {/* FSRS Rating Buttons (Again, Hard, Good, Easy) */}
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr 1fr', gap: 8, marginTop: 16 }}>
                <button
                  onClick={() => handleRating(1)}
                  style={{
                    padding: '10px 4px',
                    borderRadius: 8,
                    border: '1px solid rgba(239, 68, 68, 0.4)',
                    background: 'rgba(239, 68, 68, 0.12)',
                    color: '#f87171',
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: 'pointer',
                  }}
                >
                  <div>1. Забыл</div>
                  <div style={{ fontSize: 9, opacity: 0.8, marginTop: 2 }}>&lt; 5 мин</div>
                </button>

                <button
                  onClick={() => handleRating(2)}
                  style={{
                    padding: '10px 4px',
                    borderRadius: 8,
                    border: '1px solid rgba(245, 158, 11, 0.4)',
                    background: 'rgba(245, 158, 11, 0.12)',
                    color: '#fbbf24',
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: 'pointer',
                  }}
                >
                  <div>2. Сложно</div>
                  <div style={{ fontSize: 9, opacity: 0.8, marginTop: 2 }}>1 день</div>
                </button>

                <button
                  onClick={() => handleRating(3)}
                  style={{
                    padding: '10px 4px',
                    borderRadius: 8,
                    border: '1px solid rgba(16, 185, 129, 0.4)',
                    background: 'rgba(16, 185, 129, 0.12)',
                    color: '#34d399',
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: 'pointer',
                  }}
                >
                  <div>3. Хорошо</div>
                  <div style={{ fontSize: 9, opacity: 0.8, marginTop: 2 }}>
                    {Math.max(1, Math.round(currentCard.stability))} дн.
                  </div>
                </button>

                <button
                  onClick={() => handleRating(4)}
                  style={{
                    padding: '10px 4px',
                    borderRadius: 8,
                    border: '1px solid rgba(59, 130, 246, 0.4)',
                    background: 'rgba(59, 130, 246, 0.12)',
                    color: '#60a5fa',
                    fontSize: 11,
                    fontWeight: 700,
                    cursor: 'pointer',
                  }}
                >
                  <div>4. Легко</div>
                  <div style={{ fontSize: 9, opacity: 0.8, marginTop: 2 }}>
                    {Math.max(3, Math.round(currentCard.stability * 1.5))} дн.
                  </div>
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
