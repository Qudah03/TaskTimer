import { ChangeDetectionStrategy, Component, ElementRef, computed, inject, input, output, signal, viewChild } from '@angular/core';
import { Store, swatch } from './store';

export interface Option {
  id: number;
  name: string;
  archived: boolean;
  color?: number | null;
}

let nextId = 0;

/** Type to search, pick with mouse or keyboard, or add what was typed. */
@Component({
  selector: 'app-combobox',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (selected()?.color !== undefined) {
      <span class="swatch" [style.background]="tint(selected()!.color)"></span>
    }
    <input
      #box
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      aria-autocomplete="list"
      [class.with-swatch]="selected()?.color !== undefined"
      [attr.aria-label]="label()"
      [attr.aria-expanded]="open()"
      [attr.aria-controls]="uid"
      [attr.aria-activedescendant]="open() && choices().length ? uid + '-' + active() : null"
      [placeholder]="label()"
      [disabled]="disabled()"
      [value]="open() ? query() : (selected()?.name ?? '')"
      (focus)="box.select()"
      (click)="show()"
      (input)="type(box.value)"
      (keydown)="key($event)"
      (blur)="close()"
    />
    @if (open()) {
      <div class="popup" [style]="place()" (mousedown)="$event.preventDefault()">
        <ul role="listbox" [id]="uid" [attr.aria-label]="label()">
          @for (c of choices(); track $index) {
            <li
              role="option"
              [id]="uid + '-' + $index"
              [attr.aria-selected]="$index === active()"
              (mousemove)="active.set($index)"
              (click)="choose($index)"
            >
              @if (c.kind === 'option') {
                @if (c.option.color !== undefined) {
                  <span class="swatch" [style.background]="tint(c.option.color)"></span>
                }
                <span>{{ c.option.name }}</span>
                @if (c.option.archived) {
                  <small>{{ t().archived }}</small>
                }
              } @else if (c.kind === 'add') {
                <span>{{ t().add(c.name) }}</span>
              } @else {
                <span class="quiet">{{ t().clear }}</span>
              }
            </li>
          } @empty {
            <li class="quiet none">{{ t().typeFirst }}</li>
          }
        </ul>
        @if (hasArchived()) {
          <label class="check"><input type="checkbox" [checked]="all()" (change)="all.set(!all())" /> {{ t().showArchived }}</label>
        }
      </div>
    }
  `,
})
export class Combobox {
  readonly label = input.required<string>();
  readonly options = input.required<Option[]>();
  readonly value = input<number | null>(null);
  readonly disabled = input(false);
  readonly picked = output<number | null>();
  readonly added = output<string>();

  protected readonly uid = `combo-${nextId++}`;
  protected readonly t = inject(Store).t;
  protected readonly tint = swatch;
  protected readonly open = signal(false);
  protected readonly query = signal('');
  protected readonly typed = signal(false);
  protected readonly active = signal(0);
  protected readonly all = signal(false);
  protected readonly place = signal<Record<string, string>>({});
  private readonly box = viewChild.required<ElementRef<HTMLInputElement>>('box');
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  protected readonly selected = computed(() => this.options().find((o) => o.id === this.value()));
  protected readonly hasArchived = computed(() => this.options().some((o) => o.archived));
  protected readonly choices = computed(() => {
    const text = this.typed() ? this.query().trim().toLowerCase() : '';
    const found = this.options()
      .filter((o) => (this.all() || !o.archived) && o.name.toLowerCase().includes(text))
      .sort((a, b) => Number(b.name.toLowerCase().startsWith(text)) - Number(a.name.toLowerCase().startsWith(text)));
    const list: ({ kind: 'option'; option: Option } | { kind: 'add'; name: string } | { kind: 'clear' })[] =
      found.map((option) => ({ kind: 'option', option }));
    if (text && !this.options().some((o) => o.name.toLowerCase() === text)) {
      list.push({ kind: 'add', name: this.query().trim() });
    }
    if (!text && this.value() != null) list.push({ kind: 'clear' });
    return list;
  });

  protected show() {
    if (this.open() || this.disabled()) return;
    const r = this.host.nativeElement.getBoundingClientRect();
    const below = window.innerHeight - r.bottom;
    const up = below < 240 && r.top > below;
    this.place.set({
      left: `${r.left}px`,
      width: `${Math.min(Math.max(r.width, 224), window.innerWidth - r.left - 8)}px`,
      'max-height': `${Math.min(300, (up ? r.top : below) - 12)}px`,
      [up ? 'bottom' : 'top']: `${up ? window.innerHeight - r.top + 2 : r.bottom + 2}px`,
    });
    this.query.set(this.selected()?.name ?? '');
    this.typed.set(false);
    const at = this.choices().findIndex((c) => c.kind === 'option' && c.option.id === this.value());
    this.active.set(Math.max(0, at));
    this.open.set(true);
  }

  protected type(text: string) {
    this.show();
    this.query.set(text);
    this.typed.set(true);
    this.active.set(0);
  }

  protected close() {
    this.open.set(false);
    this.box().nativeElement.value = this.selected()?.name ?? '';
  }

  protected choose(i: number) {
    const c = this.choices()[i];
    this.close();
    if (!c) return;
    if (c.kind === 'option') this.picked.emit(c.option.id);
    else if (c.kind === 'add') this.added.emit(c.name);
    else this.picked.emit(null);
  }

  protected key(e: KeyboardEvent) {
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (step) {
      e.preventDefault();
      if (!this.open()) return this.show();
      const n = this.choices().length;
      if (n) this.active.set((this.active() + step + n) % n);
      document.getElementById(`${this.uid}-${this.active()}`)?.scrollIntoView({ block: 'nearest' });
    } else if (e.key === 'Enter' && this.open()) {
      e.preventDefault();
      if (this.typed() && !this.query().trim()) {
        this.close();
        this.picked.emit(null);
      } else this.choose(this.active());
    } else if (e.key === 'Escape' && this.open()) {
      e.stopPropagation();
      this.close();
    }
  }
}
