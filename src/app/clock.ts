import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Icon } from './icon';
import { Store } from './store';
import { hms } from './time';

/** The band under the tabs: what the clock is doing, and the only place to pause or stop it. */
@Component({
  selector: 'app-clock',
  imports: [Icon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { '[class]': 'mode()', role: 'region', '[attr.aria-label]': 't().clock' },
  template: `
    <div class="inner">
      @switch (mode()) {
        @case ('running') {
          <span class="figure">{{ time() }}</span>
          <button class="what" [title]="t().goToRow" (click)="store.openDay(running()!.day)">
            <strong>{{ running()!.project || t().noProject }}</strong>
            <span>{{ running()!.task }}</span>
          </button>
          <button class="primary" (click)="store.run('pause_timer')"><app-icon name="pause" /><span>{{ t().pause }}</span></button>
          <button (click)="store.run('stop_timer')"><app-icon name="stop" /><span>{{ t().stop }}</span></button>
        }
        @case ('break') {
          <span class="figure">{{ time() }}</span>
          <div class="what"><strong>{{ t().onBreak }}</strong></div>
          <button class="primary" (click)="store.run('resume_timer')"><app-icon name="start" /><span>{{ t().resume }}</span></button>
          <button (click)="store.run('stop_timer')"><app-icon name="stop" /><span>{{ t().stop }}</span></button>
        }
        @default {
          <div class="what">
            <strong>{{ t().clockOff }}</strong>
            <span>{{ last() ? store.name(last()!) : store.view() === 'day' ? '' : t().clockHint }}</span>
          </div>
          @if (last(); as l) {
            <button class="primary" [attr.aria-label]="t().continueWith(store.name(l))" (click)="resume(l.position)">
              <app-icon name="start" /><span>{{ t().continue }}</span>
            </button>
          }
        }
      }
    </div>
    <span class="sr" role="status">{{ says() }}</span>
  `,
})
export class Clock {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  protected readonly running = computed(() => this.store.state()?.running);
  protected readonly last = computed(() => this.store.state()?.last);
  protected readonly mode = computed(() => (this.running() ? 'running' : this.store.state()?.onBreak ? 'break' : 'off'));
  protected readonly time = computed(() => {
    const pause = this.store.state()?.onBreak;
    return hms(pause ? this.store.now() - pause.start : this.store.runningTotal());
  });
  protected readonly says = computed(() => {
    const r = this.running();
    return r ? this.t().saysRunning(this.store.name(r)) : this.mode() === 'break' ? this.t().saysBreak : this.t().saysOff;
  });

  protected async resume(position: number) {
    await this.store.run('start_timer', { day: this.store.today(), position });
  }
}
