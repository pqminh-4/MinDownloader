import { getDictionary, type SupportedLanguage, type TranslationDictionary } from "../i18n";
import { useStudioStore } from "../stores/useStudioStore";

export function useI18n(): {
  lang: SupportedLanguage;
  t: TranslationDictionary;
  setLanguage: (lang: SupportedLanguage) => Promise<void>;
} {
  const lang = useStudioStore((s) => s.settings.language);
  const setLanguage = useStudioStore((s) => s.setLanguage);
  return {
    lang,
    t: getDictionary(lang),
    setLanguage,
  };
}
