// Column offsets are zero-based in both the file reader and UI Automation.
export function letter(column: number) {
  let result = '';
  for (let n = column + 1; n > 0; n = Math.floor((n - 1) / 26))
    result = String.fromCharCode(65 + ((n - 1) % 26)) + result;
  return result;
}
