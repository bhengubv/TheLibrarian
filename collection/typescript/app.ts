import { add, table } from "./lib";

export function main(): number {
  return add(1, 2) + Object.keys(table).length;
}
