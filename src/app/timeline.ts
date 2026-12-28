import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Store, swatch } from './store';
import { clock, hm } from './time';

/** The day as a strip: timed work in project colours, breaks hatched. */
@Component({
  selector: 'app-timeline',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="track" role="img" [attr.aria-label]="summary()">
      @for (b of blocks(); track b.key) {
        <span
          class="block"
          [class.break]="b.isBreak"
          [style.left.%]="b.left"
          [style.width.%]="b.width"
          [style.background-color]="b.color"
          [title]="b.title"
        ></span>
      }
      @if (!blocks().length) {
        <span class="empty">Timed work shows here as the day goes on</span>
      }
    </div>
    <div class="hours" aria-hidden="true">
      @for (h of hours(); track h.left) {
        <span [style.left.%]="h.left">{{ h.text }}</span>
      }
    </div>
  `,
})
export class Timeline {
  private readonly store = inject(Store);

  private readonly range = computed(() => {
    const day = this.store.day();
    const all = [...(day?.segments ?? []), ...(day?.breaks ?? [])];
    if (!all.length) return null;
    const floor = (t: number) => {
      const d = new Date(t * 1000);
      return t - d.getMinutes() * 60 - d.getSeconds();
    };
    const from = floor(Math.min(...all.map((s) => s.start)));
    const to = floor(Math.max(...all.map((s) => s.end ?? this.store.now())) + 3599);
    return { from, to: Math.max(to, from + 8 * 3600) };
  });

  protected readonly blocks = computed(() => {
    const day = this.store.day();
    const range = this.range();
    if (!day || !range) return [];
    const lines = new Map(day.lines.map((l) => [l.id, l]));
    const span = range.to - range.from;
    const block = (s: { lineId: number; start: number; end: number | null }, isBreak: boolean) => {
      const end = s.end ?? this.store.now();
      const line = lines.get(s.lineId);
      const project = this.store.projectById().get(line?.projectId ?? -1);
      const task = project?.tasks.find((t) => t.id === line?.taskId);
      const name = isBreak ? 'Break' : [project?.name ?? 'No project', task?.name].filter(Boolean).join(', ');
      return {
        key: `${isBreak}${s.start}-${s.lineId}`,
        isBreak,
        left: ((s.start - range.from) / span) * 100,
        width: (Math.max(0, end - s.start) / span) * 100,
        color: isBreak ? null : swatch(project?.color),
        title: `${name}\n${clock(s.start)} to ${s.end ? clock(end) : 'now'} (${hm(end - s.start)})`,
      };
    };
    return [...day.breaks.map((b) => block(b, true)), ...day.segments.map((s) => block(s, false))];
  });

  protected readonly hours = computed(() => {
    const range = this.range();
    if (!range) return [];
    const count = Math.round((range.to - range.from) / 3600);
    const step = count > 12 ? 2 : 1;
    return Array.from({ length: Math.floor(count / step) + 1 }, (_, i) => ({
      left: ((i * step) / count) * 100,
      text: clock(range.from + i * step * 3600),
    }));
  });

  protected readonly summary = computed(
    () => this.blocks().map((b) => b.title.replace('\n', ' ')).join('; ') || 'No timed work yet',
  );
}
