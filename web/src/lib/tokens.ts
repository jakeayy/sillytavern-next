/**
 * Cheap token estimate. Exact counts depend on the model's tokenizer; this
 * errs slightly high so the context budget is not exceeded.
 */
export function estimateTokens(text: string): number {
  if (!text) return 0;
  let ascii = 0;
  let other = 0;
  for (let i = 0; i < text.length; i++) {
    if (text.charCodeAt(i) < 128) ascii++;
    else other++;
  }
  return Math.ceil(ascii / 3.6 + other / 1.5) + 1;
}
