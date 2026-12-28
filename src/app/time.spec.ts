import { addDays, firstWeekday, hm, hms, presetRange } from './time';

describe('time', () => {
  it('formats durations, past a day and below zero', () => {
    expect(hms(3725)).toBe('01:02:05');
    expect(hms(90000)).toBe('25:00:00');
    expect(hms(-5)).toBe('00:00:00');
    expect(hm(3725)).toBe('01:02');
  });

  it('steps days across months, years and clock changes', () => {
    expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
    expect(addDays('2028-03-01', -1)).toBe('2028-02-29');
    expect(addDays('2026-03-28', 2)).toBe('2026-03-30');
  });

  it('finds week ranges for any first weekday', () => {
    // 28 December 2026 is a Monday.
    expect(presetRange('week', '2026-12-28', 1)).toEqual(['2026-12-28', '2027-01-03']);
    expect(presetRange('week', '2026-12-28', 7)).toEqual(['2026-12-27', '2027-01-02']);
    expect(presetRange('week', '2026-12-28', 6)).toEqual(['2026-12-26', '2027-01-01']);
    expect(presetRange('lastWeek', '2026-12-27', 1)).toEqual(['2026-12-14', '2026-12-20']);
  });

  it('finds month ranges', () => {
    expect(presetRange('month', '2027-02-10', 1)).toEqual(['2027-02-01', '2027-02-28']);
    expect(presetRange('lastMonth', '2027-01-31', 1)).toEqual(['2026-12-01', '2026-12-31']);
  });

  it('falls back when the locale is unusable', () => {
    expect(firstWeekday('not a locale!')).toBe(1);
  });
});
