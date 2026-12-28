export type LocaleCode = 'zh-CN' | 'en-US';
export type NavTab = 'study' | 'review' | 'quiz' | 'progress' | 'lexicon';
export type RevealMode = 'hidden' | 'pos' | 'full';
export type QuizMode = 'mixed' | 'single' | 'multiple';
export type SpeechAccent = 'us' | 'uk';
export type SpeechEngineMode = 'auto' | 'os_tts' | 'ipa_synth';
export type ProgressPeriod = 'day' | 'week' | 'month';

export interface PosDefinition {
  pos: string;
  zh: string;
  en: string;
}

export interface RatingPreview {
  rating: number;
  label: string;
  scheduledDays: number;
  intervalSeconds: number;
}

export interface WordCard {
  id: number;
  wordlist: string;
  rank: number;
  word: string;
  phonetic: string;
  definitions: PosDefinition[];
  enBrief: string;
  exampleEn: string;
  exampleZh: string;
  domainDef: string;
  inflection: string;
  exampleSource: string;
  summaryMeaning: string;
  state: string;
  stability: number;
  difficulty: number;
  reps: number;
  lapses: number;
  retrievability: number;
  previews: RatingPreview[];
}

export interface ChoiceOption {
  id: string;
  pos: string;
  text: string;
}

export interface NextCardData {
  isSpotCheck: boolean;
  spotCheckSource: 'today' | 'history' | null;
  cardSource: 'new' | 'review' | 'error_book' | 'spot_check';
  card: WordCard;
  choices: ChoiceOption[];
  correctOptionId: string | null;
}

export interface SettingsData {
  dailyGoal: number;
  dailyNewWords: number;
  reminderTimes: string[];
  weekendRest: boolean;
  wordlistFilter: string;
  errorReviewProbability: number;
  speechEngine?: SpeechEngineMode;
}

export interface DashboardStats {
  today: string;
  totalWords: number;
  learnedWords: number;
  masteredWords: number;
  dueReviews: number;
  todayNewLearned: number;
  todayReviewed: number;
  todayTotalDone: number;
  todaySpotTotal: number;
  todaySpotCorrect: number;
  todayQuizTotal: number;
  todayQuizCorrect: number;
  unresolvedErrors: number;
  streakDays: number;
  settings: SettingsData;
  dbPath: string;
}

export interface QuizQuestion {
  wordId: number;
  word: string;
  phonetic: string;
  wordlist: string;
  rank: number;
  questionType: 'single' | 'multiple';
  options: ChoiceOption[];
  correctIds: string[];
  correctSummary: string;
  exampleEn: string;
  exampleZh: string;
}

export interface QuizGradeItem {
  wordId: number;
  word: string;
  correct: boolean;
  chosenMeaning: string;
  correctMeaning: string;
}

export interface ErrorLogItem {
  id: number;
  wordId: number;
  word: string;
  phonetic: string;
  wordlist: string;
  rank: number;
  sourceMode: string;
  chosenMeaning: string;
  correctMeaning: string;
  errorDate: string;
  createdAt: number;
  resolved: boolean;
}

export interface WordSearchItem {
  id: number;
  wordlist: string;
  rank: number;
  word: string;
  phonetic: string;
  definitions: PosDefinition[];
  exampleEn: string;
  exampleZh: string;
  state: string;
  reps: number;
  lapses: number;
  stability: number;
}

export interface CsvImportResult {
  inserted: number;
  updated: number;
  totalProcessed: number;
  totalWords: number;
}

export interface ProgressBucket {
  key: string;
  label: string;
  subLabel: string;
  newLearned: number;
  reviewed: number;
  totalStudied: number;
  errorCount: number;
  checksTotal: number;
  checksCorrect: number;
  accuracyPercent: number;
  goalMet: boolean;
}

export interface ProgressErrorWord {
  wordId: number;
  word: string;
  phonetic: string;
  wordlist: string;
  summaryMeaning: string;
  wrongCount: number;
  lastWrongAt: number;
  resolved: boolean;
}

export interface ProgressStats {
  period: ProgressPeriod;
  today: string;
  rangeStart: string;
  rangeEnd: string;
  dailyGoal: number;
  totalNewLearned: number;
  totalReviewed: number;
  totalStudied: number;
  totalErrors: number;
  totalChecks: number;
  totalCorrect: number;
  accuracyPercent: number;
  activeDays: number;
  goalMetDays: number;
  streakDays: number;
  totalWords: number;
  learnedWords: number;
  masteredWords: number;
  unresolvedErrors: number;
  buckets: ProgressBucket[];
  recentErrors: ProgressErrorWord[];
}

export interface SpeechEngineInfo {
  configuredMode: SpeechEngineMode;
  effectiveEngine: 'os_tts' | 'ipa_synth';
  effectiveLabel: string;
  osTtsAvailable: boolean;
  osTtsBackend: string;
  osTtsLabel: string;
  osTtsVoices: string[];
  statusText: string;
}

export interface NavigationIntent {
  seq: number;
  tab: NavTab;
  subTab?: 'errors' | 'words' | null;
  query?: string | null;
}
