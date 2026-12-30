/**
 * Bounded insertion-ordered Set that evicts the oldest entry once `maxSize` is reached.
 * Keeps long-running UI decode caches bounded in memory.
 */
export class BoundedSet<T> {
  private readonly set = new Set<T>();

  constructor(private readonly maxSize: number) {}

  has(item: T): boolean {
    return this.set.has(item);
  }

  add(item: T): void {
    if (this.set.has(item)) {
      this.set.delete(item);
    } else if (this.set.size >= this.maxSize) {
      const oldest = this.set.values().next().value;
      if (oldest !== undefined) {
        this.set.delete(oldest);
      }
    }
    this.set.add(item);
  }
}

// Shared bounded cache of decoded grid card IDs so preloaded cards render immediately at opacity-100.
export const decodedCardIds = new BoundedSet<number>(500);
