import { vi, type TranslationDictionary } from "./vi";
import { en } from "./en";

export type SupportedLanguage = "vi" | "en";

export const dictionaries: Record<SupportedLanguage, TranslationDictionary> = {
  vi,
  en,
};

export function getDictionary(lang: SupportedLanguage): TranslationDictionary {
  return dictionaries[lang] ?? vi;
}

export type { TranslationDictionary };
