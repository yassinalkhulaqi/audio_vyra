/* AURIVO UI strings. No build step: loaded as a plain script before app.js. */
(function () {
  const dictionaries = {
    en: {
      app_title: 'AURIVO',
      transport: 'Transport',
      start: 'Start',
      stop: 'Stop',
      input: 'Input',
      output: 'Output',
      gain_db: 'Gain dB',
      spectrum: 'Spectrum',
      peak_decay: 'Peak decay',
      scale: 'Scale',
      configuration: 'Configuration',
      session_state: 'Session state',
      audio_health: 'Audio health',
      recorder: 'Recorder',
      presets: 'Presets',
      effects: 'Effects (enable / bypass)',
      effect_chain: 'Effect chain',
      language: 'Language',
      skip_to_main: 'Skip to main controls'
    },
    fr: {
      app_title: 'AURIVO',
      transport: 'Lecture',
      start: 'Démarrer',
      stop: 'Arrêter',
      input: 'Entrée',
      output: 'Sortie',
      gain_db: 'Gain dB',
      spectrum: 'Spectre',
      peak_decay: 'Décroissance du pic',
      scale: 'Échelle',
      configuration: 'Configuration',
      session_state: 'État de session',
      audio_health: 'Santé audio',
      recorder: 'Enregistreur',
      presets: 'Préréglages',
      effects: 'Effets (activer / contourner)',
      effect_chain: 'Chaîne d’effets',
      language: 'Langue',
      skip_to_main: 'Aller aux commandes principales'
    }
  };

  const STORAGE_KEY = 'aurivo.locale';

  function locale() {
    let saved = null;
    try { saved = localStorage.getItem(STORAGE_KEY); } catch (_) { /* storage disabled */ }
    return dictionaries[saved] ? saved : 'en';
  }

  function apply(next) {
    const lang = next && dictionaries[next] ? next : locale();
    const dict = dictionaries[lang];
    document.documentElement.lang = lang;
    document.querySelectorAll('[data-i18n]').forEach((node) => {
      const key = node.getAttribute('data-i18n');
      const value = dict[key] || dictionaries.en[key];
      if (value !== undefined) node.textContent = value;
    });
    document.querySelectorAll('[data-i18n-aria]').forEach((node) => {
      const key = node.getAttribute('data-i18n-aria');
      const value = dict[key] || dictionaries.en[key];
      if (value !== undefined) node.setAttribute('aria-label', value);
    });
    try { localStorage.setItem(STORAGE_KEY, lang); } catch (_) { /* storage disabled */ }
    return lang;
  }

  window.AURIVO_I18N = {
    locales: Object.keys(dictionaries),
    locale,
    apply,
    text: (key, lang) => (dictionaries[lang || locale()] || dictionaries.en)[key] || key
  };
})();
