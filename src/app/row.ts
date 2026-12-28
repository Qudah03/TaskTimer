import { ChangeDetectionStrategy, Component, OnDestroy, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { Combobox } from './combobox';
import { Icon } from './icon';
import { Line, Store } from './store';
import { hm, hms } from './time';

const EMPTY = { projectId: null, taskId: null, note: '', seconds: 0, taskTotal: 0 };

@Component({
  selector: 'app-row',
  imports: [Combobox, Icon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    role: 'group',
    '[class.running]': 'running()',
    '[class.break]': 'paused()',
    '[class.blank]': '!line()',
    '[attr.aria-label]': 't().row(number())',
  },
  template: `
    <div class="what">
      <app-combobox
        class="project"
        [label]="t().project"
        [options]="store.projects()"
        [value]="data().projectId"
        (picked)="save({ projectId: $event, taskId: null })"
        (added)="addProject($event)"
      />
      @if (data().projectId != null) {
        <app-combobox
          class="task"
          [label]="t().task"
          [options]="tasks()"
          [value]="data().taskId"
          (picked)="save({ taskId: $event })"
          (added)="addTask($event)"
        />
      }
    </div>
    <div class="note">
      <textarea
        #area
        rows="1"
        [attr.aria-label]="t().note"
        [placeholder]="t().note"
        [value]="note()"
        (input)="typeNote(area.value)"
        (blur)="flush()"
      ></textarea>
      @if (saved()) {
        <span class="saved" role="status"><app-icon name="check" /><span class="sr">{{ t().saved }}</span></span>
      }
    </div>
    <div class="time">
      <input
        #box
        [attr.aria-label]="t().time"
        autocomplete="off"
        [title]="running() ? t().timeLocked : t().timeHint"
        [class.zero]="!data().seconds && !running()"
        [readOnly]="running()"
        [value]="editing() ? draft() : shown()"
        (focus)="edit(box)"
        (input)="draft.set(box.value)"
        (keydown.enter)="box.blur()"
        (keydown.escape)="draft.set(before); box.blur()"
        (blur)="commit()"
      />
      @if (data().taskTotal > data().seconds) {
        <span class="all" [title]="t().inAllHint">{{ t().inAll(total()) }}</span>
      }
    </div>
    <div class="act">
      @if (isToday() && !running() && !paused()) {
        <button [class.primary]="lead()" (click)="start()"><app-icon name="start" /><span>{{ t().start }}</span></button>
      }
    </div>
  `,
})
export class Row implements OnDestroy {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  readonly day = input.required<string>();
  readonly position = input.required<number>();
  readonly number = input.required<number>();
  readonly line = input<Line | undefined>();
  /** This row's Start is the main thing to press on the screen. */
  readonly lead = input(false);

  protected readonly data = computed(() => this.line() ?? EMPTY);
  protected readonly isToday = computed(() => this.day() === this.store.today());
  protected readonly running = computed(() => !!this.line() && this.store.state()?.running?.lineId === this.line()!.id);
  protected readonly paused = computed(() => !!this.line() && this.store.state()?.onBreak?.lineId === this.line()!.id);
  protected readonly live = computed(() => (this.running() ? this.store.runningSeconds() : 0));
  protected readonly shown = computed(() => hms(this.data().seconds + this.live()));
  protected readonly total = computed(() => hm(this.data().taskTotal + this.live()));
  protected readonly tasks = computed(() => this.store.projectById().get(this.data().projectId ?? -1)?.tasks ?? []);

  private readonly savedNote = computed(() => this.data().note);
  protected readonly note = linkedSignal(() => this.savedNote());
  protected readonly saved = signal(false);
  protected readonly editing = signal(false);
  protected readonly draft = signal('');
  protected before = '';
  private timer = 0;
  private savedTimer = 0;

  protected typeNote(text: string) {
    this.note.set(text);
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.flush(), 500);
  }

  protected async flush() {
    clearTimeout(this.timer);
    this.timer = 0;
    if (this.note() === this.savedNote()) return;
    if ((await this.save({})) === undefined) return;
    this.saved.set(true);
    clearTimeout(this.savedTimer);
    this.savedTimer = window.setTimeout(() => this.saved.set(false), 1500);
  }

  ngOnDestroy() {
    if (this.timer) this.flush();
  }

  protected save(change: { projectId?: number | null; taskId?: number | null }) {
    const { projectId, taskId } = { ...this.data(), ...change };
    return this.store.run('set_line', { day: this.day(), position: this.position(), projectId, taskId, note: this.note() });
  }

  protected async addProject(name: string) {
    const projectId = await this.store.run<number>('add_project', { name });
    if (projectId != null) this.save({ projectId, taskId: null });
  }

  protected async addTask(name: string) {
    const projectId = this.data().projectId;
    const taskId = await this.store.run<number>('add_task', { projectId, name });
    if (taskId != null) this.save({ projectId, taskId });
  }

  protected start() {
    this.store.run('start_timer', { day: this.day(), position: this.position() });
  }

  protected edit(box: HTMLInputElement) {
    if (this.running()) return;
    this.before = this.shown();
    this.draft.set(this.before);
    this.editing.set(true);
    setTimeout(() => box.select());
  }

  protected commit() {
    if (!this.editing()) return;
    this.editing.set(false);
    const text = this.draft().trim();
    if (text !== this.before) {
      this.store.run('set_time', { day: this.day(), position: this.position(), text: text || '0' });
    }
  }
}
