/** Handle standalone greetings even when no model is available. */
export function localGreeting(input: string): string | null {
  const text = input.trim().toLowerCase().replace(/[\s,.!?:;…]+/g, ' ').trim();
  const withoutName = text.replace(/^(джарвис|jarvis|жарвис|дарвис)\s+/, '').replace(/\s+(джарвис|jarvis|жарвис|дарвис)$/, '');
  if (/^(привет|здравствуй|здравствуйте|доброе утро|добрый день|добрый вечер|хай|салам)$/.test(withoutName)) {
    return 'Здравствуйте, сэр! Чем могу помочь?';
  }
  if (/^(hello|hi|hey|good morning|good afternoon|good evening)$/.test(withoutName)) {
    return 'Hello, sir! How can I help?';
  }
  return null;
}
