/** Adds a function that the web view does not have. A property like the ones of the language. */
function add(owner: object, name: string, value: unknown): void {
  if (name in owner) return;
  Object.defineProperty(owner, name, { value, configurable: true, writable: true });
}

function mapGroupBy<Item, Key>(
  items: Iterable<Item>,
  keyOf: (item: Item, index: number) => Key,
): Map<Key, Item[]> {
  const groups = new Map<Key, Item[]>();
  let index = 0;
  for (const item of items) {
    const key = keyOf(item, index);
    const group = groups.get(key);
    if (group) group.push(item);
    else groups.set(key, [item]);
    index += 1;
  }
  return groups;
}

function objectGroupBy<Item>(
  items: Iterable<Item>,
  keyOf: (item: Item, index: number) => PropertyKey,
): Record<PropertyKey, Item[]> {
  const groups = Object.create(null) as Record<PropertyKey, Item[]>;
  for (const [key, members] of mapGroupBy(items, (item, index) => {
    const key = keyOf(item, index);
    return typeof key === "symbol" ? key : String(key);
  })) {
    groups[key] = members;
  }
  return groups;
}

function withResolvers<Value>(): PromiseWithResolvers<Value> {
  let resolve!: PromiseWithResolvers<Value>["resolve"];
  let reject!: PromiseWithResolvers<Value>["reject"];
  const promise = new Promise<Value>((accept, refuse) => {
    resolve = accept;
    reject = refuse;
  });
  return { promise, resolve, reject };
}

function canParse(address: string | URL, base?: string | URL): boolean {
  try {
    new URL(address, base);
    return true;
  } catch {
    return false;
  }
}

function toWellFormed(this: string): string {
  return this.replace(/\p{Surrogate}/gu, "\uFFFD");
}

/**
 * Adds what this app and `foliate-js` use and an older web view does not have. A phone can have one
 * of 2023, because its owner decides when to update it. `tsconfig.json` allows only these functions
 * of the language after ES2023.
 */
export function completePlatform(): void {
  add(Map, "groupBy", mapGroupBy);
  add(Object, "groupBy", objectGroupBy);
  add(Promise, "withResolvers", withResolvers);
  add(URL, "canParse", canParse);
  add(String.prototype, "toWellFormed", toWellFormed);
}
