import { ChangeDetectionStrategy, Component, ElementRef, computed, effect, inject, viewChild } from '@angular/core';
import { DaySheet } from './day';
import { ImportPage } from './import';
import { Projects } from './projects';
import { Store, View } from './store';
import { Timesheet } from './timesheet';
import { clock, hm, hms, isoDate, longDate } from './time';

@Component({
  selector: 'app-root',
  imports: [DaySheet, Timesheet, Projects, ImportPage],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <header>
      <nav>
        @for (t of tabs; track t[0]) {
          <button [attr.aria-current]="store.view() === t[0] ? 'page' : null" (click)="store.view.set(t[0])">{{ t[1] }}</button>
        }
      </nav>
      @if (store.state()?.running; as r) {
        <button class="lamp" title="Go to this row" (click)="store.openDay(r.day)">
          <span class="num">{{ elapsed() }}</span>&ngsp;<bdi>{{ r.label }}</bdi>
        </button>
      } @else if (store.state()?.onBreak) {
        <span class="lamp off">On a break</span>
      }
    </header>
    <main>
      @switch (store.view()) {
        @case ('day') { <app-day /> }
        @case ('timesheet') { <app-timesheet /> }
        @case ('projects') { <app-projects /> }
        @case ('import') { <app-import /> }
      }
    </main>

    @if (store.error()) {
      <div class="toast" role="alert">{{ store.error() }} <button class="small" (click)="store.error.set('')">Close</button></div>
    }

    <dialog #gap (cancel)="$event.preventDefault()" aria-labelledby="gap-title">
      @if (gapText(); as g) {
        <h2 id="gap-title">Count the time you were away?</h2>
        <p>
          The timer for <strong><bdi>{{ g.label }}</bdi></strong> was on, but Stint was closed or the computer was asleep
          {{ g.when }}. That is {{ g.length }}.
        </p>
        <div class="buttons">
          <button (click)="store.run('resolve_gap', { keep: true })">Count it</button>
          <button class="primary" (click)="store.run('resolve_gap', { keep: false })">Leave it out</button>
        </div>
      }
    </dialog>
  `,
})
export class App {
  protected readonly store = inject(Store);
  protected readonly tabs: [View, string][] = [
    ['day', 'Day sheet'],
    ['timesheet', 'Timesheet'],
    ['projects', 'Projects'],
    ['import', 'Import'],
  ];
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('gap');

  protected readonly elapsed = computed(() => hms(this.store.runningTotal()));
  protected readonly gapText = computed(() => {
    const s = this.store.state();
    if (!s?.gap || !s.running) return null;
    const { start, end } = s.gap;
    const [a, b] = [start, end].map((t) => isoDate(new Date(t * 1000)));
    return {
      label: s.running.label,
      when: a === b ? `from ${clock(start)} to ${clock(end)}` : `from ${longDate(a)} ${clock(start)} to ${longDate(b)} ${clock(end)}`,
      length: `${hm(end - start)} hours`,
    };
  });

  constructor() {
    effect(() => {
      const dialog = this.dialog().nativeElement;
      const show = !!this.gapText();
      if (show && !dialog.open) dialog.showModal();
      if (!show && dialog.open) dialog.close();
    });
  }
}
