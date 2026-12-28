import { Injectable, computed, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { hm, isoDate } from './time';

export interface Running {
  lineId: number;
  day: string;
  position: number;
  start: number;
  seconds: number;
  label: string;
}
export interface AppState {
  today: string;
  running: Running | null;
  onBreak: { lineId: number | null; day: string; start: number } | null;
  gap: { start: number; end: number } | null;
  rows: number;
  prefill: boolean;
}
export interface Line {
  id: number;
  position: number;
  projectId: number | null;
  taskId: number | null;
  note: string;
  seconds: number;
  taskTotal: number;
}
export interface Segment {
  lineId: number;
  start: number;
  end: number | null;
}
export interface Day {
  day: string;
  lines: Line[];
  segments: Segment[];
  breaks: Segment[];
  breakAdjust: number;
  workStart: string | null;
}
export interface Task {
  id: number;
  name: string;
  archived: boolean;
  seconds: number;
}
export interface Project extends Task {
  color: number | null;
  tasks: Task[];
}
export interface Entry {
  id: number;
  day: string;
  projectId: number | null;
  project: string;
  color: number | null;
  taskId: number | null;
  task: string;
  note: string;
  seconds: number;
  firstStart: number | null;
  lastEnd: number | null;
  running: boolean;
}

export type View = 'day' | 'timesheet' | 'projects' | 'import';

export const swatch = (color: number | null | undefined) =>
  color == null ? 'var(--series-none)' : `var(--series-${color + 1})`;

@Injectable({ providedIn: 'root' })
export class Store {
  readonly view = signal<View>('day');
  readonly now = signal(Math.floor(Date.now() / 1000));
  readonly today = signal(isoDate(new Date()));
  readonly viewDay = signal(this.today());
  readonly state = signal<AppState | null>(null);
  readonly day = signal<Day | null>(null);
  readonly projects = signal<Project[]>([]);
  readonly error = signal('');
  /** Goes up whenever recorded data changed, so open reports reload. */
  readonly revision = signal(0);

  readonly projectById = computed(() => new Map(this.projects().map((p) => [p.id, p])));
  readonly runningSeconds = computed(() => {
    const r = this.state()?.running;
    return r ? Math.max(0, this.now() - r.start) : 0;
  });

  /** Everything on the running row today, as the row itself shows it. */
  readonly runningTotal = computed(() => (this.state()?.running?.seconds ?? 0) + this.runningSeconds());

  private errorTimer = 0;
  private title = '';

  constructor() {
    this.refresh();
    listen('changed', () => this.refresh());
    setInterval(() => this.tick(), 250);
    document.addEventListener('visibilitychange', () => this.tick());
  }

  private tick() {
    const now = new Date();
    this.now.set(Math.floor(now.getTime() / 1000));
    const today = isoDate(now);
    if (today !== this.today()) {
      // Work that runs past midnight stays on the sheet it started on.
      const s = this.state();
      if (this.viewDay() === this.today() && !s?.running && !s?.onBreak) this.viewDay.set(today);
      this.today.set(today);
      this.refresh();
    }
    const r = this.state()?.running;
    const title = r ? `${hm(this.runningTotal())} ${r.label}` : this.state()?.onBreak ? 'On a break' : 'Stint';
    if (title !== this.title) {
      this.title = title;
      getCurrentWindow().setTitle(title);
    }
  }

  async refresh() {
    try {
      const day = this.viewDay();
      // The day first: opening today's sheet may fill it in.
      const sheet = await invoke<Day>('get_day', { day });
      const [state, projects] = await Promise.all([
        invoke<AppState>('get_state'),
        invoke<Project[]>('get_projects'),
      ]);
      if (day !== this.viewDay()) return;
      this.now.set(Math.floor(Date.now() / 1000));
      this.day.set(sheet);
      this.state.set(state);
      this.projects.set(projects);
      this.revision.update((n) => n + 1);
    } catch (e) {
      this.fail(e);
    }
  }

  /** Runs a command and reloads. Resolves to undefined if it failed. */
  async run<T = null>(command: string, args: Record<string, unknown> = {}): Promise<T | undefined> {
    try {
      const result = await invoke<T>(command, args);
      await this.refresh();
      return result;
    } catch (e) {
      this.fail(e);
      return undefined;
    }
  }

  fail(e: unknown) {
    this.error.set(String(e));
    clearTimeout(this.errorTimer);
    this.errorTimer = window.setTimeout(() => this.error.set(''), 8000);
  }

  openDay(day: string) {
    if (!/^\d{4}-\d\d-\d\d$/.test(day)) return;
    this.viewDay.set(day);
    this.view.set('day');
    this.refresh();
  }
}
