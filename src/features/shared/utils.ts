

export function errorMessage(value: unknown) {
  return value instanceof Error ? value.message : String(value);
}

export function afterNextPaint() {
  return new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  });
}
