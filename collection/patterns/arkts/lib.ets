export const LIMIT: number = 10;

function helper(a: number): number {
  return a;
}

export function add(a: number, b: number): number {
  return helper(a) + b;
}

export function scaled(n: number): number {
  return n * LIMIT;
}
