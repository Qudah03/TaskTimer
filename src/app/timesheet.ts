import { ChangeDetectionStrategy, Component, ElementRef, computed, effect, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { Icon } from './icon';
import { Entry, Store, swatch } from './store';
import { Preset, clock, firstWeekday, hm, longDate, presetRange, shortDate } from './time';

@Component({
  selector: 'app-timesheet',
  imports: [Icon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="sr">{{ t().timesheet }}</h1>
    <div class="heading">
      <div class="fields">
        <label>
          <span>{{ t().period }}</span>
          <select #p (change)="usePreset(p.value)">
            @for (x of presets; track x) {
              <option [value]="x" [selected]="x === preset()">{{ t()[x || 'otherDates'] }}</option>
            }
          </select>
        </label>
        @if (preset()) {
          <p class="range">{{ short(from(), store.lang()) }} – {{ short(to(), store.lang()) }}</p>
        } @else {
          <label><span>{{ t().from }}</span><input #a type="date" [value]="from()" (change)="custom(a.value, to())" /></label>
          <label><span>{{ t().to }}</span><input #b type="date" [value]="to()" (change)="custom(from(), b.value)" /></label>
        }
      </div>
      <div class="actions">
        <button [disabled]="!entries().length" (click)="exportAs('csv')">{{ t().exportCsv }}</button>
        <button class="primary" [disabled]="!entries().length" (click)="exportAs('xlsx')"><app-icon name="export" />{{ t().exportExcel }}</button>
      </div>
    </div>
    @if (message()) {
      <p class="done" role="status"><app-icon name="check" />{{ message() }}</p>
    }

    @if (entries().length) {
      <div class="report">
        <section class="totals" aria-labelledby="by-project">
          <h2 id="by-project">{{ t().byProject }}</h2>
          <div class="line sum"><span>{{ t().total }}</span><strong>{{ hours(total()) }}</strong></div>
          @for (p of totals(); track p.id) {
            <div class="group">
              <div class="line"><strong>{{ p.name || t().noProject }}</strong><strong>{{ hours(p.seconds) }}</strong></div>
              <div class="meter"><span [style.width.%]="(p.seconds / totals()[0].seconds) * 100" [style.background]="tint(p.color)"></span></div>
              @for (x of p.tasks; track x.id) {
                <div class="line quiet"><span>{{ x.name || t().noTask }}</span><span>{{ hours(x.seconds) }}</span></div>
              }
            </div>
          }
        </section>
        <section class="entries" aria-labelledby="by-day">
          <h2 id="by-day">{{ t().byDay }}</h2>
          @for (d of days(); track d.day) {
            <h3>
              <button class="link" [title]="t().editDay" (click)="store.openDay(d.day)">{{ date(d.day, store.lang()) }}</button>
              <span>{{ hours(d.seconds) }}</span>
            </h3>
            @for (x of d.entries; track x.id) {
              <article>
                <span class="swatch" [style.background]="tint(x.color)"></span>
                <div class="about">
                  {{ x.project || t().noProject }}@if (x.task) {<span class="quiet">, {{ x.task }}</span>}
                  @if (x.note) {
                    <p>{{ x.note }}</p>
                  }
                </div>
                <span class="when quiet">{{ x.firstStart ? time(x.firstStart) + ' – ' + (x.running ? t().now : time(x.lastEnd!)) : '' }}</span>
                <span class="num">{{ hours(live(x)) }}</span>
                @if (asking() === x.id) {
                  <button class="danger" (click)="remove(x.id)" (blur)="asking.set(0)">{{ t().confirmDelete }}</button>
                } @else {
                  <button class="plain" [attr.aria-label]="t().delete" [title]="t().delete" [disabled]="x.running" (click)="ask(x.id, $event)"><app-icon name="delete" /></button>
                }
              </article>
            }
          }
        </section>
      </div>
    } @else {
      <div class="blank-state">
        <h2>{{ t().noHours }}</h2>
        <p>{{ t().noHoursHint }}</p>
      </div>
    }
  `,
})
export class Timesheet {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  protected readonly presets: (Preset | '')[] = ['week', 'lastWeek', 'month', 'lastMonth', ''];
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
  protected readonly short = shortDate;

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
    const projects = new Map<number | null, { id: number | null; name: string; color: number | null; seconds: number; tasks: Map<number | null, { id: number | null; name: string; seconds: number }> }>();
    for (const x of this.entries()) {
      const p = projects.get(x.projectId) ?? { id: x.projectId, name: x.project, color: x.color, seconds: 0, tasks: new Map() };
      const t = p.tasks.get(x.taskId) ?? { id: x.taskId, name: x.task, seconds: 0 };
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
    this.asking.set(0);
    this.store.run('delete_line', { id });
  }

  protected ask(id: number, event: Event) {
    this.asking.set(id);
    // The button is replaced by the question, so move focus to it.
    event.preventDefault();
    setTimeout(() => this.host.nativeElement.querySelector<HTMLElement>('.danger')?.focus());
  }

  protected async exportAs(ext: 'csv' | 'xlsx') {
    this.message.set('');
    try {
      const path = await save({
        defaultPath: `${this.t().exportName(this.from(), this.to())}.${ext}`,
        filters: [{ name: ext === 'csv' ? 'CSV' : this.t().excelFile, extensions: [ext] }],
      });
      if (!path) return;
      await invoke('export_entries', { path, from: this.from(), to: this.to() });
      this.message.set(this.t().exported(path));
    } catch (e) {
      this.store.fail(e);
    }
  }
}
