import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { Icon } from './icon';
import { Store } from './store';
import { hm, shortDate } from './time';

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

@Component({
  selector: 'app-import',
  imports: [Icon],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (file(); as f) {
      <div class="heading">
        <div class="verdict">
          <h1>{{ headline() }}</h1>
          <p class="quiet">{{ fileName() }}</p>
        </div>
        <div class="actions">
          <button (click)="choose()">{{ t().chooseOther }}</button>
          <button class="primary" [disabled]="busy() || !useful()" (click)="commit()"><app-icon name="import" />{{ action() }}</button>
        </div>
      </div>
      @if (f.sheets.length > 1) {
        <div class="fields sheet"><label>
          <span>{{ t().sheet }}</span>
          <select #s (change)="load(path, s.value)">
            @for (x of f.sheets; track x) {
              <option [value]="x" [selected]="x === f.sheet">{{ x }}</option>
            }
          </select>
        </label></div>
      }
      <details class="columns" [open]="unsure()">
        <summary>{{ t().columns }}</summary>
        <div class="fields">
          @for (field of fields; track field[0]) {
            <label>
              <span>{{ t()[field[1]] }}</span>
              <select #m (change)="map(field[0], m.value)">
                <option value="" [selected]="mapping()[field[0]] == null">{{ t().notInFile }}</option>
                @for (c of f.columns; track $index) {
                  <option [value]="$index" [selected]="mapping()[field[0]] === $index">{{ c }}</option>
                }
              </select>
            </label>
          }
          <label>
            <span>{{ t().dateOrder }}</span>
            <select #o (change)="order.set(o.value); check()">
              <option value="dmy" [selected]="order() === 'dmy'">{{ t().dayFirst }}</option>
              <option value="mdy" [selected]="order() === 'mdy'">{{ t().monthFirst }}</option>
            </select>
          </label>
        </div>
      </details>
      @if (summary(); as r) {
        @if (r.duplicates) {
          <p class="hint">{{ t().duplicates(r.duplicates) }}</p>
        }
        @if (r.problemCount) {
          <div class="problems">
            <h2>{{ t().problems(r.problemCount) }}</h2>
            <ul tabindex="0" [attr.aria-label]="t().problems(r.problemCount)">
              @for (p of r.problems; track p.row) {
                <li>{{ t().problemRow(p.row, p.message) }}</li>
              }
            </ul>
          </div>
        }
        @if (r.rows.length) {
          <div class="table" tabindex="0" role="region" [attr.aria-label]="fileName()">
            <table>
              <thead>
                <tr>
                  <th class="num">{{ t().rowNumber }}</th><th>{{ t().date }}</th><th>{{ t().project }}</th><th>{{ t().task }}</th><th class="num">{{ t().time }}</th><th>{{ t().note }}</th>
                </tr>
              </thead>
              <tbody>
                @for (x of r.rows; track x.row) {
                  <tr [class.quiet]="x.duplicate">
                    <td class="num">{{ x.row }}</td>
                    <td class="nowrap">{{ x.day ? short(x.day, store.lang()) : '' }}</td>
                    <td>{{ x.project }}</td>
                    <td>{{ x.task }}</td>
                    <td class="num">{{ x.duplicate ? t().skipped : x.seconds == null ? '' : hours(x.seconds) }}</td>
                    <td>{{ x.note }}</td>
                  </tr>
                }
              </tbody>
            </table>
          </div>
        }
      }
    } @else {
      <div class="blank-state">
        @if (message()) {
          <p class="done" role="status"><app-icon name="check" />{{ message() }}</p>
          <div class="actions">
            <button class="primary" (click)="store.view.set('timesheet')">{{ t().openTimesheet }}</button>
            <button (click)="choose()">{{ t().chooseOther }}</button>
          </div>
        } @else {
          <h1>{{ t().importTitle }}</h1>
          <p>{{ t().importHint }}</p>
          <p>{{ t().importNeeds }}</p>
          <button class="primary" (click)="choose()"><app-icon name="import" />{{ t().chooseFile }}</button>
        }
      </div>
    }
  `,
})
export class ImportPage {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  protected readonly short = shortDate;
  protected readonly hours = hm;
  protected readonly fields = [
    ['date', 'date'],
    ['project', 'project'],
    ['task', 'task'],
    ['duration', 'timeSpent'],
    ['start', 'startTime'],
    ['end', 'endTime'],
    ['note', 'note'],
  ] as const;
  /** Opens the column choices when the guess leaves something needed open. */
  protected readonly unsure = signal(false);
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
    const r = this.summary();
    const t = this.t();
    if (this.mapping().project == null) return t.needsProject;
    if (!r) return '\u2026';
    if (!this.useful()) return t.nothingNew;
    const parts = [];
    if (r.entries) parts.push(`${t.entries(r.entries)} (${hm(r.seconds)})`);
    if (r.newProjects) parts.push(t.newProjects(r.newProjects));
    if (r.newTasks) parts.push(t.newTasks(r.newTasks));
    return parts.join(', ');
  });
  protected readonly action = computed(() => {
    if (this.mapping().project == null) return this.t().import;
    const n = this.summary()?.entries ?? 0;
    return n || !this.useful() ? this.t().importEntries(n) : this.t().importList;
  });

  protected async choose() {
    const path = await open({
      filters: [{ name: this.t().fileKinds, extensions: ['csv', 'tsv', 'txt', 'xlsx', 'xls', 'xlsm', 'xlsb', 'ods'] }],
    }).catch((e) => this.store.fail(e));
    if (path) this.load(path, null);
  }

  async load(path: string, sheet: string | null) {
    this.message.set('');
    try {
      const file = await invoke<Opened>('open_import', { path, sheet });
      this.path = path;
      this.file.set(file);
      const m = file.mapping;
      this.mapping.set(m);
      this.unsure.set(m.project == null || (m.date != null) !== (m.duration != null || (m.start != null && m.end != null)));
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
    if (this.mapping().project == null) return;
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
    this.message.set(this.t().imported(this.headline()));
    this.file.set(null);
    this.summary.set(null);
  }
}
