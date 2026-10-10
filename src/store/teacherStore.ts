// src/store/teacherStore.ts
// Управление состоянием модуля «Учитель» (English Coach, FSRS интервальное повторение, Research & Study)

import { create } from 'zustand';

export interface FSRSCard {
  id: string;
  word: string;
  translation: string;
  definition: string;
  example: string;
  state: 'New' | 'Learning' | 'Review' | 'Relearning';
  stability: number;
  difficulty: number;
  reps: number;
  lapses: number;
  due_timestamp: number;
}

export interface DeckStats {
  total_cards: number;
  due_today: number;
  new_cards: number;
  learning_cards: number;
  review_cards: number;
  total_reps: number;
  average_retention_pct: number;
}

export interface CorrectionItem {
  original: string;
  corrected: string;
  explanation: string;
  error_type: string;
  cefr_level: string;
}

export interface SuggestedVocabularyItem {
  word: string;
  translation: string;
  definition: string;
  example: string;
}

export interface CoachMessage {
  id: string;
  role: 'user' | 'assistant';
  text: string;
  corrections?: CorrectionItem[];
  suggestedVocabulary?: SuggestedVocabularyItem[];
  timestamp: string;
}

export interface CurriculumModule {
  module_number: number;
  title: string;
  description: string;
  key_topics: string[];
  practical_task: string;
}

export interface LearningPlan {
  topic: string;
  user_goal: string;
  target_level: string;
  modules: CurriculumModule[];
}

export interface QuizQuestion {
  id: number;
  question: string;
  options: string[];
  correct_option_index: number;
  explanation: string;
}

export interface LessonMaterial {
  topic: string;
  module_number: number;
  module_title: string;
  summary_markdown: string;
  references: string[];
  quiz: QuizQuestion[];
  suggested_flashcards: [string, string][];
  saved_filepath?: string;
}

interface TeacherStore {
  // Navigation & Active View
  activeView: 'none' | 'coach' | 'fsrs' | 'research';
  setActiveView: (view: 'none' | 'coach' | 'fsrs' | 'research') => void;

  // FSRS Deck State
  dueCards: FSRSCard[];
  deckStats: DeckStats | null;
  currentCardIndex: number;
  isFSRSFlipped: boolean;
  loadDeck: () => Promise<void>;
  reviewCard: (cardId: string, rating: number) => Promise<void>;
  addCard: (word: string, translation: string, definition: string, example: string) => Promise<void>;
  setIsFSRSFlipped: (flipped: boolean) => void;

  // English Coach State
  cefrLevel: 'A1' | 'A2' | 'B1' | 'B2' | 'C1' | 'C2';
  coachMode: 'free_talk' | 'roleplay' | 'interview' | 'read_aloud';
  scenarioContext: string;
  messages: CoachMessage[];
  isCoachThinking: boolean;
  setCefrLevel: (level: 'A1' | 'A2' | 'B1' | 'B2' | 'C1' | 'C2') => void;
  setCoachMode: (mode: 'free_talk' | 'roleplay' | 'interview' | 'read_aloud') => void;
  setScenarioContext: (ctx: string) => void;
  sendUserMessage: (userText: string) => Promise<void>;
  clearCoachChat: () => void;

  // Research & Learning State
  currentTopic: string;
  currentGoal: string;
  learningPlan: LearningPlan | null;
  activeLesson: LessonMaterial | null;
  quizSelectedAnswers: Record<number, number>;
  quizSubmitted: boolean;
  isResearching: boolean;
  setCurrentTopic: (topic: string) => void;
  setCurrentGoal: (goal: string) => void;
  generateCurriculum: (topic: string, goal: string) => Promise<void>;
  generateLesson: (module: CurriculumModule) => Promise<void>;
  selectQuizAnswer: (questionId: number, optionIdx: number) => void;
  submitQuiz: () => void;
}

export const useTeacherStore = create<TeacherStore>((set, get) => ({
  activeView: 'none',
  setActiveView: (view) => set({ activeView: view }),

  // FSRS
  dueCards: [],
  deckStats: null,
  currentCardIndex: 0,
  isFSRSFlipped: false,

  loadDeck: async () => {
    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        const [cards, stats] = await Promise.all([
          invoke<FSRSCard[]>('teacher_get_due_cards', { limit: 30 }),
          invoke<DeckStats>('teacher_get_deck_stats'),
        ]);
        set({ dueCards: cards, deckStats: stats, currentCardIndex: 0, isFSRSFlipped: false });
      } catch (err) {
        console.warn('Failed to load FSRS deck:', err);
      }
    } else {
      // Mock data for browser
      set({
        dueCards: [
          {
            id: '1',
            word: 'resilient',
            translation: 'устойчивый, жизнестойкий',
            definition: 'able to withstand or recover quickly from difficult conditions',
            example: 'The local economy proved remarkably resilient.',
            state: 'Review',
            stability: 4.2,
            difficulty: 5.1,
            reps: 3,
            lapses: 0,
            due_timestamp: Date.now() / 1000 - 100,
          },
          {
            id: '2',
            word: 'ubiquitous',
            translation: 'вездесущий, повсеместный',
            definition: 'present, appearing, or found everywhere',
            example: 'Smartphones have become ubiquitous in daily life.',
            state: 'New',
            stability: 0.0,
            difficulty: 0.0,
            reps: 0,
            lapses: 0,
            due_timestamp: Date.now() / 1000,
          },
        ],
        deckStats: {
          total_cards: 6,
          due_today: 2,
          new_cards: 1,
          learning_cards: 0,
          review_cards: 5,
          total_reps: 18,
          average_retention_pct: 91.5,
        },
      });
    }
  },

  reviewCard: async (cardId, rating) => {
    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('teacher_review_card', { cardId, rating });
      } catch (err) {
        console.warn('FSRS review error:', err);
      }
    }

    const { currentCardIndex } = get();
    const nextIdx = currentCardIndex + 1;
    set({
      currentCardIndex: nextIdx,
      isFSRSFlipped: false,
    });
    // Refresh stats in background
    get().loadDeck();
  },

  addCard: async (word, translation, definition, example) => {
    if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('teacher_add_card', { word, translation, definition, example });
        await get().loadDeck();
      } catch (e) {
        console.error('Failed to add flashcard:', e);
      }
    }
  },

  setIsFSRSFlipped: (flipped) => set({ isFSRSFlipped: flipped }),

  // English Coach
  cefrLevel: 'B2',
  coachMode: 'free_talk',
  scenarioContext: '',
  messages: [
    {
      id: 'welcome',
      role: 'assistant',
      text: "Hello! I'm Jarvis, your personal English speaking coach. We can chat about anything you like, practice an interview, or roleplay real-world scenarios. What's on your mind today?",
      timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
    },
  ],
  isCoachThinking: false,

  setCefrLevel: (level) => set({ cefrLevel: level }),
  setCoachMode: (mode) => set({ coachMode: mode }),
  setScenarioContext: (ctx) => set({ scenarioContext: ctx }),

  sendUserMessage: async (userText) => {
    if (!userText.trim()) return;

    const userMsg: CoachMessage = {
      id: String(Date.now()),
      role: 'user',
      text: userText,
      timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
    };

    set((s) => ({
      messages: [...s.messages, userMsg],
      isCoachThinking: true,
    }));

    try {
      if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
        const { invoke } = await import('@tauri-apps/api/core');
        const systemPrompt = await invoke<string>('teacher_get_coach_prompt', {
          level: get().cefrLevel,
          mode: get().coachMode,
          scenario: get().scenarioContext || null,
        });

        // Query LLM via brain router
        const rawLlm = await invoke<string>('brain_chat', {
          messages: [
            { role: 'system', content: systemPrompt },
            ...get().messages.map((m) => ({ role: m.role, content: m.text })),
          ],
        });

        const parsed = await invoke<any>('teacher_parse_coach_response', { raw: rawLlm });

        const assistantMsg: CoachMessage = {
          id: String(Date.now() + 1),
          role: 'assistant',
          text: parsed.reply || rawLlm,
          corrections: parsed.corrections || [],
          suggestedVocabulary: parsed.suggested_vocabulary || [],
          timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
        };

        set((s) => ({
          messages: [...s.messages, assistantMsg],
          isCoachThinking: false,
        }));
      } else {
        // Mock reply
        await new Promise((r) => setTimeout(r, 800));
        const assistantMsg: CoachMessage = {
          id: String(Date.now() + 1),
          role: 'assistant',
          text: "That's an interesting point! How do you usually handle challenges like that in your projects?",
          corrections: userText.toLowerCase().includes('i work')
            ? [
                {
                  original: userText,
                  corrected: 'I have been working on this recently.',
                  explanation: 'Use Present Perfect Continuous to describe an activity that began in the past and continues.',
                  error_type: 'grammar',
                  cefr_level: 'B2',
                },
              ]
            : [],
          suggestedVocabulary: [
            {
              word: 'perseverance',
              translation: 'настойчивость, упорство',
              definition: 'persistence in doing something despite difficulty',
              example: 'Success requires patience and perseverance.',
            },
          ],
          timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
        };
        set((s) => ({
          messages: [...s.messages, assistantMsg],
          isCoachThinking: false,
        }));
      }
    } catch (err) {
      console.error('Coach reply error:', err);
      set({ isCoachThinking: false });
    }
  },

  clearCoachChat: () =>
    set({
      messages: [
        {
          id: 'welcome',
          role: 'assistant',
          text: "Let's start a fresh practice session! What would you like to speak about?",
          timestamp: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
        },
      ],
    }),

  // Research & Learning
  currentTopic: '',
  currentGoal: '',
  learningPlan: null,
  activeLesson: null,
  quizSelectedAnswers: {},
  quizSubmitted: false,
  isResearching: false,

  setCurrentTopic: (topic) => set({ currentTopic: topic }),
  setCurrentGoal: (goal) => set({ currentGoal: goal }),

  generateCurriculum: async (topic, goal) => {
    set({ isResearching: true, currentTopic: topic, currentGoal: goal, activeLesson: null });
    try {
      if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
        const { invoke } = await import('@tauri-apps/api/core');
        const prompt = await invoke<string>('teacher_get_curriculum_prompt', {
          topic,
          userGoal: goal,
          currentLevel: 'Intermediate',
        });

        const raw = await invoke<string>('brain_chat', {
          messages: [{ role: 'system', content: prompt }],
        });

        // Parse JSON
        let plan: LearningPlan;
        try {
          const jsonText = raw.slice(raw.indexOf('{'), raw.lastIndexOf('}') + 1);
          plan = JSON.parse(jsonText);
        } catch {
          plan = {
            topic,
            user_goal: goal,
            target_level: 'practical mastery',
            modules: [
              {
                module_number: 1,
                title: `Основы и концепции ${topic}`,
                description: 'Базовые принципы, архитектура и ключевые термины',
                key_topics: ['Архитектура', 'Примитивы', 'Типичные ошибки'],
                practical_task: 'Настройка окружения и первый рабочий пример',
              },
              {
                module_number: 2,
                title: `Продвинутая практика: ${topic}`,
                description: 'Глубокое погружение, паттерны и оптимизация',
                key_topics: ['Паттерны проектирования', 'Производительность', 'Безопасность'],
                practical_task: 'Создание полноценного тестового сервиса',
              },
            ],
          };
        }

        set({ learningPlan: plan, isResearching: false });
      } else {
        await new Promise((r) => setTimeout(r, 1000));
        set({
          learningPlan: {
            topic,
            user_goal: goal,
            target_level: 'practical mastery',
            modules: [
              {
                module_number: 1,
                title: `Основы ${topic}`,
                description: 'Базовые концепции и архитектурный фундамент',
                key_topics: ['Введение', 'Ключевые примитивы', 'Синтаксис'],
                practical_task: 'Реализовать первый рабочий пример',
              },
              {
                module_number: 2,
                title: `Продвинутые техники в ${topic}`,
                description: 'Асинхронность, управление памятью и паттерны',
                key_topics: ['Паттерны', 'Многопоточность', 'Оптимизация'],
                practical_task: 'Построить высоконагруженный модуль',
              },
            ],
          },
          isResearching: false,
        });
      }
    } catch (e) {
      console.error('Curriculum generation failed:', e);
      set({ isResearching: false });
    }
  },

  generateLesson: async (module) => {
    set({ isResearching: true, quizSelectedAnswers: {}, quizSubmitted: false });
    const topic = get().currentTopic || 'Изучение темы';
    try {
      if (typeof window !== 'undefined' && ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)) {
        const { invoke } = await import('@tauri-apps/api/core');
        const prompt = await invoke<string>('teacher_get_lesson_prompt', {
          topic,
          module,
        });

        const raw = await invoke<string>('brain_chat', {
          messages: [{ role: 'system', content: prompt }],
        });

        let lesson: LessonMaterial;
        try {
          const jsonText = raw.slice(raw.indexOf('{'), raw.lastIndexOf('}') + 1);
          lesson = JSON.parse(jsonText);
        } catch {
          lesson = {
            topic,
            module_number: module.module_number,
            module_title: module.title,
            summary_markdown: `## ${module.title}\n\n${module.description}\n\n### Ключевые аспекты:\n${module.key_topics.map((t) => `- **${t}**`).join('\n')}\n\n### Практика:\n${module.practical_task}`,
            references: ['https://doc.rust-lang.org', 'https://crates.io'],
            quiz: [
              {
                id: 1,
                question: `Какой главный принцип лежит в основе ${module.title}?`,
                options: ['Безопасность типов и памяти', 'Интерпретация на лету', 'Полное отсутствие типизации', 'Ручной GC'],
                correct_option_index: 0,
                explanation: 'Безопасность и строгие гарантии компилятора — фундаментальная основа.',
              },
            ],
            suggested_flashcards: [[module.key_topics[0] || topic, 'Ключевая концепция модуля']],
          };
        }

        // Save note locally to disk
        try {
          const savedPath = await invoke<string>('teacher_save_lesson_note', { lesson });
          lesson.saved_filepath = savedPath;
        } catch (e) {
          console.warn('Note save error:', e);
        }

        set({ activeLesson: lesson, isResearching: false });
      } else {
        await new Promise((r) => setTimeout(r, 900));
        set({
          activeLesson: {
            topic,
            module_number: module.module_number,
            module_title: module.title,
            summary_markdown: `## ${module.title}\n\n${module.description}\n\nПодробный технический конспект с примерами кода и цитатами из первоисточников.`,
            references: ['https://developer.mozilla.org', 'https://github.com'],
            quiz: [
              {
                id: 1,
                question: 'В чем ключевое преимущество подхода FSRS над старым SM-2?',
                options: ['Математический расчет устойчивости памяти и вероятности забывания', 'Простые фиксированные интервалы', 'Ограничение на 5 повторений', 'Отсутствие формул'],
                correct_option_index: 0,
                explanation: 'FSRS использует двумерную модель (Stability & Difficulty) и оптимизирует интервалы для заданной целевой вероятности воспроизведения.',
              },
            ],
            suggested_flashcards: [['FSRS', 'Free Spaced Repetition Scheduler']],
            saved_filepath: 'C:\\Users\\user\\AppData\\Local\\jarvis_notes\\lesson.md',
          },
          isResearching: false,
        });
      }
    } catch (e) {
      console.error('Lesson generation error:', e);
      set({ isResearching: false });
    }
  },

  selectQuizAnswer: (qId, optionIdx) => {
    set((s) => ({
      quizSelectedAnswers: {
        ...s.quizSelectedAnswers,
        [qId]: optionIdx,
      },
    }));
  },

  submitQuiz: () => set({ quizSubmitted: true }),
}));
