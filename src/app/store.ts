import { Injectable, computed, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { dictionary } from './i18n';
import { Lang, hm, isoDate } from './time';

export interface Running {
  lineId: number;
  day: string;
  position: number;
  start: number;
  seconds: number;
  project: string;
  task: string;
}
export interface AppState {
  today: string;
  running: Running | null;
  onBreak: { lineId: number | null; day: string; start: number } | null;
  gap: { start: number; end: number; idle: boolean } | null;
  last: { position: number; project: string; task: string } | null;
  prefill: boolean;
  idleMinutes: number | null;
  lang: Lang | null;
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
  color == null || color > 6 ? 'var(--series-none)' : `var(--series-${color + 1})`;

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
  /** The window is shrunk to the widget in the corner. */
  readonly mini = signal(false);
  /** What is behind the widget shines through. */
  readonly glass = signal(false);
  /** Goes up whenever recorded data changed, so open reports reload. */
  readonly revision = signal(0);

  readonly lang = computed<Lang>(() => this.state()?.lang ?? 'en');
  readonly t = computed(() => dictionary(this.lang()));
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
    this.launch();
    listen('changed', () => this.refresh());
    setInterval(() => this.tick(), 250);
    document.addEventListener('visibilitychange', () => this.tick());
  }

  private async launch() {
    await this.refresh();
    // Without a state there is nothing to show, so keep trying.
    while (!this.state()) {
      await new Promise((done) => setTimeout(done, 2000));
      await this.refresh();
      if (this.state()) this.error.set('');
    }
    // First launch: follow the computer's language.
    if (!this.state()!.lang) this.setLang(navigator.language.startsWith('de') ? 'de' : 'en');
  }

  setLang(lang: Lang) {
    return this.run('set_lang', { lang });
  }

  async setMini(on: boolean) {
    try {
      const zoom = window.devicePixelRatio / (await getCurrentWindow().scaleFactor());
      this.glass.set(await invoke<boolean>('set_mini', { on, zoom }));
      this.mini.set(on);
      document.documentElement.classList.toggle('mini', on);
    } catch (e) {
      this.fail(e);
    }
  }

  name(of: { project: string; task: string }) {
    return [of.project || this.t().noProject, of.task].filter(Boolean).join(', ');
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
    const title = r ? `${hm(this.runningTotal())} ${this.name(r)}` : this.state()?.onBreak ? this.t().saysBreak : 'Stint';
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
      document.documentElement.lang = state.lang ?? 'en';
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
    if (!this.state()) return;
    this.errorTimer = window.setTimeout(() => this.error.set(''), 8000);
  }

  openDay(day: string) {
    if (!/^\d{4}-\d\d-\d\d$/.test(day)) return;
    this.viewDay.set(day);
    this.view.set('day');
    this.refresh();
  }
}
