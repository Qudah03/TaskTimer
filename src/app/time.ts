/** Dates are 'YYYY-MM-DD' strings; instants and durations are whole seconds. */

const pad = (n: number) => String(n).padStart(2, '0');

export function hms(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  return `${Math.floor(s / 3600)}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}`;
}

export function hm(seconds: number): string {
  return hms(seconds).slice(0, -3);
}

export function isoDate(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function clock(instant: number): string {
  const d = new Date(instant * 1000);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

const utc = (day: string) => new Date(day + 'T00:00:00Z');

export function addDays(day: string, n: number): string {
  const d = utc(day);
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}

export type Lang = 'en' | 'de';

export function longDate(day: string, lang: Lang): string {
  return utc(day).toLocaleDateString(lang === 'de' ? 'de-DE' : 'en-GB', {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    // The year only when it isn't this one.
    year: day.startsWith(String(new Date().getFullYear())) ? undefined : 'numeric',
    timeZone: 'UTC',
  });
}

export function shortDate(day: string, lang: Lang): string {
  return utc(day).toLocaleDateString(lang === 'de' ? 'de-DE' : 'en-GB', {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    timeZone: 'UTC',
  });
}

/** 1 = Monday … 7 = Sunday, from the computer's region. */
export function firstWeekday(locale = navigator.language): number {
  try {
    const l = new Intl.Locale(locale) as Intl.Locale & {
      getWeekInfo?: () => { firstDay: number };
      weekInfo?: { firstDay: number };
    };
    return (l.getWeekInfo?.() ?? l.weekInfo)?.firstDay ?? 1;
  } catch {
    return 1;
  }
}

export type Preset = 'week' | 'lastWeek' | 'month' | 'lastMonth';

export function presetRange(preset: Preset, today: string, weekStart: number): [string, string] {
  if (preset === 'week' || preset === 'lastWeek') {
    const weekday = utc(today).getUTCDay() || 7;
    const start = addDays(today, -((weekday - weekStart + 7) % 7) - (preset === 'lastWeek' ? 7 : 0));
    return [start, addDays(start, 6)];
  }
  const first = today.slice(0, 8) + '01';
  if (preset === 'lastMonth') {
    const end = addDays(first, -1);
    return [end.slice(0, 8) + '01', end];
  }
  return [first, addDays(addDays(first, 31).slice(0, 8) + '01', -1)];
}
