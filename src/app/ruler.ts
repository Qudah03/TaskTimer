import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Store, swatch } from './store';
import { clock, hm } from './time';

/** The day against a ruler of hours: solid for work in project colours, hollow for breaks. */
@Component({
  selector: 'app-ruler',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="track" role="img" [attr.aria-label]="summary()">
      @for (b of blocks(); track b.key) {
        <span
          class="block"
          [class.break]="b.isBreak"
          [style.left.%]="b.left"
          [style.width.%]="b.width"
          [style.background]="b.color"
          [title]="b.title"
        ></span>
      }
    </div>
    <div class="hours" aria-hidden="true">
      @for (h of hours(); track h.left) {
        <span [class.minor]="h.minor" [style.left.%]="h.left">{{ h.text }}</span>
      }
    </div>
  `,
})
export class Ruler {
  private readonly store = inject(Store);

  /** Whole hours around the day's work, never less than 8:00 to 17:00. */
  private readonly range = computed(() => {
    const day = this.store.day();
    const [y, m, d] = (day?.day ?? this.store.viewDay()).split('-').map(Number);
    const at = (h: number) => new Date(y, m - 1, d, h).getTime() / 1000;
    const all = [...(day?.segments ?? []), ...(day?.breaks ?? [])];
    const hour = (t: number) => {
      const x = new Date(t * 1000);
      return t - x.getMinutes() * 60 - x.getSeconds();
    };
    return {
      from: Math.min(at(8), ...all.map((s) => hour(s.start))),
      to: Math.max(at(17), ...all.map((s) => hour((s.end ?? this.store.now()) + 3599))),
    };
  });

  protected readonly blocks = computed(() => {
    const day = this.store.day();
    if (!day) return [];
    const { from, to } = this.range();
    const t = this.store.t();
    const lines = new Map(day.lines.map((l) => [l.id, l]));
    const block = (s: { lineId: number; start: number; end: number | null }, isBreak: boolean) => {
      const end = s.end ?? this.store.now();
      const line = lines.get(s.lineId);
      const project = this.store.projectById().get(line?.projectId ?? -1);
      const task = project?.tasks.find((x) => x.id === line?.taskId)?.name ?? '';
      const name = isBreak ? t.onBreak : this.store.name({ project: project?.name ?? '', task });
      return {
        key: `${isBreak}${s.start}-${s.lineId}`,
        isBreak,
        left: ((s.start - from) / (to - from)) * 100,
        width: (Math.max(0, end - s.start) / (to - from)) * 100,
        color: isBreak ? null : swatch(project?.color),
        title: `${name}\n${clock(s.start)} ${t.until} ${s.end ? clock(end) : t.now} (${hm(end - s.start)})`,
      };
    };
    return [...day.breaks.map((b) => block(b, true)), ...day.segments.map((s) => block(s, false))];
  });

  protected readonly hours = computed(() => {
    const { from, to } = this.range();
    const count = Math.round((to - from) / 3600);
    return Array.from({ length: count + 1 }, (_, i) => ({
      left: (i / count) * 100,
      text: String(new Date((from + i * 3600) * 1000).getHours()),
      minor: i % (count > 14 ? 4 : 2) !== 0,
    }));
  });

  protected readonly summary = computed(
    () => this.blocks().map((b) => b.title.replace('\n', ' ')).join('; ') || this.store.t().noTimedWork,
  );
}
