import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';

/**
 * Drawn for Stint on a 20 unit grid: 2 unit strokes, square ends, sharp
 * corners. Solid shapes are recorded time; outlines are containers.
 */
const ICONS = {
  day: ['M3 3h14v14H3z M6 13.5h8', 'M6 6h5v3.5H6z'],
  timesheet: ['', 'M3 3h14v3.5H3z M3 8.25h9v3.5H3z M3 13.5h5V17H3z'],
  projects: ['M3 16V4h5.5l2 3H17v9z', ''],
  import: ['M10 2v9 M6 7.5l4 4 4-4 M3 13v4h14v-4', ''],
  export: ['M10 12V3 M6 6.5l4-4 4 4 M3 13v4h14v-4', ''],
  start: ['', 'M5 3l12 7-12 7z'],
  pause: ['', 'M4 3h4.5v14H4z M11.5 3H16v14h-4.5z'],
  stop: ['', 'M4 4h12v12H4z'],
  previous: ['M12.5 4l-6 6 6 6', ''],
  next: ['M7.5 4l6 6-6 6', ''],
  add: ['M10 4v12 M4 10h12', ''],
  archive: ['M3 4h14v4H3z M4.5 8v8.5h11V8', 'M8 10.5h4v2H8z'],
  restore: ['M4 3v5h5 M4.6 8A6.2 6.2 0 1 1 4.4 13', ''],
  delete: ['M3 5.5h14 M7.5 5V3h5v2 M5 5.5L6 17h8l1-11.5', ''],
  check: ['M3.5 10.5l4.5 4.5 8.5-10', ''],
  shrink: ['M3 3h14v14H3z', 'M9.5 10.5h5v4h-5z'],
  grow: ['M11.5 3H17v5.5 M17 3l-6.5 6.5 M8.5 17H3v-5.5 M3 17l6.5-6.5', ''],
  close: ['M5 5l10 10 M15 5L5 15', ''],
} as const;

export type IconName = keyof typeof ICONS;

@Component({
  selector: 'app-icon',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <svg viewBox="0 0 20 20" aria-hidden="true" focusable="false">
      @if (paths()[0]) {
        <path [attr.d]="paths()[0]" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="square" />
      }
      @if (paths()[1]) {
        <path [attr.d]="paths()[1]" fill="currentColor" />
      }
    </svg>
  `,
})
export class Icon {
  readonly name = input.required<IconName>();
  protected readonly paths = computed(() => ICONS[this.name()]);
}
