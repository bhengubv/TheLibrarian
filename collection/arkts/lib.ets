export function add(a: number, b: number): number {
  return helper(a) + b;
}

function helper(a: number): number {
  return a;
}

export const table: Record<string, number> = { one: 1, two: 2, three: 3 };
