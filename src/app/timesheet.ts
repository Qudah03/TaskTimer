import { ChangeDetectionStrategy, Component, computed, effect, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { Entry, Store, swatch } from './store';
import { Preset, clock, firstWeekday, hm, longDate, presetRange } from './time';

@Component({
  selector: 'app-timesheet',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="bar">
      <select #p aria-label="Period" (change)="usePreset(p.value)">
        @for (x of presets; track x[0]) {
          <option [value]="x[0]" [selected]="x[0] === preset()">{{ x[1] }}</option>
        }
      </select>
      <label>From <input #a type="date" [value]="from()" (change)="custom(a.value, to())" /></label>
      <label>to <input #b type="date" [value]="to()" (change)="custom(from(), b.value)" /></label>
      <span class="push"></span>
      <button [disabled]="!entries().length" (click)="exportAs('xlsx')">Export Excel</button>
      <button [disabled]="!entries().length" (click)="exportAs('csv')">Export CSV</button>
    </div>
    @if (message()) {
      <p class="done" role="status">{{ message() }}</p>
    }

    @if (entries().length) {
      <div class="report">
        <section class="totals" aria-label="Totals by project">
          <h2>{{ hours(total()) }} in total</h2>
          @for (p of totals(); track p.name) {
            <div class="project">
              <div class="line"><strong><bdi>{{ p.name || 'No project' }}</bdi></strong><span>{{ hours(p.seconds) }}</span></div>
              <div class="meter"><span [style.width.%]="(p.seconds / totals()[0].seconds) * 100" [style.background]="tint(p.color)"></span></div>
              @for (t of p.tasks; track t.name) {
                <div class="line task"><bdi>{{ t.name || 'No task' }}</bdi><span>{{ hours(t.seconds) }}</span></div>
              }
            </div>
          }
        </section>
        <section class="entries" aria-label="Entries">
          @for (d of days(); track d.day) {
            <h3>
              <button class="link" title="Open this day to edit it" (click)="store.openDay(d.day)">{{ date(d.day) }}</button>
              <span>{{ hours(d.seconds) }}</span>
            </h3>
            @for (x of d.entries; track x.id) {
              <article>
                <span class="swatch" [style.background]="tint(x.color)"></span>
                <div>
                  <bdi>{{ x.project || 'No project' }}</bdi>@if (x.task) {<span class="quiet">, <bdi>{{ x.task }}</bdi></span>}
                  @if (x.note) {
                    <p dir="auto">{{ x.note }}</p>
                  }
                </div>
                <span class="quiet">{{ x.firstStart ? time(x.firstStart) + ' to ' + (x.running ? 'now' : time(x.lastEnd!)) : '' }}</span>
                <span class="num">{{ hours(live(x)) }}</span>
                <button class="small" [class.danger]="asking() === x.id" [disabled]="x.running" (click)="remove(x.id)" (blur)="asking.set(0)">
                  {{ asking() === x.id ? 'Confirm' : 'Delete' }}
                </button>
              </article>
            }
          }
        </section>
      </div>
    } @else {
      <p class="blank">No hours between these dates. Start a timer on the day sheet, or import a file.</p>
    }
  `,
})
export class Timesheet {
  protected readonly store = inject(Store);
  protected readonly presets: [Preset | '', string][] = [
    ['week', 'This week'],
    ['lastWeek', 'Last week'],
    ['month', 'This month'],
    ['lastMonth', 'Last month'],
    ['', 'Other dates'],
  ];
  protected readonly preset = signal<Preset | ''>('week');
  protected readonly from = signal('');
  protected readonly to = signal('');
  protected readonly entries = signal<Entry[]>([]);
  protected readonly loadedAt = signal(0);
  protected readonly asking = signal(0);
  protected readonly message = signal('');
  protected readonly tint = swatch;
  protected readonly hours = hm;
  protected readonly time = clock;
  protected readonly date = longDate;

  protected readonly live = (x: Entry) => x.seconds + (x.running ? Math.max(0, this.store.now() - this.loadedAt()) : 0);
  protected readonly total = computed(() => this.entries().reduce((n, x) => n + this.live(x), 0));
  protected readonly days = computed(() => {
    const days: { day: string; seconds: number; entries: Entry[] }[] = [];
    for (const x of this.entries()) {
      if (days.at(-1)?.day !== x.day) days.push({ day: x.day, seconds: 0, entries: [] });
      days.at(-1)!.entries.push(x);
      days.at(-1)!.seconds += this.live(x);
    }
    return days.reverse();
  });
  protected readonly totals = computed(() => {
    const projects = new Map<number | null, { name: string; color: number | null; seconds: number; tasks: Map<number | null, { name: string; seconds: number }> }>();
    for (const x of this.entries()) {
      const p = projects.get(x.projectId) ?? { name: x.project, color: x.color, seconds: 0, tasks: new Map() };
      const t = p.tasks.get(x.taskId) ?? { name: x.task, seconds: 0 };
      p.seconds += this.live(x);
      t.seconds += this.live(x);
      p.tasks.set(x.taskId, t);
      projects.set(x.projectId, p);
    }
    const most = (a: { seconds: number }, b: { seconds: number }) => b.seconds - a.seconds;
    return [...projects.values()].sort(most).map((p) => ({ ...p, tasks: [...p.tasks.values()].sort(most) }));
  });

  constructor() {
    this.usePreset('week');
    effect(() => {
      this.store.revision();
      this.load(this.from(), this.to());
    });
  }

  private async load(from: string, to: string) {
    try {
      const got = await invoke<Entry[]>('get_entries', { from, to });
      if (from !== this.from() || to !== this.to()) return;
      this.loadedAt.set(Math.floor(Date.now() / 1000));
      this.entries.set(got);
    } catch (e) {
      this.store.fail(e);
    }
  }

  protected usePreset(value: string) {
    this.preset.set(value as Preset | '');
    if (!value) return;
    const [from, to] = presetRange(value as Preset, this.store.today(), firstWeekday());
    this.from.set(from);
    this.to.set(to);
  }

  protected custom(from: string, to: string) {
    if (!from || !to) return;
    this.preset.set('');
    this.from.set(from <= to ? from : to);
    this.to.set(from <= to ? to : from);
  }

  protected remove(id: number) {
    if (this.asking() !== id) return this.asking.set(id);
    this.asking.set(0);
    this.store.run('delete_line', { id });
  }

  protected async exportAs(ext: 'csv' | 'xlsx') {
    this.message.set('');
    try {
      const path = await save({
        defaultPath: `Hours ${this.from()} to ${this.to()}.${ext}`,
        filters: [{ name: ext === 'csv' ? 'CSV' : 'Excel workbook', extensions: [ext] }],
      });
      if (!path) return;
      await invoke('export_entries', { path, from: this.from(), to: this.to() });
      this.message.set(`Exported to ${path}`);
    } catch (e) {
      this.store.fail(e);
    }
  }
}
