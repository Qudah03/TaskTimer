import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Row } from './row';
import { Store } from './store';
import { Timeline } from './timeline';
import { addDays, clock, hm, longDate } from './time';

@Component({
  selector: 'app-day',
  imports: [Row, Timeline],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="bar">
      <button class="icon" aria-label="Previous day" (click)="go(-1)">‹</button>
      <h1>{{ title() }}</h1>
      <button class="icon" aria-label="Next day" (click)="go(1)">›</button>
      @if (!isToday()) {
        <button (click)="store.openDay(store.today())">Back to today</button>
        <span class="quiet">Type hours straight into the time boxes</span>
      }
    </div>

    <div class="rows">
      @for (r of rows(); track r.key) {
        <app-row [day]="r.day" [position]="r.position" [line]="r.line" />
      }
    </div>

    <footer>
      <app-timeline />
      <div class="figures">
        <div class="figure">
          <span>Worked</span><strong>{{ worked() }}</strong>
        </div>
        <label class="figure">
          <span>Started</span>
          <input #start [value]="workStart()" placeholder="–" autocomplete="off" (change)="set('set_work_start', start)" (keydown.enter)="start.blur()" />
        </label>
        <label class="figure">
          <span>Break</span>
          <input #pause [value]="breakTime()" autocomplete="off" [readOnly]="onBreakHere()" (change)="set('set_break', pause)" (keydown.enter)="pause.blur()" />
        </label>
        <div class="options">
          <label>Rows
            <select #count (change)="store.run('set_rows', { rows: +count.value })">
              @for (n of counts; track n) {
                <option [value]="n" [selected]="n === store.state()?.rows">{{ n }}</option>
              }
            </select>
          </label>
          <label class="check" title="Copies the projects and tasks of the last day you used, without notes or time">
            <input #fill type="checkbox" [checked]="store.state()?.prefill" (change)="store.run('set_prefill', { on: fill.checked })" />
            Start each day with the last day's tasks
          </label>
        </div>
        <div class="controls">
          @if (store.state()?.onBreak) {
            <button class="primary" (click)="store.run('resume_timer')">Resume</button>
          } @else {
            <button [disabled]="!store.state()?.running" (click)="store.run('pause_timer')">Pause</button>
          }
          <button [disabled]="!store.state()?.running && !store.state()?.onBreak" (click)="store.run('stop_timer')">Stop</button>
        </div>
      </div>
    </footer>
  `,
})
export class DaySheet {
  protected readonly store = inject(Store);
  protected readonly counts = Array.from({ length: 20 }, (_, i) => i + 1);

  protected readonly title = computed(() => longDate(this.store.viewDay()));
  protected readonly isToday = computed(() => this.store.viewDay() === this.store.today());

  protected readonly rows = computed(() => {
    const sheet = this.store.day();
    if (!sheet) return [];
    const byPosition = new Map(sheet.lines.map((l) => [l.position, l]));
    const last = Math.max(-1, ...sheet.lines.filter((l) => l.projectId != null || l.note || l.seconds).map((l) => l.position));
    const running = this.store.state()?.running;
    const live = running?.day === sheet.day ? running.position : -1;
    const n = Math.max(this.store.state()?.rows ?? 7, last + 1, live + 1);
    return Array.from({ length: n }, (_, position) => ({
      key: `${sheet.day}:${position}`,
      day: sheet.day,
      position,
      line: byPosition.get(position),
    }));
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
