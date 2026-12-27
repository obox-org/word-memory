export type LocaleCode = 'zh-CN' | 'en-US';

export type NavTab = 'study' | 'quiz' | 'lexicon';

export type RevealMode = 'hidden' | 'pos' | 'full';

export type QuizMode = 'mixed' | 'single' | 'multiple';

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
  pet?: PetStateData;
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


export interface PetActionMeta {
  id: string;
  label: string;
  unlockLevel: number;
  unlocked: boolean;
}

export interface PetStateData {
  name: string;
  title: string;
  level: number;
  maxLevel: number;
  exp: number;
  currentLevelExp: number;
  nextLevelExp: number;
  progressPercent: number;
  mood: number;
  interactions: number;
  walkEnabled: boolean;
  posX: number | null;
  posY: number | null;
  unlockedActions: string[];
  actions: PetActionMeta[];
  unlockedDialogueCount: number;
}

export interface PetEventItem {
  id: number;
  eventType: string;
  message: string;
  action: string;
  expDelta: number;
  newLevel: number;
  createdAt: number;
}

export interface PetRewardResult {
  expDelta: number;
  leveledUp: boolean;
  oldLevel: number;
  newLevel: number;
  message: string;
  action: string;
  state: PetStateData;
}

export interface PetInteractResult {
  action: string;
  message: string;
  state: PetStateData;
}
