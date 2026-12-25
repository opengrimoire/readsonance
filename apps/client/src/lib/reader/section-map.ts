/** The indexes of the same sections in Rust and in the page layout. */
export class SectionMap {
  readonly #toLayout = new Map<number, number>();
  readonly #toLocator = new Map<number, number>();

  /**
   * Joins two lists in the same order. One can have sections that the other one leaves out.
   *
   * @param paths - The paths of the sections in Rust.
   * @param sections - The sections of the page layout.
   */
  constructor(paths: readonly string[], sections: readonly { readonly id: string }[]) {
    let from = 0;
    paths.forEach((path, index) => {
      const found = sections.findIndex((section, at) => at >= from && section.id === path);
      if (found < 0) return;
      this.#toLayout.set(index, found);
      this.#toLocator.set(found, index);
      from = found + 1;
    });
  }

  /** The index in the page layout of a section of a locator. */
  toLayout(section: number): number | undefined {
    return this.#toLayout.get(section);
  }

  /** The section of a locator for an index of the page layout. */
  toLocator(index: number): number | undefined {
    return this.#toLocator.get(index);
  }
}
