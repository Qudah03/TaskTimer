import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { Store, Task, swatch } from './store';
import { hm } from './time';

@Component({
  selector: 'app-projects',
  imports: [NgTemplateOutlet],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="bar">
      <form (submit)="$event.preventDefault(); add('add_project', { name: name.value }, name)">
        <input #name aria-label="New project name" placeholder="New project" dir="auto" autocomplete="off" />
        <button>Add project</button>
      </form>
      <span class="push"></span>
      @if (anyArchived()) {
        <label class="check"><input type="checkbox" [checked]="all()" (change)="all.set(!all())" /> Show archived</label>
      }
    </div>
    <div class="projects">
      @for (p of shown(); track p.id) {
        <section [class.archived]="p.archived">
          <div class="item head">
            <span class="swatch" [style.background]="tint(p.color)"></span>
            <ng-container *ngTemplateOutlet="item; context: { $implicit: p, kind: 'project' }" />
          </div>
          @for (t of p.tasks; track t.id) {
            @if (all() || !t.archived) {
              <div class="item" [class.archived]="t.archived">
                <ng-container *ngTemplateOutlet="item; context: { $implicit: t, kind: 'task' }" />
              </div>
            }
          }
          <form (submit)="$event.preventDefault(); add('add_task', { projectId: p.id, name: task.value }, task)">
            <input #task [attr.aria-label]="'New task in ' + p.name" placeholder="New task" dir="auto" autocomplete="off" />
            <button class="small">Add task</button>
          </form>
        </section>
      } @empty {
        <p class="blank">No projects yet. Add one above, type one into the day sheet, or import a list.</p>
      }
    </div>

    <ng-template #item let-x let-kind="kind">
      <input #box class="name" dir="auto" [value]="x.name" [attr.aria-label]="'Rename ' + x.name" (change)="rename(kind, x, box)" (keydown.enter)="box.blur()" />
      <span class="num">{{ hours(x.seconds) }}</span>
      <button class="small" (click)="store.run('set_archived', { kind, id: x.id, archived: !x.archived })">
        {{ x.archived ? 'Restore' : 'Archive' }}
      </button>
      <button class="small" [style.visibility]="x.seconds ? 'hidden' : ''" (click)="store.run('delete_unused', { kind, id: x.id })">Delete</button>
    </ng-template>
  `,
})
export class Projects {
  protected readonly store = inject(Store);
  protected readonly all = signal(false);
  protected readonly tint = swatch;
  protected readonly hours = hm;
  protected readonly anyArchived = computed(() => this.store.projects().some((p) => p.archived || p.tasks.some((t) => t.archived)));
  protected readonly shown = computed(() => this.store.projects().filter((p) => this.all() || !p.archived));

  protected async add(command: string, args: Record<string, unknown>, box: HTMLInputElement) {
    if ((await this.store.run(command, args)) != null) box.value = '';
    box.focus();
  }

  protected async rename(kind: string, x: Task, box: HTMLInputElement) {
    await this.store.run('rename', { kind, id: x.id, name: box.value });
    const list: Task[] = kind === 'project' ? this.store.projects() : this.store.projects().flatMap((p) => p.tasks);
    box.value = list.find((y) => y.id === x.id)?.name ?? x.name;
  }
}
