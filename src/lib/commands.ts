import type { ThreadKind } from '@contracts/index';

const MNEMONICS = new Set([
  'DATASET',
  'DES',
  'FA',
  'CP',
  'VS',
  'CYCLE',
  'CONC',
  'COVERAGE',
  'REPORT',
  'DOC',
  'CHECK', 'RECON', 'SOURCES', 'TRACE', 'FRESH', 'DIFF', 'WHY', 'VERIFY',
]);

export interface CommandPreview {
  command: string;
  translated: boolean;
  mode: 'command' | 'view';
}

export function toCommandPreview(
  input: string,
  scope: string,
  threadKind?: ThreadKind,
): CommandPreview {
  const normalized = input.trim().replace(/\s+/g, ' ');
  if (!normalized) return { command: '', translated: false, mode: 'command' };

  const firstSegment = normalized.split('|', 1)[0].trim();
  const tokens = firstSegment.split(' ').map((token) => token.toUpperCase());
  if (tokens.length >= 2 && (MNEMONICS.has(tokens[0]) || MNEMONICS.has(tokens[1]))) {
    return { command: normalized, translated: false, mode: 'command' };
  }

  if (threadKind === 'view') {
    return { command: normalized, translated: true, mode: 'view' };
  }

  const subject = terminalSymbol(scope);
  const intent = normalized.toLocaleLowerCase();
  let mnemonic = 'DES';
  if (/\b(financial|revenue|income|margin|balance|cash flow|earnings)\b/u.test(intent)) {
    mnemonic = 'FA';
  } else if (/\b(circular|cycle|round.?trip)\w*\b/u.test(intent)) {
    mnemonic = 'CYCLE';
  } else if (/\b(concentration|depend|dependent|dependency)\w*\b/u.test(intent)) {
    mnemonic = 'CONC';
  } else if (/\b(counterpart|customer|supplier|relationship)\w*\b/u.test(intent)) {
    mnemonic = 'CP';
  } else if (/\b(coverage|missing|blind spot)\w*\b/u.test(intent)) {
    mnemonic = 'COVERAGE';
  } else if (/\b(report|surveillance|findings?)\b/u.test(intent)) {
    mnemonic = 'REPORT';
  }
  return { command: `${subject} ${mnemonic}`, translated: true, mode: 'command' };
}

export function terminalSymbol(value: string) {
  if (/^(SEC|LEI|FX|ETIMAD|SANCTIONS):[a-z0-9_.\/-]+$/iu.test(value.trim())) return value.trim().toUpperCase();
  return value
    .trim()
    .toLocaleUpperCase()
    .replace(/[^\p{L}\p{N}_.-]+/gu, '_')
    .replace(/^_+|_+$/g, '');
}
