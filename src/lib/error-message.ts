export function errorMessage(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}
