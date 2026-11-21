// A natural 20 or a 1, as the dice land: `CritFlash` lights the screen for it.
// Each one is new (`key`), so two in a row both show.

export const crit: { kind: "crit" | "fumble" | null; key: number } = $state({ kind: null, key: 0 });

export function flashCrit(kind: "crit" | "fumble") {
  crit.kind = kind;
  crit.key++;
}
