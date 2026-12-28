import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { Icon } from './icon';
import { Store, Task, swatch } from './store';
import { hm } from './time';

@Component({
  selector: 'app-projects',
  imports: [Icon, NgTemplateOutlet],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <h1 class="sr">{{ t().projects }}</h1>
    <div class="heading">
      <form (submit)="$event.preventDefault(); add('add_project', { name: name.value }, name)">
        <input #name [attr.aria-label]="t().newProject" [placeholder]="t().newProject" autocomplete="off" />
        <button class="primary"><app-icon name="add" />{{ t().addProject }}</button>
      </form>
      @if (anyArchived()) {
        <label class="check"><input type="checkbox" [checked]="all()" (change)="all.set(!all())" /> {{ t().showArchived }}</label>
      }
    </div>
    <div class="projects">
      @for (p of shown(); track p.id) {
        <section>
          <div class="item head" [class.archived]="p.archived">
            <span class="swatch" [style.background]="tint(p.color)"></span>
            <ng-container *ngTemplateOutlet="item; context: { $implicit: p, kind: 'project' }" />
          </div>
          @for (x of p.tasks; track x.id) {
            @if (all() || !x.archived) {
              <div class="item" [class.archived]="x.archived || p.archived">
                <span></span>
                <ng-container *ngTemplateOutlet="item; context: { $implicit: x, kind: 'task' }" />
              </div>
            }
          }
          @if (!p.archived) {
            <form class="item" (submit)="$event.preventDefault(); add('add_task', { projectId: p.id, name: task.value }, task)">
              <span></span>
              <input #task class="name" [attr.aria-label]="t().newTaskIn(p.name)" [placeholder]="t().newTask" autocomplete="off" />
              <button class="plain" [attr.aria-label]="t().newTaskIn(p.name)" [title]="t().addTask"><app-icon name="add" /></button>
            </form>
          }
        </section>
      } @empty {
        <div class="blank-state">
          <h2>{{ t().noProjects }}</h2>
          <p>{{ t().noProjectsHint }}</p>
        </div>
      }
    </div>

    <ng-template #item let-x let-kind="kind">
      <input #box class="name" [value]="x.name" [attr.aria-label]="t().rename(x.name)" (change)="rename(kind, x, box)" (keydown.enter)="box.blur()" />
      <span class="num">{{ hours(x.seconds) }}</span>
      @if (x.archived) {
        <button class="plain" [attr.aria-label]="t().restore(x.name)" [title]="t().restore(x.name)" (click)="archive(kind, x, false)"><app-icon name="restore" /></button>
      } @else {
        <button class="plain" [attr.aria-label]="t().archive(x.name)" [title]="t().archive(x.name)" (click)="archive(kind, x, true)"><app-icon name="archive" /></button>
      }
      @if (!x.seconds) {
        <button class="plain" [attr.aria-label]="t().deleteNamed(x.name)" [title]="t().deleteNamed(x.name)" (click)="store.run('delete_unused', { kind, id: x.id })"><app-icon name="delete" /></button>
      }
    </ng-template>
  `,
})
export class Projects {
  protected readonly store = inject(Store);
  protected readonly t = this.store.t;
  protected readonly all = signal(false);
  protected readonly tint = swatch;
  protected readonly hours = hm;
  protected readonly anyArchived = computed(() => this.store.projects().some((p) => p.archived || p.tasks.some((t) => t.archived)));
  protected readonly shown = computed(() => this.store.projects().filter((p) => this.all() || !p.archived));

  protected async add(command: string, args: Record<string, unknown>, box: HTMLInputElement) {
    if ((await this.store.run(command, args)) != null) box.value = '';
    box.focus();
  }

  protected archive(kind: string, x: Task, archived: boolean) {
    return this.store.run('set_archived', { kind, id: x.id, archived });
  }

  protected async rename(kind: string, x: Task, box: HTMLInputElement) {
    await this.store.run('rename', { kind, id: x.id, name: box.value });
    const list: Task[] = kind === 'project' ? this.store.projects() : this.store.projects().flatMap((p) => p.tasks);
    box.value = list.find((y) => y.id === x.id)?.name ?? x.name;
  }
}
