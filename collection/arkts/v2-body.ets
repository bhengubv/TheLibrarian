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
    const n = Object.keys(this.entries).length;
    return `Catalogue with ${n} entries`;
  }
}
