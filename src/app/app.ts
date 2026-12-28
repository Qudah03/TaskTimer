import { ChangeDetectionStrategy, Component, ElementRef, computed, effect, inject, viewChild } from '@angular/core';
import { Clock } from './clock';
import { DaySheet } from './day';
import { Icon } from './icon';
import { ImportPage } from './import';
import { Projects } from './projects';
import { Store, View } from './store';
import { Timesheet } from './timesheet';
import { clock, hm, isoDate, longDate } from './time';

@Component({
  selector: 'app-root',
  imports: [Clock, DaySheet, Icon, ImportPage, Projects, Timesheet],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (store.state()) {
      <header>
        <nav>
          @for (v of views; track v) {
            <button [attr.aria-current]="store.view() === v ? 'page' : null" (click)="store.view.set(v)">
              <app-icon [name]="v" />{{ t()[v] }}
            </button>
          }
        </nav>
        <div class="lang" role="group" [attr.aria-label]="t().language">
          <button lang="en" title="English" [attr.aria-pressed]="store.lang() === 'en'" (click)="store.setLang('en')">EN</button>
          <button lang="de" title="Deutsch" [attr.aria-pressed]="store.lang() === 'de'" (click)="store.setLang('de')">DE</button>
        </div>
      </header>
      <app-clock />
      <main>
        @switch (store.view()) {
          @case ('day') { <app-day class="page" /> }
          @case ('timesheet') { @defer (on immediate) { <app-timesheet class="page" /> } }
          @case ('projects') { @defer (on immediate) { <app-projects class="page" /> } }
          @case ('import') { @defer (on immediate) { <app-import class="page" /> } }
        }
      </main>
    }

    @if (store.error()) {
      <div class="toast" role="alert">
        <span>{{ store.error() }}</span>
        <button class="plain" [attr.aria-label]="t().close" (click)="store.error.set('')"><app-icon name="close" /></button>
      </div>
    }

    <dialog #gap (cancel)="$event.preventDefault()" aria-labelledby="gap-title" aria-describedby="gap-text">
      @if (gapText(); as text) {
        <h1 id="gap-title">{{ t().awayTitle }}</h1>
        <p id="gap-text">{{ text }}</p>
        <div class="actions">
          <button (click)="store.run('resolve_gap', { keep: true })">{{ t().count }}</button>
          <button class="primary" (click)="store.run('resolve_gap', { keep: false })">{{ t().leaveOut }}</button>
        </div>
      }
    </dialog>
  `,
})
export class App {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  protected readonly views: View[] = ['day', 'timesheet', 'projects', 'import'];
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('gap');

  protected readonly gapText = computed(() => {
    const s = this.store.state();
    if (!s?.gap || !s.running) return null;
    const { start, end } = s.gap;
    const lang = this.store.lang();
    const days = [start, end].map((x) => isoDate(new Date(x * 1000)));
    const [a, b] = [start, end].map((x, i) => (days[0] === days[1] ? clock(x) : `${longDate(days[i], lang)}, ${clock(x)}`));
    return this.t().awayText(this.store.name(s.running), this.t().awayWhen(a, b), hm(end - start));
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
