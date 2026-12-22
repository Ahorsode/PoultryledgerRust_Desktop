// Port of `downloadCsv` in poultry-pms EggProductionHistoryPanel.tsx.

function csvCell(value: unknown) {
  const text = value == null ? "" : String(value);
  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

/** The rows as a CSV file, with a BOM so Excel reads it as UTF-8. */
export function buildCsv(header: string[], rows: unknown[][]): Uint8Array {
  const body = [header, ...rows].map((row) => row.map(csvCell).join(",")).join("\r\n");
  return new TextEncoder().encode("\uFEFF" + body);
}
