import { ChangeDetectionStrategy, Component, OnDestroy, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { Combobox } from './combobox';
import { Line, Store } from './store';
import { hm, hms } from './time';

const EMPTY = { projectId: null, taskId: null, note: '', seconds: 0, taskTotal: 0 };

@Component({
  selector: 'app-row',
  imports: [Combobox],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { '[class.running]': 'running()', '[class.paused]': 'paused()', role: 'group', '[attr.aria-label]': '"Row " + (position() + 1)' },
  template: `
    <div class="what">
      <app-combobox
        label="Project"
        [options]="store.projects()"
        [value]="data().projectId"
        (picked)="save({ projectId: $event, taskId: null })"
        (added)="addProject($event)"
      />
      <app-combobox
        label="Task"
        [options]="tasks()"
        [value]="data().taskId"
        [disabled]="data().projectId == null"
        (picked)="save({ taskId: $event })"
        (added)="addTask($event)"
      />
    </div>
    <textarea
      #area
      aria-label="Note"
      placeholder="Note"
      dir="auto"
      [value]="note()"
      (input)="typeNote(area.value)"
      (blur)="flush()"
    ></textarea>
    <div class="time">
      <input
        #box
        aria-label="Time on this row"
        autocomplete="off"
        [title]="running() ? 'Pause to change this' : 'Type a time, like 1:30 or 1.5'"
        [readOnly]="running()"
        [value]="editing() ? draft() : shown()"
        (focus)="edit(box)"
        (input)="draft.set(box.value)"
        (keydown.enter)="box.blur()"
        (keydown.escape)="draft.set(shown()); box.blur()"
        (blur)="commit()"
      />
      @if (data().taskId != null) {
        <span class="total" title="All time ever recorded on this task">{{ total() }} in all</span>
      }
    </div>
    <div class="act">
      @if (running()) {
        <button class="primary" (click)="store.run('pause_timer')">Pause</button>
      } @else if (paused()) {
        <button class="primary" (click)="store.run('resume_timer')">Resume</button>
      } @else if (isToday()) {
        <button (click)="start()">Start</button>
      }
    </div>
  `,
})
export class Row implements OnDestroy {
  protected readonly store = inject(Store);
  readonly day = input.required<string>();
  readonly position = input.required<number>();
  readonly line = input<Line | undefined>();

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
  protected readonly editing = signal(false);
  protected readonly draft = signal('');
  private before = '';
  private timer = 0;

  protected typeNote(text: string) {
    this.note.set(text);
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.flush(), 400);
  }

  protected flush() {
    clearTimeout(this.timer);
    this.timer = 0;
    if (this.note() !== this.savedNote()) this.save({});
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
