const RELATIVE_RE = /^in\s+(\d+)\s*([smhd])$/i;
const ABSOLUTE_RE = /^at\s+(\d{1,2}):(\d{2})$/i;

export function parseScheduleTime(input: string): number | null {
  const trimmed = input.trim().replace(/\s+/g, " ");
  if (!trimmed) return null;

  const relMatch = trimmed.match(RELATIVE_RE);
  if (relMatch && relMatch[1] && relMatch[2]) {
    const amount = parseInt(relMatch[1], 10);
    if (amount <= 0) return null;
    const unit = relMatch[2].toLowerCase();
    const multipliers: Record<string, number> = {
      s: 1_000,
      m: 60_000,
      h: 3_600_000,
      d: 86_400_000,
    };
    return Date.now() + amount * (multipliers[unit] ?? 0);
  }

  const absMatch = trimmed.match(ABSOLUTE_RE);
  if (absMatch && absMatch[1] && absMatch[2]) {
    const hours = parseInt(absMatch[1], 10);
    const minutes = parseInt(absMatch[2], 10);
    if (hours > 23 || minutes > 59) return null;

    const now = new Date();
    const target = new Date(now);
    target.setHours(hours, minutes, 0, 0);

    if (target.getTime() <= now.getTime()) {
      target.setDate(target.getDate() + 1);
    }
    return target.getTime();
  }

  return null;
}
