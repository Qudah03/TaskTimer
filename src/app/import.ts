import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { Store } from './store';
import { hm } from './time';

type Field = 'date' | 'project' | 'task' | 'note' | 'duration' | 'start' | 'end';
type Mapping = Record<Field, number | null>;
interface Opened {
  sheets: string[];
  sheet: string | null;
  columns: string[];
  mapping: Mapping;
}
interface Summary {
  rows: { row: number; day: string; project: string; task: string; note: string; seconds: number | null; duplicate: boolean }[];
  entries: number;
  seconds: number;
  duplicates: number;
  newProjects: number;
  newTasks: number;
  problems: { row: number; message: string }[];
  problemCount: number;
}

const many = (n: number, one: string, more = one + 's') => `${n} ${n === 1 ? one : more}`;

@Component({
  selector: 'app-import',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="bar">
      <button [class.primary]="!file()" (click)="choose()">{{ file() ? 'Choose another file' : 'Choose a CSV or Excel file' }}</button>
      @if (file()) {
        <strong><bdi>{{ fileName() }}</bdi></strong>
      }
    </div>
    @if (message()) {
      <p class="done" role="status">{{ message() }} <button class="link" (click)="store.view.set('timesheet')">Open timesheet</button></p>
    }
    @if (file(); as f) {
      <div class="mapping">
        @if (f.sheets.length > 1) {
          <label>Sheet
            <select #s (change)="load(path, s.value)">
              @for (x of f.sheets; track x) {
                <option [value]="x" [selected]="x === f.sheet">{{ x }}</option>
              }
            </select>
          </label>
        }
        @for (field of fields; track field[0]) {
          <label>{{ field[1] }}
            <select #m (change)="map(field[0], m.value)">
              <option value="" [selected]="mapping()[field[0]] == null">Not in this file</option>
              @for (c of f.columns; track $index) {
                <option [value]="$index" [selected]="mapping()[field[0]] === $index">{{ c }}</option>
              }
            </select>
          </label>
        }
        <label>Dates like 03/12
          <select #o (change)="order.set(o.value); check()">
            <option value="dmy">Day first (3 December)</option>
            <option value="mdy">Month first (March 12)</option>
          </select>
        </label>
      </div>
      @if (summary(); as r) {
        <div class="verdict">
          <p>
            {{ headline() }}
            @if (r.duplicates) {
              {{ many(r.duplicates, 'entry is', 'entries are') }} already recorded and will be skipped.
            }
          </p>
          <button class="primary" [disabled]="busy() || !useful()" (click)="commit()">{{ action() }}</button>
        </div>
        @if (r.problemCount) {
          <details open>
            <summary>{{ many(r.problemCount, 'row') }} can't be imported and will be left out</summary>
            <ul>
              @for (p of r.problems; track p.row) {
                <li>Row {{ p.row }}: {{ p.message }}</li>
              }
            </ul>
          </details>
        }
        @if (r.rows.length) {
          <div class="table">
            <table>
              <thead><tr><th>Row</th><th>Date</th><th>Project</th><th>Task</th><th>Time</th><th>Note</th></tr></thead>
              <tbody>
                @for (x of r.rows; track x.row) {
                  <tr [class.skipped]="x.duplicate">
                    <td>{{ x.row }}</td>
                    <td class="nowrap">{{ x.day }}</td>
                    <td><bdi>{{ x.project }}</bdi></td>
                    <td><bdi>{{ x.task }}</bdi></td>
                    <td class="num">{{ x.duplicate ? 'Skipped' : x.seconds == null ? '' : hours(x.seconds) }}</td>
                    <td dir="auto">{{ x.note }}</td>
                  </tr>
                }
              </tbody>
            </table>
          </div>
        }
      }
    } @else if (!message()) {
      <div class="blank">
        <p>Bring in hours you kept somewhere else, or a list of projects and tasks. You'll see every row before anything is saved.</p>
        <p>The first row should name the columns. A project column is enough for a list; hours also need a date and either a duration or start and end times.</p>
      </div>
    }
  `,
})
export class ImportPage {
  protected readonly store = inject(Store);
  protected readonly many = many;
  protected readonly hours = hm;
  protected readonly fields: [Field, string][] = [
    ['date', 'Date'],
    ['project', 'Project'],
    ['task', 'Task'],
    ['duration', 'Time spent'],
    ['start', 'Start time'],
    ['end', 'End time'],
    ['note', 'Note'],
  ];
  protected path = '';
  protected readonly file = signal<Opened | null>(null);
  protected readonly mapping = signal({} as Mapping);
  protected readonly order = signal('dmy');
  protected readonly summary = signal<Summary | null>(null);
  protected readonly message = signal('');
  protected readonly busy = signal(false);
  private check_ = 0;

  protected readonly fileName = () => this.path.split(/[\\/]/).pop();
  protected readonly useful = computed(() => {
    const r = this.summary();
    return !!r && r.entries + r.newProjects + r.newTasks > 0;
  });
  protected readonly headline = computed(() => {
    const r = this.summary()!;
    if (!this.useful()) return 'Nothing new to import.';
    const parts = [];
    if (r.entries) parts.push(`${many(r.entries, 'entry', 'entries')} (${hm(r.seconds)})`);
    if (r.newProjects) parts.push(many(r.newProjects, 'new project'));
    if (r.newTasks) parts.push(many(r.newTasks, 'new task'));
    return parts.join(', ') + '.';
  });
  protected readonly action = computed(() => {
    const n = this.summary()?.entries ?? 0;
    return n ? `Import ${many(n, 'entry', 'entries')}` : 'Import projects and tasks';
  });

  protected async choose() {
    const path = await open({
      filters: [{ name: 'CSV or Excel', extensions: ['csv', 'tsv', 'txt', 'xlsx', 'xls', 'xlsm', 'xlsb', 'ods'] }],
    }).catch((e) => this.store.fail(e));
    if (path) this.load(path, null);
  }

  async load(path: string, sheet: string | null) {
    this.message.set('');
    try {
      const file = await invoke<Opened>('open_import', { path, sheet });
      this.path = path;
      this.file.set(file);
      this.mapping.set(file.mapping);
      this.check();
    } catch (e) {
      this.store.fail(e);
    }
  }

  protected map(field: Field, value: string) {
    this.mapping.update((m) => ({ ...m, [field]: value === '' ? null : +value }));
    this.check();
  }

  private args(commit: boolean) {
    return { path: this.path, sheet: this.file()!.sheet, mapping: this.mapping(), order: this.order(), commit };
  }

  protected async check() {
    const turn = ++this.check_;
    this.summary.set(null);
    try {
      const summary = await invoke<Summary>('run_import', this.args(false));
      if (turn === this.check_) this.summary.set(summary);
    } catch (e) {
      this.store.fail(e);
    }
  }

  protected async commit() {
    this.busy.set(true);
    const done = await this.store.run<Summary>('run_import', this.args(true));
    this.busy.set(false);
    if (!done) return;
    this.summary.set(done);
    this.message.set(`Imported: ${this.headline()}`);
    this.file.set(null);
    this.summary.set(null);
  }
}
