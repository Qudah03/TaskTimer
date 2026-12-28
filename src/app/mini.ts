import { ChangeDetectionStrategy, Component, computed, effect } from '@angular/core';
import { Clock } from './clock';
import { Icon } from './icon';

/** The clock as a small bar that stays on top of other windows. */
@Component({
  selector: 'app-mini',
  imports: [Icon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: 'main' },
  template: `
    <h1 class="sr">Stint</h1>
    <span class="figure" data-tauri-drag-region [title]="t().dragBar">{{ time() }}</span>
    <select #s [attr.aria-label]="t().chooseTask" [title]="current()?.name ?? ''" (change)="pick(s)">
      @if (!listed()) {
        <option value="" selected>{{ current()?.name ?? t().chooseTask }}</option>
      }
      @for (r of rows(); track r.position) {
        <option [value]="r.position" [selected]="r.position === current()?.position">{{ r.name }}</option>
      }
    </select>
    @switch (mode()) {
      @case ('running') {
        <button class="primary" [attr.aria-label]="t().pause" [title]="t().pause" (click)="store.run('pause_timer')"><app-icon name="pause" /></button>
        <button [attr.aria-label]="t().stop" [title]="t().stop" (click)="store.run('stop_timer')"><app-icon name="stop" /></button>
      }
      @case ('break') {
        <button class="primary" [attr.aria-label]="t().resume" [title]="t().resume" (click)="store.run('resume_timer')"><app-icon name="start" /></button>
        <button [attr.aria-label]="t().stop" [title]="t().stop" (click)="store.run('stop_timer')"><app-icon name="stop" /></button>
      }
      @default {
        @if (last(); as l) {
          <button class="primary" [attr.aria-label]="t().continueWith(store.name(l))" [title]="t().continue" (click)="resume(l.position)"><app-icon name="start" /></button>
        }
      }
    }
    <button class="plain" [attr.aria-label]="t().fullWindow" [title]="t().fullWindow" (click)="store.setMini(false)"><app-icon name="grow" /></button>
    <span class="sr" role="status">{{ says() }}</span>
  `,
})
export class Mini extends Clock {
  /** Today's rows, to start any of them from here. */
  protected readonly rows = computed(() => {
    const sheet = this.store.day();
    if (sheet?.day !== this.store.today()) return [];
    return sheet.lines
      .filter((l) => l.projectId != null)
      .map((l) => {
        const project = this.store.projectById().get(l.projectId!);
        const task = project?.tasks.find((x) => x.id === l.taskId)?.name ?? '';
        return { id: l.id, position: l.position, name: this.store.name({ project: project?.name ?? '', task }) };
      });
  });

  /** The row the clock is on, or was on last. */
  protected readonly current = computed(() => {
    const s = this.store.state();
    if (s?.onBreak) return this.rows().find((r) => r.id === s.onBreak!.lineId);
    const row = s?.running ?? s?.last;
    return row ? { position: row.position, name: this.store.name(row) } : undefined;
  });
  protected readonly listed = computed(() => this.rows().some((r) => r.position === this.current()?.position));

  constructor() {
    super();
    effect(() => {
      // The list belongs to today; work past midnight keeps its own day until it stops.
      if (this.mode() === 'off' && this.store.viewDay() !== this.store.today()) this.store.openDay(this.store.today());
    });
  }

  protected async pick(box: HTMLSelectElement) {
    if (box.value !== '') await this.resume(+box.value);
    // Show what is really running, also when starting was refused.
    box.value = this.listed() ? String(this.current()!.position) : '';
  }
}
