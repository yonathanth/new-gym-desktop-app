export function money(n: number): string {
  return `${n.toLocaleString(undefined, { maximumFractionDigits: 2 })} ETB`;
}

export function errorText(e: unknown, fallback: string): string {
  return (e as { message?: string })?.message || fallback;
}
