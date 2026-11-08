export const enum Limit {
  Max = 1
}

export class Catalogue {
  private entries: Record<string, string> = {};
  public constructor() {}
  public get count(): number {
    return Object.keys(this.entries).length;
  }
  public add(key: string, value: string): void {
    this.entries[key] = value;
  }
  public describe(): string {
    return `Catalogue with ${Object.keys(this.entries).length} entries`;
  }
}
