import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Icon } from './icon';
import { Row } from './row';
import { Ruler } from './ruler';
import { Store } from './store';
import { addDays, clock, hm, longDate } from './time';

@Component({
  selector: 'app-day',
  imports: [Icon, Row, Ruler],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="heading">
      <div class="date">
        <button class="plain" [attr.aria-label]="t().previousDay" [title]="t().previousDay" (click)="go(-1)"><app-icon name="previous" /></button>
        <h1>{{ title() }}</h1>
        <button class="plain" [attr.aria-label]="t().nextDay" [title]="t().nextDay" (click)="go(1)"><app-icon name="next" /></button>
        @if (!isToday()) {
          <button (click)="store.openDay(store.today())">{{ t().today }}</button>
        }
      </div>
      <div class="figures">
        <label>
          <span>{{ t().started }}</span>
          <input #start [value]="workStart()" placeholder="–" autocomplete="off" (change)="set('set_work_start', start)" (keydown.enter)="start.blur()" />
        </label>
        <label>
          <span>{{ t().breakTime }}</span>
          <input #pause [value]="breakTime()" autocomplete="off" [readOnly]="onBreakHere()" (change)="set('set_break', pause)" (keydown.enter)="pause.blur()" />
        </label>
        <div class="worked">
          <span>{{ t().worked }}</span>
          <strong>{{ worked() }}</strong>
        </div>
      </div>
    </div>
    <app-ruler />

    @if (!isToday() || !used().length) {
      <p class="hint">{{ isToday() ? t().firstRow : t().otherDay }}</p>
    }
    <div class="ledger">
      @for (r of rows(); track r.key; let i = $index) {
        <app-row [day]="r.day" [position]="r.position" [number]="i + 1" [line]="r.line" [lead]="i === lead()" />
      }
    </div>
    <label class="check prefill">
      <input #fill type="checkbox" [checked]="store.state()?.prefill" (change)="store.run('set_prefill', { on: fill.checked })" />
      {{ t().prefill }}
    </label>
    @if (store.state()?.idleMinutes != null) {
      <label class="idle">
        {{ t().idleAsk }}
        <select #idle (change)="store.run('set_idle', { minutes: +idle.value })">
          @for (n of idleChoices(); track n) {
            <option [value]="n" [selected]="n === store.state()!.idleMinutes">{{ n ? t().minutes(n) : t().neverAsk }}</option>
          }
        </select>
      </label>
    }
  `,
})
export class DaySheet {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;

  protected readonly idleChoices = computed(() => {
    const now = this.store.state()?.idleMinutes ?? 0;
    return [...new Set([5, 10, 15, 30, now, 0])].sort((a, b) => (a || 999) - (b || 999));
  });

  protected readonly title = computed(() => longDate(this.store.viewDay(), this.store.lang()));
  protected readonly isToday = computed(() => this.store.viewDay() === this.store.today());

  protected readonly used = computed(() => {
    const active = this.store.state()?.running?.lineId ?? this.store.state()?.onBreak?.lineId;
    return (this.store.day()?.lines ?? []).filter((l) => l.projectId != null || l.note || l.seconds || l.id === active);
  });

  /** The rows in use and one blank row to add the next. */
  protected readonly rows = computed(() => {
    const day = this.store.day()?.day;
    if (!day) return [];
    const next = Math.max(-1, ...this.used().map((l) => l.position)) + 1;
    return [
      ...this.used().map((line) => ({ key: `${day}:${line.position}`, day, position: line.position, line })),
      { key: `${day}:${next}`, day, position: next, line: undefined },
    ];
  });

  /** With the clock off and nothing to continue, the first row's Start leads. */
  protected readonly lead = computed(() => {
    const s = this.store.state();
    return !s || s.running || s.onBreak || s.last ? -1 : 0;
  });

  protected readonly worked = computed(() => {
    const sheet = this.store.day();
    const live = this.store.state()?.running?.day === sheet?.day ? this.store.runningSeconds() : 0;
    return hm((sheet?.lines ?? []).reduce((sum, l) => sum + l.seconds, 0) + live);
  });
  protected readonly workStart = computed(() => {
    const sheet = this.store.day();
    return sheet?.workStart ?? (sheet?.segments.length ? clock(sheet.segments[0].start) : '');
  });
  protected readonly onBreakHere = computed(() => {
    const b = this.store.state()?.onBreak;
    return !!b && b.day === this.store.day()?.day;
  });
  protected readonly breakTime = computed(() => {
    const sheet = this.store.day();
    return hm((sheet?.breaks ?? []).reduce((sum, b) => sum + (b.end ?? this.store.now()) - b.start, sheet?.breakAdjust ?? 0));
  });

  protected go(n: number) {
    this.store.openDay(addDays(this.store.viewDay(), n));
  }

  protected async set(command: string, box: HTMLInputElement) {
    const text = box.value.trim() || (command === 'set_break' ? '0' : '');
    await this.store.run(command, { day: this.store.viewDay(), text });
    // Show the stored value, also when it was refused or did not change.
    box.value = command === 'set_break' ? this.breakTime() : this.workStart();
  }
}
